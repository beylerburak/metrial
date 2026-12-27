//! The build queue in the database (`build_jobs`), shared by every panel process: the web panel
//! runs webhook and UI deployments, `metrial git deploy` runs its own. Any process's tick
//! decides for all jobs under one advisory lock and flips admitted rows to `running`; the
//! owner of a job polls its row and goes ahead. Owners keep `heartbeat_at` fresh; rows of a
//! process that died are dropped after [`STALE_SECS`].

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::OnceLock,
    time::{Duration, Instant},
};

use tokio::sync::{Mutex, Notify};

use super::{
    admit::{self, Job},
    system,
};
use crate::core::{Core, CoreResult};

/// Lock key of the queue tick (`pg_advisory_xact_lock`).
const LOCK: i64 = 0x6d65_7472_6275_696c; // "metrbuil"
/// A row whose owner stopped refreshing it for this long is gone.
const STALE_SECS: i64 = 60;
const POLL: Duration = Duration::from_secs(1);
const HEARTBEAT: Duration = Duration::from_secs(10);

/// What waits for a build slot.
#[derive(Clone, Debug)]
pub struct JobSpec {
    /// `git` or `container`.
    pub kind: &'static str,
    pub subscription_id: i64,
    pub domain_id: i64,
    pub deployment_id: Option<i64>,
    /// `git:<source id>` for builds of a shared repository.
    pub group: Option<String>,
    /// The build unit's cgroup relative to `/sys/fs/cgroup`.
    pub cgroup: Option<String>,
    pub cap_mb: u32,
    pub expected_mb: u32,
}

/// This process in `build_jobs.owner`.
fn owner() -> &'static str {
    static OWNER: OnceLock<String> = OnceLock::new();
    OWNER.get_or_init(|| {
        format!(
            "{}-{}",
            std::process::id(),
            crate::core::secret::random_hex(6).unwrap_or_default()
        )
    })
}

/// Wakes this process's waiters (a slot was freed here).
fn wake() -> &'static Notify {
    static WAKE: OnceLock<Notify> = OnceLock::new();
    WAKE.get_or_init(Notify::new)
}

/// One tick per process at a time, at most every 300 ms.
fn ticking() -> &'static Mutex<Option<Instant>> {
    static T: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    T.get_or_init(|| Mutex::new(None))
}

/// A started build: dropping it frees the slot.
pub struct Permit {
    id: i64,
    core: Core,
    heartbeat: tokio::task::JoinHandle<()>,
    /// Other builds ran when this one started.
    pub parallel: bool,
}

impl Drop for Permit {
    fn drop(&mut self) {
        self.heartbeat.abort();
        let (db, id) = (self.core.db.clone(), self.id);
        let core = self.core.clone();
        tokio::spawn(async move {
            let _ = sqlx::query("DELETE FROM build_jobs WHERE id = $1")
                .bind(id)
                .execute(&db)
                .await;
            wake().notify_waiters();
            let _ = tick(&core, true).await;
        });
    }
}

async fn insert(core: &Core, job: &JobSpec) -> CoreResult<i64> {
    Ok(sqlx::query_scalar(
        "INSERT INTO build_jobs (kind, subscription_id, domain_id, deployment_id, group_key,
                                 cgroup, cap_mb, expected_mb, owner)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING id",
    )
    .bind(job.kind)
    .bind(job.subscription_id)
    .bind(job.domain_id)
    .bind(job.deployment_id)
    .bind(&job.group)
    .bind(&job.cgroup)
    .bind(job.cap_mb as i32)
    .bind(job.expected_mb.max(1) as i32)
    .bind(owner())
    .fetch_one(&core.db)
    .await?)
}

/// Waits until the queue admits the build. The row stays visible (position and reason) while
/// it waits.
pub async fn acquire(core: &Core, job: JobSpec) -> CoreResult<Permit> {
    let mut id = insert(core, &job).await?;
    loop {
        tick(core, false).await?;
        let status: Option<String> = sqlx::query_scalar(
            "UPDATE build_jobs SET heartbeat_at = now() WHERE id = $1 RETURNING status",
        )
        .bind(id)
        .fetch_optional(&core.db)
        .await?;
        match status.as_deref() {
            Some("running") => break,
            Some(_) => {}
            // Dropped as stale (the process stalled): queue again.
            None => id = insert(core, &job).await?,
        }
        let _ = tokio::time::timeout(POLL, wake().notified()).await;
    }
    let parallel: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM build_jobs WHERE status = 'running' AND id <> $1)",
    )
    .bind(id)
    .fetch_one(&core.db)
    .await?;
    let db = core.db.clone();
    let heartbeat = tokio::spawn(async move {
        loop {
            tokio::time::sleep(HEARTBEAT).await;
            let _ = sqlx::query("UPDATE build_jobs SET heartbeat_at = now() WHERE id = $1")
                .bind(id)
                .execute(&db)
                .await;
        }
    });
    Ok(Permit {
        id,
        core: core.clone(),
        heartbeat,
        parallel,
    })
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    subscription_id: i64,
    group_key: Option<String>,
    status: String,
    expected_mb: i32,
    cgroup: Option<String>,
    sys_user: String,
    /// The plan's memory limit of the subscription (MiB, 0 = unlimited).
    plan_memory_mb: i32,
    /// The group's source finished a build before the group's oldest job was queued (or never).
    cold: bool,
}

