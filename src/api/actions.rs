use axum::{
    Extension, Json,
    extract::{Query, State},
};

use crate::core::{
    Actor, Core,
    actions::{ActionFilter, ActionPage},
    scoped,
};
use crate::error::ApiResult;

/// `GET /api/actions?subscription_id=&customer_id=&actor=&action=&limit=&before=`
pub async fn list(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Query(filter): Query<ActionFilter>,
) -> ApiResult<Json<ActionPage>> {
    Ok(Json(scoped::actions(&core, &actor, &filter).await?))
}
