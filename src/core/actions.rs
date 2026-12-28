//! The action log: one entry per write done through the core, successful or not.
//!
//! Write side: build an [`Entry`] at the start of an operation, fill in the target as it becomes
//! known, then hand the operation's result to [`Entry::finish`], which records and returns it.

use std::net::IpAddr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sqlx::{Postgres, QueryBuilder};

use super::{Actor, Core, CoreResult, access::absent::Absent};

tokio::task_local! {
    /// The client address of the HTTP request being served (set by the panel's middleware).
    static CLIENT_IP: Option<IpAddr>;
}

/// Runs `f` with `ip` as the client address its action-log entries record.
pub async fn with_client_ip<F: Future>(ip: Option<IpAddr>, f: F) -> F::Output {
    CLIENT_IP.scope(ip, f).await
}

/// The client address of the current request, if any (also for work it hands to
/// [`Core::spawn`]).
pub fn client_ip() -> Option<IpAddr> {
    CLIENT_IP.try_with(|ip| *ip).ok().flatten()
}

/// An action log entry being built by a write operation.
#[derive(Debug)]
pub struct Entry {
    action: &'static str,
    target_type: Option<&'static str>,
    target_id: Option<String>,
    target_label: Option<String>,
    subscription_id: Option<i64>,
    detail: Map<String, Value>,
}

impl Entry {
    /// `action` is `<noun>.<verb>`, e.g. `subscription.suspend`.
    pub fn new(action: &'static str) -> Self {
        Self {
            action,
            target_type: None,
            target_id: None,
            target_label: None,
            subscription_id: None,
            detail: Map::new(),
        }
    }

    /// Target is the subscription itself (also sets `subscription_id`).
    pub fn subscription(mut self, id: i64) -> Self {
        self.set_target("subscription", id);
        self.subscription_id = Some(id);
        self
    }

    pub fn set_target(&mut self, kind: &'static str, id: impl ToString) {
        self.target_type = Some(kind);
        self.target_id = Some(id.to_string());
    }

    /// Human-readable name of the target (domain, plan name, email, ...).
    pub fn label(&mut self, label: impl Into<String>) {
        let label = label.into();
        self.target_label = Some(crate::hosting::private_name::shown(&label).into());
    }

    pub fn set_subscription(&mut self, id: i64) {
        self.subscription_id = Some(id);
    }

    /// Extra structured detail (never secrets).
    pub fn detail(&mut self, key: &str, value: impl Serialize) {
        let value = serde_json::to_value(value).unwrap_or(Value::Null);
        self.detail.insert(key.to_string(), value);
    }

    /// This action is visible only to admins, even when it has no project.
    pub fn admin_only(mut self) -> Self {
        self.detail("admin_only_action", true);
        self
    }

    /// Records the entry with the outcome of the operation and returns that outcome unchanged.
    /// A failure to write the log is reported on stderr but never changes the result: the
    /// operation already happened.
    pub async fn finish<T>(
        self,
        core: &Core,
        actor: &Actor,
        result: CoreResult<T>,
    ) -> CoreResult<T> {
        let (outcome, error) = match &result {
            Ok(_) => ("ok", None),
            Err(e) => ("error", Some(e.to_string())),
        };
        let written = sqlx::query(
            "INSERT INTO action_log (actor_kind, actor_label, action, target_type, target_id,
                                     target_label, subscription_id, result, error, detail, ip)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11::inet)",
        )
        .bind(actor.kind())
        .bind(actor.label())
        .bind(self.action)
        .bind(self.target_type)
        .bind(&self.target_id)
        .bind(&self.target_label)
        .bind(self.subscription_id)
        .bind(outcome)
        .bind(error)
        .bind(Value::Object(self.detail))
        .bind(client_ip().map(|ip| ip.to_string()))
        .execute(&core.db)
        .await;
        if let Err(e) = written {
            eprintln!("action log: cannot record {}: {e}", self.action);
        }
        result
    }
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ActionEntry {
    pub id: i64,
    pub at: DateTime<Utc>,
    pub actor_kind: String,
    pub actor_label: String,
    pub action: String,
    pub target_type: Option<String>,
    pub target_id: Option<String>,
    pub target_label: Option<String>,
    pub subscription_id: Option<i64>,
    pub result: String,
    pub error: Option<String>,
    pub detail: Value,
    /// Client address of the request (web UI, HTTP MCP, webhooks); `null` otherwise.
    pub ip: Option<String>,
}

