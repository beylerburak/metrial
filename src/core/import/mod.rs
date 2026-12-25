//! Importer: take subscriptions over from another hosting panel (Plesk now, cPanel later).
//!
//! Flow: **connect** a source (SSH host + a key pair the panel generates; the admin adds the
//! public key to the source's `authorized_keys`), **discover** its subscriptions, **plan** one
//! (what will be created, matched and copied; conflicts; what cannot move), **run** it as a
//! background job with steps that can be followed, cancelled and resumed. The source is only
//! ever read. Cutover (DNS) is not part of the import: the run ends with a checklist.
//! See `docs/import.md`.

mod approval;
pub use approval::is_changed;
pub(crate) mod cert;
#[cfg(test)]
pub(crate) mod guard_tests;
pub(crate) mod htaccess;
pub mod model;
mod php;
pub mod plan;
pub mod quota;
mod report;
mod rewrite;
mod runner;
pub mod sources;
pub mod ssh;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use model::SourceSubscription;
pub use plan::{ImportOptions, ImportPlan};
pub use runner::recover;
pub use sources::Kind;

use super::{Actor, Core, CoreError, CoreResult, access, actions::Entry, as_id, crypto};
use sources::AnySource;
use ssh::{Endpoint, Jump, Session};

/// A source server as the UI, CLI and MCP show it. The private key never leaves the panel.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct SourceView {
    pub id: i64,
    pub kind: String,
    pub name: String,
    pub host: String,
    pub port: i32,
    pub username: String,
    pub jump: Option<String>,
    /// Add this line to `~/.ssh/authorized_keys` of the user on the source.
    pub public_key: String,
    /// The host key is pinned (a connection succeeded once).
    pub pinned: bool,
    /// What the last successful check found (`Plesk 18.0.79.11`).
    pub server: Option<String>,
    pub checked_at: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
    pub discovered_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

macro_rules! source_select {
    ($tail:literal) => {
        concat!(
            "SELECT id, kind, name, host, port, username, jump, public_key,
                    known_hosts <> '' AS pinned, discovery->>'server' AS server, checked_at,
                    last_error, discovered_at, created_at
             FROM import_sources ",
            $tail
        )
    };
}

/// Connect (create or change) a source.
#[derive(Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectSource {
    /// `plesk` (default).
    #[serde(default)]
    pub kind: Option<String>,
    /// Default: the host.
    #[serde(default)]
    pub name: Option<String>,
    pub host: String,
    #[serde(default)]
    pub port: Option<u16>,
    /// Default `root`.
    #[serde(default)]
    pub username: Option<String>,
    /// `user@host[:port]` when the source is only reachable through a jump host.
    #[serde(default)]
    pub jump: Option<String>,
    /// Use this private key (OpenSSH/PEM, no passphrase) instead of generating one. Never
    /// logged or returned.
    #[serde(default)]
    pub private_key: Option<String>,
}

impl std::fmt::Debug for ConnectSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectSource")
            .field("host", &self.host)
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// The source plus the outcome of the connection check made right after saving.
#[derive(Debug, Serialize)]
pub struct Connected {
    #[serde(flatten)]
    pub source: SourceView,
    /// `true` when the panel could log in and recognised the panel on the source.
    pub reachable: bool,
}

pub async fn sources(core: &Core) -> CoreResult<Vec<SourceView>> {
    Ok(sqlx::query_as(source_select!("ORDER BY name"))
        .fetch_all(&core.db)
        .await?)
}

/// A source by id or name; `None` key = the only source.
pub async fn find_source(core: &Core, key: Option<&str>) -> CoreResult<SourceView> {
    let row: Option<SourceView> = match key.map(str::trim).filter(|k| !k.is_empty()) {
        Some(k) => match as_id(k) {
            Some(id) => {
                sqlx::query_as(source_select!("WHERE id = $1"))
                    .bind(id)
                    .fetch_optional(&core.db)
                    .await?
            }
            None => {
                sqlx::query_as(source_select!("WHERE name = $1"))
                    .bind(k)
                    .fetch_optional(&core.db)
                    .await?
            }
        },
        None => {
            let all = sources(core).await?;
            if all.len() > 1 {
                return Err(CoreError::invalid(
                    "there is more than one source: name one",
                ));
            }
            all.into_iter().next()
        }
    };
    row.ok_or_else(|| CoreError::not_found("import source"))
}

