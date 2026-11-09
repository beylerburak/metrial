//! Per-subscription PHP: version, on/off and settings.

use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Deserialize;

use crate::core::{
    Actor, Core,
    php::{self, PhpChange, PhpVersions, PhpView},
};
use crate::error::ApiResult;
use crate::hosting::php::PhpSettings;

/// Installed PHP versions (administrators: the plan form).
pub async fn versions(State(core): State<Core>) -> Json<PhpVersions> {
    Json(php::versions(&core))
}

pub async fn show(State(core): State<Core>, Path(id): Path<i64>) -> ApiResult<Json<PhpView>> {
    Ok(Json(php::show(&core, id).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Update {
    enabled: Option<bool>,
    version: Option<String>,
    settings: Option<PhpSettings>,
    directives: Option<String>,
}

/// Validation errors answer `400 {"error", "field"}` so the form can show them inline.
pub async fn update(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<Update>,
) -> ApiResult<Response> {
    let change = PhpChange {
        subscription_id: id,
        enabled: body.enabled,
        version: body.version,
        settings: body.settings,
        directives: body.directives,
    };
    if let Err(e) = php::check(&core, &change) {
        return Ok((StatusCode::BAD_REQUEST, Json(e)).into_response());
    }
    Ok(Json(php::update(&core, &actor, change).await?).into_response())
}
