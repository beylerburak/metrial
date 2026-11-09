//! Database servers (admin only: enforced in core and by the route policy).

use axum::{
    Extension, Json,
    extract::{Path, Query, State},
};
use serde::Deserialize;

use crate::core::{
    Actor, Core,
    databases::{self, ChangeCheck, ClearOutcome, ServerStatus, SetOutcome, SetServer},
};
use crate::error::ApiResult;
use crate::hosting::database::Engine;

pub async fn list(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Vec<ServerStatus>>> {
    Ok(Json(databases::list_servers(&core, &actor).await?))
}

/// `{ "host", "port", "admin_user", "password"?, "force"? }`; the connection is tested before
/// saving. Another host/port while customer databases exist is `409` unless `force`.
pub async fn set(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(engine): Path<Engine>,
    Json(body): Json<SetServer>,
) -> ApiResult<Json<SetOutcome>> {
    Ok(Json(
        databases::set_server(&core, &actor, engine, body).await?,
    ))
}

pub async fn test(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(engine): Path<Engine>,
) -> ApiResult<Json<ServerStatus>> {
    Ok(Json(databases::test_server(&core, &actor, engine).await?))
}

#[derive(Deserialize)]
pub struct CheckBody {
    host: String,
    port: Option<u16>,
}

/// `{ "host", "port"? }`: what a change to that server would leave behind; changes nothing.
pub async fn check(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(engine): Path<Engine>,
    Json(body): Json<CheckBody>,
) -> ApiResult<Json<ChangeCheck>> {
    Ok(Json(
        databases::check_server(&core, &actor, engine, &body.host, body.port).await?,
    ))
}

#[derive(Deserialize)]
pub struct ClearQuery {
    #[serde(default)]
    force: bool,
}

/// `?force=true` allows switching to an environment server at another address.
pub async fn clear(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(engine): Path<Engine>,
    Query(q): Query<ClearQuery>,
) -> ApiResult<Json<ClearOutcome>> {
    Ok(Json(
        databases::clear_server(&core, &actor, engine, q.force).await?,
    ))
}