/// Everything needed to open a connection (with the decrypted key).
pub(crate) struct Credentials {
    pub kind: Kind,
    pub endpoint: Endpoint,
    pub private_key: String,
    pub known_hosts: String,
}

/// `kind, host, port, username, jump, private_key, known_hosts`.
type CredentialRow = (String, String, i32, String, Option<String>, String, String);

pub(crate) async fn credentials(core: &Core, id: i64) -> CoreResult<Credentials> {
    let row: Option<CredentialRow> = sqlx::query_as(
        "SELECT kind, host, port, username, jump, private_key, known_hosts FROM import_sources WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&core.db)
    .await?;
    let (kind, host, port, user, jump, key, known_hosts) =
        row.ok_or_else(|| CoreError::not_found("import source"))?;
    Ok(Credentials {
        kind: Kind::parse(&kind)?,
        endpoint: Endpoint {
            host,
            port: u16::try_from(port).map_err(|_| CoreError::invalid("port"))?,
            user,
            jump: jump.as_deref().map(Jump::parse).transpose()?,
        },
        private_key: crypto::decrypt(&key)?,
        known_hosts,
    })
}

impl Credentials {
    pub fn session(&self) -> CoreResult<Session> {
        Session::new(&self.endpoint, &self.private_key, &self.known_hosts)
    }

    pub fn source(&self) -> AnySource {
        AnySource::new(self.kind)
    }
}

/// Pins the host keys after the first successful connection.
async fn pin(core: &Core, id: i64, session: &Session) -> CoreResult<()> {
    if session.first_use() {
        let known = session.known_hosts();
        if !known.trim().is_empty() {
            sqlx::query(
                "UPDATE import_sources SET known_hosts = $2 WHERE id = $1 AND known_hosts = ''",
            )
            .bind(id)
            .bind(known)
            .execute(&core.db)
            .await?;
        }
    }
    Ok(())
}

/// Creates or changes a source and checks the connection. A failed check still saves the
/// source (the admin has to add the public key first); `reachable` tells which.
pub async fn connect(core: &Core, actor: &Actor, input: ConnectSource) -> CoreResult<Connected> {
    access::require_admin(actor)?;
    let mut log = Entry::new("import.connect");
    log.label(input.host.trim());
    log.detail("own_key", input.private_key.is_some());
    let result = save_source(core, &mut log, input).await;
    let saved = log.finish(core, actor, result).await?;
    let reachable = check(core, saved).await.is_ok();
    Ok(Connected {
        source: find_source(core, Some(&saved.to_string())).await?,
        reachable,
    })
}

async fn save_source(core: &Core, log: &mut Entry, input: ConnectSource) -> CoreResult<i64> {
    let kind = Kind::parse(input.kind.as_deref().unwrap_or("plesk"))?;
    let host = input.host.trim().to_lowercase();
    let endpoint = Endpoint {
        host: host.clone(),
        port: input.port.unwrap_or(22),
        user: input
            .username
            .as_deref()
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .unwrap_or("root")
            .to_string(),
        jump: input
            .jump
            .as_deref()
            .map(str::trim)
            .filter(|j| !j.is_empty())
            .map(Jump::parse)
            .transpose()?,
    };
    endpoint.validate()?;
    let name = input
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(&host)
        .to_string();
    if name.chars().count() > 100 || name.chars().any(char::is_control) {
        return Err(CoreError::invalid("name: at most 100 characters"));
    }
    let key = match &input.private_key {
        Some(k) if !k.trim().is_empty() => Some(ssh::import_key(k).await?),
        _ => None,
    };
    let existing: Option<(i64, String, i32, String, Option<String>)> =
        sqlx::query_as("SELECT id, host, port, username, jump FROM import_sources WHERE name = $1")
            .bind(&name)
            .fetch_optional(&core.db)
            .await?;
    let jump = endpoint.jump.as_ref().map(ToString::to_string);
    let id = match existing {
        Some((id, old_host, old_port, old_user, old_jump)) => {
            // A different server (or route) means the pinned host key no longer applies.
            let moved = old_host != endpoint.host
                || old_port != i32::from(endpoint.port)
                || old_jump != jump
                || old_user != endpoint.user;
            sqlx::query(
                "UPDATE import_sources SET kind = $2, host = $3, port = $4, username = $5, jump = $6,
                     known_hosts = CASE WHEN $7 THEN '' ELSE known_hosts END,
                     private_key = COALESCE($8, private_key), public_key = COALESCE($9, public_key),
                     updated_at = now() WHERE id = $1",
            )
            .bind(id)
            .bind(kind.as_str())
            .bind(&endpoint.host)
            .bind(i32::from(endpoint.port))
            .bind(&endpoint.user)
            .bind(&jump)
            .bind(moved || key.is_some())
            .bind(key.as_ref().map(|k| crypto::encrypt(&k.private)).transpose()?)
            .bind(key.as_ref().map(|k| k.public.clone()))
            .execute(&core.db)
            .await?;
            log.detail("updated", true);
            id
        }
        None => {
            let key = match key {
                Some(k) => k,
                None => ssh::generate_key(&format!("metrial-import@{}", hostname())).await?,
            };
            sqlx::query_scalar(
                "INSERT INTO import_sources (kind, name, host, port, username, jump, private_key, public_key)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING id",
            )
            .bind(kind.as_str())
            .bind(&name)
            .bind(&endpoint.host)
            .bind(i32::from(endpoint.port))
            .bind(&endpoint.user)
            .bind(&jump)
            .bind(crypto::encrypt(&key.private)?)
            .bind(&key.public)
            .fetch_one(&core.db)
            .await?
        }
    };
    log.set_target("import_source", id);
    Ok(id)
}

fn hostname() -> String {
    std::fs::read_to_string("/etc/hostname")
        .ok()
        .map(|h| h.trim().to_string())
        .filter(|h| {
            !h.is_empty()
                && h.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
        })
        .unwrap_or_else(|| "panel".into())
}

/// Logs in, recognises the panel on the source, pins the host key and records the outcome.
async fn check(core: &Core, id: i64) -> CoreResult<String> {
    let creds = credentials(core, id).await?;
    let result = async {
        let session = creds.session()?;
        let server = creds.source().probe(&session).await?;
        pin(core, id, &session).await?;
        Ok::<_, CoreError>(server)
    }
    .await;
    match &result {
        Ok(server) => {
            sqlx::query(
                "UPDATE import_sources SET checked_at = now(), last_error = NULL,
                     discovery = jsonb_set(COALESCE(discovery, '{}'), '{server}', to_jsonb($2::text)) WHERE id = $1",
            )
            .bind(id)
            .bind(server)
            .execute(&core.db)
            .await?;
        }
        Err(e) => {
            sqlx::query(
                "UPDATE import_sources SET checked_at = now(), last_error = $2 WHERE id = $1",
            )
            .bind(id)
            .bind(e.to_string())
            .execute(&core.db)
            .await?;
        }
    }
    result
}

/// Checks the connection again (after the public key was added).
pub async fn test(core: &Core, actor: &Actor, id: i64) -> CoreResult<Connected> {
    access::require_admin(actor)?;
    let mut log = Entry::new("import.test");
    log.set_target("import_source", id);
    let result = check(core, id).await;
    let reachable = log.finish(core, actor, result).await.is_ok();
    Ok(Connected {
        source: find_source(core, Some(&id.to_string())).await?,
        reachable,
    })
}

/// Removes a source with its run history (not what the runs created). Refused while a run is
/// active.
pub async fn remove_source(core: &Core, actor: &Actor, id: i64) -> CoreResult<SourceView> {
    access::require_admin(actor)?;
    let mut log = Entry::new("import.remove");
    log.set_target("import_source", id);
    let result = async {
        let s = find_source(core, Some(&id.to_string())).await?;
        log.label(&s.name);
        let active: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM import_runs WHERE source_id = $1 AND status IN ('queued', 'running'))",
        )
        .bind(id)
        .fetch_one(&core.db)
        .await?;
        if active {
            return Err(CoreError::conflict("an import from this source is running: cancel it first"));
        }
        sqlx::query("DELETE FROM import_sources WHERE id = $1").bind(id).execute(&core.db).await?;
        Ok(s)
    }
    .await;
    log.finish(core, actor, result).await
}

