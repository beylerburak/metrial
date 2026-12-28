//! Security core; all adapters use these operations, including authorization and audit.
mod bans;
mod basic_auth;
pub use basic_auth::*;
mod blocks;
pub use crate::hosting::security::block::BlockMatch;
mod rewrites;
pub use crate::hosting::security::rewrite::{RewriteAction, RewriteMatch};
pub(crate) use blocks::protect_block_import;
pub use blocks::{
    BlockRuleView, NewBlockRule, RemoveBlockRule, protect_block_add, protect_block_list,
    protect_block_remove,
};
pub(crate) use rewrites::protect_rewrite_import_rules;
pub use rewrites::{
    HtaccessImport, HtaccessPreview, NewRewriteRule, RemoveRewriteRule, RewriteRuleView,
    protect_rewrite_add, protect_rewrite_import, protect_rewrite_list, protect_rewrite_remove,
};
mod firewall;
mod loopback;
pub use loopback::{SETTING as LOOPBACK_SETTING, loopback_changed, loopback_flush, spawn_loopback};
mod overview;
mod protection;
use super::{Core, CoreError, CoreResult};
pub use crate::hosting::security::{Firewall, protect::Protection};
pub use bans::*;
pub use firewall::*;
pub use overview::*;
pub use protection::*;
fn invalid(e: std::io::Error) -> CoreError {
    CoreError::invalid(e.to_string())
}
async fn stored<T: serde::de::DeserializeOwned + Default>(
    core: &Core,
    column: &str,
) -> CoreResult<T> {
    let query = match column {
        "firewall" => "SELECT firewall FROM security_settings WHERE id",
        _ => "SELECT brute_force FROM security_settings WHERE id",
    };
    let value: serde_json::Value = sqlx::query_scalar(query).fetch_one(&core.db).await?;
    if value == serde_json::json!({}) {
        return Ok(T::default());
    }
    serde_json::from_value(value)
        .map_err(|e| CoreError::Internal(format!("invalid stored security settings: {e}")))
}
