//! Project observability: the adapters share these scoped operations.
mod search;
mod traffic;
mod uptime;
mod worker;
use super::{Actor, Core, CoreError, CoreResult, access, blocking};
pub use crate::hosting::observability::LogQuery;
pub use search::{Kind as SearchKind, Line as SearchLine, Search, SearchInput, search};
use serde::Serialize;
pub use traffic::{Hour, stats};
pub use uptime::{UptimeConfig, UptimeView, configure, uptime};
pub use worker::spawn_ticker;

#[derive(Serialize)]
pub struct Logs {
    pub lines: Vec<String>,
}
pub async fn logs(core: &Core, actor: &Actor, domain: i64, query: LogQuery) -> CoreResult<Logs> {
    query.validate().map_err(CoreError::invalid)?;
    access::domain(core, actor, domain).await?;
    let mut logs = read(core, domain, query).await?;
    without_absent(core, actor, &mut logs).await?;
    Ok(logs)
}
/// A site's own lines that name a project which does not exist for `actor` (a referrer, a
/// proxied host) are left out.
async fn without_absent(core: &Core, actor: &Actor, logs: &mut Logs) -> CoreResult<()> {
    let absent = access::absent::load(core, actor).await?;
    logs.lines.retain(|line| !absent.mentions(line));
    Ok(())
}
async fn read(core: &Core, domain: i64, query: LogQuery) -> CoreResult<Logs> {
    let kind = query.kind.as_deref().unwrap_or("access");
    if kind == "node" {
        let result = super::apps::logs(core, domain, query.lines).await?;
        return Ok(Logs {
            lines: result
                .lines
                .into_iter()
                .filter(|s| query.matches(s))
                .collect(),
        });
    }
    let (main, name, user) = identity(core, domain).await?;
    let host = core.host();
    let lines = blocking("read log", move || {
        Ok(host.logs_read(&main, &name, &user, &query)?)
    })
    .await?;
    Ok(Logs { lines })
}
async fn identity(core: &Core, domain: i64) -> CoreResult<(String, String, String)> {
    sqlx::query_as("SELECT s.domain,COALESCE(d.site_key,d.name),s.sys_user FROM domains d JOIN subscriptions s ON s.id=d.subscription_id WHERE d.id=$1").bind(domain).fetch_optional(&core.db).await?.ok_or_else(||CoreError::not_found("domain"))
}
#[derive(Serialize, sqlx::FromRow)]
pub struct Resource {
    pub sampled_at: chrono::DateTime<chrono::Utc>,
    pub cpu_percent: f64,
    pub memory_bytes: i64,
}
pub async fn resources(core: &Core, actor: &Actor, id: i64) -> CoreResult<Vec<Resource>> {
    access::view_subscription(core, actor, id).await?;
    Ok(sqlx::query_as("SELECT sampled_at,cpu_percent,memory_bytes FROM resource_samples WHERE subscription_id=$1 AND sampled_at>now()-interval '24 hours' ORDER BY sampled_at").bind(id).fetch_all(&core.db).await?)
}

/// Opaque in-process follow cursor. Each poll rechecks ownership and the guarded file.
#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LogCursor {
    inode: String,
    position: u64,
    initialized: bool,
}
pub async fn follow_logs(
    core: &Core,
    actor: &Actor,
    id: i64,
    query: LogQuery,
    mut cursor: LogCursor,
) -> CoreResult<(Logs, LogCursor)> {
    query.validate().map_err(CoreError::invalid)?;
    access::domain(core, actor, id).await?;
    if query.kind.as_deref() == Some("node") {
        let (_, name, user) = identity(core, id).await?;
        let host = core.host();
        let (mut logs, cursor) = blocking("follow journal", move || {
            let (lines, next) =
                host.logs_journal(&user, &name, &cursor.inode, query.lines.unwrap_or(200))?;
            cursor.inode = next;
            Ok((
                Logs {
                    lines: lines.into_iter().filter(|s| query.matches(s)).collect(),
                },
                cursor,
            ))
        })
        .await?;
        without_absent(core, actor, &mut logs).await?;
        return Ok((logs, cursor));
    }
    let (main, name, user) = identity(core, id).await?;
    let host = core.host();
    let (mut logs, cursor) = blocking("follow log", move || {
        let kind = query.kind.clone().unwrap_or_else(|| "access".into());
        let lines = if cursor.initialized {
            let Some(b) =
                host.logs_batch(&main, &name, &user, &kind, &cursor.inode, cursor.position)?
            else {
                return Ok((Logs { lines: vec![] }, cursor));
            };
            cursor.inode = b.inode;
            cursor.position = b.position;
            b.lines
                .into_iter()
                .map(|l| l.trim_end_matches('\n').to_owned())
                .filter(|l| query.matches(l))
                .collect()
        } else {
            let Some(b) = host.logs_follow_open(&main, &name, &user, &query)? else {
                return Ok((Logs { lines: vec![] }, cursor));
            };
            cursor.inode = b.inode;
            cursor.position = b.position;
            cursor.initialized = true;
            b.lines
        };
        Ok((Logs { lines }, cursor))
    })
    .await?;
    without_absent(core, actor, &mut logs).await?;
    Ok((logs, cursor))
}

#[derive(Serialize)]
pub struct LogFollow {
    pub lines: Vec<String>,
    pub cursor: String,
}
/// MCP follows with a bounded poll and returns an opaque cursor for the next call.
pub async fn follow_poll(
    core: &Core,
    actor: &Actor,
    id: i64,
    query: LogQuery,
    cursor: Option<String>,
) -> CoreResult<LogFollow> {
    let cursor = match cursor {
        Some(s) if s.len() <= 4096 => {
            serde_json::from_str(&s).map_err(|_| CoreError::invalid("invalid log cursor"))?
        }
        Some(_) => return Err(CoreError::invalid("invalid log cursor")),
        None => LogCursor::default(),
    };
    let (result, cursor) = follow_logs(core, actor, id, query, cursor).await?;
    Ok(LogFollow {
        lines: result.lines,
        cursor: serde_json::to_string(&cursor).map_err(|e| CoreError::Internal(e.to_string()))?,
    })
}

#[cfg(test)]
mod tests;