/// A discovered subscription and whether it was imported already.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredSubscription {
    #[serde(flatten)]
    pub source: SourceSubscription,
    /// The latest run of this subscription.
    pub last_run: Option<RunRef>,
    /// A run finished: the subscription exists here.
    pub imported: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct RunRef {
    pub id: i64,
    pub status: String,
    pub subscription_id: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct Discovery {
    pub source_id: i64,
    pub server: Option<String>,
    pub discovered_at: Option<DateTime<Utc>>,
    pub subscriptions: Vec<DiscoveredSubscription>,
}

/// The last discovery, without asking the source.
pub async fn discovery(core: &Core, source_id: i64) -> CoreResult<Discovery> {
    let (value, at): (Option<Value>, Option<DateTime<Utc>>) =
        sqlx::query_as("SELECT discovery, discovered_at FROM import_sources WHERE id = $1")
            .bind(source_id)
            .fetch_optional(&core.db)
            .await?
            .ok_or_else(|| CoreError::not_found("import source"))?;
    let value = value.unwrap_or(Value::Null);
    let list: Vec<SourceSubscription> = value
        .get("subscriptions")
        .cloned()
        .map(serde_json::from_value)
        .transpose()
        .map_err(|e| CoreError::Internal(e.to_string()))?
        .unwrap_or_default();
    let runs: Vec<(String, i64, String, Option<i64>)> = sqlx::query_as(
        "SELECT DISTINCT ON (source_key) source_key, id, status, subscription_id FROM import_runs
         WHERE source_id = $1 ORDER BY source_key, id DESC",
    )
    .bind(source_id)
    .fetch_all(&core.db)
    .await?;
    let done: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT r.source_key FROM import_runs r JOIN subscriptions s ON s.id = r.subscription_id
         WHERE r.source_id = $1 AND r.status = 'done'",
    )
    .bind(source_id)
    .fetch_all(&core.db)
    .await?;
    Ok(Discovery {
        source_id,
        server: value
            .get("server")
            .and_then(Value::as_str)
            .map(str::to_string),
        discovered_at: at,
        subscriptions: list
            .into_iter()
            .map(|s| DiscoveredSubscription {
                last_run: runs.iter().find(|r| r.0 == s.key).map(|r| RunRef {
                    id: r.1,
                    status: r.2.clone(),
                    subscription_id: r.3,
                }),
                imported: done.contains(&s.key),
                source: s,
            })
            .collect(),
    })
}

