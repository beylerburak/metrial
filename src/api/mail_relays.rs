//! Outbound relays (admin): smarthosts and their recipient/sender/default rules, and the import
//! of the old server's relay rules. See `docs/mail.md` › Outbound relays.

use axum::{
    Extension, Json, Router,
    extract::{Path, State},
    routing::{get, post},
};
use serde::Deserialize;

use crate::core::{
    Actor, Core,
    mail::{self, MailRelay, MailRelayChanges, NewMailRelay, migration::RelayImport},
};
use crate::error::ApiResult;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/mail/relays", get(list).post(create))
        .route("/mail/relays/import", post(import))
        .route("/mail/relays/{id}", get(show).put(update).delete(remove))
}

async fn list(State(core): State<Core>) -> ApiResult<Json<Vec<MailRelay>>> {
    Ok(Json(mail::list_relays(&core).await?))
}

async fn show(State(core): State<Core>, Path(id): Path<i64>) -> ApiResult<Json<MailRelay>> {
    Ok(Json(mail::find_relay(&core, &id.to_string()).await?))
}

async fn create(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<NewMailRelay>,
) -> ApiResult<Json<MailRelay>> {
    Ok(Json(mail::create_relay(&core, &actor, body).await?))
}

async fn update(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<MailRelayChanges>,
) -> ApiResult<Json<MailRelay>> {
    Ok(Json(mail::update_relay(&core, &actor, id, body).await?))
}

async fn remove(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<MailRelay>> {
    Ok(Json(mail::remove_relay(&core, &actor, id).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Import {
    /// Import source id (SSH to the old server).
    source: i64,
}

async fn import(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<Import>,
) -> ApiResult<Json<RelayImport>> {
    Ok(Json(
        mail::migration::import_relays(&core, &actor, body.source).await?,
    ))
}
