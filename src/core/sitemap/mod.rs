//! Site map: a read-only graph of how one subscription is wired (which domains receive
//! traffic, which app, process or stack service each route reaches, which databases each part
//! uses, plus mail and cron). Built from the existing read functions; the web UI draws it and
//! agents read it over MCP. Reads write no action-log entry.
//!
//! `types.rs` is the JSON contract, `collect.rs` gathers the plain data (database, guarded
//! file reads as the subscription user, decrypted variables that never leave core),
//! `build.rs` turns it into nodes and edges and `links.rs` holds the matching rules.

mod build;
mod collect;
mod links;
pub mod types;

pub use types::{EdgeKind, MapEdge, MapNode, NodeKind, SiteMap};

use super::{Actor, Core, CoreResult, access};

/// The map of one subscription. For a customer the edges never carry variable names or file
/// names (`via` is empty).
pub async fn map(core: &Core, actor: &Actor, subscription_id: i64) -> CoreResult<SiteMap> {
    access::view_subscription(core, actor, subscription_id).await?;
    let input = collect::gather(core, actor, subscription_id).await?;
    Ok(build::build(input))
}
