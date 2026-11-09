use axum::{
    Extension, Json,
    extract::{Path, Query, State},
};

use crate::core::{
    Actor, Core,
    notifications::{self, MarkedRead, Notification, NotificationFilter, NotificationList},
};
use crate::error::ApiResult;

/// `GET /api/notifications?unread=true&limit=20`
pub async fn list(
    State(core): State<Core>,
    Query(filter): Query<NotificationFilter>,
) -> ApiResult<Json<NotificationList>> {
    Ok(Json(notifications::list(&core, &filter).await?))
}

pub async fn mark_read(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Notification>> {
    Ok(Json(notifications::mark_read(&core, &actor, id).await?))
}

pub async fn mark_all_read(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<MarkedRead>> {
    Ok(Json(notifications::mark_all_read(&core, &actor).await?))
}
