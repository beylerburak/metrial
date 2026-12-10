use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::Deserialize;

use crate::core::{
    Actor, Core,
    sitemap::{self, SiteMap},
    subscriptions::{
        self, NewSubscription, RemoveSubscription, Subscription, SubscriptionChanges,
        SubscriptionDetail,
    },
};
use crate::error::ApiResult;

pub async fn list(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Vec<Subscription>>> {
    Ok(Json(
        crate::core::scoped::subscriptions(&core, &actor).await?,
    ))
}

pub async fn get(
    State(core): State<Core>,
    Path(id): Path<i64>,
) -> ApiResult<Json<SubscriptionDetail>> {
    Ok(Json(subscriptions::get(&core, id).await?))
}

/// `GET /subscriptions/:id/map`: how the subscription is wired (read-only graph).
pub async fn map(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<SiteMap>> {
    Ok(Json(sitemap::map(&core, &actor, id).await?))
}

pub async fn create(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<NewSubscription>,
) -> ApiResult<(StatusCode, Json<Subscription>)> {
    let row = subscriptions::create(&core, &actor, input).await?;
    Ok((StatusCode::CREATED, Json(row)))
}

/// Body: any of `plan_id`, `customer_id`, `starts_at`, `ends_at` (`null` = no end).
pub async fn update(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(changes): Json<SubscriptionChanges>,
) -> ApiResult<Json<Subscription>> {
    Ok(Json(
        subscriptions::update(&core, &actor, id, changes).await?,
    ))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tags {
    tags: Vec<String>,
}

/// `PUT /subscriptions/:id/tags` `{tags: [...]}` (admin only).
pub async fn set_tags(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<Tags>,
) -> ApiResult<Json<Subscription>> {
    Ok(Json(
        subscriptions::set_tags(&core, &actor, id, body.tags).await?,
    ))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContainerTier {
    /// `standard`, `extended`, `trusted`; `plan` or `null` follows the plan.
    tier: Option<String>,
}

/// `PUT /subscriptions/:id/container-tier` `{tier}` (admin only; `trusted` only without a
/// customer).
pub async fn set_container_tier(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<ContainerTier>,
) -> ApiResult<Json<Subscription>> {
    let tier = crate::core::tiers::parse(body.tier.as_deref().unwrap_or("plan"))?;
    Ok(Json(
        crate::core::tiers::set_subscription_tier(&core, &actor, id, tier).await?,
    ))
}

pub async fn suspend(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Subscription>> {
    Ok(Json(subscriptions::suspend(&core, &actor, id).await?))
}

pub async fn resume(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Subscription>> {
    Ok(Json(subscriptions::resume(&core, &actor, id).await?))
}

#[derive(Deserialize)]
pub struct DeleteRequest {
    /// Must equal the subscription's domain.
    confirm: String,
}

pub async fn remove(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(req): Json<DeleteRequest>,
) -> ApiResult<StatusCode> {
    let input = RemoveSubscription {
        id,
        confirm: req.confirm,
    };
    subscriptions::remove(&core, &actor, input).await?;
    Ok(StatusCode::NO_CONTENT)
}
