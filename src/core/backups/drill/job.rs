//! The weekly job: every minute the backup ticker calls [`tick`], which starts at most one test
//! (one at a time in this process, on low-priority I/O) for a subscription that is due. The test
//! takes the same per-subscription lock as a backup or restore, so it never runs next to one; a
//! subscription whose lock is busy is left for a later minute.
use super::super::{CoreResult, lock, schedule::due_slot, schedule::schedule};
use super::status::{DrillStatus, drill_status, due};
use super::{Core, get_drill, start_scheduled, sweep_drill_databases};
use chrono::{DateTime, Duration, Utc};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// A test of this process is working.
static BUSY: AtomicBool = AtomicBool::new(false);

/// Ticks since the last sweep of expired scratch databases.
static TICKS: AtomicU32 = AtomicU32::new(0);

/// The sweep runs every this many ticks (minutes).
const SWEEP_EVERY: u32 = 30;

struct Busy;
impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::SeqCst);
    }
}

/// At start, before the first tick: tests that were running when the process ended are forgotten
/// (they proved nothing; they are neither passed nor failed). Only rows no other process is
/// working on: a CLI run of a test holds the subscription's lock.
pub(in super::super) async fn recover(core: &Core) {
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT DISTINCT subscription_id FROM backup_drills WHERE status = 'running'",
    )
    .fetch_all(&core.db)
    .await
    .unwrap_or_default();
    for id in ids {
        let Ok(mut tx) = lock(core, id).await else {
            continue;
        };
        let _ = sqlx::query(
            "DELETE FROM backup_drills WHERE subscription_id = $1 AND status = 'running'",
        )
        .bind(id)
        .execute(&mut *tx)
        .await;
        let _ = tx.commit().await;
    }
    sweep_drill_databases(core).await;
}

/// Whether the subscription's own backup schedule starts a run within the next ~90 minutes (an
/// hourly schedule always does and is not considered: its next run comes soon enough anyway). A
/// test holds the backup lock, and a scheduled backup that finds it busy is lost for its slot.
async fn backup_soon(core: &Core, subscription_id: i64, now: DateTime<Utc>) -> bool {
    let Ok(s) = schedule(core, subscription_id).await else {
        return false;
    };
    if !s.enabled || s.frequency == "hourly" {
        return false;
    }
    (0..=3).any(|k| due_slot(&s, now + Duration::minutes(30 * k)).is_some())
}

/// Whether a server backup plan runs now or starts within the next [`PLAN_QUIET_MINUTES`]. A
/// plan covers many subscriptions and an item that finds a test holding its lock is lost for the
/// night, so no test starts in that window, whichever subscriptions the plan covers.
async fn plan_soon(core: &Core, now: DateTime<Utc>) -> bool {
    let running: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM backup_plan_runs WHERE status = 'running')",
    )
    .fetch_one(&core.db)
    .await
    .unwrap_or(true);
    if running {
        return true;
    }
    let Ok(plans) = super::super::plans::list(core).await else {
        return true;
    };
    plan_starts_within(&plans, now, Duration::minutes(PLAN_QUIET_MINUTES))
}

/// Minutes before a plan run in which no restore test starts (a test of a large site can take
/// most of an hour).
const PLAN_QUIET_MINUTES: i64 = 120;

fn plan_starts_within(
    plans: &[super::super::plans::Plan],
    now: DateTime<Utc>,
    window: Duration,
) -> bool {
    plans
        .iter()
        .any(|p| super::super::plans::due::starts_within(p, now, window))
}

/// Called every minute by the backup ticker; never waits for a test.
pub(in super::super) async fn tick(core: &Core) {
    if TICKS.fetch_add(1, Ordering::SeqCst) % SWEEP_EVERY == SWEEP_EVERY - 1 {
        sweep_drill_databases(core).await;
    }
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let busy = Busy;
    let core = core.clone();
    tokio::spawn(async move {
        let _busy = busy;
        if let Err(e) = next(&core).await {
            eprintln!("restore test: {e}");
        }
    });
}

/// Starts the due subscription that was tested longest ago and waits until its test is over.
async fn next(core: &Core) -> CoreResult<()> {
    let now = Utc::now();
    let mut due_now: Vec<DrillStatus> = drill_status(core, None)
        .await?
        .into_iter()
        .filter(|s| due(s, now))
        .collect();
    if plan_soon(core, now).await {
        return Ok(());
    }
    // Never tested first, then the longest ago.
    due_now.sort_by_key(|s| (s.last_finished_at, s.subscription_id));
    for s in due_now {
        if backup_soon(core, s.subscription_id, now).await {
            continue;
        }
        // A busy lock (a backup, a restore) or a missing backup: try the next one.
        let Ok(row) = start_scheduled(core, s.subscription_id).await else {
            continue;
        };
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            match get_drill(core, row.id).await {
                Ok(r) if r.status == "running" => {}
                _ => break,
            }
        }
        return Ok(());
    }
    Ok(())
}