/// Admits what fits and stores why the rest waits. `force` skips the 300 ms coalescing.
pub async fn tick(core: &Core, force: bool) -> CoreResult<()> {
    let mut last = ticking().lock().await;
    if !force && last.is_some_and(|t| t.elapsed() < Duration::from_millis(300)) {
        return Ok(());
    }
    *last = Some(Instant::now());
    let limits = super::limits(core).await;
    let mut tx = core.db.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(LOCK)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM build_jobs WHERE heartbeat_at < now() - make_interval(secs => $1)")
        .bind(STALE_SECS as f64)
        .execute(&mut *tx)
        .await?;
    let rows = sqlx::query_as::<_, Row>(
        "SELECT j.id, j.subscription_id, j.group_key, j.status, j.expected_mb, j.cgroup,
                s2.sys_user, p.memory_mb AS plan_memory_mb,
                (j.group_key IS NOT NULL AND (s.last_build_at IS NULL OR s.last_build_at <
                    (SELECT min(o.created_at) FROM build_jobs o WHERE o.group_key = j.group_key)))
                AS cold
         FROM build_jobs j
         LEFT JOIN git_sources s ON j.group_key = 'git:' || s.id
         JOIN subscriptions s2 ON s2.id = j.subscription_id
         JOIN effective_limits p ON p.subscription_id = s2.id
         ORDER BY j.id",
    )
    .fetch_all(&mut *tx)
    .await?;
    if rows.iter().all(|r| r.status == "running") {
        return Ok(tx.commit().await?);
    }
    let cold_groups: BTreeSet<String> = rows
        .iter()
        .filter(|r| r.cold)
        .filter_map(|r| r.group_key.clone())
        .collect();
    let jobs: Vec<Job> = rows
        .iter()
        .map(|r| {
            let running = r.status == "running";
            Job {
                id: r.id,
                subscription_id: r.subscription_id,
                group: r.group_key.clone(),
                running,
                expected_mb: r.expected_mb.max(1) as u32,
                current_mb: match (&r.cgroup, running) {
                    (Some(c), true) => system::cgroup_current_mb(c),
                    _ => 0,
                },
            }
        })
        .collect();
    let mut subscription_free_mb = BTreeMap::new();
    for r in rows.iter().filter(|r| r.plan_memory_mb > 0) {
        if subscription_free_mb.contains_key(&r.subscription_id) {
            continue;
        }
        let used = system::slice_current_mb(&r.sys_user) as u64;
        let promised = admit::promised_mb(
            &jobs
                .iter()
                .filter(|j| j.subscription_id == r.subscription_id)
                .cloned()
                .collect::<Vec<_>>(),
        );
        subscription_free_mb.insert(
            r.subscription_id,
            (r.plan_memory_mb as u64).saturating_sub(used + promised),
        );
    }
    let (_, available) = system::meminfo();
    let cfg = admit::Config {
        global: limits.global,
        per_subscription: limits.per_subscription,
        available_mb: available.saturating_sub(limits.reserve_mb as u64),
        cold_groups,
        subscription_free_mb,
    };
    let plan = admit::plan(&jobs, &cfg);
    if !plan.start.is_empty() {
        sqlx::query(
            "UPDATE build_jobs SET status = 'running', started_at = now(), position = NULL,
                    reason = NULL, need_mb = NULL, free_mb = NULL
             WHERE id = ANY($1)",
        )
        .bind(&plan.start)
        .execute(&mut *tx)
        .await?;
    }
    for w in &plan.waits {
        sqlx::query(
            "UPDATE build_jobs SET position = $2, reason = $3, need_mb = $4, free_mb = $5
             WHERE id = $1",
        )
        .bind(w.id)
        .bind(w.position as i32)
        .bind(w.reason.as_str())
        .bind(w.need_mb as i32)
        .bind(w.free_mb.min(i32::MAX as u32) as i32)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    if !plan.start.is_empty() {
        wake().notify_waiters();
    }
    Ok(())
}
