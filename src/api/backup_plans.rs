//! Server backup plans (admin; docs/backup-plans.md).
use crate::{
    core::{
        Actor, Core, CoreError,
        backups::plans::{self, Plan, PlanInput, Recovered, Run, RunDetail},
    },
    error::ApiResult,
};
use axum::{
    Extension, Json,
    extract::{Path, Query, State},
};
use serde::Deserialize;

pub async fn list(State(core): State<Core>) -> ApiResult<Json<Vec<Plan>>> {
    Ok(Json(plans::list(&core).await?))
}
pub async fn show(State(core): State<Core>, Path(id): Path<i64>) -> ApiResult<Json<Plan>> {
    Ok(Json(plans::get(&core, id).await?))
}
pub async fn create(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<PlanInput>,
) -> ApiResult<Json<Plan>> {
    Ok(Json(plans::create(&core, &actor, input).await?))
}
pub async fn update(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(input): Json<PlanInput>,
) -> ApiResult<Json<Plan>> {
    Ok(Json(plans::update(&core, &actor, id, input).await?))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Enabled {
    enabled: bool,
}
pub async fn set_enabled(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(e): Json<Enabled>,
) -> ApiResult<Json<Plan>> {
    Ok(Json(
        plans::set_enabled(&core, &actor, id, e.enabled).await?,
    ))
}
#[derive(Deserialize)]
pub struct Confirm {
    confirm: bool,
}
pub async fn remove(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(c): Json<Confirm>,
) -> ApiResult<Json<Plan>> {
    if !c.confirm {
        return Err(CoreError::invalid("confirmation required").into());
    }
    Ok(Json(plans::remove(&core, &actor, id).await?))
}
pub async fn run(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<RunDetail>> {
    Ok(Json(plans::run_now(&core, &actor, id, false).await?))
}
#[derive(Deserialize)]
pub struct RunsQuery {
    limit: Option<i64>,
}
pub async fn runs(
    State(core): State<Core>,
    Path(id): Path<i64>,
    Query(q): Query<RunsQuery>,
) -> ApiResult<Json<Vec<Run>>> {
    Ok(Json(plans::runs(&core, id, q.limit.unwrap_or(30)).await?))
}
pub async fn run_detail(
    State(core): State<Core>,
    Path(id): Path<i64>,
) -> ApiResult<Json<RunDetail>> {
    Ok(Json(plans::run_detail(&core, id).await?))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoverInput {
    #[serde(default)]
    run_id: Option<i64>,
    confirm: bool,
}
pub async fn recover(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(input): Json<RecoverInput>,
) -> ApiResult<Json<Recovered>> {
    if !input.confirm {
        return Err(CoreError::invalid("confirmation required").into());
    }
    Ok(Json(plans::recover(&core, &actor, id, input.run_id).await?))
}

pub async fn project_plans(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(project): Path<i64>,
) -> ApiResult<Json<Vec<plans::Membership>>> {
    Ok(Json(plans::project_plans(&core, &actor, project).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectMembership {
    included: bool,
}

pub async fn set_project(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path((project, plan)): Path<(i64, i64)>,
    Json(input): Json<ProjectMembership>,
) -> ApiResult<Json<plans::Membership>> {
    Ok(Json(
        plans::set_project(&core, &actor, project, plan, input.included).await?,
    ))
}
