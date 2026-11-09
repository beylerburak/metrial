//! Writes: create, change, enable/disable, run now, delete.

use serde::Deserialize;
use sqlx::{Postgres, Transaction};

use super::{
    CronJob, CronJobView, DEFAULT_TIMEOUT_SECS, MAX_JOBS, describe, get, host, install, io_invalid,
    job_row,
};
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    actions::Entry,
    blocking,
    slice::{self, Owner},
};
use crate::hosting::systemd::valid_command;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewCronJob {
    #[serde(default)]
    pub subscription_id: i64,
    /// 5-field cron expression or `@hourly`, `@daily`, `@weekly`, `@monthly`, `@yearly`.
    pub schedule: String,
    /// Shell command, run with `/bin/sh -c` in the subscription home.
    pub command: String,
    /// Seconds until the run is killed (1..=86400, default 3600).
    #[serde(default)]
    pub timeout_secs: Option<i32>,
    /// Default on.
    #[serde(default)]
    pub enabled: Option<bool>,
}

/// A change of a job; fields left out stay as they are.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CronChanges {
    #[serde(default)]
    pub id: i64,
    pub schedule: Option<String>,
    pub command: Option<String>,
    pub timeout_secs: Option<i32>,
    pub enabled: Option<bool>,
}

/// Checked values of a job.
#[derive(Debug, PartialEq)]
struct Checked {
    schedule: String,
    command: String,
    timeout_secs: i32,
}

fn check(schedule: &str, command: &str, timeout_secs: i32) -> CoreResult<Checked> {
    let schedule = schedule.split_whitespace().collect::<Vec<_>>().join(" ");
    host::to_on_calendar(&schedule).map_err(io_invalid)?;
    let command = command.trim().to_string();
    valid_command(&command).map_err(io_invalid)?;
    if !(1..=host::MAX_TIMEOUT_SECS as i32).contains(&timeout_secs) {
        return Err(CoreError::invalid(format!(
            "timeout must be 1..{} seconds",
            host::MAX_TIMEOUT_SECS
        )));
    }
    Ok(Checked {
        schedule,
        command,
        timeout_secs,
    })
}

fn label(log: &mut Entry, owner: &Owner, job: &CronJob) {
    log.label(format!("{}: {}", owner.domain, describe(&job.schedule)));
}

/// Adds a job (within [`MAX_JOBS`]) and installs its timer.
pub async fn create(core: &Core, actor: &Actor, input: NewCronJob) -> CoreResult<CronJobView> {
    crate::core::access::subscription(core, actor, input.subscription_id).await?;
    let mut log = Entry::new("cron.create");
    log.set_subscription(input.subscription_id);
    log.detail("schedule", input.schedule.trim());
    let result = insert(core, &mut log, input).await;
    match result {
        Ok(id) => {
            log.finish(core, actor, Ok(())).await?;
            get(core, id).await
        }
        Err(e) => log.finish(core, actor, Err(e)).await,
    }
}

async fn insert(core: &Core, log: &mut Entry, input: NewCronJob) -> CoreResult<i64> {
    let c = check(
        &input.schedule,
        &input.command,
        input.timeout_secs.unwrap_or(DEFAULT_TIMEOUT_SECS),
    )?;
    let mut tx = core.db.begin().await?;
    let owner = slice::lock(&mut tx, input.subscription_id).await?;
    log.label(&owner.domain);
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM cron_jobs WHERE subscription_id = $1")
            .bind(owner.id)
            .fetch_one(&mut *tx)
            .await?;
    if count >= MAX_JOBS {
        return Err(CoreError::conflict(format!(
            "a subscription can have at most {MAX_JOBS} cron jobs"
        )));
    }
    let job = sqlx::query_as::<_, CronJob>(
        "INSERT INTO cron_jobs (subscription_id, schedule, command, timeout_secs, enabled)
         VALUES ($1, $2, $3, $4, $5) RETURNING *",
    )
    .bind(owner.id)
    .bind(&c.schedule)
    .bind(&c.command)
    .bind(c.timeout_secs)
    .bind(input.enabled.unwrap_or(true))
    .fetch_one(&mut *tx)
    .await?;
    log.set_target("cron_job", job.id);
    label(log, &owner, &job);
    log.detail("enabled", job.enabled);
    if let Err(e) = install(core, &owner, vec![job.clone()]).await {
        remove_units(core, &owner.sys_user, job.id).await;
        return Err(e);
    }
    tx.commit().await?;
    Ok(job.id)
}

/// Best effort after a failed install, so no unit outlives the rolled back row.
async fn remove_units(core: &Core, user: &str, id: i64) {
    let (hosting, user) = (core.host(), user.to_string());
    let _ = blocking("removing cron units failed", move || {
        hosting.cron_remove(&user, id)
    })
    .await;
}

