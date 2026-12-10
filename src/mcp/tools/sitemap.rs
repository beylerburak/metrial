//! MCP tool `subscription_map`: how one subscription is wired (read-only).

use serde::Deserialize;
use serde_json::Value;

use super::{Key, Kind, Tool, out, parse, sub};
use crate::core::{Actor, Core, CoreResult, sitemap};

pub(super) fn tools() -> Vec<Tool> {
    vec![Tool::new(
        "subscription_map",
        Kind::Read,
        "Read-only map of how a subscription is wired, as a graph of nodes and edges: domains and redirects (runtime, PHP version, https, suspended), the app, processes or compose services each route reaches (edge kind route with its path), the databases each part uses (kind uses, via = wp-config.php, .env or the variable names; empty for customers), depends_on between services, aliases, mail per domain and cron. Every node has an id (domain:<id>, app:<domain id>, process:<domain id>:<name>, service:<stack id>:<name>, database:<id>, mail:<domain id>, cron). Use it to understand a site before changing it.",
    )
    .param("subscription", super::subscription())]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SubOnly {
    subscription: Key,
}

pub(super) async fn dispatch(core: &Core, actor: &Actor, args: Value) -> CoreResult<Value> {
    let a: SubOnly = parse(args)?;
    out(sitemap::map(core, actor, sub(core, &a.subscription).await?).await?)
}
