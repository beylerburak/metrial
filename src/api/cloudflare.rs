//! Cloudflare in front of sites: visitor-IP restore and the trusted range list (admin only:
//! enforced in core and by the route policy).

use axum::{Extension, Json, extract::State};

use crate::core::{
    Actor, Core,
    cloudflare::{self, CloudflareSettings, CloudflareView},
};
use crate::error::ApiResult;

pub async fn show(State(core): State<Core>) -> ApiResult<Json<CloudflareView>> {
    Ok(Json(cloudflare::view(&core).await?))
}

/// `{"enabled": true, "auto_refresh": false}`; absent fields stay.
pub async fn update(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<CloudflareSettings>,
) -> ApiResult<Json<CloudflareView>> {
    Ok(Json(cloudflare::set(&core, &actor, body).await?))
}

pub async fn refresh(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<CloudflareView>> {
    Ok(Json(cloudflare::refresh(&core, &actor).await?))
}

pub async fn apply(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<CloudflareView>> {
    Ok(Json(cloudflare::apply(&core, &actor).await?))
}
