//! Compose stacks of a subscription (`/subscriptions/{id}/stacks`, `/stacks/{id}`).

use axum::{
    Extension, Json,
    extract::{Path, Query, State},
};
use serde::Deserialize;

use crate::core::{
    Actor, Core, conceal,
    stacks::{
        self, NewStack, StackChange, StackCheck, StackExpose, StackLogs, StackSource, StackView,
    },
};
use crate::error::ApiResult;

pub async fn list(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Vec<StackView>>> {
    Ok(Json(
        conceal::view(&core, &actor, stacks::list(&core, id).await?).await?,
    ))
}

pub async fn create(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(mut input): Json<NewStack>,
) -> ApiResult<Json<StackView>> {
    input.subscription_id = id;
    Ok(Json(stacks::create(&core, &actor, input).await?))
}

/// What a compose file would run, without saving (same refusals as create).
pub async fn check(
    State(core): State<Core>,
    Path(id): Path<i64>,
    Json(src): Json<StackSource>,
) -> ApiResult<Json<StackCheck>> {
    Ok(Json(stacks::check(&core, id, src).await?))
}

pub async fn get(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<StackView>> {
    Ok(Json(
        conceal::view(&core, &actor, stacks::get(&core, id).await?).await?,
    ))
}

pub async fn update(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(mut ch): Json<StackChange>,
) -> ApiResult<Json<StackView>> {
    ch.id = id;
    Ok(Json(stacks::update(&core, &actor, ch).await?))
}

#[derive(Deserialize)]
pub struct Confirm {
    /// Must equal the stack's name.
    confirm: String,
}

pub async fn remove(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(c): Json<Confirm>,
) -> ApiResult<Json<serde_json::Value>> {
    stacks::remove(&core, &actor, id, &c.confirm).await?;
    Ok(Json(serde_json::json!({})))
}

macro_rules! verb {
    ($name:ident) => {
        pub async fn $name(
            State(core): State<Core>,
            Extension(actor): Extension<Actor>,
            Path(id): Path<i64>,
        ) -> ApiResult<Json<StackView>> {
            Ok(Json(stacks::$name(&core, &actor, id).await?))
        }
    };
}

verb!(up);
verb!(down);
verb!(restart);
verb!(pull);
verb!(rebuild);

pub async fn expose(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(mut input): Json<StackExpose>,
) -> ApiResult<Json<StackView>> {
    input.stack_id = id;
    Ok(Json(stacks::expose(&core, &actor, input).await?))
}

#[derive(Deserialize)]
pub struct RouteQuery {
    path: Option<String>,
}

/// `DELETE /stacks/{id}/routes/{domain}[?path=/api/]`: every route of the domain, or one.
pub async fn unexpose(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path((id, domain)): Path<(i64, i64)>,
    Query(q): Query<RouteQuery>,
) -> ApiResult<Json<StackView>> {
    let view = stacks::unexpose(&core, &actor, domain, q.path).await?;
    if view.id != id {
        return Err(crate::core::CoreError::not_found("route").into());
    }
    Ok(Json(view))
}

#[derive(Deserialize)]
pub struct LogsQuery {
    service: Option<String>,
    lines: Option<usize>,
}

pub async fn logs(
    State(core): State<Core>,
    Path(id): Path<i64>,
    Query(q): Query<LogsQuery>,
) -> ApiResult<Json<StackLogs>> {
    Ok(Json(stacks::logs(&core, id, q.service, q.lines).await?))
}
