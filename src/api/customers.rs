use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
};

use crate::core::{Actor, Core, customers};
use crate::error::ApiResult;

pub async fn list(State(core): State<Core>) -> ApiResult<Json<Vec<customers::Customer>>> {
    Ok(Json(customers::list(&core).await?))
}

pub async fn get(
    State(core): State<Core>,
    Path(id): Path<i64>,
) -> ApiResult<Json<customers::CustomerDetail>> {
    Ok(Json(customers::get(&core, id).await?))
}

pub async fn create(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<customers::NewCustomer>,
) -> ApiResult<(StatusCode, Json<customers::Customer>)> {
    let customer = customers::create(&core, &actor, input).await?;
    Ok((StatusCode::CREATED, Json(customer)))
}

pub async fn update(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(input): Json<customers::NewCustomer>,
) -> ApiResult<Json<customers::Customer>> {
    Ok(Json(customers::update(&core, &actor, id, input).await?))
}

/// `409` while the customer has subscriptions.
pub async fn remove(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    customers::remove(&core, &actor, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
