//! The database web UIs' internal endpoints (`core::databases::adminer`). Not part of the panel's
//! API: no session, no JSON error body. Every refusal is the same empty 404, so an endpoint
//! reveals nothing to a caller who lacks the secret. Both answer only a direct loopback
//! connection (the web server adds forwarding headers, and also blocks `/internal/` from
//! outside) that presents the secret of that UI:
//!
//! - `POST /internal/adminer/redeem` (name kept from Adminer): phpMyAdmin's `metrial.php`
//!   exchanges the one-time token of an "Open in phpMyAdmin" click for the temporary MariaDB
//!   credentials; secret in `X-Metrial-Adminer-Secret`.
//! - `POST /internal/pgweb/connect`: pgweb's connect backend. pgweb posts
//!   `{"resource": <token>, "token": <connect token>, "headers": {}}` when the browser opens
//!   `/pgweb/connect/<token>` and gets `{"database_url": ...}` for the temporary PostgreSQL
//!   account; the connect token is the secret.
//! - `POST /internal/webmail/redeem`: Roundcube's `metrial_sso` plugin exchanges a one-click
//!   webmail token for the mailbox address; secret in `X-Metrial-Webmail-Secret`.

use std::collections::HashMap;
use std::net::SocketAddr;

use axum::{
    Json,
    extract::{ConnectInfo, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::json;

use crate::core::{
    Core,
    databases::adminer::{self, Settings, Ui},
};

const SECRET_HEADER: &str = "x-metrial-adminer-secret";
/// Headers a reverse proxy sets; the UIs' own requests have none of them.
const PROXY_HEADERS: [&str; 5] = [
    "x-forwarded-for",
    "x-real-ip",
    "forwarded",
    "x-forwarded-host",
    "x-forwarded-proto",
];

#[derive(Deserialize)]
pub struct Redeem {
    token: String,
}

/// pgweb's connect backend request (`pkg/connect` in pgweb).
#[derive(Deserialize)]
pub struct PgwebConnect {
    resource: String,
    token: String,
    #[serde(default)]
    #[allow(dead_code)]
    headers: HashMap<String, String>,
}

fn refused() -> Response {
    StatusCode::NOT_FOUND.into_response()
}

fn proxied(headers: &HeaderMap) -> bool {
    PROXY_HEADERS.iter().any(|h| headers.contains_key(*h))
}

pub async fn redeem(
    State(core): State<Core>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Result<Json<Redeem>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let settings = Settings::from_env();
    let given = headers.get(SECRET_HEADER).and_then(|v| v.to_str().ok());
    if !settings.configured
        || !adminer::may_redeem(
            peer.ip().is_loopback(),
            proxied(&headers),
            given,
            &settings.secret_file,
        )
    {
        return refused();
    }
    let Ok(Json(body)) = body else {
        return refused();
    };
    match adminer::redeem_for(&core, &body.token, Ui::Phpmyadmin).await {
        Ok(credentials) => {
            ([(header::CACHE_CONTROL, "no-store")], Json(credentials)).into_response()
        }
        Err(_) => refused(),
    }
}

pub async fn pgweb_connect(
    State(core): State<Core>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Result<Json<PgwebConnect>, axum::extract::rejection::JsonRejection>,
) -> Response {
    let settings = Settings::from_env();
    let Ok(Json(body)) = body else {
        return refused();
    };
    if !settings.pgweb_configured
        || !adminer::may_redeem(
            peer.ip().is_loopback(),
            proxied(&headers),
            Some(&body.token),
            &settings.pgweb_secret_file,
        )
    {
        return refused();
    }
    match adminer::pgweb_database_url(&core, &body.resource).await {
        Ok(url) => (
            [(header::CACHE_CONTROL, "no-store")],
            Json(json!({ "database_url": url })),
        )
            .into_response(),
        Err(_) => refused(),
    }
}

/// Roundcube's `metrial_sso` plugin: `{"token", "host", "ip"}` -> `{"address"}` for a one-click
/// webmail link (`core::mail::webmail_sso`); secret in `X-Metrial-Webmail-Secret`.
#[derive(Deserialize)]
pub struct WebmailRedeem {
    token: String,
    host: String,
    #[serde(default)]
    ip: Option<String>,
}

const WEBMAIL_SECRET_HEADER: &str = "x-metrial-webmail-secret";

pub async fn webmail_redeem(
    State(core): State<Core>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Result<Json<WebmailRedeem>, axum::extract::rejection::JsonRejection>,
) -> Response {
    use crate::core::mail::webmail_sso;
    let given = headers
        .get(WEBMAIL_SECRET_HEADER)
        .and_then(|v| v.to_str().ok());
    if !core.hosting.webmail
        || !webmail_sso::may_redeem(peer.ip().is_loopback(), proxied(&headers), given)
    {
        return refused();
    }
    let Ok(Json(body)) = body else {
        return refused();
    };
    let visitor = body.ip.as_deref().and_then(|s| s.trim().parse().ok());
    match webmail_sso::redeem(&core, &body.token, &body.host, visitor).await {
        Ok(found) => ([(header::CACHE_CONTROL, "no-store")], Json(found)).into_response(),
        Err(_) => refused(),
    }
}
