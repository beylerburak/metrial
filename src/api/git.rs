//! Git deployment API: the repository connection of a site, deployments, rollback, the
//! subscription's shared environment and the push webhook.

use axum::{
    Extension, Json,
    body::Bytes,
    extract::{Path, Query, State},
    http::StatusCode,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::core::{
    Actor, Core, conceal,
    git::{
        self, BuildView, ConnectSite, Deployment, DeploymentDetail, Detection, DisconnectSite,
        EnvVarInput, SetBuild, SetSharedEnv, SharedEnv, SharedEnvChange, SiteGitView,
        WebhookOutcome,
    },
};
use crate::error::ApiResult;

/// The site's connection, or `null` when it does not deploy from git.
pub async fn show(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Option<SiteGitView>>> {
    Ok(Json(
        conceal::view(&core, &actor, git::show(&core, id).await?).await?,
    ))
}

/// Every site of a subscription that deploys from git.
pub async fn list_sites(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Vec<SiteGitView>>> {
    Ok(Json(
        conceal::view(&core, &actor, git::list_sites(&core, id).await?).await?,
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Connect {
    url: String,
    #[serde(default = "default_branch")]
    branch: String,
    #[serde(default)]
    subdir: Option<String>,
    #[serde(default)]
    watch_paths: Option<Vec<String>>,
    #[serde(default)]
    shared_paths: Option<Vec<String>>,
    #[serde(default)]
    auto_deploy: Option<bool>,
    #[serde(default)]
    keep_releases: Option<i32>,
}

fn default_branch() -> String {
    "main".into()
}

/// Connects the site or changes its settings; omitted optional fields keep their value.
pub async fn connect(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<Connect>,
) -> ApiResult<Json<SiteGitView>> {
    let input = ConnectSite {
        domain_id: id,
        url: body.url,
        branch: body.branch,
        subdir: body.subdir,
        watch_paths: body.watch_paths,
        shared_paths: body.shared_paths,
        auto_deploy: body.auto_deploy,
        keep_releases: body.keep_releases,
    };
    Ok(Json(git::connect(&core, &actor, input).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Confirm {
    confirm: String,
}

/// Body `{confirm: "<domain>"}`.
pub async fn disconnect(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<Confirm>,
) -> ApiResult<StatusCode> {
    let input = DisconnectSite {
        domain_id: id,
        confirm: Some(body.confirm),
    };
    git::disconnect(&core, &actor, input).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Build {
    #[serde(default)]
    command: Option<String>,
    #[serde(default)]
    publish_dir: Option<String>,
    #[serde(default)]
    env: Vec<EnvVarInput>,
}

/// Replaces the build settings: `{command, publish_dir, env: [{key, value?, secret}]}`; a
/// variable without `value` keeps its stored value.
pub async fn set_build(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<Build>,
) -> ApiResult<Json<BuildView>> {
    let input = SetBuild {
        domain_id: id,
        command: body.command,
        publish_dir: body.publish_dir.unwrap_or_default(),
        env: body.env,
    };
    Ok(Json(git::set_build(&core, &actor, input).await?))
}

/// Suggested build settings for the site's folder of the branch.
pub async fn detect(State(core): State<Core>, Path(id): Path<i64>) -> ApiResult<Json<Detection>> {
    Ok(Json(git::detect(&core, id).await?))
}

#[derive(Deserialize)]
pub struct RecentQuery {
    /// `1`/`true`: only projects without a customer.
    #[serde(default)]
    own: Option<String>,
}

/// `GET /api/deployments[?own=1]`: the latest across every project the actor sees.
pub async fn list_recent_deployments(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Query(query): Query<RecentQuery>,
) -> ApiResult<Json<Vec<Deployment>>> {
    let own = matches!(query.own.as_deref(), Some("1" | "true"));
    Ok(Json(
        crate::core::scoped::deployments(&core, &actor, own).await?,
    ))
}

/// The subscription's deployments across its sites.
pub async fn list_deployments(
    State(core): State<Core>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Vec<Deployment>>> {
    Ok(Json(git::list_deployments(&core, id).await?))
}

pub async fn list_site_deployments(
    State(core): State<Core>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Vec<Deployment>>> {
    Ok(Json(git::list_site_deployments(&core, id).await?))
}

pub async fn get_deployment(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<DeploymentDetail>> {
    Ok(Json(
        conceal::view(&core, &actor, git::get_deployment(&core, id).await?).await?,
    ))
}

pub async fn create_deployment(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<(StatusCode, Json<Deployment>)> {
    let deployment = git::deploy(&core, &actor, id).await?;
    Ok((StatusCode::ACCEPTED, Json(deployment)))
}

/// `POST /deployments/:id/rollback`: makes that deployment's release live again.
pub async fn rollback(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<(StatusCode, Json<Deployment>)> {
    let target = git::get_deployment(&core, id).await?;
    let done = git::rollback(&core, &actor, target.deployment.domain_id, Some(id)).await?;
    Ok((StatusCode::ACCEPTED, Json(done)))
}

pub async fn shared_env(
    State(core): State<Core>,
    Path(id): Path<i64>,
) -> ApiResult<Json<SharedEnv>> {
    Ok(Json(git::shared_env(&core, id).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SharedEnvBody {
    env: Vec<EnvVarInput>,
}

/// Replaces the shared variables: `{env: [{key, value?, secret}]}`.
pub async fn set_shared_env(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<SharedEnvBody>,
) -> ApiResult<Json<SharedEnvChange>> {
    let input = SetSharedEnv {
        subscription_id: id,
        env: body.env,
    };
    Ok(Json(git::set_shared_env(&core, &actor, input).await?))
}

/// `POST /hooks/git/:token`, called by GitHub, GitLab or Gitea on push. Outside the auth
/// middleware: the unguessable token is the credential. Answers which sites were queued.
pub async fn webhook(
    State(core): State<Core>,
    Path(token): Path<String>,
    body: Bytes,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let body = match git::webhook(&core, &token, &body).await? {
        WebhookOutcome::Ignored => json!({ "status": "ignored" }),
        WebhookOutcome::Pushed { queued, skipped } => json!({
            "status": if queued.is_empty() { "unchanged" } else { "queued" },
            "deployment_id": queued.first().map(|d| d.id),
            "deployments": queued
                .iter()
                .map(|d| json!({ "id": d.id, "domain": d.domain }))
                .collect::<Vec<_>>(),
            "skipped": skipped,
        }),
    };
    Ok((StatusCode::ACCEPTED, Json(body)))
}
