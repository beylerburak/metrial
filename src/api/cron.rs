//! Cron jobs of a subscription.

use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use serde::Deserialize;

use crate::core::{
    Actor, Core, conceal,
    cron::{self, CronChanges, CronJob, CronJobView, CronPreview, CronRun, NewCronJob},
};
use crate::error::ApiResult;

pub async fn list(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Vec<CronJobView>>> {
    Ok(Json(
        conceal::view(&core, &actor, cron::list(&core, id).await?).await?,
    ))
}

pub async fn create(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(mut input): Json<NewCronJob>,
) -> ApiResult<(StatusCode, Json<CronJobView>)> {
    input.subscription_id = id;
    let job = cron::create(&core, &actor, input).await?;
    Ok((StatusCode::CREATED, Json(job)))
}

pub async fn get(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<CronJobView>> {
    Ok(Json(
        conceal::view(&core, &actor, cron::get(&core, id).await?).await?,
    ))
}

pub async fn update(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(mut changes): Json<CronChanges>,
) -> ApiResult<Json<CronJobView>> {
    changes.id = id;
    Ok(Json(cron::update(&core, &actor, changes).await?))
}

pub async fn remove(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<CronJob>> {
    Ok(Json(cron::remove(&core, &actor, id).await?))
}

pub async fn enable(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<CronJobView>> {
    Ok(Json(cron::set_enabled(&core, &actor, id, true).await?))
}

pub async fn disable(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<CronJobView>> {
    Ok(Json(cron::set_enabled(&core, &actor, id, false).await?))
}

pub async fn run(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<CronJobView>> {
    Ok(Json(cron::run_now(&core, &actor, id).await?))
}

#[derive(Deserialize)]
pub struct RunsQuery {
    limit: Option<usize>,
}

pub async fn runs(
    State(core): State<Core>,
    Path(id): Path<i64>,
    Query(q): Query<RunsQuery>,
) -> ApiResult<Json<Vec<CronRun>>> {
    Ok(Json(cron::runs(&core, id, q.limit).await?))
}

#[derive(Deserialize)]
pub struct PreviewQuery {
    schedule: String,
}

pub async fn preview(Query(q): Query<PreviewQuery>) -> ApiResult<Json<CronPreview>> {
    Ok(Json(cron::preview(&q.schedule)?))
}
