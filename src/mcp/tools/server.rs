//! MCP tools for the server as a whole: health, the overview and search.

use serde::Deserialize;
use serde_json::Value;

use super::{Kind, Tool, integer, out, parse, string};
use crate::core::{
    Actor, Core, CoreResult,
    server::{self, SearchQuery},
};

pub(super) fn tools() -> Vec<Tool> {
    use Kind::*;
    vec![
        Tool::new("server_status", Read, "Server health: hostname, OS, uptime, load, CPUs, memory, disks per mount, state and version of nginx/PHP-FPM/MariaDB/PostgreSQL (unknown outside system mode), panel version and memory."),
        Tool::new("server_overview", Read, "Dashboard overview: subscription/customer/plan/domain/database/certificate counts and what needs attention (expiring or expired terms, certificates expiring within 14 days or failing renewal, failed deployments, failed provisioning)."),
        Tool::new("search", Read, "Search subscriptions (domain, system user), customers (name, email, company) and additional domains by a case-insensitive substring.")
            .param("q", string("Search term."))
            .optional("limit", integer("Results per kind, default 5, max 20.")),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchArgs {
    q: String,
    limit: Option<i64>,
}

/// `None` when `name` is not one of these tools.
pub(super) async fn dispatch(
    core: &Core,
    actor: &Actor,
    name: &str,
    args: Value,
) -> Option<CoreResult<Value>> {
    let result = match name {
        "server_status" => {
            async {
                parse::<super::NoArgs>(args)?;
                out(server::status(core).await?)
            }
            .await
        }
        "server_overview" => {
            async {
                parse::<super::NoArgs>(args)?;
                out(server::overview(core).await?)
            }
            .await
        }
        "search" => {
            async {
                let a: SearchArgs = parse(args)?;
                let query = SearchQuery {
                    q: a.q,
                    limit: a.limit,
                };
                out(crate::core::scoped::search(core, actor, &query).await?)
            }
            .await
        }
        _ => return None,
    };
    Some(result)
}
