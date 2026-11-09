//! The signed-in user's own account (`/account/*`: sessions, 2FA, password) and "log in as
//! customer". Protected routes: the actor comes from [`super::require_auth`].

use axum::{
    Extension, Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::{delete, get, post},
};
use serde::Deserialize;

use super::{routes::UserBody, session};
use crate::core::{
    Actor, Core,
    sessions::{self, Revoked, SessionInfo},
    users::{self, ChangePassword, TotpEnabled, TotpEnrollment},
};
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/account/sessions", get(list_sessions))
        .route("/account/sessions/{id}", delete(revoke_session))
        .route("/account/sessions/revoke-others", post(revoke_others))
        .route("/account/totp/enroll", post(totp_enroll))
        .route("/account/totp/confirm", post(totp_confirm))
        .route("/account/totp/disable", post(totp_disable))
        .route("/account/password", post(change_password))
        .route("/account/stop-impersonation", post(stop_impersonation))
        .route("/customers/{id}/impersonate", post(impersonate))
}

/// The stored id of the session making the request.
fn current(headers: &HeaderMap) -> ApiResult<String> {
    session::token_from_headers(headers)
        .map(|t| session::token_id(&t))
        .ok_or(ApiError::Unauthorized)
}

async fn me(core: &Core, headers: &HeaderMap) -> ApiResult<Json<UserBody>> {
    let token = session::token_from_headers(headers).ok_or(ApiError::Unauthorized)?;
    let row = session::lookup(&core.db, &token)
        .await?
        .ok_or(ApiError::Unauthorized)?;
    Ok(Json(row.into()))
}

async fn list_sessions(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<SessionInfo>>> {
    Ok(Json(
        sessions::list(&core, &actor, &current(&headers)?).await?,
    ))
}

async fn revoke_session(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    sessions::revoke(&core, &actor, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn revoke_others(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    headers: HeaderMap,
) -> ApiResult<Json<Revoked>> {
    Ok(Json(
        sessions::revoke_others(&core, &actor, &current(&headers)?).await?,
    ))
}

async fn totp_enroll(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<TotpEnrollment>> {
    Ok(Json(users::totp_enroll(&core, &actor).await?))
}

#[derive(Deserialize)]
struct Code {
    code: String,
}

async fn totp_confirm(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<Code>,
) -> ApiResult<Json<TotpEnabled>> {
    Ok(Json(users::totp_confirm(&core, &actor, &body.code).await?))
}

#[derive(Deserialize)]
struct Password {
    password: String,
}

async fn totp_disable(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<Password>,
) -> ApiResult<StatusCode> {
    users::totp_disable(&core, &actor, &body.password).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct NewPassword {
    current: String,
    password: String,
}

async fn change_password(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    headers: HeaderMap,
    Json(body): Json<NewPassword>,
) -> ApiResult<StatusCode> {
    let input = ChangePassword {
        current: body.current,
        password: body.password,
        keep_session: Some(current(&headers)?),
    };
    users::change_password(&core, &actor, input).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn impersonate(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> ApiResult<Json<UserBody>> {
    sessions::impersonate(&core, &actor, &current(&headers)?, id).await?;
    me(&core, &headers).await
}

async fn stop_impersonation(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    headers: HeaderMap,
) -> ApiResult<Json<UserBody>> {
    sessions::stop_impersonation(&core, &actor, &current(&headers)?).await?;
    me(&core, &headers).await
}
