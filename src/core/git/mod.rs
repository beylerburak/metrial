//! Git deployment per site (domain): the repository connection (a git source per subscription
//! and repository URL holds the deploy key and the webhook token; a site adds branch,
//! subdirectory and build settings), deployments with releases and rollback, the push webhook
//! and the subscription's shared environment.

mod build;
mod deployments;
mod env;
mod paths;
mod rollback;
mod site;
mod webhook;

pub use build::{BuildView, Detection, EnvVarInput, EnvVarView, SetBuild, detect, set_build};
pub(crate) use build::{build_env, edit_build_env};
pub(crate) use deployments::list_recent;
pub use deployments::{
    Deployment, DeploymentDetail, deploy, get_deployment, list_deployments, list_site_deployments,
    recover_interrupted,
};
pub(crate) use env::merge_app_env;
pub use env::{SetSharedEnv, SharedEnv, SharedEnvChange, set_shared_env, shared_env};
pub use rollback::rollback;
pub(crate) use site::forget_site;
pub use site::{ConnectSite, DisconnectSite, SiteGitView, connect, disconnect, list_sites, show};
pub use webhook::{WebhookOutcome, webhook};

use sqlx::{Postgres, Transaction};

use super::{CoreError, CoreResult};

/// The parts of a site (domain) and its subscription git operations need.
#[derive(sqlx::FromRow)]
struct Site {
    /// The domain being deployed.
    name: String,
    /// What its releases and units are named after (the name, unless the address was added later).
    key: String,
    /// Relative to the home; `None` for redirects.
    docroot: Option<String>,
    subscription_id: i64,
    /// The subscription's main domain (names the home).
    main: String,
    sys_user: String,
    status: String,
}

impl Site {
    /// The docroot a release goes live in; redirects have none.
    fn docroot(&self) -> CoreResult<String> {
        self.docroot
            .clone()
            .ok_or_else(|| CoreError::invalid("a redirect has no files to deploy"))
    }
}

/// Loads the site and locks its subscription row for the rest of the transaction, so connect,
/// disconnect, deploy and rollback requests of one subscription never interleave.
async fn lock_site(tx: &mut Transaction<'_, Postgres>, domain_id: i64) -> CoreResult<Site> {
    let site = sqlx::query_as::<_, Site>(
        "SELECT d.name, COALESCE(d.site_key, d.name) AS key, d.docroot, s.id AS subscription_id,
                s.domain AS main, s.sys_user, s.status
         FROM domains d JOIN subscriptions s ON s.id = d.subscription_id
         WHERE d.id = $1 FOR UPDATE OF s",
    )
    .bind(domain_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| CoreError::not_found("domain"))?;
    Ok(site)
}

/// True while the site has a queued or running deployment.
pub async fn has_active_deployment(
    tx: &mut Transaction<'_, Postgres>,
    domain_id: i64,
) -> CoreResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM deployments
                        WHERE domain_id = $1 AND status IN ('queued', 'running'))",
    )
    .bind(domain_id)
    .fetch_one(&mut **tx)
    .await?)
}

/// The git settings of a site joined with its source.
#[derive(Clone, sqlx::FromRow)]
struct GitRow {
    source_id: i64,
    url: String,
    webhook_token: String,
    key_name: String,
    branch: String,
    subdir: String,
    watch_paths: Vec<String>,
    shared_paths: Vec<String>,
    build_command: Option<String>,
    publish_dir: String,
    build_env: serde_json::Value,
    keep_releases: i32,
    auto_deploy: bool,
    live_deployment_id: Option<i64>,
    created_at: chrono::DateTime<chrono::Utc>,
    workspace_deps: Option<Vec<String>>,
    last_push_at: Option<chrono::DateTime<chrono::Utc>>,
    last_push_deployed: Option<bool>,
    last_push_reason: Option<String>,
}

const GIT_SELECT: &str = "SELECT g.source_id, s.url, s.webhook_token, s.key_name, g.branch,
        g.subdir, g.watch_paths, g.shared_paths, g.build_command, g.publish_dir, g.build_env, g.keep_releases,
        g.auto_deploy, g.live_deployment_id, g.created_at, g.workspace_deps, g.last_push_at,
        g.last_push_deployed, g.last_push_reason
     FROM site_git g JOIN git_sources s ON s.id = g.source_id WHERE g.domain_id = $1";

async fn git_row<'e>(
    exec: impl sqlx::PgExecutor<'e>,
    domain_id: i64,
) -> CoreResult<Option<GitRow>> {
    Ok(sqlx::query_as::<_, GitRow>(GIT_SELECT)
        .bind(domain_id)
        .fetch_optional(exec)
        .await?)
}
