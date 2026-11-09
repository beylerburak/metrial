//! Server services: status, restart/reload (allowlisted units only), config test.

use axum::{
    Extension, Json,
    extract::{Path, State},
};
use serde::Deserialize;

use crate::core::{
    Actor, Core, CoreError,
    services::{self, ConfigTest, ServiceView, ServicesList, Verb},
};
use crate::error::ApiResult;

pub async fn list(State(core): State<Core>) -> ApiResult<Json<ServicesList>> {
    Ok(Json(services::list(&core).await?))
}

#[derive(Deserialize)]
pub struct Action {
    verb: String,
}

pub async fn act(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(name): Path<String>,
    Json(body): Json<Action>,
) -> ApiResult<Json<ServiceView>> {
    let verb = Verb::parse(&body.verb)
        .ok_or_else(|| CoreError::invalid("verb must be start, stop, restart or reload"))?;
    Ok(Json(services::act(&core, &actor, &name, verb).await?))
}

pub async fn test(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(name): Path<String>,
) -> ApiResult<Json<ConfigTest>> {
    crate::core::access::require_admin(&actor)?;
    Ok(Json(services::test_config(&core, &name).await?))
}
