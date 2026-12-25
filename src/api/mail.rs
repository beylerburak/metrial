//! Email hosting: mail per domain, mailboxes, aliases, DNS.

use axum::{
    Extension, Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, post},
};
use serde::Deserialize;

use crate::core::{
    Actor, Core,
    domains::webmail_cert::{self, WebmailCertificate},
    mail::{
        self, MailAlias, MailDnsCheck, MailDomain, MailOverview, MailRecord, Mailbox,
        MailboxChanges, MailboxCredentials, NewAlias, NewMailbox, RemoveMailDomain, RemoveMailbox,
        SetPassword,
    },
    scoped,
};
use crate::error::ApiResult;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/subscriptions/{id}/mail", get(overview))
        .route("/mail/webmail", get(webmail))
        .route("/mail/server", get(server_mail))
        .route("/mailboxes", get(list_mailboxes))
        .route("/domains/{id}/mail", get(domain).delete(remove_domain))
        .route("/domains/{id}/mail/enable", post(enable))
        .route("/domains/{id}/mail/disable", post(disable))
        .route(
            "/domains/{id}/mail/catch-all",
            axum::routing::put(catch_all),
        )
        .route("/domains/{id}/mail/dkim", post(dkim))
        .route("/domains/{id}/mail/dns", get(dns))
        .route("/domains/{id}/mail/webmail-cert", get(webmail_cert))
        .route(
            "/domains/{id}/mail/webmail-cert/issue",
            post(webmail_cert_issue),
        )
        .route("/domains/{id}/mail/records", get(records))
        .route("/domains/{id}/mailboxes", post(create_mailbox))
        .route(
            "/mailboxes/{id}",
            get(get_mailbox)
                .patch(update_mailbox)
                .delete(remove_mailbox),
        )
        .route("/mailboxes/{id}/password", post(set_password))
        .route("/mailboxes/{id}/webmail", post(open_webmail))
        .route("/domains/{id}/mail-aliases", post(create_alias))
        .route(
            "/mail-aliases/{id}",
            axum::routing::put(update_alias).delete(remove_alias),
        )
}

async fn overview(State(core): State<Core>, Path(id): Path<i64>) -> ApiResult<Json<MailOverview>> {
    Ok(Json(mail::overview(&core, id).await?))
}

#[derive(Deserialize)]
struct ListQuery {
    subscription: Option<i64>,
}

async fn list_mailboxes(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Query(q): Query<ListQuery>,
) -> ApiResult<Json<Vec<Mailbox>>> {
    Ok(Json(
        scoped::mailboxes(&core, &actor, q.subscription).await?,
    ))
}

async fn domain(State(core): State<Core>, Path(id): Path<i64>) -> ApiResult<Json<MailDomain>> {
    Ok(Json(mail::get_domain(&core, id).await?))
}

async fn enable(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<MailDomain>> {
    Ok(Json(mail::enable(&core, &actor, id).await?))
}

async fn disable(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<MailDomain>> {
    Ok(Json(mail::disable(&core, &actor, id).await?))
}

async fn remove_domain(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(mut input): Json<RemoveMailDomain>,
) -> ApiResult<Json<MailDomain>> {
    input.domain_id = id;
    Ok(Json(mail::remove_domain(&core, &actor, input).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Targets {
    targets: Vec<String>,
}

async fn catch_all(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(t): Json<Targets>,
) -> ApiResult<Json<MailDomain>> {
    Ok(Json(
        mail::set_catch_all(&core, &actor, id, t.targets).await?,
    ))
}

async fn dkim(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<MailDomain>> {
    Ok(Json(mail::rotate_dkim(&core, &actor, id).await?))
}

/// The certificate of `webmail.<domain>` (admin only: denied in `auth::policy`, checked in core).
async fn webmail_cert(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<WebmailCertificate>> {
    Ok(Json(webmail_cert::show(&core, &actor, id).await?))
}

/// Orders the certificate of `webmail.<domain>` now (admin only).
async fn webmail_cert_issue(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<WebmailCertificate>> {
    Ok(Json(webmail_cert::issue(&core, &actor, id).await?))
}

/// Roundcube on this server (admin only: not in the customer route list).
async fn webmail(State(core): State<Core>) -> ApiResult<Json<mail::WebmailStatus>> {
    Ok(Json(mail::webmail_status(&core).await?))
}

async fn server_mail(State(core): State<Core>) -> ApiResult<Json<mail::system::ServerMail>> {
    Ok(Json(mail::system::server_mail(&core).await?))
}

async fn dns(State(core): State<Core>, Path(id): Path<i64>) -> ApiResult<Json<MailDnsCheck>> {
    Ok(Json(mail::check_dns(&core, id).await?))
}

async fn records(
    State(core): State<Core>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Vec<MailRecord>>> {
    Ok(Json(mail::records(&core, id).await?))
}

async fn create_mailbox(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(mut input): Json<NewMailbox>,
) -> ApiResult<(StatusCode, Json<MailboxCredentials>)> {
    input.domain_id = id;
    let created = mail::create_mailbox(&core, &actor, input).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

async fn get_mailbox(State(core): State<Core>, Path(id): Path<i64>) -> ApiResult<Json<Mailbox>> {
    Ok(Json(mail::get_mailbox(&core, id).await?))
}

async fn update_mailbox(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(mut changes): Json<MailboxChanges>,
) -> ApiResult<Json<Mailbox>> {
    changes.id = id;
    Ok(Json(mail::update_mailbox(&core, &actor, changes).await?))
}

/// `POST /mailboxes/:id/webmail`: a single-use link (60 s) that opens Roundcube logged in as
/// this mailbox, bound to the caller's address (docs/mail.md › Single sign-on).
async fn open_webmail(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<mail::webmail_sso::WebmailLink>> {
    let ip = crate::core::actions::client_ip();
    Ok(Json(mail::webmail_sso::open(&core, &actor, id, ip).await?))
}

async fn set_password(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(mut input): Json<SetPassword>,
) -> ApiResult<Json<MailboxCredentials>> {
    input.id = id;
    Ok(Json(mail::set_password(&core, &actor, input).await?))
}

async fn remove_mailbox(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(mut input): Json<RemoveMailbox>,
) -> ApiResult<Json<Mailbox>> {
    input.id = id;
    Ok(Json(mail::remove_mailbox(&core, &actor, input).await?))
}

async fn create_alias(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(mut input): Json<NewAlias>,
) -> ApiResult<(StatusCode, Json<MailAlias>)> {
    input.domain_id = id;
    let created = mail::create_alias(&core, &actor, input).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

async fn update_alias(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(t): Json<Targets>,
) -> ApiResult<Json<MailAlias>> {
    Ok(Json(
        mail::update_alias(&core, &actor, id, t.targets).await?,
    ))
}

async fn remove_alias(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<MailAlias>> {
    Ok(Json(mail::remove_alias(&core, &actor, id).await?))
}
