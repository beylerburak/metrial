//! Threshold alerts (monitors) of a subscription.

use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
};

use crate::core::{
    Actor, Core,
    monitors::{self, Monitor, MonitorChanges, NewMonitor},
};
use crate::error::ApiResult;

pub async fn list(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Vec<Monitor>>> {
    Ok(Json(monitors::list(&core, &actor, id).await?))
}

pub async fn create(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(mut input): Json<NewMonitor>,
) -> ApiResult<(StatusCode, Json<Monitor>)> {
    input.subscription_id = id;
    let monitor = monitors::create(&core, &actor, input).await?;
    Ok((StatusCode::CREATED, Json(monitor)))
}

pub async fn update(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(mut changes): Json<MonitorChanges>,
) -> ApiResult<Json<Monitor>> {
    changes.id = id;
    Ok(Json(monitors::update(&core, &actor, changes).await?))
}

pub async fn remove(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Monitor>> {
    Ok(Json(monitors::remove(&core, &actor, id).await?))
}