/// Asks the source for its subscriptions and stores the list.
pub async fn discover(core: &Core, actor: &Actor, source_id: i64) -> CoreResult<Discovery> {
    access::require_admin(actor)?;
    let mut log = Entry::new("import.discover");
    log.set_target("import_source", source_id);
    let result = async {
        let creds = credentials(core, source_id).await?;
        let session = creds.session()?;
        let source = creds.source();
        let server = source.probe(&session).await?;
        pin(core, source_id, &session).await?;
        let list = source.discover(&session).await?;
        log.detail("subscriptions", list.len());
        sqlx::query(
            "UPDATE import_sources SET discovery = $2, discovered_at = now(), checked_at = now(),
                 last_error = NULL WHERE id = $1",
        )
        .bind(source_id)
        .bind(serde_json::json!({ "server": server, "subscriptions": list }))
        .execute(&core.db)
        .await?;
        Ok::<(), CoreError>(())
    }
    .await;
    if let Err(e) = &result {
        let _ = sqlx::query(
            "UPDATE import_sources SET last_error = $2, checked_at = now() WHERE id = $1",
        )
        .bind(source_id)
        .bind(e.to_string())
        .execute(&core.db)
        .await;
    }
    log.finish(core, actor, result).await?;
    discovery(core, source_id).await
}

/// The preview of one subscription of the source. Reads the source (no secrets) and the panel;
/// changes nothing. A start names its [`ImportPlan::digest`].
pub async fn plan(
    core: &Core,
    actor: &Actor,
    source_id: i64,
    key: &str,
    options: ImportOptions,
) -> CoreResult<ImportPlan> {
    access::require_admin(actor)?;
    let key = key.trim().trim_end_matches('.').to_lowercase();
    if !crate::hosting::valid_domain(&key) {
        return Err(CoreError::invalid("invalid domain"));
    }
    let creds = credentials(core, source_id).await?;
    let session = creds.session()?;
    let (inv, _) = creds.source().inventory(&session, &key, false).await?;
    pin(core, source_id, &session).await?;
    let snap = plan::snapshot(core, source_id, &inv).await?;
    let mut built = plan::build(source_id, &inv, &snap, options);
    // Said now, not halfway through the run: the server's own names are no one's domain.
    let names = std::iter::once((&inv.key, crate::hosting::apex::default_www(&inv.key)))
        .chain(inv.domains.iter().map(|d| (&d.name, false)));
    for (name, www) in names {
        if let Err(e) = super::domains::reservation::check_domain(core, name, www, false).await {
            built.conflicts.push(e.to_string());
            built.ready = false;
        }
    }
    built.digest = built.approval_digest();
    Ok(built)
}