/// Locks the job's subscription and the job.
async fn lock(tx: &mut Transaction<'_, Postgres>, id: i64) -> CoreResult<(Owner, CronJob)> {
    let job = job_row(tx, id).await?;
    let owner = slice::lock(tx, job.subscription_id).await?;
    let job = sqlx::query_as::<_, CronJob>("SELECT * FROM cron_jobs WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| CoreError::not_found("cron job"))?;
    Ok((owner, job))
}

/// Changes schedule, command, timeout and/or enabled, and rewrites the units.
pub async fn update(core: &Core, actor: &Actor, changes: CronChanges) -> CoreResult<CronJobView> {
    crate::core::access::cron_job(core, actor, changes.id).await?;
    let mut log = Entry::new("cron.update");
    log.set_target("cron_job", changes.id);
    if let Some(s) = &changes.schedule {
        log.detail("schedule", s.trim());
    }
    if let Some(e) = changes.enabled {
        log.detail("enabled", e);
    }
    log.detail("command", changes.command.is_some());
    let id = changes.id;
    let result = change(core, &mut log, changes).await;
    log.finish(core, actor, result).await?;
    get(core, id).await
}

async fn change(core: &Core, log: &mut Entry, ch: CronChanges) -> CoreResult<()> {
    let mut tx = core.db.begin().await?;
    let (owner, job) = lock(&mut tx, ch.id).await?;
    log.set_subscription(owner.id);
    label(log, &owner, &job);
    let c = check(
        ch.schedule.as_deref().unwrap_or(&job.schedule),
        ch.command.as_deref().unwrap_or(&job.command),
        ch.timeout_secs.unwrap_or(job.timeout_secs),
    )?;
    let job = sqlx::query_as::<_, CronJob>(
        "UPDATE cron_jobs SET schedule = $2, command = $3, timeout_secs = $4, enabled = $5,
                              updated_at = now()
         WHERE id = $1 RETURNING *",
    )
    .bind(ch.id)
    .bind(&c.schedule)
    .bind(&c.command)
    .bind(c.timeout_secs)
    .bind(ch.enabled.unwrap_or(job.enabled))
    .fetch_one(&mut *tx)
    .await?;
    label(log, &owner, &job);
    install(core, &owner, vec![job]).await?;
    tx.commit().await?;
    Ok(())
}

/// Turns the timer on or off (`cron.enable` / `cron.disable`). A running command is not killed.
pub async fn set_enabled(
    core: &Core,
    actor: &Actor,
    id: i64,
    enabled: bool,
) -> CoreResult<CronJobView> {
    crate::core::access::cron_job(core, actor, id).await?;
    let mut log = Entry::new(if enabled {
        "cron.enable"
    } else {
        "cron.disable"
    });
    log.set_target("cron_job", id);
    let result = toggle(core, &mut log, id, enabled).await;
    log.finish(core, actor, result).await?;
    get(core, id).await
}

async fn toggle(core: &Core, log: &mut Entry, id: i64, enabled: bool) -> CoreResult<()> {
    let mut tx = core.db.begin().await?;
    let (owner, job) = lock(&mut tx, id).await?;
    log.set_subscription(owner.id);
    label(log, &owner, &job);
    let job = sqlx::query_as::<_, CronJob>(
        "UPDATE cron_jobs SET enabled = $2, updated_at = now() WHERE id = $1 RETURNING *",
    )
    .bind(id)
    .bind(enabled)
    .fetch_one(&mut *tx)
    .await?;
    install(core, &owner, vec![job]).await?;
    tx.commit().await?;
    Ok(())
}

/// Starts the job now without waiting for it (also when its timer is off). `Conflict` while the
/// subscription is suspended.
pub async fn run_now(core: &Core, actor: &Actor, id: i64) -> CoreResult<CronJobView> {
    crate::core::access::cron_job(core, actor, id).await?;
    let mut log = Entry::new("cron.run");
    log.set_target("cron_job", id);
    let result = start(core, &mut log, id).await;
    log.finish(core, actor, result).await?;
    get(core, id).await
}

async fn start(core: &Core, log: &mut Entry, id: i64) -> CoreResult<()> {
    let mut tx = core.db.begin().await?;
    let (owner, job) = lock(&mut tx, id).await?;
    log.set_subscription(owner.id);
    label(log, &owner, &job);
    if !owner.active() {
        return Err(CoreError::conflict("the subscription is suspended"));
    }
    // Units may be missing (restored database, manual cleanup): write them first.
    install(core, &owner, vec![job]).await?;
    let (hosting, user) = (core.host(), owner.sys_user.clone());
    blocking("starting the cron job failed", move || {
        hosting.cron_run(&user, id)
    })
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Deletes the job and its units. Returns the removed row.
pub async fn remove(core: &Core, actor: &Actor, id: i64) -> CoreResult<CronJob> {
    crate::core::access::cron_job(core, actor, id).await?;
    let mut log = Entry::new("cron.remove");
    log.set_target("cron_job", id);
    let result = delete(core, &mut log, id).await;
    log.finish(core, actor, result).await
}

async fn delete(core: &Core, log: &mut Entry, id: i64) -> CoreResult<CronJob> {
    let mut tx = core.db.begin().await?;
    let (owner, job) = lock(&mut tx, id).await?;
    log.set_subscription(owner.id);
    label(log, &owner, &job);
    sqlx::query("DELETE FROM cron_jobs WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let (hosting, user) = (core.host(), owner.sys_user.clone());
    blocking("removing the cron job failed", move || {
        hosting.cron_remove(&user, id)
    })
    .await?;
    tx.commit().await?;
    Ok(job)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_jobs() {
        let c = check("  0  3 * * * ", " php artisan schedule:run ", 60).unwrap();
        assert_eq!(c.schedule, "0 3 * * *");
        assert_eq!(c.command, "php artisan schedule:run");
        assert!(check("@daily", "echo hi", 86_400).is_ok());
        assert!(matches!(
            check("0 25 * * *", "x", 60),
            Err(CoreError::Invalid(_))
        ));
        assert!(check("@reboot", "x", 60).is_err());
        assert!(check("@daily", "   ", 60).is_err());
        assert!(check("@daily", "a\0b", 60).is_err());
        assert!(check("@daily", "x", 0).is_err());
        assert!(check("@daily", "x", 86_401).is_err());
    }
}
