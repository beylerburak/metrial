//! Cron jobs of a subscription: panel-managed scheduled commands, run as the subscription user
//! by a systemd timer inside the subscription's slice. The DB is the source of truth; units
//! follow it (suspend disables every timer, resume restores the enabled ones).

mod manage;

pub use manage::{CronChanges, NewCronJob, create, remove, run_now, set_enabled, update};

use chrono::{DateTime, TimeZone, Utc};
use serde::Serialize;
use sqlx::PgConnection;

use super::{
    Core, CoreError, CoreResult, blocking,
    slice::{self, Owner},
};
use crate::hosting::{cron as host, systemd::Limits};
use crate::privsep::ops::units::CronWire;

/// Most jobs one subscription may have.
pub const MAX_JOBS: i64 = 100;
/// Timeout of a new job unless given: one hour.
pub const DEFAULT_TIMEOUT_SECS: i32 = 3600;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct CronJob {
    pub id: i64,
    pub subscription_id: i64,
    pub schedule: String,
    pub command: String,
    pub timeout_secs: i32,
    pub enabled: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// One run, rebuilt from the journal (empty without systemd, e.g. in dev mode).
#[derive(Debug, Clone, Serialize)]
pub struct CronRun {
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub duration_ms: Option<i64>,
    /// `0` on success; `null` when killed, timed out or still running.
    pub exit_code: Option<i32>,
    /// `success`, `exit-code`, `timeout`, `signal`, `running`, ...
    pub result: String,
    /// Last lines of output (bounded).
    pub output: String,
}

#[derive(Debug, Serialize)]
pub struct CronJobView {
    #[serde(flatten)]
    pub job: CronJob,
    /// English description of the schedule, e.g. "every day at 03:00".
    pub description: String,
    pub last_run: Option<CronRun>,
}

/// A schedule checked without saving anything.
#[derive(Debug, Serialize)]
pub struct CronPreview {
    pub schedule: String,
    pub description: String,
    /// The systemd `OnCalendar=` values it becomes.
    pub on_calendar: Vec<String>,
}

fn io_invalid(e: std::io::Error) -> CoreError {
    CoreError::invalid(e.to_string())
}

/// Validates a schedule and describes it.
pub fn preview(schedule: &str) -> CoreResult<CronPreview> {
    let schedule = schedule.trim().to_string();
    let on_calendar = host::to_on_calendar(&schedule).map_err(io_invalid)?;
    let description = host::describe(&schedule).map_err(io_invalid)?;
    Ok(CronPreview {
        schedule,
        description,
        on_calendar,
    })
}

fn describe(schedule: &str) -> String {
    host::describe(schedule).unwrap_or_else(|_| schedule.to_string())
}

fn run_view(r: host::Run) -> CronRun {
    let at = |ms: i64| Utc.timestamp_millis_opt(ms).single().unwrap_or_default();
    CronRun {
        started_at: at(r.started_ms),
        finished_at: r.ended_ms.map(at),
        duration_ms: r.ended_ms.map(|end| (end - r.started_ms).max(0)),
        exit_code: r.exit_code,
        result: r.result,
        output: r.output_tail,
    }
}

async fn jobs_of(conn: &mut PgConnection, subscription_id: i64) -> CoreResult<Vec<CronJob>> {
    Ok(sqlx::query_as::<_, CronJob>(
        "SELECT * FROM cron_jobs WHERE subscription_id = $1 ORDER BY id",
    )
    .bind(subscription_id)
    .fetch_all(conn)
    .await?)
}

async fn job_row(conn: &mut PgConnection, id: i64) -> CoreResult<CronJob> {
    sqlx::query_as::<_, CronJob>("SELECT * FROM cron_jobs WHERE id = $1")
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or_else(|| CoreError::not_found("cron job"))
}

async fn sys_user(core: &Core, subscription_id: i64) -> CoreResult<String> {
    sqlx::query_scalar("SELECT sys_user FROM subscriptions WHERE id = $1")
        .bind(subscription_id)
        .fetch_optional(&core.db)
        .await?
        .ok_or_else(|| CoreError::not_found("subscription"))
}

/// Newest `limit` runs of each job, in one blocking call.
async fn runs_of(
    core: &Core,
    user: String,
    ids: Vec<i64>,
    limit: usize,
) -> CoreResult<Vec<Vec<CronRun>>> {
    let hosting = core.host();
    blocking("reading the job history failed", move || {
        ids.iter()
            .map(|id| {
                hosting
                    .cron_runs(&user, *id, limit)
                    .map(|runs| runs.into_iter().map(run_view).collect())
            })
            .collect()
    })
    .await
}

/// The jobs of a subscription with their last run.
pub async fn list(core: &Core, subscription_id: i64) -> CoreResult<Vec<CronJobView>> {
    let user = sys_user(core, subscription_id).await?;
    let mut conn = core.db.acquire().await?;
    let jobs = jobs_of(&mut conn, subscription_id).await?;
    drop(conn);
    let ids = jobs.iter().map(|j| j.id).collect();
    let runs = runs_of(core, user, ids, 1).await?;
    Ok(jobs
        .into_iter()
        .zip(runs)
        .map(|(job, runs)| CronJobView {
            description: describe(&job.schedule),
            last_run: runs.into_iter().next(),
            job,
        })
        .collect())
}

pub async fn get(core: &Core, id: i64) -> CoreResult<CronJobView> {
    let mut conn = core.db.acquire().await?;
    let job = job_row(&mut conn, id).await?;
    drop(conn);
    let user = sys_user(core, job.subscription_id).await?;
    let last_run = runs_of(core, user, vec![id], 1)
        .await?
        .remove(0)
        .into_iter()
        .next();
    Ok(CronJobView {
        description: describe(&job.schedule),
        last_run,
        job,
    })
}

/// The newest `limit` (1..=50, default 20) runs of a job, newest first.
pub async fn runs(core: &Core, id: i64, limit: Option<usize>) -> CoreResult<Vec<CronRun>> {
    let mut conn = core.db.acquire().await?;
    let job = job_row(&mut conn, id).await?;
    drop(conn);
    let user = sys_user(core, job.subscription_id).await?;
    let limit = limit.unwrap_or(20).clamp(1, 50);
    Ok(runs_of(core, user, vec![id], limit).await?.remove(0))
}

/// The hosting description of a stored job.
fn host_job(owner: &Owner, job: &CronJob) -> CronWire {
    CronWire {
        main: owner.domain.clone(),
        id: job.id,
        user: owner.sys_user.clone(),
        schedule: job.schedule.clone(),
        command: job.command.clone(),
        timeout_secs: job.timeout_secs.max(0) as u32,
        limits: Limits::default(),
    }
}

/// Writes the slice and the job's units (create or update); the timer runs only while the job
/// is enabled and the subscription active.
async fn install(core: &Core, owner: &Owner, jobs: Vec<CronJob>) -> CoreResult<()> {
    slice::ensure(core, owner).await?;
    let hosting = core.host();
    let active = owner.active();
    let specs: Vec<(CronWire, bool)> = jobs
        .iter()
        .map(|j| (host_job(owner, j), j.enabled && active))
        .collect();
    blocking("installing the cron job failed", move || {
        for (job, enabled) in specs {
            hosting.cron_install(job, enabled)?;
        }
        Ok(())
    })
    .await
}

// --- Hooks for the subscription lifecycle (all run inside its transaction) ---

/// Suspend disables every timer; resume reinstalls the jobs and enables the enabled ones.
pub(crate) async fn sync(
    core: &Core,
    conn: &mut PgConnection,
    subscription_id: i64,
    status: &str,
) -> CoreResult<()> {
    let jobs = jobs_of(conn, subscription_id).await?;
    if jobs.is_empty() {
        return Ok(());
    }
    let mut owner = slice::lock(conn, subscription_id).await?;
    owner.status = status.to_string();
    if owner.active() {
        return install(core, &owner, jobs).await;
    }
    let (hosting, user) = (core.host(), owner.sys_user.clone());
    blocking("disabling cron jobs failed", move || {
        for j in &jobs {
            hosting.cron_enabled(&user, j.id, false)?;
        }
        Ok(())
    })
    .await
}

/// Removes the units of every job before the subscription is torn down. Idempotent.
pub(crate) async fn teardown(
    core: &Core,
    conn: &mut PgConnection,
    subscription_id: i64,
    user: &str,
) -> CoreResult<()> {
    let jobs = jobs_of(conn, subscription_id).await?;
    let (hosting, user) = (core.host(), user.to_string());
    blocking("removing cron jobs failed", move || {
        for j in &jobs {
            hosting.cron_remove(&user, j.id)?;
        }
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_validates_and_describes() {
        let p = preview(" 0 3 * * * ").unwrap();
        assert_eq!(p.schedule, "0 3 * * *");
        assert_eq!(p.description, "every day at 03:00");
        assert_eq!(p.on_calendar, vec!["*-*-* 03:00:00"]);
        assert!(matches!(preview("61 * * * *"), Err(CoreError::Invalid(_))));
    }

    #[test]
    fn runs_from_the_journal() {
        let r = run_view(host::Run {
            invocation: "x".into(),
            started_ms: 1_000,
            ended_ms: Some(3_500),
            exit_code: Some(0),
            result: "success".into(),
            output_tail: "ok".into(),
        });
        assert_eq!(r.duration_ms, Some(2_500));
        assert_eq!(r.started_at.timestamp_millis(), 1_000);
    }
}
