//! Deployments of a site: queued by any surface or the webhook, executed in a background task.
//! A successful deployment leaves a release folder; `release_kept` follows what is on disk.

use std::{future::Future, pin::Pin};

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;

use super::{git_row, has_active_deployment, lock_site};
use crate::core::builds::JobSpec;
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    actions::Entry,
    notifications::{self, NewNotification},
};
use crate::hosting::git::{self, unit};

/// A deployment without its (large) log.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Deployment {
    pub id: i64,
    pub subscription_id: i64,
    pub domain_id: i64,
    pub domain: String,
    /// `manual` or `webhook`.
    pub trigger: String,
    /// `deploy` or `rollback`.
    pub kind: String,
    pub status: String,
    pub commit_sha: Option<String>,
    pub commit_message: Option<String>,
    /// Rollback: the deployment whose release was made live again.
    pub release_of: Option<i64>,
    /// The release folder of this deployment exists.
    pub release_kept: bool,
    /// This deployment's release is the live one.
    pub live: bool,
    /// It can be made live again (a kept, succeeded deploy that is not live).
    pub can_rollback: bool,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
    /// While queued for a build slot: place in the server-wide build queue (1 = next).
    pub queue_position: Option<i32>,
    /// Why it waits: `slots` (server-wide limit), `subscription` (the subscription's limit),
    /// `group` (another site of the repository warms the package store), `memory`, `queue`
    /// (behind a build that waits for memory).
    pub queue_reason: Option<String>,
    /// With `memory`: what the build needs and what is free (MiB).
    pub queue_need_mb: Option<i32>,
    pub queue_free_mb: Option<i32>,
    /// What the build's unit used (MiB) and its cap; `build_oom`: it ran out of memory.
    pub build_peak_mb: Option<i32>,
    pub build_memory_mb: Option<i32>,
    pub build_oom: bool,
    /// Webhook deployments: the changed path that started it and what it matched.
    pub trigger_reason: Option<String>,
}

