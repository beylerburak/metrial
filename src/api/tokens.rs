//! API tokens: all of them for admins (`/tokens`), a login's own for admins and staff
//! (`/account/tokens`). The token value is returned once, by `create`.

use axum::{
    Extension, Json,
    extract::{Path, State},
};
use chrono::Utc;
use serde::Deserialize;

use crate::core::{
    Actor, Core,
    tokens::{self, ApiToken, CreatedToken},
};
use crate::error::ApiResult;

pub async fn list(State(core): State<Core>) -> ApiResult<Json<Vec<ApiToken>>> {
    Ok(Json(tokens::list(&core).await?))
}

#[derive(Deserialize)]
pub struct NewToken {
    name: String,
    #[serde(default)]
    customer_id: Option<i64>,
    /// `never` (default), `30d`, `90d`, `1y` or a date `YYYY-MM-DD`.
    #[serde(default)]
    expires: Option<String>,
}

pub async fn create(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<NewToken>,
) -> ApiResult<Json<CreatedToken>> {
    let expires_at = match &body.expires {
        Some(input) => tokens::parse_expiry(input, Utc::now())?,
        None => None,
    };
    Ok(Json(
        tokens::create_scoped(&core, &actor, &body.name, body.customer_id, expires_at).await?,
    ))
}

#[derive(Deserialize)]
pub struct Enabled {
    enabled: bool,
}

pub async fn set_enabled(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(name): Path<String>,
    Json(body): Json<Enabled>,
) -> ApiResult<Json<ApiToken>> {
    Ok(Json(
        tokens::set_enabled(&core, &actor, &name, body.enabled).await?,
    ))
}

pub async fn revoke(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(name): Path<String>,
) -> ApiResult<Json<ApiToken>> {
    Ok(Json(tokens::revoke(&core, &actor, &name).await?))
}

/// `GET /account/tokens`: the acting login's own tokens.
pub async fn list_own(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Vec<ApiToken>>> {
    Ok(Json(tokens::list_own(&core, &actor).await?))
}

#[derive(Deserialize)]
pub struct NewOwnToken {
    name: String,
    /// `never` (default), `30d`, `90d`, `1y` or a date `YYYY-MM-DD`.
    #[serde(default)]
    expires: Option<String>,
}

pub async fn create_own(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<NewOwnToken>,
) -> ApiResult<Json<CreatedToken>> {
    let expires_at = match &body.expires {
        Some(input) => tokens::parse_expiry(input, Utc::now())?,
        None => None,
    };
    Ok(Json(
        tokens::create_own(&core, &actor, &body.name, expires_at).await?,
    ))
}

pub async fn set_enabled_own(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(name): Path<String>,
    Json(body): Json<Enabled>,
) -> ApiResult<Json<ApiToken>> {
    Ok(Json(
        tokens::set_enabled_own(&core, &actor, &name, body.enabled).await?,
    ))
}

pub async fn revoke_own(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(name): Path<String>,
) -> ApiResult<Json<ApiToken>> {
    Ok(Json(tokens::revoke_own(&core, &actor, &name).await?))
}
