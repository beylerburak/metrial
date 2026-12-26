//! `/api/updates` (admin only: the route policy and core both check): what is new, the daily
//! check's switch, and installing the available version.

use axum::{Extension, Json, extract::State, http::StatusCode};
use serde::Deserialize;

use crate::core::{
    Actor, Core,
    updates::{self, Status},
};
use crate::error::ApiResult;

pub async fn show(State(core): State<Core>) -> ApiResult<Json<Status>> {
    Ok(Json(updates::status(&core).await?))
}

pub async fn check(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Status>> {
    Ok(Json(updates::check(&core, &actor).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Install {
    version: String,
}

pub async fn install(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<Install>,
) -> ApiResult<(StatusCode, Json<Status>)> {
    let status = updates::install(&core, &actor, &body.version).await?;
    Ok((StatusCode::ACCEPTED, Json(status)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    check_enabled: bool,
}

pub async fn update(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<Settings>,
) -> ApiResult<Json<Status>> {
    Ok(Json(
        updates::set_check_enabled(&core, &actor, body.check_enabled).await?,
    ))
}
