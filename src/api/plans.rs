use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
};

use crate::core::{Actor, Core, plans};
use crate::error::ApiResult;

pub async fn list(State(core): State<Core>) -> ApiResult<Json<Vec<plans::Plan>>> {
    Ok(Json(plans::list(&core).await?))
}

pub async fn create(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<plans::NewPlan>,
) -> ApiResult<(StatusCode, Json<plans::Plan>)> {
    let plan = plans::create(&core, &actor, input).await?;
    Ok((StatusCode::CREATED, Json(plan)))
}

pub async fn update(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(input): Json<plans::NewPlan>,
) -> ApiResult<Json<plans::Plan>> {
    Ok(Json(plans::update(&core, &actor, id, input).await?))
}

/// `409` while subscriptions use the plan.
pub async fn remove(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    plans::remove(&core, &actor, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