/// A run in a list.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct RunSummary {
    pub id: i64,
    pub source_id: i64,
    pub source_key: String,
    pub status: String,
    pub cancel_requested: bool,
    pub customer_id: Option<i64>,
    pub subscription_id: Option<i64>,
    pub error: Option<String>,
    pub actor: String,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
    /// Steps done / all steps.
    pub steps_done: i64,
    pub steps_total: i64,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct StepView {
    pub position: i32,
    pub key: String,
    pub label: String,
    pub status: String,
    pub log: String,
    pub error: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
}

/// A run with its plan, steps and (at the end) the cutover checklist.
#[derive(Debug, Serialize)]
pub struct RunView {
    #[serde(flatten)]
    pub run: RunSummary,
    pub options: Value,
    pub plan: Value,
    pub steps: Vec<StepView>,
    pub report: Option<Value>,
}

macro_rules! run_select {
    ($tail:literal) => {
        concat!(
            "SELECT r.id, r.source_id, r.source_key, r.status, r.cancel_requested, r.customer_id,
                    r.subscription_id, r.error, r.actor, r.created_at, r.started_at, r.finished_at,
                    (SELECT count(*) FROM import_steps s WHERE s.run_id = r.id AND s.status IN ('done', 'skipped')) AS steps_done,
                    (SELECT count(*) FROM import_steps s WHERE s.run_id = r.id) AS steps_total
             FROM import_runs r ",
            $tail
        )
    };
}

pub async fn runs(core: &Core, source_id: Option<i64>) -> CoreResult<Vec<RunSummary>> {
    runner::reap(core).await?;
    Ok(sqlx::query_as(run_select!(
        "WHERE $1::BIGINT IS NULL OR r.source_id = $1 ORDER BY r.id DESC LIMIT 500"
    ))
    .bind(source_id)
    .fetch_all(&core.db)
    .await?)
}

pub async fn run(core: &Core, id: i64) -> CoreResult<RunView> {
    runner::reap(core).await?;
    let run: RunSummary = sqlx::query_as(run_select!("WHERE r.id = $1"))
        .bind(id)
        .fetch_optional(&core.db)
        .await?
        .ok_or_else(|| CoreError::not_found("import run"))?;
    let (options, plan, report): (Value, Value, Option<Value>) =
        sqlx::query_as("SELECT options, plan, report FROM import_runs WHERE id = $1")
            .bind(id)
            .fetch_one(&core.db)
            .await?;
    let steps = sqlx::query_as(
        "SELECT position, key, label, status, log, error, started_at, finished_at
         FROM import_steps WHERE run_id = $1 ORDER BY position",
    )
    .bind(id)
    .fetch_all(&core.db)
    .await?;
    Ok(RunView {
        run,
        options,
        plan,
        steps,
        report,
    })
}

/// Starts (queues) the import of one subscription from the preview whose
/// [`ImportPlan::digest`] is `approved`; refused without one. The plan is made again right now,
/// must be that one and free of conflicts. An earlier failed or cancelled run of the same
/// subscription is continued: what it created is reused.
pub async fn start_approved(
    core: &Core,
    actor: &Actor,
    source_id: i64,
    key: &str,
    options: ImportOptions,
    approved: Option<&str>,
) -> CoreResult<RunView> {
    access::require_admin(actor)?;
    let planned = approved_plan(core, actor, source_id, key, options, approved).await;
    queue(core, actor, key, planned).await
}

