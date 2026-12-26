//! Backup destinations and the Google Drive connection (docs/backup-destinations.md).
use crate::{
    auth::session,
    core::{
        Actor, Core, CoreError,
        backups::{
            destinations::{
                self, Destination, NewDestination, PickerToken, TestResult, UpdateDestination,
            },
            oauth::{self, Callback, Complete, Connect, GoogleStatus, Started},
        },
    },
    error::ApiResult,
};
use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse, Redirect, Response},
};
use serde::Deserialize;

pub async fn list(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Vec<Destination>>> {
    Ok(Json(destinations::list(&core, &actor).await?))
}
pub async fn show(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Destination>> {
    Ok(Json(destinations::show(&core, &actor, id).await?))
}
pub async fn create(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<NewDestination>,
) -> ApiResult<Json<Destination>> {
    Ok(Json(destinations::create(&core, &actor, input).await?))
}
pub async fn update(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(input): Json<UpdateDestination>,
) -> ApiResult<Json<Destination>> {
    Ok(Json(destinations::update(&core, &actor, id, input).await?))
}
#[derive(Deserialize)]
pub struct Confirm {
    confirm: bool,
}
pub async fn remove(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(c): Json<Confirm>,
) -> ApiResult<Json<Destination>> {
    if !c.confirm {
        return Err(CoreError::invalid("confirmation required").into());
    }
    Ok(Json(destinations::remove(&core, &actor, id).await?))
}
pub async fn test(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<TestResult>> {
    Ok(Json(destinations::test(&core, &actor, id).await?))
}
/// What the Google Picker needs to choose the destination's parent folder.
pub async fn picker(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<PickerToken>> {
    Ok(Json(destinations::picker_token(&core, &actor, id).await?))
}
pub async fn google(State(core): State<Core>) -> Json<GoogleStatus> {
    Json(oauth::google_status(&core).await)
}
pub async fn connect(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    headers: HeaderMap,
    Json(mut input): Json<Connect>,
) -> ApiResult<Response> {
    let nonce = crate::core::secret::random_hex(32)?;
    input.browser = Some(nonce.clone());
    let started = oauth::connect(&core, &actor, input).await?;
    let (name, secure) = oauth_cookie(&headers);
    Ok((
        [(
            header::SET_COOKIE,
            format!("{name}={nonce}; HttpOnly; SameSite=Lax; Path=/; Max-Age=600{secure}"),
        )],
        Json(started),
    )
        .into_response())
}

/// The cookie that ties Google's answer to the browser that started the connection (see `oauth`).
fn oauth_cookie(headers: &HeaderMap) -> (&'static str, &'static str) {
    if session::secure(headers) {
        ("__Host-metrial_oauth", "; Secure")
    } else {
        ("metrial_oauth", "")
    }
}
pub async fn complete(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Complete>,
) -> ApiResult<Json<Destination>> {
    Ok(Json(oauth::complete(&core, &actor, input).await?))
}

#[derive(Deserialize)]
pub struct CallbackQuery {
    state: Option<String>,
    code: Option<String>,
    error: Option<String>,
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Google's redirect back (public: the state is the credential, see `oauth`).
pub async fn callback(
    State(core): State<Core>,
    headers: HeaderMap,
    Query(q): Query<CallbackQuery>,
) -> Response {
    let browser = session::cookie_value(&headers, oauth_cookie(&headers).0);
    match oauth::callback(&core, q.state, q.code, q.error, browser).await {
        Callback::Redirect(to) => Redirect::to(&to).into_response(),
        Callback::Page { ok, message } => {
            let title = if ok {
                "Google Drive connected"
            } else {
                "Google Drive not connected"
            };
            let page = format!(
                "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width'><title>{title}</title><body style='font-family:system-ui,sans-serif;max-width:40rem;margin:4rem auto;padding:0 1rem'><h1>{title}</h1><p>{}</p>",
                escape(&message)
            );
            (
                if ok {
                    StatusCode::OK
                } else {
                    StatusCode::BAD_REQUEST
                },
                [
                    (header::CACHE_CONTROL, "no-store"),
                    (header::REFERRER_POLICY, "no-referrer"),
                ],
                Html(page),
            )
                .into_response()
        }
    }
}
