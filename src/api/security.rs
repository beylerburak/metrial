use crate::{
    core::{Actor, Core, security::*},
    error::ApiResult,
};
use axum::{
    Extension, Json,
    extract::{Path, State},
};
pub async fn overview(
    State(c): State<Core>,
    Extension(a): Extension<Actor>,
) -> ApiResult<Json<Overview>> {
    Ok(Json(crate::core::security::overview(&c, &a).await?))
}
pub async fn firewall(
    State(c): State<Core>,
    Extension(a): Extension<Actor>,
) -> ApiResult<Json<FirewallView>> {
    Ok(Json(firewall_show(&c, &a).await?))
}
pub async fn apply(
    State(c): State<Core>,
    Extension(a): Extension<Actor>,
    Json(v): Json<Firewall>,
) -> ApiResult<Json<FirewallView>> {
    Ok(Json(firewall_apply(&c, &a, v).await?))
}
pub async fn confirm(
    State(c): State<Core>,
    Extension(a): Extension<Actor>,
    Json(v): Json<FirewallConfirm>,
) -> ApiResult<Json<FirewallView>> {
    Ok(Json(firewall_confirm(&c, &a, v).await?))
}
pub async fn bans(
    State(c): State<Core>,
    Extension(a): Extension<Actor>,
) -> ApiResult<Json<BanView>> {
    Ok(Json(ban_list(&c, &a).await?))
}
pub async fn ban(
    State(c): State<Core>,
    Extension(a): Extension<Actor>,
    Json(v): Json<BanInput>,
) -> ApiResult<Json<BanView>> {
    Ok(Json(ban_add(&c, &a, v).await?))
}
pub async fn unban(
    State(c): State<Core>,
    Extension(a): Extension<Actor>,
    Json(v): Json<Unban>,
) -> ApiResult<Json<BanView>> {
    Ok(Json(ban_remove(&c, &a, v).await?))
}
pub async fn configure(
    State(c): State<Core>,
    Extension(a): Extension<Actor>,
    Json(v): Json<BruteForce>,
) -> ApiResult<Json<BanView>> {
    Ok(Json(ban_configure(&c, &a, v).await?))
}
pub async fn protection(
    State(c): State<Core>,
    Extension(a): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Protection>> {
    Ok(Json(protect_show(&c, &a, id).await?))
}
pub async fn protect(
    State(c): State<Core>,
    Extension(a): Extension<Actor>,
    Path(id): Path<i64>,
    Json(v): Json<Protection>,
) -> ApiResult<Json<Protection>> {
    Ok(Json(protect_set(&c, &a, id, v).await?))
}
pub async fn blocks(
    State(c): State<Core>,
    Extension(a): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Vec<BlockRuleView>>> {
    Ok(Json(protect_block_list(&c, &a, id).await?))
}
pub async fn block_add(
    State(c): State<Core>,
    Extension(a): Extension<Actor>,
    Path(id): Path<i64>,
    Json(v): Json<NewBlockRule>,
) -> ApiResult<Json<BlockRuleView>> {
    Ok(Json(protect_block_add(&c, &a, id, v).await?))
}
pub async fn block_remove(
    State(c): State<Core>,
    Extension(a): Extension<Actor>,
    Path((id, rule)): Path<(i64, i64)>,
) -> ApiResult<Json<Vec<BlockRuleView>>> {
    Ok(Json(
        protect_block_remove(&c, &a, id, RemoveBlockRule { id: rule }).await?,
    ))
}
pub async fn auth_show(
    State(c): State<Core>,
    Extension(a): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Option<crate::hosting::security::protect::BasicAuth>>> {
    Ok(Json(protect_auth_show(&c, &a, id).await?))
}
pub async fn auth_set(
    State(c): State<Core>,
    Extension(a): Extension<Actor>,
    Path(id): Path<i64>,
    Json(v): Json<AuthInput>,
) -> ApiResult<Json<Option<crate::hosting::security::protect::BasicAuth>>> {
    Ok(Json(protect_auth_set(&c, &a, id, Some(v)).await?))
}
pub async fn auth_remove(
    State(c): State<Core>,
    Extension(a): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Option<crate::hosting::security::protect::BasicAuth>>> {
    Ok(Json(protect_auth_set(&c, &a, id, None).await?))
}
pub async fn rewrites(
    State(c): State<Core>,
    Extension(a): Extension<Actor>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Vec<RewriteRuleView>>> {
    Ok(Json(protect_rewrite_list(&c, &a, id).await?))
}
pub async fn rewrite_add(
    State(c): State<Core>,
    Extension(a): Extension<Actor>,
    Path(id): Path<i64>,
    Json(v): Json<NewRewriteRule>,
) -> ApiResult<Json<RewriteRuleView>> {
    Ok(Json(protect_rewrite_add(&c, &a, id, v).await?))
}
pub async fn rewrite_remove(
    State(c): State<Core>,
    Extension(a): Extension<Actor>,
    Path((id, rule)): Path<(i64, i64)>,
) -> ApiResult<Json<Vec<RewriteRuleView>>> {
    Ok(Json(
        protect_rewrite_remove(&c, &a, id, RemoveRewriteRule { id: rule }).await?,
    ))
}
/// `.htaccess` translation of the domain: `{"apply": false}` previews, `true` saves.
pub async fn rewrite_import(
    State(c): State<Core>,
    Extension(a): Extension<Actor>,
    Path(id): Path<i64>,
    Json(v): Json<HtaccessImport>,
) -> ApiResult<Json<HtaccessPreview>> {
    Ok(Json(protect_rewrite_import(&c, &a, id, v).await?))
}
