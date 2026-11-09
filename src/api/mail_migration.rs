//! Moving mail from another server (admin): mail host aliases, mail sources, remote domains
//! with cutover and rollback. See `docs/mail.md` › Moving mail from another server.

use axum::{
    Extension, Json, Router,
    extract::{Path, Query, State},
    routing::{get, post},
};
use serde::Deserialize;

use crate::core::{
    Actor, Core,
    mail::migration::{
        self as mig, Cutover, MailHostAlias, MailSource, MailSourceChanges, NewMailHost,
        NewMailSource, NewRemoteDomain, Preflight, RemoteDomain, RemoteDomainChanges, SourceTest,
        UploadCertificate,
    },
};
use crate::error::ApiResult;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/mail/hosts", get(list_hosts).post(create_host))
        .route("/mail/hosts/{id}", axum::routing::delete(remove_host))
        .route("/mail/hosts/{id}/issue", post(issue_host))
        .route("/mail/hosts/{id}/upload", post(upload_host))
        .route("/mail/hosts/{id}/import", post(import_host))
        .route("/mail/sources", get(list_sources).post(create_source))
        .route(
            "/mail/sources/{id}",
            get(get_source).put(update_source).delete(remove_source),
        )
        .route("/mail/sources/{id}/test", post(test_source))
        .route("/mail/remote-domains", get(list_remote).post(create_remote))
        .route(
            "/mail/remote-domains/{id}",
            get(get_remote).put(update_remote).delete(remove_remote),
        )
        .route("/mail/remote-domains/{id}/cutover", post(cutover))
        .route("/mail/remote-domains/{id}/rollback", post(rollback))
        .route("/mail/remote-domains/{id}/preflight", get(preflight))
}

async fn list_hosts(State(core): State<Core>) -> ApiResult<Json<Vec<MailHostAlias>>> {
    Ok(Json(mig::list_hosts(&core).await?))
}

async fn create_host(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<NewMailHost>,
) -> ApiResult<Json<MailHostAlias>> {
    Ok(Json(mig::create_host(&core, &actor, body).await?))
}

async fn remove_host(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<MailHostAlias>> {
    Ok(Json(mig::remove_host(&core, &actor, id).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Issue {
    /// DNS provider id (else the one used last).
    provider: Option<i64>,
}

async fn issue_host(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<Issue>,
) -> ApiResult<Json<MailHostAlias>> {
    Ok(Json(
        mig::issue_host_certificate(&core, &actor, id, body.provider).await?,
    ))
}

async fn upload_host(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<UploadCertificate>,
) -> ApiResult<Json<MailHostAlias>> {
    Ok(Json(
        mig::upload_host_certificate(&core, &actor, id, body).await?,
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportCert {
    /// Import source id (SSH to the old server).
    source: i64,
}

async fn import_host(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<ImportCert>,
) -> ApiResult<Json<MailHostAlias>> {
    Ok(Json(
        mig::import_host_certificate(&core, &actor, id, body.source).await?,
    ))
}

async fn list_sources(State(core): State<Core>) -> ApiResult<Json<Vec<MailSource>>> {
    Ok(Json(mig::list_sources(&core).await?))
}

async fn get_source(State(core): State<Core>, Path(id): Path<i64>) -> ApiResult<Json<MailSource>> {
    Ok(Json(mig::find_source(&core, &id.to_string()).await?))
}

async fn create_source(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<NewMailSource>,
) -> ApiResult<Json<MailSource>> {
    Ok(Json(mig::create_source(&core, &actor, body).await?))
}

async fn update_source(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<MailSourceChanges>,
) -> ApiResult<Json<MailSource>> {
    Ok(Json(mig::update_source(&core, &actor, id, body).await?))
}

async fn remove_source(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<MailSource>> {
    Ok(Json(mig::remove_source(&core, &actor, id).await?))
}

async fn test_source(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<SourceTest>> {
    Ok(Json(mig::test_source(&core, &actor, id).await?))
}

#[derive(Deserialize)]
struct RemoteQuery {
    source: Option<i64>,
}

async fn list_remote(
    State(core): State<Core>,
    Query(q): Query<RemoteQuery>,
) -> ApiResult<Json<Vec<RemoteDomain>>> {
    Ok(Json(mig::list_remote(&core, q.source).await?))
}

async fn get_remote(
    State(core): State<Core>,
    Path(id): Path<i64>,
) -> ApiResult<Json<RemoteDomain>> {
    Ok(Json(mig::get_remote(&core, id).await?))
}

async fn create_remote(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<NewRemoteDomain>,
) -> ApiResult<Json<RemoteDomain>> {
    Ok(Json(mig::create_remote(&core, &actor, body).await?))
}

async fn update_remote(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<RemoteDomainChanges>,
) -> ApiResult<Json<RemoteDomain>> {
    Ok(Json(mig::update_remote(&core, &actor, id, body).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Confirm {
    /// Must equal the domain name.
    confirm: String,
}

async fn remove_remote(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<Confirm>,
) -> ApiResult<Json<RemoteDomain>> {
    Ok(Json(
        mig::remove_remote(&core, &actor, id, &body.confirm).await?,
    ))
}

async fn cutover(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Cutover>> {
    Ok(Json(mig::cutover(&core, &actor, id).await?))
}

async fn rollback(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<Confirm>,
) -> ApiResult<Json<RemoteDomain>> {
    Ok(Json(mig::rollback(&core, &actor, id, &body.confirm).await?))
}

async fn preflight(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Preflight>> {
    Ok(Json(mig::preflight(&core, &actor, id).await?))
}
