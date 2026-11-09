//! DNS providers (admin only).

use axum::{
    Extension, Json,
    extract::{Path, State},
};

use crate::core::{
    Actor, Core,
    dns_providers::{self, DnsProviderChanges, DnsProviderView, NewDnsProvider, TestResult},
};
use crate::error::ApiResult;

pub async fn list(State(core): State<Core>) -> ApiResult<Json<Vec<DnsProviderView>>> {
    Ok(Json(dns_providers::list(&core).await?))
}

pub async fn create(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<NewDnsProvider>,
) -> ApiResult<Json<DnsProviderView>> {
    Ok(Json(dns_providers::create(&core, &actor, body).await?))
}

pub async fn update(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<DnsProviderChanges>,
) -> ApiResult<Json<DnsProviderView>> {
    Ok(Json(dns_providers::update(&core, &actor, id, body).await?))
}

pub async fn remove(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<DnsProviderView>> {
    Ok(Json(dns_providers::remove(&core, &actor, id).await?))
}

pub async fn test(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<TestResult>> {
    Ok(Json(dns_providers::test(&core, &actor, id).await?))
}
