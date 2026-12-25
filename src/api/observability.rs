use crate::{
    auth::session,
    core::{
        Actor, Core,
        observability::{self as obs, LogQuery, UptimeConfig},
    },
    error::{ApiError, ApiResult},
};
use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::HeaderMap,
    response::sse::{Event, KeepAlive, Sse},
};
use futures_util::stream;
use serde::Deserialize;
use std::convert::Infallible;
/// Search the web server logs of every site (admin and staff).
pub async fn search(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Query(q): Query<obs::SearchInput>,
) -> ApiResult<Json<obs::Search>> {
    Ok(Json(obs::search(&core, &actor, q).await?))
}
pub async fn logs(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Query(q): Query<LogQuery>,
) -> ApiResult<Json<obs::Logs>> {
    Ok(Json(obs::logs(&core, &actor, id, q).await?))
}
/// Poll guarded files or the unit journal by cursor; disconnects drop all state.
pub async fn follow(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Query(q): Query<LogQuery>,
    headers: HeaderMap,
) -> ApiResult<Sse<impl futures_util::Stream<Item = Result<Event, Infallible>>>> {
    let token = session::token_from_headers(&headers).ok_or(ApiError::Unauthorized)?;
    let (initial, cursor) =
        obs::follow_logs(&core, &actor, id, q.clone(), obs::LogCursor::default()).await?;
    let events = stream::unfold(
        (core, actor, token, q, cursor, Some(initial)),
        move |(core, actor, token, q, cursor, initial)| async move {
            let snapshot = initial.is_some();
            let (result, cursor) = if let Some(initial) = initial {
                (initial, cursor)
            } else {
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                // Signed out, revoked or disabled since; the poll checks the domain itself.
                if !session::still_acts_as(&core.db, &token, &actor).await {
                    return None;
                }
                obs::follow_logs(&core, &actor, id, q.clone(), cursor)
                    .await
                    .ok()?
            };
            let event = Event::default()
                .event(if snapshot { "snapshot" } else { "lines" })
                .json_data(result.lines)
                .ok()?;
            Some((Ok(event), (core, actor, token, q, cursor, None)))
        },
    );
    Ok(Sse::new(events).keep_alive(KeepAlive::default()))
}
#[derive(Deserialize)]
pub struct StatsQuery {
    pub days: Option<i32>,
    pub domain: Option<i64>,
}
pub async fn stats(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Query(q): Query<StatsQuery>,
) -> ApiResult<Json<Vec<obs::Hour>>> {
    Ok(Json(
        obs::stats(&core, &actor, id, q.domain, q.days.unwrap_or(1)).await?,
    ))
}
pub async fn resources(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Vec<obs::Resource>>> {
    Ok(Json(obs::resources(&core, &actor, id).await?))
}
pub async fn uptime(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<obs::UptimeView>> {
    Ok(Json(obs::uptime(&core, &actor, id).await?))
}
pub async fn configure(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(q): Json<UptimeConfig>,
) -> ApiResult<Json<obs::UptimeView>> {
    Ok(Json(obs::configure(&core, &actor, id, q).await?))
}
