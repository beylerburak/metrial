//! Notification channels (admin only).

use axum::{
    Extension, Json,
    extract::{Path, State},
};

use crate::core::{
    Actor, Core,
    channels::{self, Channel, ChannelChanges, ChannelTest, NewChannel},
};
use crate::error::ApiResult;

pub async fn list(State(core): State<Core>) -> ApiResult<Json<Vec<Channel>>> {
    Ok(Json(channels::list(&core).await?))
}

pub async fn create(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<NewChannel>,
) -> ApiResult<Json<Channel>> {
    Ok(Json(channels::create(&core, &actor, body).await?))
}

pub async fn update(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<ChannelChanges>,
) -> ApiResult<Json<Channel>> {
    Ok(Json(
        channels::update(&core, &actor, &id.to_string(), body).await?,
    ))
}

pub async fn remove(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Channel>> {
    Ok(Json(
        channels::remove(&core, &actor, &id.to_string()).await?,
    ))
}

pub async fn test(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<ChannelTest>> {
    Ok(Json(channels::test(&core, &actor, &id.to_string()).await?))
}
