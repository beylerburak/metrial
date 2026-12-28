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
        Tool::new("server_tailscale", Read, "Show the Tailscale connection, network name and this server’s name and addresses (admin only)."),
        Tool::new("server_status", Read, "Server health: hostname, OS, uptime, load, CPUs, memory, disks per mount (percent = df's Use%), state and version of nginx/PHP-FPM/MariaDB/PostgreSQL (unknown outside system mode), panel version and memory."),
        Tool::new("system_version", Read, "Metrial version, build commit and UTC build date."),
        Tool::new("server_overview", Read, "Dashboard overview: project/customer/plan/domain/database/certificate counts and what needs attention (expiring or expired terms, certificates expiring within 14 days or failing renewal, failed deployments, failed provisioning)."),
        Tool::new("attention_list", Read, "What needs looking at across the server (admin and staff): items with kind, severity (critical|warning), label, subscription_id and subscription_domain, domain, tab, plus counts. Kinds: expiring/expired terms, expiring/expired/failing certificates, failed deployments and backups, suspended projects, disk near the plan limit, uptime down, stale backups, domains whose DNS does not point here."),
        Tool::new("search", Read, "Search projects (domain, system user), customers (name, email, company) and additional domains by a case-insensitive substring.")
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
        "system_version" => parse::<super::NoArgs>(args).and_then(|_| out(server::version())),
        "server_tailscale" => {
            async {
                parse::<super::NoArgs>(args)?;
                out(server::tailscale_status(core, actor).await?)
            }
            .await
        }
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
                out(server::overview(core, actor).await?)
            }
            .await
        }
        "attention_list" => {
            async {
                parse::<super::NoArgs>(args)?;
                crate::core::access::require_operator(actor)?;
                out(server::attention::AttentionList::new(
                    server::attention::for_actor(core, actor, None).await?,
                ))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn returns_the_build_metadata_without_querying_the_database() {
        let db = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://nobody@127.0.0.1:1/none")
            .unwrap();
        let core = Core::new(
            db,
            std::sync::Arc::new(crate::hosting::HostingConfig::dev()),
        );
        let result =
            crate::mcp::tools::call(&core, &Actor::Cli, "system_version", serde_json::json!({}))
                .await;
        assert_eq!(result, Some(out(server::version())));
    }
}
