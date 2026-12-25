//! Site runtimes (static / php / node) and app services of domains.

use axum::{
    Extension, Json,
    extract::{Path, Query, State},
};
use serde::Deserialize;

use crate::core::{
    Actor, Core,
    apps::{self, AppLogs, AppView, EnvTarget, EnvValue, EnvVar, ProcessChange, RuntimeChange},
    conceal,
};
use crate::error::ApiResult;

pub async fn list(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Vec<AppView>>> {
    Ok(Json(
        conceal::view(&core, &actor, apps::list(&core, id).await?).await?,
    ))
}

pub async fn get(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<AppView>> {
    Ok(Json(
        conceal::view(&core, &actor, apps::get(&core, id).await?).await?,
    ))
}

pub async fn set(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(mut change): Json<RuntimeChange>,
) -> ApiResult<Json<AppView>> {
    change.domain_id = id;
    Ok(Json(apps::set(&core, &actor, change).await?))
}

pub async fn start(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<AppView>> {
    Ok(Json(apps::start(&core, &actor, id).await?))
}

pub async fn stop(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<AppView>> {
    Ok(Json(apps::stop(&core, &actor, id).await?))
}

pub async fn restart(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<AppView>> {
    Ok(Json(apps::restart(&core, &actor, id).await?))
}

#[derive(Deserialize)]
pub struct LogsQuery {
    lines: Option<usize>,
}

pub async fn logs(
    State(core): State<Core>,
    Path(id): Path<i64>,
    Query(q): Query<LogsQuery>,
) -> ApiResult<Json<AppLogs>> {
    Ok(Json(apps::logs(&core, id, q.lines).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvQuery {
    process: Option<String>,
    #[serde(default)]
    build: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetEnv {
    env: Vec<EnvValue>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnsetEnv {
    keys: Vec<String>,
}

pub async fn env_list(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Query(q): Query<EnvQuery>,
) -> ApiResult<Json<Vec<EnvVar>>> {
    let target = EnvTarget::select(q.process.as_deref(), q.build)?;
    Ok(Json(apps::env_list(&core, &actor, id, target).await?))
}

pub async fn env_set(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Query(q): Query<EnvQuery>,
    Json(input): Json<SetEnv>,
) -> ApiResult<Json<Vec<EnvVar>>> {
    let target = EnvTarget::select(q.process.as_deref(), q.build)?;
    Ok(Json(
        apps::env_set(&core, &actor, id, target, input.env).await?,
    ))
}

pub async fn env_unset(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Query(q): Query<EnvQuery>,
    Json(input): Json<UnsetEnv>,
) -> ApiResult<Json<Vec<EnvVar>>> {
    let target = EnvTarget::select(q.process.as_deref(), q.build)?;
    Ok(Json(
        apps::env_unset(&core, &actor, id, target, input.keys).await?,
    ))
}

// --- Extra processes of a node site ---

pub async fn process_set(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path((id, name)): Path<(i64, String)>,
    Json(mut change): Json<ProcessChange>,
) -> ApiResult<Json<AppView>> {
    change.domain_id = id;
    change.name = name;
    Ok(Json(apps::process_set(&core, &actor, change).await?))
}

pub async fn process_remove(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path((id, name)): Path<(i64, String)>,
) -> ApiResult<Json<AppView>> {
    Ok(Json(apps::process_remove(&core, &actor, id, &name).await?))
}

pub async fn process_start(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path((id, name)): Path<(i64, String)>,
) -> ApiResult<Json<AppView>> {
    Ok(Json(apps::process_start(&core, &actor, id, &name).await?))
}

pub async fn process_stop(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path((id, name)): Path<(i64, String)>,
) -> ApiResult<Json<AppView>> {
    Ok(Json(apps::process_stop(&core, &actor, id, &name).await?))
}

pub async fn process_restart(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path((id, name)): Path<(i64, String)>,
) -> ApiResult<Json<AppView>> {
    Ok(Json(apps::process_restart(&core, &actor, id, &name).await?))
}

pub async fn process_logs(
    State(core): State<Core>,
    Path((id, name)): Path<(i64, String)>,
    Query(q): Query<LogsQuery>,
) -> ApiResult<Json<AppLogs>> {
    Ok(Json(apps::process_logs(&core, id, &name, q.lines).await?))
}
