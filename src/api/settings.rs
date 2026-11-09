//! Panel settings and the SMTP test mail (admin only: enforced in core and by the route policy).

use axum::{Extension, Json, extract::State};
use serde::Deserialize;

use crate::core::{
    Actor, Core,
    network::{self, NetworkView},
    settings::{self, Changes, MailTest, SettingsView},
};
use crate::error::ApiResult;

pub async fn network(State(core): State<Core>) -> ApiResult<Json<NetworkView>> {
    Ok(Json(network::view(&core).await?))
}

pub async fn show(State(core): State<Core>) -> ApiResult<Json<SettingsView>> {
    Ok(Json(settings::view(&core).await?))
}

/// `{"values": {"public_url": "https://...", "smtp_password": null}}`; null or "" removes.
pub async fn update(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<Changes>,
) -> ApiResult<Json<SettingsView>> {
    Ok(Json(settings::update(&core, &actor, body.values).await?))
}

#[derive(Deserialize)]
pub struct To {
    to: String,
}

pub async fn smtp_test(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<To>,
) -> ApiResult<Json<MailTest>> {
    Ok(Json(settings::smtp_test(&core, &actor, &body.to).await?))
}
