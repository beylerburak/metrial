//! Rollback: makes the kept release of an earlier deployment live again. Recorded as a
//! deployment of kind `rollback` (with the commit of the release) so the history shows it.

/// Identity, status, commit and shared paths of a candidate deployment.
type TargetRow = (
    i64,
    i64,
    String,
    String,
    bool,
    Option<String>,
    Option<String>,
    Vec<String>,
);

use super::{
    Deployment,
    deployments::{get_row, mark_running, notify_failed},
    git_row, has_active_deployment, lock_site,
};
use crate::core::{Actor, Core, CoreError, CoreResult, actions::Entry};
use crate::hosting::git::ActivateSpec;

/// Makes the release of deployment `to` live again; without `to`, the newest kept release
/// older than the live one. Returns the queued rollback (it runs in the background, usually
/// within a second). `Conflict` while suspended, deploying or when there is nothing to go back
/// to; `Invalid` for a deployment of another site or one whose release is gone.
pub async fn rollback(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
    to: Option<i64>,
) -> CoreResult<Deployment> {
    crate::core::access::domain(core, actor, domain_id).await?;
    let mut log = Entry::new("git.rollback");
    log.set_target("domain", domain_id);
    if let Some(to) = to {
        log.detail("to", to);
    }
    let result = start(core, &mut log, domain_id, to).await;
    log.finish(core, actor, result).await
}

async fn start(
    core: &Core,
    log: &mut Entry,
    domain_id: i64,
    to: Option<i64>,
) -> CoreResult<Deployment> {
    let mut tx = core.db.begin().await?;
    let site = lock_site(&mut tx, domain_id).await?;
    log.label(&site.name);
    log.set_subscription(site.subscription_id);
    if site.status != "active" {
        return Err(CoreError::conflict("the subscription is suspended"));
    }
    let docroot = site.docroot()?;
    let g = git_row(&mut *tx, domain_id)
        .await?
        .ok_or_else(|| CoreError::not_found("git repository"))?;
    if has_active_deployment(&mut tx, domain_id).await? {
        return Err(CoreError::conflict("a deployment is already running"));
    }
    let target = match to {
        Some(to) => {
            let row: Option<TargetRow> = sqlx::query_as(
                "SELECT id, domain_id, kind, status, release_kept, commit_sha, commit_message,
                        shared_paths
                     FROM deployments WHERE id = $1",
            )
            .bind(to)
            .fetch_optional(&mut *tx)
            .await?;
            let (id, dom, kind, status, kept, sha, msg, shared_paths) =
                row.ok_or_else(|| CoreError::not_found("deployment"))?;
            if dom != domain_id {
                return Err(CoreError::invalid("the deployment belongs to another site"));
            }
            if kind != "deploy" || status != "succeeded" || !kept {
                return Err(CoreError::invalid(
                    "that deployment has no release to go back to",
                ));
            }
            if g.live_deployment_id == Some(id) {
                return Err(CoreError::conflict("that release is already live"));
            }
            Some((id, sha, msg, shared_paths))
        }
        None => {
            sqlx::query_as(
                "SELECT id, commit_sha, commit_message, shared_paths FROM deployments
                 WHERE domain_id = $1 AND kind = 'deploy' AND status = 'succeeded'
                   AND release_kept AND ($2::bigint IS NULL OR id < $2)
                 ORDER BY id DESC LIMIT 1",
            )
            .bind(domain_id)
            .bind(g.live_deployment_id)
            .fetch_optional(&mut *tx)
            .await?
        }
    };
    let (target, sha, message, shared_paths) =
        target.ok_or_else(|| CoreError::conflict("there is no earlier release to go back to"))?;
    log.detail("release_of", target);
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO deployments (subscription_id, domain_id, trigger, kind, release_of,
                                  commit_sha, commit_message)
         VALUES ($1, $2, 'manual', 'rollback', $3, $4, $5) RETURNING id",
    )
    .bind(site.subscription_id)
    .bind(domain_id)
    .bind(target)
    .bind(sha)
    .bind(message)
    .fetch_one(&mut *tx)
    .await?;
    let deployment = get_row(&mut tx, id).await?;
    tx.commit().await?;
    log.detail("deployment_id", id);
    let spec = ActivateSpec {
        domain: site.main,
        sys_user: site.sys_user,
        site: site.name,
        docroot,
        release: target,
        shared_paths,
    };
    core.spawn(execute(
        core.clone(),
        id,
        site.subscription_id,
        domain_id,
        spec,
    ));
    Ok(deployment)
}

async fn execute(core: Core, id: i64, subscription_id: i64, domain_id: i64, spec: ActivateSpec) {
    mark_running(&core, id).await;
    let (host, target, domain) = (core.host(), spec.release, spec.site.clone());
    let done = tokio::task::spawn_blocking(move || host.git_activate(&spec)).await;
    let outcome = match done {
        Ok(Ok(())) => Ok(()),
        Ok(Err(fault)) => Err(fault.to_string()),
        Err(e) => Err(format!("the rollback task crashed ({e})")),
    };
    let (status, text) = match &outcome {
        Ok(()) => (
            "succeeded",
            format!("Release of deployment {target} is live again.\n"),
        ),
        Err(why) => ("failed", format!("Rollback failed: {why}\n")),
    };
    let stored = async {
        let mut tx = core.db.begin().await?;
        sqlx::query(
            "UPDATE deployments SET status = $2, log = $3, finished_at = now() WHERE id = $1",
        )
        .bind(id)
        .bind(status)
        .bind(&text)
        .execute(&mut *tx)
        .await?;
        if outcome.is_ok() {
            sqlx::query("UPDATE site_git SET live_deployment_id = $2 WHERE domain_id = $1")
                .bind(domain_id)
                .bind(target)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok::<_, CoreError>(())
    };
    if let Err(e) = stored.await {
        eprintln!("rollback {id}: cannot store result: {e}");
    }
    if outcome.is_ok() {
        crate::core::apps::after_deploy(&core, subscription_id, domain_id, id).await;
    } else {
        notify_failed(&core, id, subscription_id, domain).await;
    }
}