/// Filters for [`list`]; all optional.
#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
pub struct ActionFilter {
    pub subscription_id: Option<i64>,
    /// Entries about this customer: its own record (`customer` target) and any of its
    /// subscriptions.
    pub customer_id: Option<i64>,
    /// Actor kind (`user`, `cli`, `mcp`, `system`, `webhook`) or exact label (`mcp:claude`).
    pub actor: Option<String>,
    /// Exact action, or a prefix ending in `.*` (`subscription.*`).
    pub action: Option<String>,
    /// Page size, default 50, at most 200.
    pub limit: Option<i64>,
    /// Only entries older than this id (the previous page's `next_before`).
    pub before: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct ActionPage {
    pub items: Vec<ActionEntry>,
    /// Pass as `before` to get the next (older) page; `null` on the last page.
    pub next_before: Option<i64>,
}

pub const DEFAULT_LIMIT: i64 = 50;
pub const MAX_LIMIT: i64 = 200;

/// Newest first.
pub async fn list(core: &Core, filter: &ActionFilter) -> CoreResult<ActionPage> {
    list_in(core, filter, None).await
}

/// Like [`list`], restricted to entries of the subscriptions `only` (when given).
pub async fn list_in(
    core: &Core,
    filter: &ActionFilter,
    only: Option<&[i64]>,
) -> CoreResult<ActionPage> {
    query(core, filter, only, None).await
}

/// Like [`list`], without the entries about the panel's own backups (staff: see
/// [`super::access::panel_data`]) and without those about, or naming, what is `absent` for them.
pub async fn list_for_staff(
    core: &Core,
    filter: &ActionFilter,
    absent: &Absent,
) -> CoreResult<ActionPage> {
    query(core, filter, None, Some(absent)).await
}

async fn query(
    core: &Core,
    filter: &ActionFilter,
    only: Option<&[i64]>,
    staff: Option<&Absent>,
) -> CoreResult<ActionPage> {
    let limit = filter.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let mut q: QueryBuilder<Postgres> = QueryBuilder::new(
        "SELECT id, at, actor_kind, actor_label, action, target_type, target_id, target_label,
                subscription_id, result, error, detail, host(ip) AS ip
         FROM action_log WHERE true",
    );
    if staff.is_some() || only.is_some() {
        q.push(" AND NOT (detail @> '{\"admin_only_action\":true}'::jsonb)");
    }
    if let Some(absent) = staff {
        // `backup.panel` (the snapshot itself) carries no subscription.
        q.push(" AND subscription_id IS DISTINCT FROM ")
            .push_bind(super::access::PANEL_SUBSCRIPTION)
            .push(" AND action <> 'backup.panel'");
        if !absent.projects.is_empty() {
            q.push(" AND (subscription_id IS NULL OR NOT subscription_id = ANY(")
                .push_bind(absent.projects.clone())
                .push("))");
        }
        // A success on a record that has no subscription on its entry. A failed attempt on its
        // id stays: it reads like one on a missing id, which is what its maker was told.
        if !absent.records.is_empty() {
            q.push(" AND NOT (result = 'ok' AND COALESCE(target_type || ':' || target_id = ANY(")
                .push_bind(absent.records.clone())
                .push("), false))");
        }
        // Free text naming it: the label, who did it, the error and every value of the detail.
        if let Some(pattern) = absent.pattern() {
            q.push(" AND NOT (concat_ws(' ', target_label, actor_label, error) ~* ")
                .push_bind(pattern.clone())
                .push(
                    " OR EXISTS (SELECT 1 FROM jsonb_path_query(detail, 'strict $.** ? (@.type() == \"string\")') AS v
                      WHERE v #>> '{}' ~* ",
                )
                .push_bind(pattern)
                .push("))");
        }
    }
    if let Some(ids) = only {
        q.push(" AND subscription_id = ANY(")
            .push_bind(ids.to_vec())
            .push(")");
    }
    if let Some(id) = filter.subscription_id {
        q.push(" AND subscription_id = ").push_bind(id);
    }
    if let Some(id) = filter.customer_id {
        q.push(" AND ((target_type = 'customer' AND target_id = ")
            .push_bind(id.to_string())
            .push(") OR subscription_id IN (SELECT id FROM subscriptions WHERE customer_id = ")
            .push_bind(id)
            .push("))");
    }
    if let Some(actor) = filter
        .actor
        .as_deref()
        .map(str::trim)
        .filter(|a| !a.is_empty())
    {
        q.push(" AND (actor_kind = ")
            .push_bind(actor.to_string())
            .push(" OR actor_label = ")
            .push_bind(actor.to_string())
            .push(")");
    }
    if let Some(action) = filter
        .action
        .as_deref()
        .map(str::trim)
        .filter(|a| !a.is_empty())
    {
        match action.strip_suffix('*') {
            Some(prefix) => q
                .push(" AND starts_with(action, ")
                .push_bind(prefix.to_string())
                .push(")"),
            None => q.push(" AND action = ").push_bind(action.to_string()),
        };
    }
    if let Some(before) = filter.before {
        q.push(" AND id < ").push_bind(before);
    }
    q.push(" ORDER BY id DESC LIMIT ").push_bind(limit + 1);
    let mut items = q
        .build_query_as::<ActionEntry>()
        .fetch_all(&core.db)
        .await?;
    let next_before = if items.len() as i64 > limit {
        items.truncate(limit as usize);
        items.last().map(|e| e.id)
    } else {
        None
    };
    Ok(ActionPage { items, next_before })
}