/// [`start_approved`] for several subscriptions (`(key, approved)`): every plan is made and
/// checked before the first run is queued, so that one run of the batch cannot change what
/// another's preview showed (a customer or plan they share). One result per wanted key.
pub async fn start_approved_many(
    core: &Core,
    actor: &Actor,
    source_id: i64,
    wanted: &[(String, Option<String>)],
    options: ImportOptions,
) -> CoreResult<Vec<CoreResult<RunView>>> {
    access::require_admin(actor)?;
    let mut planned = Vec::with_capacity(wanted.len());
    for (key, approved) in wanted {
        let approved = approved.as_deref();
        planned.push(approved_plan(core, actor, source_id, key, options.clone(), approved).await);
    }
    let mut out = Vec::with_capacity(wanted.len());
    for ((key, _), planned) in wanted.iter().zip(planned) {
        out.push(queue(core, actor, key, planned).await);
    }
    Ok(out)
}

/// The plan made now, when it is the approved one.
async fn approved_plan(
    core: &Core,
    actor: &Actor,
    source_id: i64,
    key: &str,
    options: ImportOptions,
    approved: Option<&str>,
) -> CoreResult<ImportPlan> {
    let digest = approval::required(approved)?;
    let built = plan(core, actor, source_id, key, options).await?;
    approval::check(&built, digest)?;
    Ok(built)
}

/// Queues the run of a plan that may start and logs the start (or why there is none).
async fn queue(
    core: &Core,
    actor: &Actor,
    key: &str,
    planned: CoreResult<ImportPlan>,
) -> CoreResult<RunView> {
    let mut log = Entry::new("import.start");
    log.label(key.trim());
    let result = async {
        let plan = planned?;
        if !plan.ready {
            return Err(CoreError::conflict(format!(
                "cannot import {}: {}",
                plan.key,
                plan.conflicts.join("; ")
            )));
        }
        let id = runner::create(core, actor, &plan).await?;
        log.set_target("import_run", id);
        if let Some(s) = plan.resume_subscription {
            log.set_subscription(s);
            log.detail("resume", true);
        }
        Ok(id)
    }
    .await;
    let id = log.finish(core, actor, result).await?;
    runner::spawn(core, actor.clone(), id);
    run(core, id).await
}

/// Continues a failed or cancelled run (a new run that reuses what the old one created).
pub async fn resume(core: &Core, actor: &Actor, run_id: i64) -> CoreResult<RunView> {
    let old = run(core, run_id).await?;
    if !matches!(old.run.status.as_str(), "failed" | "cancelled") {
        return Err(CoreError::conflict(
            "only a failed or cancelled run can be resumed",
        ));
    }
    let options: ImportOptions = serde_json::from_value(old.options).unwrap_or_default();
    // Continuing is continuing what was approved: from the same source data.
    let was = old.plan["source_digest"].as_str().map(str::to_string);
    access::require_admin(actor)?;
    let key = &old.run.source_key;
    let planned = plan(core, actor, old.run.source_id, key, options)
        .await
        .and_then(|plan| match was {
            Some(was) if was != plan.source_digest => Err(approval::changed(&plan.key)),
            _ => Ok(plan),
        });
    queue(core, actor, key, planned).await
}

/// Asks a queued or running run to stop. It stops after the current item (a transfer is
/// interrupted); what was created stays and a resume continues from there.
pub async fn cancel(core: &Core, actor: &Actor, run_id: i64) -> CoreResult<RunSummary> {
    access::require_admin(actor)?;
    let mut log = Entry::new("import.cancel");
    log.set_target("import_run", run_id);
    let result = async {
        let changed = sqlx::query(
            "UPDATE import_runs SET cancel_requested = true WHERE id = $1 AND status IN ('queued', 'running')",
        )
        .bind(run_id)
        .execute(&core.db)
        .await?
        .rows_affected();
        if changed == 0 {
            return Err(CoreError::conflict("the run is not running"));
        }
        let r: RunSummary = sqlx::query_as(run_select!("WHERE r.id = $1")).bind(run_id).fetch_one(&core.db).await?;
        log.label(&r.source_key);
        if let Some(s) = r.subscription_id {
            log.set_subscription(s);
        }
        Ok(r)
    }
    .await;
    log.finish(core, actor, result).await
}

/// Waits until the run is finished (CLI `--wait`); returns it.
pub async fn wait(core: &Core, run_id: i64) -> CoreResult<RunView> {
    loop {
        let r = run(core, run_id).await?;
        if !matches!(r.run.status.as_str(), "queued" | "running") {
            return Ok(r);
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
}
