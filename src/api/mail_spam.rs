//! Spam filtering: server settings (admin), per domain and per mailbox settings, counters.

use axum::{
    Extension, Json, Router,
    extract::{Path, State},
    routing::get,
};

use crate::core::{
    Actor, Core,
    mail::spam::{
        self, DomainSpam, MailboxSpam, ServerChanges, SpamChanges, SpamServer, SubscriptionSpam,
    },
};
use crate::error::ApiResult;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/mail/spam", get(server).patch(set_server))
        .route("/subscriptions/{id}/mail/spam", get(subscription))
        .route("/domains/{id}/mail/spam", get(domain).patch(set_domain))
        .route("/mailboxes/{id}/spam", get(mailbox).patch(set_mailbox))
}

/// Admin only (not in the customer route list).
async fn server(State(core): State<Core>) -> ApiResult<Json<SpamServer>> {
    Ok(Json(spam::server(&core).await?))
}

async fn set_server(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(ch): Json<ServerChanges>,
) -> ApiResult<Json<SpamServer>> {
    Ok(Json(spam::set_server(&core, &actor, ch).await?))
}

async fn subscription(
    State(core): State<Core>,
    Path(id): Path<i64>,
) -> ApiResult<Json<SubscriptionSpam>> {
    Ok(Json(spam::subscription(&core, id).await?))
}

async fn domain(State(core): State<Core>, Path(id): Path<i64>) -> ApiResult<Json<DomainSpam>> {
    Ok(Json(spam::domain(&core, id).await?))
}

async fn set_domain(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(ch): Json<SpamChanges>,
) -> ApiResult<Json<DomainSpam>> {
    Ok(Json(spam::set_domain(&core, &actor, id, ch).await?))
}

async fn mailbox(State(core): State<Core>, Path(id): Path<i64>) -> ApiResult<Json<MailboxSpam>> {
    Ok(Json(spam::mailbox(&core, id).await?))
}

async fn set_mailbox(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(ch): Json<SpamChanges>,
) -> ApiResult<Json<MailboxSpam>> {
    Ok(Json(spam::set_mailbox(&core, &actor, id, ch).await?))
}
