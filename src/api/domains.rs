//! Domains and their TLS certificates.

use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::Deserialize;

use crate::core::{
    Actor, Core,
    domains::{
        self, CertificateOverview, DnsCheck, Domain, DomainUpdate, DomainView, NewDomain,
        ProbeResult, RemoveDomain, SetPrivate, SslOptions, UploadCertificate,
    },
};
use crate::error::{ApiError, ApiResult};

pub async fn list(
    State(core): State<Core>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Vec<DomainView>>> {
    Ok(Json(domains::list(&core, id).await?))
}

pub async fn add(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(mut input): Json<NewDomain>,
) -> ApiResult<(StatusCode, Json<DomainView>)> {
    input.subscription_id = id;
    let view = domains::add(&core, &actor, input).await?;
    Ok((StatusCode::CREATED, Json(view)))
}

pub async fn get(State(core): State<Core>, Path(id): Path<i64>) -> ApiResult<Json<DomainView>> {
    Ok(Json(domains::get(&core, id).await?))
}

pub async fn update(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(mut input): Json<DomainUpdate>,
) -> ApiResult<Json<DomainView>> {
    input.id = id;
    Ok(Json(domains::update(&core, &actor, input).await?))
}

/// `{tailnet_only, confirm}`: `confirm` (the domain's name) makes a private domain public.
pub async fn set_private(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(mut input): Json<SetPrivate>,
) -> ApiResult<Json<DomainView>> {
    input.id = id;
    Ok(Json(domains::set_private(&core, &actor, input).await?))
}

#[derive(Deserialize)]
pub struct Confirm {
    /// Must equal the domain name.
    confirm: String,
}

pub async fn remove(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<Confirm>,
) -> ApiResult<Json<Domain>> {
    let input = RemoveDomain {
        id,
        confirm: body.confirm,
    };
    Ok(Json(domains::remove(&core, &actor, input).await?))
}

pub async fn dns(State(core): State<Core>, Path(id): Path<i64>) -> ApiResult<Json<DnsCheck>> {
    Ok(Json(domains::check_dns(&core, id).await?))
}

pub async fn probe(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<ProbeResult>> {
    Ok(Json(domains::probe(&core, &actor, id).await?))
}

/// Optional body `{challenge: "http-01"|"dns-01", provider: <dns provider id>}`.
pub async fn issue(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    body: Option<Json<domains::SslIssue>>,
) -> ApiResult<Json<DomainView>> {
    let mut input = body.map(|b| b.0).unwrap_or_default();
    input.id = id;
    Ok(Json(domains::issue_with(&core, &actor, input).await?))
}

pub async fn self_signed(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<DomainView>> {
    Ok(Json(domains::self_signed(&core, &actor, id).await?))
}

pub async fn issue_wildcard(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    body: Option<Json<domains::IssueWildcard>>,
) -> ApiResult<Json<domains::WildcardResult>> {
    let mut input = body
        .map(|b| b.0)
        .unwrap_or(domains::IssueWildcard { id, provider: None });
    input.id = id;
    Ok(Json(domains::issue_wildcard(&core, &actor, input).await?))
}

pub async fn verify_wildcard(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<domains::WildcardResult>> {
    Ok(Json(domains::verify_wildcard(&core, &actor, id).await?))
}

pub async fn upload(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(mut input): Json<UploadCertificate>,
) -> ApiResult<Json<DomainView>> {
    input.id = id;
    Ok(Json(domains::upload(&core, &actor, input).await?))
}

pub async fn configure(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(mut input): Json<SslOptions>,
) -> ApiResult<Json<DomainView>> {
    input.id = id;
    Ok(Json(domains::configure(&core, &actor, input).await?))
}

pub async fn remove_certificate(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<Confirm>,
) -> ApiResult<Json<DomainView>> {
    let name = domains::get(&core, id).await?.domain.name;
    if body.confirm != name {
        return Err(ApiError::BadRequest(
            "confirmation does not match the domain".into(),
        ));
    }
    Ok(Json(domains::remove_certificate(&core, &actor, id).await?))
}

pub async fn certificates(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Vec<CertificateOverview>>> {
    Ok(Json(
        crate::core::scoped::certificates(&core, &actor).await?,
    ))
}

pub async fn publish_private_dns(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(input): Json<domains::PrivateDnsInput>,
) -> ApiResult<Json<domains::PublishResult>> {
    Ok(Json(
        domains::publish_private_dns(&core, &actor, id, input).await?,
    ))
}
