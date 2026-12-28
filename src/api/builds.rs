//! Builds: a site's build memory and the server-wide build queue.

use axum::{
    Extension, Json,
    extract::{Path, State},
};
use serde::Deserialize;

use crate::core::{
    Actor, Core,
    builds::{self, QueueView, SetBuildMemory, SiteBuild},
};
use crate::error::ApiResult;

/// `GET /domains/:id/build`: the site's build memory, default and learned peak.
pub async fn show(State(core): State<Core>, Path(id): Path<i64>) -> ApiResult<Json<SiteBuild>> {
    Ok(Json(builds::show(&core, id).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetMemory {
    /// MiB; `null` = the default.
    memory_mb: Option<u32>,
}

/// `PUT /domains/:id/build` `{memory_mb}` (admins).
pub async fn set_memory(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<SetMemory>,
) -> ApiResult<Json<SiteBuild>> {
    let input = SetBuildMemory {
        domain_id: id,
        memory_mb: body.memory_mb,
    };
    Ok(Json(builds::set_memory(&core, &actor, input).await?))
}

/// `GET /builds`: running and waiting builds of the server with the queue's limits.
pub async fn queue(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<QueueView>> {
    Ok(Json(builds::queue(&core, &actor).await?))
}
