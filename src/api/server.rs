use axum::{
    Json,
    extract::{Query, State},
};

use crate::core::{
    Core,
    server::{self, Health, Overview, SearchHit, SearchQuery, attention::AttentionList},
};
use crate::error::ApiResult;

/// `GET /api/server/status`
pub async fn status(State(core): State<Core>) -> ApiResult<Json<Health>> {
    Ok(Json(server::status(&core).await?))
}

/// `GET /api/server/overview`
pub async fn overview(
    State(core): State<Core>,
    axum::Extension(actor): axum::Extension<crate::core::Actor>,
) -> ApiResult<Json<Overview>> {
    Ok(Json(server::overview(&core, &actor).await?))
}

/// `GET /api/attention`: what needs looking at across the server (admin and staff).
pub async fn attention(
    State(core): State<Core>,
    axum::Extension(actor): axum::Extension<crate::core::Actor>,
) -> ApiResult<Json<AttentionList>> {
    crate::core::access::require_operator(&actor)?;
    Ok(Json(AttentionList::new(
        server::attention::for_actor(&core, &actor, None).await?,
    )))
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

pub async fn tailscale(
    State(core): State<Core>,
    axum::Extension(actor): axum::Extension<crate::core::Actor>,
) -> ApiResult<Json<crate::privsep::ops::tailscale::Status>> {
    Ok(Json(server::tailscale_status(&core, &actor).await?))
}
