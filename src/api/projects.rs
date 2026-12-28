use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use serde::Deserialize;

use crate::core::{
    Actor, Core,
    projects::{
        self, NewProject, Project, ProjectChanges, ProjectDetail, ProjectRow, RemoveProject,
        health::Health,
    },
    sitemap::{self, SiteMap},
};
use crate::error::ApiResult;

#[derive(Deserialize)]
pub struct ListQuery {
    /// `1`/`true`: only subscriptions with attention items.
    #[serde(default)]
    attention: Option<String>,
}

/// `GET /api/projects[?attention=1]`: each row carries `attention: {critical, warning}`.
pub async fn list(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Json<Vec<ProjectRow>>> {
    let only = matches!(query.attention.as_deref(), Some("1" | "true"));
    Ok(Json(
        crate::core::scoped::subscriptions(&core, &actor, only).await?,
    ))
}

/// `GET /api/projects/{id}/health`
pub async fn health(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Health>> {
    Ok(Json(projects::health::health(&core, &actor, id).await?))
}

pub async fn get(State(core): State<Core>, Path(id): Path<i64>) -> ApiResult<Json<ProjectDetail>> {
    Ok(Json(projects::get(&core, id).await?))
}

/// `GET /projects/:id/map`: how the subscription is wired (read-only graph).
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
    Json(input): Json<NewProject>,
) -> ApiResult<(StatusCode, Json<Project>)> {
    let row = projects::create(&core, &actor, input).await?;
    Ok((StatusCode::CREATED, Json(row)))
}

/// Body: any of `plan_id`, `customer_id`, `starts_at`, `ends_at` (`null` = no end).
pub async fn update(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(changes): Json<ProjectChanges>,
) -> ApiResult<Json<Project>> {
    Ok(Json(projects::update(&core, &actor, id, changes).await?))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tags {
    tags: Vec<String>,
}

/// `PUT /projects/:id/tags` `{tags: [...]}` (admin only).
pub async fn set_tags(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<Tags>,
) -> ApiResult<Json<Project>> {
    Ok(Json(
        projects::set_tags(&core, &actor, id, body.tags).await?,
    ))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Features {
    features: Vec<String>,
}

/// `PUT /projects/:id/features` `{features: [...]}`: the optional parts the platform owner's own
/// project shows.
pub async fn set_features(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<Features>,
) -> ApiResult<Json<ProjectDetail>> {
    Ok(Json(
        projects::features::set_features(&core, &actor, id, body.features).await?,
    ))
}

/// `PUT /projects/:id/limits`: any of `disk_mb`, `cpu_percent`, `memory_mb`, `tasks_max`
/// (`0` = unlimited, `null` = the plan's).
pub async fn set_limits(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(changes): Json<projects::limits::LimitChanges>,
) -> ApiResult<Json<ProjectDetail>> {
    Ok(Json(
        projects::limits::set_limits(&core, &actor, id, changes).await?,
    ))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContainerTier {
    /// `standard`, `extended`, `trusted`; `plan` or `null` follows the plan.
    tier: Option<String>,
    /// Needed for `trusted`; see [`trusted_leftovers`].
    #[serde(default)]
    confirm: bool,
}

#[derive(serde::Serialize)]
pub struct Leftovers {
    remaining: Vec<crate::core::tiers::Leftover>,
}

/// `GET /projects/:id/container-tier` (admins): what would stay in place if the
/// subscription became `trusted`.
pub async fn trusted_leftovers(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Leftovers>> {
    Ok(Json(Leftovers {
        remaining: crate::core::tiers::trusted_leftovers(&core, &actor, id).await?,
    }))
}

/// `PUT /projects/:id/container-tier` `{tier, confirm?}` (admin only; `trusted` only
/// without a customer).
pub async fn set_container_tier(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<ContainerTier>,
) -> ApiResult<Json<crate::core::tiers::TierChange>> {
    let tier = crate::core::tiers::parse(body.tier.as_deref().unwrap_or("plan"))?;
    Ok(Json(
        crate::core::tiers::set_subscription_tier(&core, &actor, id, tier, body.confirm).await?,
    ))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdminOnly {
    enabled: bool,
    /// Needed to switch it on; see [`admin_only_leftovers`].
    #[serde(default)]
    confirm: bool,
}

/// `GET /projects/:id/admin-only` (admins): what would stay in place if the project stopped
/// existing for staff.
pub async fn admin_only_leftovers(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Leftovers>> {
    Ok(Json(Leftovers {
        remaining: projects::admin_only_leftovers(&core, &actor, id).await?,
    }))
}

/// `PUT /projects/:id/admin-only` `{enabled, confirm?}` (admin only; only without a customer).
pub async fn set_admin_only(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<AdminOnly>,
) -> ApiResult<Json<projects::AdminOnlyChange>> {
    Ok(Json(
        projects::set_admin_only(&core, &actor, id, body.enabled, body.confirm).await?,
    ))
}

pub async fn suspend(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Project>> {
    Ok(Json(projects::suspend(&core, &actor, id).await?))
}

pub async fn resume(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Project>> {
    Ok(Json(projects::resume(&core, &actor, id).await?))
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
    let input = RemoveProject {
        id,
        confirm: req.confirm,
    };
    projects::remove(&core, &actor, input).await?;
    Ok(StatusCode::NO_CONTENT)
}
