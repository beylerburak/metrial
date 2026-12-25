//! Public auth routes: login (throttled, optional TOTP), logout, me, set-password links.

use std::time::Instant;

use axum::{
    Extension, Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};

use super::{client_ip::ClientAddr, limiter, password, session};
use crate::core::{
    Core,
    users::{self, InviteInfo},
};
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

#[derive(Serialize)]
pub struct Impersonating {
    customer_id: i64,
    customer_name: String,
}

/// `role` and `customer_id` are the effective ones: an admin logged in as a customer is a
/// `customer` with `impersonating` set.
#[derive(Serialize)]
pub struct UserView {
    id: i64,
    email: String,
    name: String,
    role: String,
    customer_id: Option<i64>,
    customer_name: Option<String>,
    totp_enabled: bool,
    impersonating: Option<Impersonating>,
}

#[derive(Serialize)]
pub struct UserBody {
    user: UserView,
}

impl From<session::UserRow> for UserBody {
    fn from(u: session::UserRow) -> Self {
        let impersonating = u.as_customer_id.map(|customer_id| Impersonating {
            customer_id,
            customer_name: u.as_customer_name.clone().unwrap_or_default(),
        });
        let (role, customer_id, customer_name) = match &impersonating {
            Some(i) => (
                "customer".to_string(),
                Some(i.customer_id),
                Some(i.customer_name.clone()),
            ),
            None => (u.role, u.customer_id, u.customer_name),
        };
        UserBody {
            user: UserView {
                id: u.id,
                email: u.email,
                name: u.name,
                role,
                customer_id,
                customer_name,
                totp_enabled: u.totp_enabled,
                impersonating,
            },
        }
    }
}

#[derive(Deserialize)]
struct Login {
    email: String,
    password: String,
    /// TOTP code or recovery code, when the login has 2FA.
    #[serde(default)]
    totp: Option<String>,
}

#[derive(sqlx::FromRow)]
struct Credentials {
    id: i64,
    password_hash: String,
    disabled: bool,
    totp_enabled: bool,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/auth/login", post(login))
        .route("/auth/logout", post(logout))
        .route("/auth/me", get(me))
        .route("/auth/invite/{token}", get(invite).post(accept_invite))
}

async fn login(
    State(core): State<Core>,
    headers: HeaderMap,
    client: Option<Extension<ClientAddr>>,
    Json(body): Json<Login>,
) -> ApiResult<Response> {
    let email = body.email.trim().to_lowercase();
    let client = client.map(|Extension(c)| c).unwrap_or_default();
    // The real client behind nginx (see client_ip): it is what gets throttled and banned.
    let ip = client.ip_string();
    let keys = limiter::keys(&email, ip.as_deref());
    let limits = limiter::global();
    // Counted from here on, until a verdict or the request ends (see `limiter::Attempt`).
    let attempt = limits
        .begin(&keys, Instant::now())
        .map_err(ApiError::TooManyAttempts)?;
    let row = sqlx::query_as::<_, Credentials>(
        "SELECT id, password_hash, disabled_at IS NOT NULL AS disabled,
                totp_enabled_at IS NOT NULL AS totp_enabled
         FROM users WHERE email = $1",
    )
    .bind(&email)
    .fetch_optional(&core.db)
    .await?;

    let user = match row {
        Some(c) if password::verify(&body.password, &c.password_hash) => c,
        Some(_) => {
            attempt.fail(Instant::now());
            if let Some(ip) = ip.as_deref()
                && let Err(e) = crate::core::security::failure(&core, ip, "panel").await
            {
                eprintln!("auth ban: {e}");
            }
            return Err(ApiError::InvalidCredentials);
        }
        None => {
            password::dummy_verify(&body.password);
            attempt.fail(Instant::now());
            if let Some(ip) = ip.as_deref()
                && let Err(e) = crate::core::security::failure(&core, ip, "panel").await
            {
                eprintln!("auth ban: {e}");
            }
            return Err(ApiError::InvalidCredentials);
        }
    };
    if user.disabled {
        return Err(ApiError::AccountDisabled);
    }
    if user.totp_enabled {
        let code = body.totp.as_deref().map(str::trim).unwrap_or_default();
        if code.is_empty() {
            return Err(ApiError::TotpRequired);
        }
        if !users::verify_second_factor(&core, user.id, code).await? {
            attempt.fail(Instant::now());
            if let Some(ip) = ip.as_deref()
                && let Err(e) = crate::core::security::failure(&core, ip, "panel").await
            {
                eprintln!("auth ban: {e}");
            }
            return Err(ApiError::InvalidTotp);
        }
    }
    limits.succeed(&keys[0]);

    let origin = session::Origin {
        ip,
        user_agent: headers
            .get(header::USER_AGENT)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string),
    };
    let token = session::create(&core.db, user.id, origin).await?;
    sqlx::query("UPDATE users SET last_login_at = now() WHERE id = $1")
        .bind(user.id)
        .execute(&core.db)
        .await?;
    let row = session::lookup(&core.db, &token)
        .await?
        .ok_or(ApiError::Unauthorized)?;
    Ok((
        [(
            header::SET_COOKIE,
            session::set_cookie(&token, &headers, &client),
        )],
        Json(UserBody::from(row)),
    )
        .into_response())
}

async fn logout(
    State(core): State<Core>,
    headers: HeaderMap,
    client: Option<Extension<ClientAddr>>,
) -> ApiResult<Response> {
    let client = client.map(|Extension(c)| c).unwrap_or_default();
    if let Some(token) = session::token_from_headers(&headers) {
        session::delete(&core.db, &token).await?;
    }
    Ok((
        StatusCode::NO_CONTENT,
        [(header::SET_COOKIE, session::clear_cookie(&headers, &client))],
    )
        .into_response())
}

async fn me(State(core): State<Core>, headers: HeaderMap) -> ApiResult<Json<UserBody>> {
    let token = session::token_from_headers(&headers).ok_or(ApiError::Unauthorized)?;
    let user = session::lookup(&core.db, &token)
        .await?
        .ok_or(ApiError::Unauthorized)?;
    Ok(Json(user.into()))
}

async fn invite(
    State(core): State<Core>,
    Path(token): Path<String>,
) -> ApiResult<Json<InviteInfo>> {
    Ok(Json(users::invite_info(&core, &token).await?))
}

#[derive(Deserialize)]
struct SetPassword {
    password: String,
}

async fn accept_invite(
    State(core): State<Core>,
    Path(token): Path<String>,
    Json(body): Json<SetPassword>,
) -> ApiResult<StatusCode> {
    users::accept_invite(&core, &token, &body.password).await?;
    Ok(StatusCode::NO_CONTENT)
}
