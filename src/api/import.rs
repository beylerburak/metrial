//! Importer (admin only): sources, discovery, plans and runs. See docs/import.md.

use std::collections::HashMap;

use axum::{
    Extension, Json,
    extract::{Path, Query, State},
};
use serde::{Deserialize, Serialize};

use crate::core::{
    Actor, Core,
    import::{
        self, ConnectSource, Connected, Discovery, ImportOptions, ImportPlan, RunSummary, RunView,
        SourceView,
    },
};
use crate::error::ApiResult;

pub async fn sources(State(core): State<Core>) -> ApiResult<Json<Vec<SourceView>>> {
    Ok(Json(import::sources(&core).await?))
}

pub async fn connect(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<ConnectSource>,
) -> ApiResult<Json<Connected>> {
    Ok(Json(import::connect(&core, &actor, body).await?))
}

pub async fn test(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Connected>> {
    Ok(Json(import::test(&core, &actor, id).await?))
}

pub async fn remove(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<SourceView>> {
    Ok(Json(import::remove_source(&core, &actor, id).await?))
}

pub async fn discovery(
    State(core): State<Core>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Discovery>> {
    Ok(Json(import::discovery(&core, id).await?))
}

pub async fn discover(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Discovery>> {
    Ok(Json(import::discover(&core, &actor, id).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanBody {
    pub key: String,
    #[serde(default)]
    pub options: ImportOptions,
}

pub async fn plan(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<PlanBody>,
) -> ApiResult<Json<ImportPlan>> {
    Ok(Json(
        import::plan(&core, &actor, id, &body.key, body.options).await?,
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartBody {
    pub keys: Vec<String>,
    #[serde(default)]
    pub options: ImportOptions,
    /// Key -> `digest` of the plan that was read (`POST .../plan`, same options). A key without
    /// one is not started.
    #[serde(default)]
    pub approved: HashMap<String, String>,
}

/// One started subscription, or why it did not start.
#[derive(Serialize)]
pub struct Started {
    pub key: String,
    pub run: Option<RunView>,
    pub error: Option<String>,
    /// The plan is not the approved one any more: read the new one.
    pub plan_changed: bool,
}

pub async fn start(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(body): Json<StartBody>,
) -> ApiResult<Json<Vec<Started>>> {
    if body.keys.is_empty() || body.keys.len() > 200 {
        return Err(crate::core::CoreError::invalid("choose 1 to 200 subscriptions").into());
    }
    let mut approved = body.approved;
    let wanted: Vec<(String, Option<String>)> = body
        .keys
        .into_iter()
        .map(|key| {
            let digest = approved.remove(&key);
            (key, digest)
        })
        .collect();
    let results = import::start_approved_many(&core, &actor, id, &wanted, body.options).await?;
    let out = wanted
        .into_iter()
        .zip(results)
        .map(|((key, _), r)| match r {
            Ok(run) => Started {
                key,
                run: Some(run),
                error: None,
                plan_changed: false,
            },
            Err(e) => Started {
                key,
                run: None,
                plan_changed: import::is_changed(&e),
                error: Some(e.to_string()),
            },
        })
        .collect::<Vec<_>>();
    Ok(Json(out))
}

#[derive(Deserialize)]
pub struct RunsQuery {
    pub source_id: Option<i64>,
}

pub async fn runs(
    State(core): State<Core>,
    Query(q): Query<RunsQuery>,
) -> ApiResult<Json<Vec<RunSummary>>> {
    Ok(Json(import::runs(&core, q.source_id).await?))
}

pub async fn run(State(core): State<Core>, Path(id): Path<i64>) -> ApiResult<Json<RunView>> {
    Ok(Json(import::run(&core, id).await?))
}

pub async fn cancel(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<RunSummary>> {
    Ok(Json(import::cancel(&core, &actor, id).await?))
}

pub async fn resume(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<RunView>> {
    Ok(Json(import::resume(&core, &actor, id).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_start_without_an_approved_plan_is_refused_per_key() {
        let Some(core) = import::guard_tests::core().await else {
            return;
        };
        // The digest of another key does not count.
        let body: StartBody = serde_json::from_value(serde_json::json!({
            "keys": ["a.test"],
            "approved": { "b.test": "abc" },
        }))
        .unwrap();
        let answer = start(State(core), Extension(Actor::Cli), Path(1), Json(body)).await;
        let Ok(Json(out)) = answer else {
            panic!("the request itself is answered");
        };
        assert!(out[0].run.is_none() && !out[0].plan_changed);
        let error = out[0].error.as_deref().unwrap();
        assert!(error.contains("make the plan"), "{error}");
    }
}
