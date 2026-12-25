use crate::{
    core::{
        Actor, Core,
        backups::{self, Backup, Create, Restore, Schedule},
        scoped,
    },
    error::ApiResult,
};
use axum::{
    Extension, Json,
    body::Body,
    extract::{Path, Query, State},
    http::header,
};
use serde::Deserialize;
#[derive(Deserialize)]
pub struct Filter {
    subscription_id: Option<i64>,
}
pub async fn list(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Query(q): Query<Filter>,
) -> ApiResult<Json<Vec<Backup>>> {
    Ok(Json(
        scoped::backups(&core, &actor, q.subscription_id).await?,
    ))
}
pub async fn create(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Create>,
) -> ApiResult<Json<Backup>> {
    Ok(Json(backups::create(&core, &actor, input).await?))
}
pub async fn restore(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Restore>,
) -> ApiResult<Json<backups::Restored>> {
    Ok(Json(backups::restore(&core, &actor, input).await?))
}
#[derive(Deserialize)]
pub struct Confirm {
    confirm: bool,
}
#[derive(Deserialize, Default)]
pub struct ForceQuery {
    #[serde(default)]
    force: bool,
}
pub async fn remove(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Query(q): Query<ForceQuery>,
    Json(c): Json<Confirm>,
) -> ApiResult<Json<backups::Removed>> {
    if !c.confirm {
        return Err(crate::core::CoreError::invalid("confirmation required").into());
    }
    Ok(Json(backups::remove(&core, &actor, id, q.force).await?))
}
pub async fn download(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<impl axum::response::IntoResponse> {
    let d = backups::download(&core, &actor, id).await?;
    // Domains are plain ASCII; nothing else reaches the header.
    let name: String = d
        .filename
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c))
        .collect();
    Ok((
        [
            (header::CONTENT_TYPE, d.content_type.to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{name}\""),
            ),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
        ],
        Body::from_stream(tokio_util::io::ReaderStream::new(d.file)),
    ))
}
pub async fn quota(
    State(core): State<Core>,
    Path(id): Path<i64>,
) -> ApiResult<Json<backups::Quota>> {
    Ok(Json(backups::quota(&core, id).await?))
}
pub async fn schedule(
    State(core): State<Core>,
    Path(scope): Path<i64>,
) -> ApiResult<Json<Schedule>> {
    Ok(Json(backups::schedule(&core, scope).await?))
}
pub async fn set_schedule(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(scope): Path<i64>,
    Json(mut input): Json<Schedule>,
) -> ApiResult<Json<Schedule>> {
    input.scope = scope;
    Ok(Json(backups::set_schedule(&core, &actor, input).await?))
}

pub async fn targets() -> Json<Vec<backups::Target>> {
    Json(backups::targets().await)
}

pub async fn recovery_key(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<backups::RecoveryKey>> {
    Ok(Json(backups::recovery_key(&core, &actor, id).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Prune {
    #[serde(default)]
    destination_id: Option<i64>,
}
pub async fn prune(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(p): Json<Prune>,
) -> ApiResult<Json<backups::Collected>> {
    Ok(Json(
        backups::collect(&core, &actor, id, p.destination_id).await?,
    ))
}

/// Starts a restore test of the subscription's latest backup; returns the running record.
pub async fn drill(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<backups::BackupDrill>> {
    Ok(Json(backups::start_drill(&core, &actor, id).await?))
}

#[derive(Deserialize)]
pub struct DrillLimit {
    limit: Option<i64>,
}
/// The restore tests of a subscription, newest first.
pub async fn drills(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Query(q): Query<DrillLimit>,
) -> ApiResult<Json<Vec<backups::BackupDrill>>> {
    crate::core::access::view_subscription(&core, &actor, id).await?;
    Ok(Json(
        backups::drills(&core, id, q.limit.unwrap_or(backups::DRILL_LIMIT)).await?,
    ))
}

/// The restore tests of every active subscription with a backup, worst first (admin and staff).
pub async fn drill_overview(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
) -> ApiResult<Json<Vec<backups::DrillOverview>>> {
    Ok(Json(backups::drill_overview(&core, &actor).await?))
}
