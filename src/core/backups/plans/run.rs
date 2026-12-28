//! Running a plan: one snapshot (or archive) per selected subscription, then the panel, with
//! the plan's retention; at most `concurrency` items at a time, on the low-priority workers. A
//! scheduled slot whose previous run still works is skipped (and logged). Failures are reported
//! once per run to the admin, naming the failed items.
use super::*;
use crate::core::notifications::{self, NewNotification};

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Run {
    pub id: i64,
    pub plan_id: i64,
    pub trigger: String,
    pub slot: Option<String>,
    /// running | succeeded | partial | failed | skipped.
    pub status: String,
    pub items_total: i32,
    pub items_failed: i32,
    pub size_bytes: i64,
    pub uploaded_bytes: i64,
    pub error: Option<String>,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct RunItem {
    pub id: i64,
    /// panel | subscription.
    pub kind: String,
    pub subscription_id: Option<i64>,
    pub label: String,
    pub backup_id: Option<i64>,
    /// pending | running | succeeded | failed.
    pub status: String,
    pub size_bytes: i64,
    pub uploaded_bytes: i64,
    pub error: Option<String>,
    /// Succeeded, but unreadable paths were left out (the backup's warning).
    pub warning: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RunDetail {
    #[serde(flatten)]
    pub run: Run,
    pub plan_name: String,
    pub items: Vec<RunItem>,
}

macro_rules! select_runs {
    ($rest:literal) => {
        concat!(
            "SELECT id,plan_id,trigger,slot,status,items_total,items_failed,size_bytes,uploaded_bytes,error,started_at,finished_at FROM backup_plan_runs ",
            $rest
        )
    };
}

pub(super) async fn last(core: &Core, plan_id: i64) -> CoreResult<Option<Run>> {
    Ok(
        sqlx::query_as(select_runs!("WHERE plan_id=$1 ORDER BY id DESC LIMIT 1"))
            .bind(plan_id)
            .fetch_optional(&core.db)
            .await?,
    )
}

/// The newest runs of a plan.
pub async fn runs(core: &Core, plan_id: i64, limit: i64) -> CoreResult<Vec<Run>> {
    get(core, plan_id).await?;
    Ok(
        sqlx::query_as(select_runs!("WHERE plan_id=$1 ORDER BY id DESC LIMIT $2"))
            .bind(plan_id)
            .bind(limit.clamp(1, 500))
            .fetch_all(&core.db)
            .await?,
    )
}

pub async fn run_detail(core: &Core, run_id: i64) -> CoreResult<RunDetail> {
    let run: Run = sqlx::query_as(select_runs!("WHERE id=$1"))
        .bind(run_id)
        .fetch_optional(&core.db)
        .await?
        .ok_or_else(|| CoreError::not_found("backup plan run"))?;
    let plan_name: String = sqlx::query_scalar("SELECT name FROM backup_plans WHERE id=$1")
        .bind(run.plan_id)
        .fetch_one(&core.db)
        .await?;
    let items = sqlx::query_as(
        "SELECT id,kind,subscription_id,label,backup_id,status,size_bytes,uploaded_bytes,error,warning,started_at,finished_at
         FROM backup_plan_run_items WHERE run_id=$1 ORDER BY id",
    )
    .bind(run_id)
    .fetch_all(&core.db)
    .await?;
    Ok(RunDetail {
        run,
        plan_name,
        items,
    })
}

fn is_running_conflict(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(d) if d.constraint() == Some("backup_plan_runs_one_running"))
}

/// Runs a plan now. With `wait` the call returns when the run has finished (the shell), else at
/// once with the run started (web, MCP).
pub async fn run_now(
    core: &Core,
    actor: &Actor,
    plan_id: i64,
    wait: bool,
) -> CoreResult<RunDetail> {
    let mut log = Entry::new("backup_plan.run");
    log.set_target("backup_plan", plan_id);
    let result = async {
        access::require_admin(actor)?;
        let plan = get(core, plan_id).await?;
        log.label(&plan.name);
        let run_id: i64 = sqlx::query_scalar(
            "INSERT INTO backup_plan_runs(plan_id,trigger,status) VALUES($1,'manual','running') RETURNING id",
        )
        .bind(plan_id)
        .fetch_one(&core.db)
        .await
        .map_err(|e| {
            if is_running_conflict(&e) {
                CoreError::conflict("the plan is running already")
            } else {
                e.into()
            }
        })?;
        log.detail("run", run_id);
        if wait {
            execute(core, plan_id, run_id).await;
        } else {
            let c = core.clone();
            core.spawn(async move { execute(&c, plan_id, run_id).await });
        }
        run_detail(core, run_id).await
    }
    .await;
    log.finish(core, actor, result).await
}

/// Every minute: starts the plans that are due (one run per slot; a slot whose previous run is
/// still working is recorded as skipped).
pub async fn spawn_ticker_work(core: &Core) -> CoreResult<()> {
    let now = Utc::now();
    for plan in list(core).await? {
        if !plan.enabled {
            continue;
        }
        let Some(slot) = due_slot(&plan, now) else {
            continue;
        };
        let taken: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM backup_plan_runs WHERE plan_id=$1 AND slot=$2)",
        )
        .bind(plan.id)
        .bind(&slot)
        .fetch_one(&core.db)
        .await?;
        if taken {
            continue;
        }
        let inserted = sqlx::query_scalar::<_, i64>(
            "INSERT INTO backup_plan_runs(plan_id,trigger,slot,status) VALUES($1,'schedule',$2,'running') ON CONFLICT (plan_id, slot) WHERE slot IS NOT NULL DO NOTHING RETURNING id",
        )
        .bind(plan.id)
        .bind(&slot)
        .fetch_optional(&core.db)
        .await;
        match inserted {
            Ok(Some(run_id)) => {
                let (c, id) = (core.clone(), plan.id);
                tokio::spawn(async move {
                    execute(&c, id, run_id).await;
                    let detail = run_detail(&c, run_id).await;
                    let mut log = Entry::new("backup_plan.run");
                    log.set_target("backup_plan", id);
                    log.detail("run", run_id);
                    log.detail("slot", slot);
                    let result = detail.inspect(|d| {
                        log.label(&d.plan_name);
                        log.detail("status", &d.run.status);
                        log.detail("failed", d.run.items_failed);
                    });
                    let _ = log.finish(&c, &Actor::System, result).await;
                });
            }
            Ok(None) => {}
            Err(e) if is_running_conflict(&e) => skip(core, &plan, &slot).await,
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

/// The previous run of the plan still works: this slot is recorded as skipped.
async fn skip(core: &Core, plan: &Plan, slot: &str) {
    let mut log = Entry::new("backup_plan.skip");
    log.set_target("backup_plan", plan.id);
    log.label(&plan.name);
    log.detail("slot", slot);
    let result: CoreResult<()> = async {
        sqlx::query(
            "INSERT INTO backup_plan_runs(plan_id,trigger,slot,status,error,finished_at) VALUES($1,'schedule',$2,'skipped','the previous run was still running',now()) ON CONFLICT (plan_id, slot) WHERE slot IS NOT NULL DO NOTHING",
        )
        .bind(plan.id)
        .bind(slot)
        .execute(&core.db)
        .await?;
        Ok(())
    }
    .await;
    let _ = log.finish(core, &Actor::System, result).await;
}

/// Runs cut off by a restart are failed (at start, before the ticker).
pub(crate) async fn recover_interrupted(core: &Core) {
    let _ = sqlx::query("UPDATE backup_plan_run_items SET status='failed',error='interrupted (panel restarted)',finished_at=now() WHERE status IN ('pending','running')")
        .execute(&core.db)
        .await;
    let _ = sqlx::query("UPDATE backup_plan_runs SET status='failed',error='interrupted (panel restarted)',finished_at=now() WHERE status='running'")
        .execute(&core.db)
        .await;
}

/// Works through one run; never fails (everything ends up on the run and its items).
async fn execute(core: &Core, plan_id: i64, run_id: i64) {
    if let Err(e) = work(core, plan_id, run_id).await {
        let _ = sqlx::query("UPDATE backup_plan_runs SET status='failed',error=$2,finished_at=now() WHERE id=$1 AND status='running'")
            .bind(run_id)
            .bind(e.to_string())
            .execute(&core.db)
            .await;
        let _ = sqlx::query("UPDATE backup_plan_run_items SET status='failed',error=$2,finished_at=now() WHERE run_id=$1 AND status IN ('pending','running')")
            .bind(run_id)
            .bind(e.to_string())
            .execute(&core.db)
            .await;
        notify(core, plan_id, run_id).await;
    }
}

async fn work(core: &Core, plan_id: i64, run_id: i64) -> CoreResult<()> {
    let plan = get(core, plan_id).await?;
    let dest = check_destination(core, plan.destination_id).await?;
    let subs: Vec<(i64, String)> =
        sqlx::query_as("SELECT id, COALESCE(name, domain) FROM subscriptions ORDER BY id")
            .fetch_all(&core.db)
            .await?;
    let targets = targets(&plan, &subs);
    let mut items = Vec::new();
    for t in &targets {
        let id: i64 = sqlx::query_scalar("INSERT INTO backup_plan_run_items(run_id,kind,subscription_id,label,status) VALUES($1,'subscription',$2,$3,'pending') RETURNING id")
            .bind(run_id).bind(t.subscription_id).bind(&t.domain)
            .fetch_one(&core.db).await?;
        items.push((id, t.clone()));
    }
    let panel_item: Option<i64> = if plan.include_panel {
        Some(
            sqlx::query_scalar("INSERT INTO backup_plan_run_items(run_id,kind,label,status) VALUES($1,'panel','panel','pending') RETURNING id")
                .bind(run_id)
                .fetch_one(&core.db)
                .await?,
        )
    } else {
        None
    };
    sqlx::query("UPDATE backup_plan_runs SET items_total=$2 WHERE id=$1")
        .bind(run_id)
        .bind((items.len() + usize::from(panel_item.is_some())) as i32)
        .execute(&core.db)
        .await?;

    // Projects first, `concurrency` at a time; the panel last, so its database copy
    // already lists this run's subscription snapshots (what a disaster recovery restores).
    let limit = std::sync::Arc::new(tokio::sync::Semaphore::new(
        plan.concurrency.clamp(1, 4) as usize
    ));
    let mut set = tokio::task::JoinSet::new();
    let plan = std::sync::Arc::new(plan);
    for (item, target) in items {
        let permit = limit.clone().acquire_owned().await.map_err(internal)?;
        let (c, p, d) = (core.clone(), plan.clone(), dest.clone());
        set.spawn(async move {
            subscription_item(&c, &p, &d, item, &target).await;
            drop(permit);
        });
    }
    while set.join_next().await.is_some() {}
    if let Some(item) = panel_item {
        panel_item_run(core, &plan, &dest, run_id, item).await;
    }
    finish(core, &plan, run_id).await
}

async fn item_started(core: &Core, item: i64) {
    let _ = sqlx::query(
        "UPDATE backup_plan_run_items SET status='running',started_at=now() WHERE id=$1",
    )
    .bind(item)
    .execute(&core.db)
    .await;
}

async fn item_done(core: &Core, item: i64, result: &CoreResult<Backup>) {
    let _ = match result {
        Ok(b) => {
            let uploaded = if b.mode == "incremental" {
                b.stats["bytes_added"].as_i64().unwrap_or(b.size_bytes)
            } else {
                b.size_bytes
            };
            let total = if b.mode == "incremental" {
                b.stats["bytes"].as_i64().unwrap_or(b.size_bytes)
            } else {
                b.size_bytes
            };
            sqlx::query("UPDATE backup_plan_run_items SET status='succeeded',backup_id=$2,size_bytes=$3,uploaded_bytes=$4,warning=$5,finished_at=now() WHERE id=$1")
                .bind(item).bind(b.id).bind(total).bind(uploaded).bind(&b.warning)
                .execute(&core.db).await
        }
        Err(e) => {
            sqlx::query("UPDATE backup_plan_run_items SET status='failed',error=$2,finished_at=now() WHERE id=$1")
                .bind(item).bind(e.to_string())
                .execute(&core.db).await
        }
    };
}

/// How the per-subscription backup lock refuses a second operation.
const BUSY: &str = "a backup operation is active";

/// Waits (up to 720 polls, an hour at 5 s) while another backup operation has the project: a
/// panel that was just restored starts its own due backups and restore tests, and recovering must
/// not leave a project out because of them. Still busy after that: the restore says so.
pub(super) async fn wait_until_free(
    core: &Core,
    subscription_id: i64,
    poll: std::time::Duration,
) -> CoreResult<()> {
    for _ in 0..720 {
        match super::super::lock(core, subscription_id).await {
            Err(CoreError::Conflict(_)) => tokio::time::sleep(poll).await,
            other => return other.map(drop),
        }
    }
    Ok(())
}

/// A per-subscription backup lock held by another run (a customer's own schedule, a manual
/// backup, a restore test): waited for, up to about an hour.
async fn with_lock_retry<F, Fut>(mut f: F) -> CoreResult<Backup>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = CoreResult<Backup>>,
{
    let mut tries = 0;
    loop {
        match f().await {
            Err(CoreError::Conflict(m)) if m.starts_with(BUSY) && tries < 120 => {
                tries += 1;
                tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            }
            other => return other,
        }
    }
}

async fn subscription_item(
    core: &Core,
    plan: &Plan,
    dest: &destinations::Row,
    item: i64,
    t: &Target,
) {
    item_started(core, item).await;
    if let Err(e) = prune_plan(core, plan, dest, t.subscription_id, false).await {
        eprintln!("backup plan {}: prune {}: {e}", plan.id, t.domain);
    }
    let result = with_lock_retry(|| {
        create_with(
            core,
            &Actor::System,
            Create {
                subscription_id: t.subscription_id,
                excludes: Some(plan.excludes.clone()),
                target: None,
                destination_id: Some(dest.id),
                mode: Some(plan.mode.clone()),
                content: Some(t.content),
            },
            RunOptions {
                plan_id: Some(plan.id),
                quiet: true,
            },
        )
    })
    .await;
    item_done(core, item, &result).await;
    if result.is_ok()
        && let Err(e) = prune_plan(core, plan, dest, t.subscription_id, true).await
    {
        eprintln!("backup plan {}: prune {}: {e}", plan.id, t.domain);
    }
}

async fn panel_item_run(
    core: &Core,
    plan: &Plan,
    dest: &destinations::Row,
    run_id: i64,
    item: i64,
) {
    item_started(core, item).await;
    if let Err(e) = prune_plan(core, plan, dest, 0, false).await {
        eprintln!("backup plan {}: prune panel: {e}", plan.id);
    }
    let result =
        with_lock_retry(|| super::super::panel::snapshot(core, plan.id, dest, run_id)).await;
    item_done(core, item, &result).await;
    if result.is_ok()
        && let Err(e) = prune_plan(core, plan, dest, 0, true).await
    {
        eprintln!("backup plan {}: prune panel: {e}", plan.id);
    }
}

/// Removes this plan's finished runs of one subscription (0 = the panel) outside its
/// retention; with `collect`, frees unreferenced repository data (at most twice a day).
async fn prune_plan(
    core: &Core,
    plan: &Plan,
    dest: &destinations::Row,
    subscription_id: i64,
    collect: bool,
) -> CoreResult<()> {
    let rows: Vec<Backup> = super::super::list(core, Some(subscription_id))
        .await?
        .into_iter()
        .filter(|b| {
            b.status == "succeeded"
                && b.destination_id == Some(dest.id)
                && b.plan_id == Some(plan.id)
        })
        .collect();
    let dates: Vec<_> = rows.iter().map(|b| (b.id, b.created_at)).collect();
    let keep = super::super::schedule::retained(&dates, plan.keep());
    let mut forgot = false;
    for b in rows {
        if !keep.contains(&b.id) {
            forgot |= b.mode == "incremental";
            // A row whose remote data cannot be deleted stays (visible, removable with
            // `--force`); it must not block the rest of the retention run.
            match super::super::remove(core, &Actor::System, b.id, false).await {
                Ok(_) => {}
                Err(e) => eprintln!("retention: backup {} not removed: {e}", b.id),
            }
        }
    }
    if collect && forgot {
        let due: bool = sqlx::query_scalar(
            "SELECT pruned_at IS NULL OR pruned_at < now() - interval '12 hours' FROM backup_repos WHERE destination_id=$1 AND subscription_id=$2",
        )
        .bind(dest.id)
        .bind(subscription_id)
        .fetch_optional(&core.db)
        .await?
        .unwrap_or(false);
        if due {
            super::super::incremental::collect_locked(core, &Actor::System, subscription_id, dest)
                .await?;
        }
    }
    Ok(())
}

async fn finish(core: &Core, plan: &Plan, run_id: i64) -> CoreResult<()> {
    let (total, failed, size, uploaded): (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT count(*), count(*) FILTER (WHERE status <> 'succeeded'), coalesce(sum(size_bytes),0)::bigint, coalesce(sum(uploaded_bytes),0)::bigint
         FROM backup_plan_run_items WHERE run_id=$1",
    )
    .bind(run_id)
    .fetch_one(&core.db)
    .await?;
    let status = match (total, failed) {
        (_, 0) => "succeeded",
        (t, f) if f >= t => "failed",
        _ => "partial",
    };
    sqlx::query("UPDATE backup_plan_runs SET status=$2,items_total=$3,items_failed=$4,size_bytes=$5,uploaded_bytes=$6,finished_at=now() WHERE id=$1")
        .bind(run_id).bind(status).bind(total as i32).bind(failed as i32).bind(size).bind(uploaded)
        .execute(&core.db).await?;
    if failed > 0 {
        notify(core, plan.id, run_id).await;
    }
    Ok(())
}

/// One admin notification per failed run, naming the failed items.
async fn notify(core: &Core, plan_id: i64, run_id: i64) {
    let Ok(d) = run_detail(core, run_id).await else {
        return;
    };
    let failed: Vec<Value> = d
        .items
        .iter()
        .filter(|i| i.status != "succeeded")
        .map(|i| json!({"label": i.label, "error": i.error}))
        .collect();
    let names: Vec<&str> = d
        .items
        .iter()
        .filter(|i| i.status != "succeeded")
        .map(|i| i.label.as_str())
        .collect();
    notifications::push(
        core,
        NewNotification {
            kind: notifications::BACKUP_PLAN_FAILED,
            subscription_id: None,
            label: d.plan_name.clone(),
            detail: json!({
                "plan_id": plan_id,
                "run_id": run_id,
                "status": d.run.status,
                "error": if names.is_empty() { d.run.error.clone().unwrap_or_default() } else { format!("failed: {}", names.join(", ")) },
                "failed": failed,
            }),
            dedupe_key: Some(format!("backup_plan.failed:{run_id}")),
        },
    )
    .await;
}

#[derive(Serialize)]
pub struct RecoveredItem {
    pub subscription_id: i64,
    pub domain: String,
    pub backup_id: i64,
    pub ok: bool,
    pub error: Option<String>,
    pub restored: Option<super::super::Restored>,
}

#[derive(Serialize)]
pub struct Recovered {
    pub plan_id: i64,
    pub run_id: i64,
    pub items: Vec<RecoveredItem>,
}

/// Disaster recovery, after `metrial restore-panel`: restores every subscription of a run
/// (default: the newest run with subscription snapshots) in full from its snapshot, into the
/// same subscription. Databases are imported without their passwords (admin restore).
pub async fn recover(
    core: &Core,
    actor: &Actor,
    plan_id: i64,
    run_id: Option<i64>,
) -> CoreResult<Recovered> {
    let mut log = Entry::new("backup_plan.recover");
    log.set_target("backup_plan", plan_id);
    let result = async {
        access::require_admin(actor)?;
        let plan = get(core, plan_id).await?;
        log.label(&plan.name);
        let run_id: i64 = match run_id {
            Some(r) => r,
            None => sqlx::query_scalar(
                "SELECT r.id FROM backup_plan_runs r WHERE r.plan_id=$1 AND EXISTS (SELECT 1 FROM backup_plan_run_items i JOIN backups b ON b.id=i.backup_id WHERE i.run_id=r.id AND i.kind='subscription' AND b.status='succeeded') ORDER BY r.id DESC LIMIT 1",
            )
            .bind(plan_id)
            .fetch_optional(&core.db)
            .await?
            .ok_or_else(|| CoreError::not_found("a run of this plan with project snapshots"))?,
        };
        log.detail("run", run_id);
        let rows: Vec<(i64, String, i64)> = sqlx::query_as(
            "SELECT i.subscription_id, i.label, i.backup_id FROM backup_plan_run_items i JOIN backups b ON b.id=i.backup_id JOIN backup_plan_runs r ON r.id=i.run_id
             WHERE i.run_id=$1 AND r.plan_id=$2 AND i.kind='subscription' AND b.status='succeeded' ORDER BY i.id",
        )
        .bind(run_id)
        .bind(plan_id)
        .fetch_all(&core.db)
        .await?;
        let mut items = Vec::new();
        for (subscription_id, label, backup_id) in rows {
            let domain = projects::find(core, subscription_id)
                .await
                .map(|s| s.label().to_string())
                .unwrap_or(label);
            let mut tries = 0;
            let r = loop {
                wait_until_free(core, subscription_id, std::time::Duration::from_secs(5)).await?;
                match super::super::restore(
                    core,
                    actor,
                    Restore {
                        id: backup_id,
                        subscription_id,
                        path: None,
                        safety_snapshot: false,
                        confirm: domain.clone(),
                        mode: Some("full".into()),
                        database: None,
                        mailbox: None,
                        clone_domain: None,
                        passwords: Default::default(),
                    },
                )
                .await {
                    // Another operation took the project in between.
                    Err(CoreError::Conflict(m)) if m.starts_with(BUSY) && tries < 5 => tries += 1,
                    other => break other,
                }
            };
            items.push(RecoveredItem {
                subscription_id,
                domain,
                backup_id,
                ok: r.is_ok(),
                error: r.as_ref().err().map(|e| e.to_string()),
                restored: r.ok(),
            });
        }
        log.detail("failed", items.iter().filter(|i| !i.ok).count());
        Ok(Recovered {
            plan_id,
            run_id,
            items,
        })
    }
    .await;
    log.finish(core, actor, result).await
}