impl Deployment {
    pub fn finished(&self) -> bool {
        matches!(self.status.as_str(), "succeeded" | "failed")
    }
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct DeploymentDetail {
    #[serde(flatten)]
    #[sqlx(flatten)]
    pub deployment: Deployment,
    pub log: String,
}

macro_rules! select {
    () => {
        "SELECT x.id, x.subscription_id, x.domain_id, d.name AS domain, x.trigger, x.kind,
                x.status, x.commit_sha, x.commit_message, x.release_of, x.release_kept,
                (g.live_deployment_id IS NOT NULL AND g.live_deployment_id = x.id) AS live,
                (x.kind = 'deploy' AND x.status = 'succeeded' AND x.release_kept
                 AND g.domain_id IS NOT NULL
                 AND g.live_deployment_id IS DISTINCT FROM x.id) AS can_rollback,
                x.created_at, x.started_at, x.finished_at,
                q.position AS queue_position, q.reason AS queue_reason,
                q.need_mb AS queue_need_mb, q.free_mb AS queue_free_mb,
                x.build_peak_mb, x.build_memory_mb, x.build_oom, x.trigger_reason"
    };
}

macro_rules! from {
    () => {
        " FROM deployments x JOIN domains d ON d.id = x.domain_id
          LEFT JOIN site_git g ON g.domain_id = x.domain_id
          LEFT JOIN build_jobs q ON q.deployment_id = x.id AND q.status = 'queued'"
    };
}

/// The latest 30 deployments of a subscription's sites, newest first.
pub async fn list_deployments(core: &Core, subscription_id: i64) -> CoreResult<Vec<Deployment>> {
    Ok(sqlx::query_as::<_, Deployment>(concat!(
        select!(),
        from!(),
        " WHERE x.subscription_id = $1 ORDER BY x.id DESC LIMIT 30"
    ))
    .bind(subscription_id)
    .fetch_all(&core.db)
    .await?)
}

/// The latest 30 deployments across projects, newest first: those of `visible` (`None` = every
/// project); `own_only` leaves out projects that belong to a customer. Adapters go through
/// [`crate::core::scoped::deployments`].
pub(crate) async fn list_recent(
    core: &Core,
    visible: Option<&[i64]>,
    own_only: bool,
) -> CoreResult<Vec<Deployment>> {
    Ok(sqlx::query_as::<_, Deployment>(concat!(
        select!(),
        from!(),
        " WHERE ($1::bigint[] IS NULL OR x.subscription_id = ANY($1))
            AND (NOT $2 OR EXISTS (SELECT 1 FROM subscriptions s
                                   WHERE s.id = x.subscription_id AND s.customer_id IS NULL))
          ORDER BY x.id DESC LIMIT 30"
    ))
    .bind(visible)
    .bind(own_only)
    .fetch_all(&core.db)
    .await?)
}

/// The latest 30 deployments of a site, newest first.
pub async fn list_site_deployments(core: &Core, domain_id: i64) -> CoreResult<Vec<Deployment>> {
    Ok(sqlx::query_as::<_, Deployment>(concat!(
        select!(),
        from!(),
        " WHERE x.domain_id = $1 ORDER BY x.id DESC LIMIT 30"
    ))
    .bind(domain_id)
    .fetch_all(&core.db)
    .await?)
}

pub async fn get_deployment(core: &Core, id: i64) -> CoreResult<DeploymentDetail> {
    sqlx::query_as::<_, DeploymentDetail>(concat!(
        select!(),
        ", x.log",
        from!(),
        " WHERE x.id = $1"
    ))
    .bind(id)
    .fetch_optional(&core.db)
    .await?
    .ok_or_else(|| CoreError::not_found("deployment"))
}

pub(super) async fn get_row(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    id: i64,
) -> CoreResult<Deployment> {
    Ok(
        sqlx::query_as::<_, Deployment>(concat!(select!(), from!(), " WHERE x.id = $1"))
            .bind(id)
            .fetch_one(&mut **tx)
            .await?,
    )
}

/// Queues a deployment of the site and hands it to a background task of this process; returns
/// the queued row at once. `Conflict` while the subscription is suspended or the site already
/// has a queued/running deployment, `NotFound` without a connected repository. The trigger is
/// `webhook` for the webhook actor and `manual` otherwise.
pub async fn deploy(core: &Core, actor: &Actor, domain_id: i64) -> CoreResult<Deployment> {
    crate::core::access::domain(core, actor, domain_id).await?;
    let mut log = Entry::new("git.deploy");
    log.set_target("domain", domain_id);
    let result = start(core, &mut log, actor, domain_id).await;
    log.finish(core, actor, result).await
}

async fn start(
    core: &Core,
    log: &mut Entry,
    actor: &Actor,
    domain_id: i64,
) -> CoreResult<Deployment> {
    let trigger = if *actor == Actor::Webhook {
        "webhook"
    } else {
        "manual"
    };
    let mut tx = core.db.begin().await?;
    let site = lock_site(&mut tx, domain_id).await?;
    log.label(&site.name);
    log.set_subscription(site.subscription_id);
    if site.status != "active" {
        return Err(CoreError::conflict("the project is suspended"));
    }
    let docroot = site.docroot()?;
    let g = git_row(&mut *tx, domain_id)
        .await?
        .ok_or_else(|| CoreError::not_found("git repository"))?;
    if has_active_deployment(&mut tx, domain_id).await? {
        return Err(CoreError::conflict("a deployment is already running"));
    }
    let shared: Value = sqlx::query_scalar("SELECT shared_env FROM subscriptions WHERE id = $1")
        .bind(site.subscription_id)
        .fetch_one(&mut *tx)
        .await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO deployments (subscription_id, domain_id, trigger, shared_paths)
         VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(site.subscription_id)
    .bind(domain_id)
    .bind(trigger)
    .bind(&g.shared_paths)
    .fetch_one(&mut *tx)
    .await?;
    let deployment = get_row(&mut tx, id).await?;
    tx.commit().await?;
    log.detail("deployment_id", id);
    log.detail("branch", &g.branch);
    if !g.subdir.is_empty() {
        log.detail("subdir", &g.subdir);
    }
    if let Some(command) = &g.build_command {
        log.detail("build", command);
    }

    let builds = g.build_command.is_some();
    let job = if builds {
        let b = crate::core::builds::show(core, domain_id).await?;
        Some((b.effective_mb, b.expected_mb))
    } else {
        None
    };
    let spec = git::GitSpec {
        limits: job.map(|(cap, _)| git::BuildLimits { memory_mb: cap }),
        domain: site.main,
        sys_user: site.sys_user,
        site: site.name,
        docroot,
        key: g.key_name,
        url: g.url,
        branch: g.branch,
        subdir: g.subdir,
        shared_paths: g.shared_paths,
        build: super::build::spec(g.build_command, g.publish_dir, shared, g.build_env),
        release: id,
        keep: g.keep_releases.clamp(1, git::MAX_KEEP as i32) as u32,
    };
    let job = job.map(|(cap, expected)| JobSpec {
        kind: "git",
        subscription_id: site.subscription_id,
        domain_id,
        deployment_id: Some(id),
        group: Some(format!("git:{}", g.source_id)),
        cgroup: Some(unit::unit_cgroup(
            &spec.sys_user,
            &unit::unit_name(&spec.site, spec.release),
        )),
        cap_mb: cap,
        expected_mb: expected,
    });
    core.spawn(execute(
        core.clone(),
        Run {
            id,
            subscription_id: site.subscription_id,
            domain_id,
            source_id: g.source_id,
            spec,
            job,
        },
    ));
    Ok(deployment)
}

/// Marks a deployment running.
pub(super) async fn mark_running(core: &Core, id: i64) {
    if let Err(e) =
        sqlx::query("UPDATE deployments SET status = 'running', started_at = now() WHERE id = $1")
            .bind(id)
            .execute(&core.db)
            .await
    {
        eprintln!("deployment {id}: cannot mark running: {e}");
    }
}

/// Notifies about a failed deployment or rollback.
pub(super) async fn notify_failed(core: &Core, id: i64, subscription_id: i64, domain: String) {
    let n = NewNotification {
        kind: notifications::DEPLOYMENT_FAILED,
        subscription_id: Some(subscription_id),
        label: domain,
        detail: serde_json::json!({ "deployment_id": id }),
        dedupe_key: Some(format!("deployment:{id}")),
    };
    notifications::push(core, n).await;
}

/// A queued deployment handed to the background task.
struct Run {
    id: i64,
    subscription_id: i64,
    domain_id: i64,
    source_id: i64,
    spec: git::GitSpec,
    /// Set for deployments with a build: it waits for a slot in the build queue first.
    job: Option<JobSpec>,
}

/// Waits for a build slot (builds only), runs the deployment on a blocking thread and stores
/// its outcome. A build that ran out of memory while other builds ran (not at its own cap) is
/// tried once more, alone in what the queue reserves for it.
async fn execute(core: Core, run: Run) {
    let Run {
        id,
        subscription_id,
        domain_id,
        source_id,
        spec,
        mut job,
    } = run;
    let domain = spec.site.clone();
    // The build unit runs in the subscription's slice: make sure it carries the plan's limits.
    if job.is_some()
        && let Err(e) = ensure_slice(&core, subscription_id).await
    {
        eprintln!("deployment {id}: cannot write the project's slice: {e}");
    }
    let mut earlier = String::new();
    let mut attempt = 1;
    let report = loop {
        let permit = match &job {
            Some(j) => match crate::core::builds::acquire(&core, j.clone()).await {
                Ok(p) => Some(p),
                Err(e) => break failed_report(format!("the build queue failed ({e})")),
            },
            None => None,
        };
        mark_running(&core, id).await;
        let mut report = run_once(&core, id, &spec, &earlier).await;
        if let Some(stats) = &report.build
            && let Err(e) =
                crate::core::builds::record(&core, domain_id, Some(id), Some(source_id), stats)
                    .await
        {
            eprintln!("deployment {id}: cannot record build stats: {e}");
        } else if report.build.is_none() && spec.build.command.is_some() {
            crate::core::builds::mark_warm(&core, source_id).await;
        }
        let parallel = permit.as_ref().is_some_and(|p| p.parallel);
        drop(permit);
        let retry = match (&report.build, job.as_mut()) {
            (Some(stats), Some(j)) if stats.oom && !stats.own_cap() && attempt == 1 => {
                j.expected_mb = j.cap_mb;
                Some(format!(
                    "\nThe build ran out of memory (peak {} MB of {} MB) while {}; trying once \
                     more with its full cap reserved.\n\n",
                    stats.peak_mb,
                    stats.cap_mb,
                    if parallel {
                        "other builds ran"
                    } else {
                        "the project or the server ran short"
                    }
                ))
            }
            _ => None,
        };
        match retry {
            Some(note) => {
                earlier = format!("{earlier}{}{note}", report.log);
                attempt += 1;
                let _ =
                    sqlx::query("UPDATE deployments SET status = 'queued', log = $2 WHERE id = $1")
                        .bind(id)
                        .bind(&earlier)
                        .execute(&core.db)
                        .await;
            }
            None => {
                report.log = format!("{earlier}{}", report.log);
                break report;
            }
        }
    };
    if let Err(e) = store(&core, id, domain_id, &report).await {
        eprintln!("deployment {id}: cannot store result: {e}");
    }
    if report.success {
        crate::core::apps::after_deploy(&core, subscription_id, domain_id, id).await;
    } else {
        notify_failed(&core, id, subscription_id, domain).await;
    }
    // A push came in while this one ran (it had fetched already): build the newest commit.
    if take_redeploy(&core, domain_id).await {
        redeploy(core, id, domain_id).await;
    }
}

/// Boxed: `deploy` spawns `execute`, which would otherwise be a future of itself.
fn redeploy(core: Core, after: i64, domain_id: i64) -> Pin<Box<dyn Future<Output = ()> + Send>> {
    Box::pin(async move {
        match deploy(&core, &Actor::Webhook, domain_id).await {
            Ok(d) => {
                let _ = sqlx::query("UPDATE deployments SET trigger_reason = $2 WHERE id = $1")
                    .bind(d.id)
                    .bind("a push arrived while the previous deployment ran")
                    .execute(&core.db)
                    .await;
            }
            Err(e) => eprintln!("deployment after {after}: cannot deploy again: {e}"),
        }
    })
}

/// Clears the site's "deploy again" mark when nothing runs any more; true when it was set.
pub(super) async fn take_redeploy(core: &Core, domain_id: i64) -> bool {
    sqlx::query_scalar::<_, bool>(
        "UPDATE site_git SET redeploy_pending = false
         WHERE domain_id = $1 AND redeploy_pending
           AND NOT EXISTS (SELECT 1 FROM deployments
                           WHERE domain_id = $1 AND status IN ('queued', 'running'))
         RETURNING true",
    )
    .bind(domain_id)
    .fetch_optional(&core.db)
    .await
    .ok()
    .flatten()
    .unwrap_or(false)
}

async fn ensure_slice(core: &Core, subscription_id: i64) -> CoreResult<()> {
    let mut conn = core.db.acquire().await?;
    let owner = crate::core::slice::lock(&mut conn, subscription_id).await?;
    drop(conn);
    crate::core::slice::ensure(core, &owner).await
}

fn failed_report(why: String) -> git::Report {
    git::Report {
        success: false,
        commit: None,
        log: format!("Deployment failed: {why}"),
        kept: Vec::new(),
        build: None,
        workspace: None,
    }
}

/// One run of the deployment with its progress written to the row (after `earlier`, the log of
/// a previous attempt).
async fn run_once(core: &Core, id: i64, spec: &git::GitSpec, earlier: &str) -> git::Report {
    let host = core.host();
    // The log so far, about once a second, so a running deployment can be watched.
    let (progress, mut updates) = tokio::sync::mpsc::unbounded_channel::<String>();
    let writer = {
        let db = core.db.clone();
        let earlier = earlier.to_string();
        tokio::spawn(async move {
            while let Some(mut log) = updates.recv().await {
                while let Ok(newer) = updates.try_recv() {
                    log = newer;
                }
                let _ = sqlx::query(
                    "UPDATE deployments SET log = $2 WHERE id = $1 AND status = 'running'",
                )
                .bind(id)
                .bind(format!("{earlier}{log}"))
                .execute(&db)
                .await;
            }
        })
    };
    let spec = spec.clone();
    let report = tokio::task::spawn_blocking(move || {
        host.git_deploy(&spec, |log| {
            let _ = progress.send(log);
        })
    })
    .await;
    let report = match report {
        Ok(Ok(report)) => report,
        Ok(Err(fault)) => failed_report(fault.to_string()),
        Err(e) => failed_report(format!("the deploy task crashed ({e})")),
    };
    // The sender is gone with the closure; wait for the last progress write so it cannot
    // land after (and overwrite) the final log.
    let _ = writer.await;
    report
}

/// Stores the outcome; on success the release is live and `release_kept` follows the folders
/// that remain.
async fn store(core: &Core, id: i64, domain_id: i64, report: &git::Report) -> CoreResult<()> {
    let (sha, message) = match &report.commit {
        Some(c) => (Some(c.sha.clone()), Some(c.subject.clone())),
        None => (None, None),
    };
    let mut tx = core.db.begin().await?;
    sqlx::query(
        "UPDATE deployments
         SET status = $2, commit_sha = $3, commit_message = $4, log = $5, finished_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(if report.success {
        "succeeded"
    } else {
        "failed"
    })
    .bind(sha)
    .bind(message)
    .bind(&report.log)
    .execute(&mut *tx)
    .await?;
    if report.success {
        let ws = report.workspace.as_ref();
        sqlx::query(
            "UPDATE site_git SET live_deployment_id = $2, workspace_deps = $3,
                    workspace_packages = $4
             WHERE domain_id = $1",
        )
        .bind(domain_id)
        .bind(id)
        .bind(ws.map(|w| w.deps.clone()))
        .bind(ws.map(|w| w.packages.clone()))
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE deployments SET release_kept = (id = ANY($2))
             WHERE domain_id = $1 AND kind = 'deploy'",
        )
        .bind(domain_id)
        .bind(&report.kept)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Deployments that were queued or running when the panel stopped can never finish; fail
/// them on startup so they do not block the site forever. Logged as `deployment.recover`
/// (by the system) when anything was changed.
pub async fn recover_interrupted(core: &Core) -> CoreResult<u64> {
    let result = sqlx::query(
        "UPDATE deployments
         SET status = 'failed', finished_at = now(),
             log = log || 'Deployment interrupted: the panel restarted.'
         WHERE status IN ('queued', 'running')",
    )
    .execute(&core.db)
    .await
    .map(|done| done.rows_affected())
    .map_err(CoreError::from);
    // Slots of builds that died with this process (a running CLI keeps its rows fresh).
    let _ = sqlx::query(
        "DELETE FROM build_jobs WHERE heartbeat_at < now() - interval '60 seconds'
            OR deployment_id IN (SELECT id FROM deployments WHERE status = 'failed')",
    )
    .execute(&core.db)
    .await;
    if matches!(result, Ok(0)) {
        return result;
    }
    let mut log = Entry::new("deployment.recover");
    if let Ok(n) = &result {
        log.detail("failed", n);
    }
    log.finish(core, &Actor::System, result).await
}
