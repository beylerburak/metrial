use axum::{
    Json,
    extract::{Query, State},
};

use crate::core::{
    Core,
    server::{self, Health, Overview, SearchHit, SearchQuery},
};
use crate::error::ApiResult;

/// `GET /api/server/status`
pub async fn status(State(core): State<Core>) -> ApiResult<Json<Health>> {
    Ok(Json(server::status(&core).await?))
}

/// `GET /api/server/overview`
pub async fn overview(State(core): State<Core>) -> ApiResult<Json<Overview>> {
    Ok(Json(server::overview(&core).await?))
}

/// `GET /api/search?q=shop&limit=5`
pub async fn search(
    State(core): State<Core>,
    axum::Extension(actor): axum::Extension<crate::core::Actor>,
    Query(query): Query<SearchQuery>,
) -> ApiResult<Json<Vec<SearchHit>>> {
    Ok(Json(
        crate::core::scoped::search(&core, &actor, &query).await?,
    ))
}
