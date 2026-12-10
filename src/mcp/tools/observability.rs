fn domain() -> serde_json::Value {
    super::string("Domain name or id")
}
use super::*;
use crate::core::{domains, observability as obs};
pub fn all() -> Vec<Tool> {
    vec![
        Tool::new("logs_tail", Kind::Read, "Read domain logs.")
            .param("domain", domain())
            .optional("kind", string("access, error, php-error, php-slow, node"))
            .optional("lines", integer("1-1000"))
            .optional("filter", string("Text"))
            .optional("status", integer("HTTP status")),
        Tool::new(
            "logs_follow",
            Kind::Read,
            "Poll new log lines; reuse returned cursor.",
        )
        .param("domain", domain())
        .optional("cursor", string("Previous cursor"))
        .optional("kind", string("Log source"))
        .optional("lines", integer("1-1000"))
        .optional("filter", string("Text"))
        .optional("status", integer("HTTP status")),
        Tool::new(
            "logs_search",
            Kind::Read,
            "Search the web server logs of every site (admin and staff). Newest first; the \
             histogram counts every match in the scanned part of the range.",
        )
        .optional(
            "query",
            string("Free text and tokens: site:example.com status:5xx|404 kind:access|error method:GET path:/x"),
        )
        .optional("range", string("1h, 6h, 24h (default), 7d"))
        .optional("limit", integer("1-1000, default 200"))
        .optional("before", string("next_before of the previous result: older lines")),
        Tool::new("stats_show", Kind::Read, "Hourly traffic.")
            .param("subscription", subscription())
            .optional("domain", domain())
            .optional("days", integer("1, 7, 30")),
        Tool::new("stats_resources", Kind::Read, "CPU and RAM samples.")
            .param("subscription", subscription()),
        Tool::new("uptime_show", Kind::Read, "Uptime settings and results.")
            .param("domain", domain()),
        Tool::new("uptime_set", Kind::Write, "Configure uptime checks.")
            .param("domain", domain())
            .param("enabled", boolean("Enable"))
            .optional("https", boolean("HTTPS"))
            .optional("expected_status", integer("Expected HTTP status"))
            .optional("timeout_ms", integer("100-30000")),
    ]
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Logs {
    domain: Key,
    kind: Option<String>,
    lines: Option<usize>,
    filter: Option<String>,
    status: Option<u16>,
    cursor: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    query: Option<String>,
    range: Option<String>,
    limit: Option<usize>,
    before: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stats {
    subscription: Key,
    domain: Option<Key>,
    days: Option<i32>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sub {
    subscription: Key,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Domain {
    domain: Key,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    domain: Key,
    enabled: bool,
    https: Option<bool>,
    expected_status: Option<i32>,
    timeout_ms: Option<i32>,
}
pub async fn dispatch(core: &Core, actor: &Actor, name: &str, args: Value) -> CoreResult<Value> {
    match name {
        "logs_follow" => {
            let a: Logs = parse(args)?;
            out(obs::follow_poll(
                core,
                actor,
                domains::resolve(core, &a.domain.text()).await?,
                obs::LogQuery {
                    kind: a.kind,
                    lines: a.lines,
                    filter: a.filter,
                    status: a.status,
                },
                a.cursor,
            )
            .await?)
        }
        "logs_search" => {
            let a: Search = parse(args)?;
            out(obs::search(
                core,
                actor,
                obs::SearchInput {
                    q: a.query,
                    range: a.range,
                    limit: a.limit,
                    before: a.before,
                    from: None,
                    to: None,
                },
            )
            .await?)
        }
        "logs_tail" => {
            let a: Logs = parse(args)?;
            if a.cursor.is_some() {
                return Err(CoreError::invalid("cursor is only for logs_follow"));
            }
            out(obs::logs(
                core,
                actor,
                domains::resolve(core, &a.domain.text()).await?,
                obs::LogQuery {
                    kind: a.kind,
                    lines: a.lines,
                    filter: a.filter,
                    status: a.status,
                },
            )
            .await?)
        }
        "stats_show" => {
            let a: Stats = parse(args)?;
            let id = sub(core, &a.subscription).await?;
            let domain = match a.domain {
                Some(d) => Some(domains::resolve(core, &d.text()).await?),
                None => None,
            };
            out(obs::stats(core, actor, id, domain, a.days.unwrap_or(1)).await?)
        }
        "stats_resources" => {
            let a: Sub = parse(args)?;
            out(obs::resources(core, actor, sub(core, &a.subscription).await?).await?)
        }
        "uptime_show" => {
            let a: Domain = parse(args)?;
            out(obs::uptime(core, actor, domains::resolve(core, &a.domain.text()).await?).await?)
        }
        "uptime_set" => {
            let a: Config = parse(args)?;
            out(obs::configure(
                core,
                actor,
                domains::resolve(core, &a.domain.text()).await?,
                obs::UptimeConfig {
                    enabled: a.enabled,
                    https: a.https.unwrap_or(true),
                    expected_status: a.expected_status.unwrap_or(200),
                    timeout_ms: a.timeout_ms.unwrap_or(5000),
                },
            )
            .await?)
        }
        _ => Err(CoreError::invalid("unknown observability tool")),
    }
}
