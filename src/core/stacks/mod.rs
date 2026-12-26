//! Compose stacks of a subscription (`compose_stacks`, `compose_routes`): a compose file (pasted,
//! or a file in the live release of one of the subscription's git-deployed sites) translated to a
//! Podman pod with one unit per service, run as the subscription user (`hosting::compose`).
//! Domains are routed to a service port by nginx. Server effects go through `core.host().stack_*`
//! (helper area `stacks`).

mod links;
mod manage;

pub(crate) use links::service_envs;
pub use manage::{
    NewStack, StackChange, StackExpose, StackSource, create, down, expose, pull, rebuild, remove,
    restart, unexpose, up, update,
};

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::PgConnection;

use super::{
    Actor, Core, CoreError, CoreResult,
    actions::Entry,
    apps::EnvVar,
    blocking,
    slice::{self, Owner},
};
use crate::hosting::{
    compose::{
        self as cp, Publish,
        parse::{Input, ServiceInfo, Translated},
        units::{Images, InstallReport, Run, StackStatus},
    },
    container::tier::{self, Tier},
    runtime::{AppStatus, upstream},
};

/// Stored stack.
#[derive(Debug, Clone, sqlx::FromRow)]
pub(crate) struct Row {
    pub id: i64,
    pub subscription_id: i64,
    pub name: String,
    pub source: String,
    pub yaml: String,
    pub domain_id: Option<i64>,
    pub file: String,
    pub env: Value,
    pub running: bool,
    pub redeploy_on_deploy: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Row {
    fn env(&self) -> Vec<EnvVar> {
        let mut stored = self.env.clone();
        super::crypto::open_env(&mut stored);
        serde_json::from_value(stored).unwrap_or_default()
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub(crate) struct RouteRow {
    pub domain_id: i64,
    pub domain: String,
    /// `/` (the whole domain) or a prefix like `/api/`.
    pub path: String,
    pub strip_prefix: bool,
    pub service: String,
    pub container_port: i32,
    pub port: i32,
}

/// The git-deployed site whose live release holds the compose file.
#[derive(Debug, Clone, Serialize)]
pub struct SiteRef {
    pub domain_id: i64,
    pub domain: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ServiceView {
    #[serde(flatten)]
    pub info: ServiceInfo,
    /// Live state of the service's unit (`live: false` without systemd).
    pub status: Option<super::apps::AppStatus>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RouteView {
    pub domain_id: i64,
    pub domain: String,
    /// `/` (the whole domain) or a path prefix like `/api/` (longest prefix wins).
    pub path: String,
    /// Drop the prefix before proxying (`/api/users` reaches the service as `/users`).
    pub strip_prefix: bool,
    pub service: String,
    pub container_port: i32,
    /// Host port of the pool that nginx proxies to.
    pub port: i32,
    pub upstream: String,
}

#[derive(Debug, Serialize)]
pub struct StackView {
    pub id: i64,
    pub subscription_id: i64,
    pub name: String,
    /// `raw` (pasted) or `git` (a file of a site's live release).
    pub source: String,
    pub site: Option<SiteRef>,
    /// Path of the compose file in the site's release (source `git`).
    pub file: String,
    /// The pasted compose file (source `raw`).
    pub yaml: Option<String>,
    /// Interpolation variables; secret values are `null`.
    pub env: Vec<EnvVar>,
    /// Desired state (up/down); a suspended subscription's stacks are stopped regardless.
    pub running: bool,
    pub redeploy_on_deploy: bool,
    /// Folder of the stack under the home (named volumes in `<folder>/volumes/<name>`).
    pub folder: String,
    pub services: Vec<ServiceView>,
    pub routes: Vec<RouteView>,
    /// Ignored keys, unset variables, skipped services.
    pub warnings: Vec<String>,
    /// Set when the compose file cannot be read or translated right now.
    pub error: Option<String>,
    /// State of the pod unit (the stack's network).
    pub pod: Option<super::apps::AppStatus>,
    /// Podman is installed on the server.
    pub containers_available: bool,
    /// The container tier the stack needs (`None` while it cannot be translated).
    pub tier: Option<Tier>,
    /// Rootful Podman (`x-metrial: {rootful: true}`, trusted only).
    pub rootful: bool,
    /// The subscription's container tier (the ceiling).
    pub container_tier: Tier,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Result of [`check`]: what a compose file would run, without saving anything.
#[derive(Debug, Serialize)]
pub struct StackCheck {
    pub services: Vec<ServiceInfo>,
    pub warnings: Vec<String>,
    /// The container tier the file needs (at most the subscription's, else it is refused).
    pub tier: Tier,
    /// The subscription's container tier.
    pub container_tier: Tier,
}

#[derive(Debug, Serialize)]
pub struct StackLogs {
    pub stack: String,
    pub service: Option<String>,
    pub lines: Vec<String>,
}

pub fn available() -> bool {
    super::apps::containers_available()
}

macro_rules! select {
    () => {
        "SELECT id, subscription_id, name, source, yaml, domain_id, file, env, running,
                redeploy_on_deploy, created_at, updated_at FROM compose_stacks"
    };
}

pub(crate) async fn row(conn: &mut PgConnection, id: i64) -> CoreResult<Row> {
    sqlx::query_as::<_, Row>(concat!(select!(), " WHERE id = $1"))
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or_else(|| CoreError::not_found("stack"))
}

async fn rows_of(conn: &mut PgConnection, subscription_id: i64) -> CoreResult<Vec<Row>> {
    Ok(sqlx::query_as::<_, Row>(concat!(
        select!(),
        " WHERE subscription_id = $1 ORDER BY name"
    ))
    .bind(subscription_id)
    .fetch_all(conn)
    .await?)
}

pub(crate) async fn routes_of(conn: &mut PgConnection, stack_id: i64) -> CoreResult<Vec<RouteRow>> {
    Ok(sqlx::query_as::<_, RouteRow>(
        "SELECT r.domain_id, d.name AS domain, r.path, r.strip_prefix, r.service,
                r.container_port, r.port
         FROM compose_routes r JOIN domains d ON d.id = r.domain_id
         WHERE r.stack_id = $1 ORDER BY d.name, r.path",
    )
    .bind(stack_id)
    .fetch_all(conn)
    .await?)
}

/// `42` or `<subscription domain>/<name>`.
pub async fn resolve(core: &Core, key: &str) -> CoreResult<i64> {
    let key = key.trim();
    if let Some(id) = super::as_id(key) {
        return Ok(id);
    }
    let (sub, name) = key
        .rsplit_once('/')
        .ok_or_else(|| CoreError::invalid("a stack is its id or <subscription>/<name>"))?;
    let sub = super::subscriptions::resolve(core, sub).await?;
    sqlx::query_scalar("SELECT id FROM compose_stacks WHERE subscription_id = $1 AND name = $2")
        .bind(sub)
        .bind(name.trim())
        .fetch_optional(&core.db)
        .await?
        .ok_or_else(|| CoreError::not_found("stack"))
}

/// The subscription of a stack (for access checks).
pub async fn subscription_of(core: &Core, id: i64) -> CoreResult<i64> {
    sqlx::query_scalar("SELECT subscription_id FROM compose_stacks WHERE id = $1")
        .bind(id)
        .fetch_optional(&core.db)
        .await?
        .ok_or_else(|| CoreError::not_found("stack"))
}

/// The owner without locking it (reads).
async fn owner(conn: &mut PgConnection, subscription_id: i64) -> CoreResult<Owner> {
    slice::lock(conn, subscription_id).await
}

/// Where the compose file comes from (resolved from a row or a change).
#[derive(Debug, Clone)]
pub(crate) enum Origin {
    Raw(String),
    /// Site (domain id, name, docroot relative to the home) and file in its release.
    Git {
        domain_id: i64,
        domain: String,
        docroot: String,
        file: String,
    },
}

/// The compose file path inside a release: relative, plain characters, no `..`.
pub(crate) fn valid_file(raw: &str) -> CoreResult<String> {
    let f = raw.trim().trim_start_matches("./").trim_matches('/');
    let ok = !f.is_empty()
        && f.len() <= 255
        && f.chars()
            .all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c))
        && f.split('/').all(|p| !p.is_empty() && p != "." && p != "..");
    if !ok {
        return Err(CoreError::invalid(
            "the compose file path must be relative to the site's release (compose.yaml, deploy/compose.yaml)",
        ));
    }
    Ok(f.to_string())
}

/// A git source site of the subscription: (name, docroot relative to the home).
pub(crate) async fn source_site(
    conn: &mut PgConnection,
    subscription_id: i64,
    domain_id: i64,
) -> CoreResult<(String, String)> {
    let (name, docroot, kind): (String, Option<String>, String) = sqlx::query_as(
        "SELECT name, docroot, kind FROM domains WHERE id = $1 AND subscription_id = $2",
    )
    .bind(domain_id)
    .bind(subscription_id)
    .fetch_optional(conn)
    .await?
    .ok_or_else(|| CoreError::not_found("domain"))?;
    if kind == "redirect" {
        return Err(CoreError::invalid("a redirect has no files"));
    }
    Ok((name, docroot.unwrap_or_else(|| "httpdocs".into())))
}

async fn origin(conn: &mut PgConnection, r: &Row) -> CoreResult<Origin> {
    if r.source == "raw" {
        return Ok(Origin::Raw(r.yaml.clone()));
    }
    let domain_id = r
        .domain_id
        .ok_or_else(|| CoreError::conflict("the stack's source site was removed; set a new one"))?;
    let (domain, docroot) = source_site(conn, r.subscription_id, domain_id).await?;
    Ok(Origin::Git {
        domain_id,
        domain,
        docroot,
        file: r.file.clone(),
    })
}

/// The compose text and its project folder (relative to the home).
async fn read_origin(
    core: &Core,
    subscription_id: i64,
    name: &str,
    o: &Origin,
) -> CoreResult<(String, PathBuf)> {
    match o {
        Origin::Raw(yaml) => Ok((yaml.clone(), cp::stack_dir(name))),
        Origin::Git {
            docroot,
            file,
            domain,
            ..
        } => {
            let path = format!("{docroot}/{file}");
            let text = super::files::read_text(core, subscription_id, &path)
                .await
                .map_err(|e| match e {
                    CoreError::NotFound(_) => CoreError::invalid(format!(
                        "{file} is not in the live release of {domain} (deploy the site first)"
                    )),
                    other => other,
                })?
                .text;
            let dir = Path::new(&path)
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default();
            Ok((text, dir))
        }
    }
}

/// Interpolation variables: the subscription's shared environment, then the stack's own.
fn vars(owner: &Owner, env: &[EnvVar]) -> BTreeMap<String, String> {
    let own: BTreeMap<String, String> = env
        .iter()
        .map(|v| (v.key.clone(), v.value.clone().unwrap_or_default()))
        .collect();
    super::git::merge_app_env(&owner.shared_env, own)
}

pub(crate) struct Translation {
    pub t: Translated,
}

/// Translates a compose file for a stack (no DB writes). Refusals answer `Invalid`; a stack
/// that needs `trusted` on a server without the opt-in answers `Conflict`.
pub(crate) async fn translate(
    core: &Core,
    owner: &Owner,
    id: i64,
    name: &str,
    origin: &Origin,
    env: &[EnvVar],
    routes: &[RouteRow],
) -> CoreResult<Translation> {
    let t = translate_raw(core, owner, id, name, origin, env, routes).await?;
    if t.t.wire.tier == Tier::Trusted && !tier::trusted_enabled() {
        return Err(CoreError::conflict(super::apps::TRUSTED_OFF));
    }
    Ok(t)
}

/// The tier each stack of the subscription needs (stacks whose file cannot be read or
/// translated right now are left out).
pub(crate) async fn tier_needs(
    core: &Core,
    conn: &mut PgConnection,
    owner: &Owner,
) -> CoreResult<Vec<(String, Tier)>> {
    let mut top = owner.clone();
    top.customer_id = None;
    top.container_tier = Tier::Trusted.as_str().into();
    let mut out = Vec::new();
    for r in rows_of(conn, owner.id).await? {
        let Ok(o) = origin(conn, &r).await else {
            continue;
        };
        let routes = routes_of(conn, r.id).await?;
        if let Ok(t) = translate_raw(core, &top, r.id, &r.name, &o, &r.env(), &routes).await {
            out.push((r.name.clone(), t.t.wire.tier));
        }
    }
    Ok(out)
}

async fn translate_raw(
    core: &Core,
    owner: &Owner,
    id: i64,
    name: &str,
    origin: &Origin,
    env: &[EnvVar],
    routes: &[RouteRow],
) -> CoreResult<Translation> {
    let (yaml, project) = read_origin(core, owner.id, name, origin).await?;
    let vars = vars(owner, env);
    let home = core.hosting.vhosts_root.join(&owner.domain);
    let home = std::path::absolute(&home).unwrap_or(home);
    // Routes to the same container port share one published host port.
    let mut publish: Vec<Publish> = Vec::new();
    for r in routes {
        if !publish.iter().any(|p| p.host_port == r.port as u16) {
            publish.push(Publish {
                host_port: r.port as u16,
                container_port: r.container_port as u16,
            });
        }
    }
    let t = cp::parse::translate(&Input {
        id,
        name,
        main: &owner.domain,
        user: &owner.sys_user,
        home: &home,
        project: &project,
        yaml: &yaml,
        vars: &vars,
        publish,
        ceiling: owner.tier(),
        plan: owner.limits(),
    })
    .map_err(CoreError::invalid)?;
    for r in routes {
        if t.wire.service(&r.service).is_none() {
            return Err(CoreError::invalid(format!(
                "{} is routed to service {}, which is no longer in the compose file (unexpose it first)",
                r.domain, r.service
            )));
        }
    }
    Ok(Translation { t })
}

/// Writes the units and builds/starts through the helper. A failed build is a `Conflict`
/// carrying the build log's tail.
pub(crate) async fn install(
    core: &Core,
    owner: &Owner,
    wire: cp::StackWire,
    images: Images,
    run: Run,
) -> CoreResult<()> {
    if !available() {
        return Err(CoreError::conflict(
            "containers are not enabled on this server (run the installer again with --containers)",
        ));
    }
    slice::ensure(core, owner).await?;
    let hosting = core.host();
    let report: InstallReport = blocking("installing the stack failed", move || {
        hosting.stack_install(wire, images, run)
    })
    .await
    .map_err(|e| match e {
        CoreError::Internal(m) if m.contains("invalid") => CoreError::invalid(m),
        other => other,
    })?;
    match report.build_failed {
        None => Ok(()),
        Some(tail) => Err(CoreError::conflict(format!(
            "an image of the stack could not be built or pulled:\n{}",
            tail.join("\n")
        ))),
    }
}

fn status_view(s: AppStatus, live: bool) -> super::apps::AppStatus {
    super::apps::AppStatus {
        installed: s.installed,
        state: if live {
            s.active_state
        } else {
            "unknown".into()
        },
        sub_state: s.sub_state,
        pid: s.pid,
        memory_bytes: s.memory_bytes,
        uptime_secs: s.uptime_secs,
        restarts: s.restarts,
        live,
        unit: None,
    }
}

async fn view(core: &Core, conn: &mut PgConnection, r: Row) -> CoreResult<StackView> {
    let owner = owner(conn, r.subscription_id).await?;
    let routes = routes_of(conn, r.id).await?;
    let env = r.env();
    let site = match r.domain_id {
        Some(id) => sqlx::query_scalar::<_, String>("SELECT name FROM domains WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?
            .map(|domain| SiteRef {
                domain_id: id,
                domain,
            }),
        None => None,
    };
    let translated = match origin(conn, &r).await {
        Ok(o) => translate(core, &owner, r.id, &r.name, &o, &env, &routes).await,
        Err(e) => Err(e),
    };
    let (infos, warnings, error, tier, rootful) = match translated {
        Ok(x) => (
            x.t.services,
            x.t.warnings,
            None,
            Some(x.t.wire.tier),
            x.t.wire.rootful,
        ),
        Err(e) => (Vec::new(), Vec::new(), Some(e.to_string()), None, false),
    };
    let names: Vec<String> = infos.iter().map(|s| s.name.clone()).collect();
    let (hosting, live, id) = (core.host(), core.systemd.enabled, r.id);
    let status: StackStatus = blocking("reading the stack status failed", move || {
        hosting.stack_status(id, names)
    })
    .await?;
    let services = infos
        .into_iter()
        .zip(status.services)
        .map(|(info, s)| ServiceView {
            info,
            status: Some(status_view(s, live)),
        })
        .collect();
    Ok(StackView {
        id: r.id,
        subscription_id: r.subscription_id,
        folder: cp::stack_dir(&r.name).to_string_lossy().into_owned(),
        file: r.file.clone(),
        yaml: (r.source == "raw").then(|| r.yaml.clone()),
        env: env
            .iter()
            .map(|v| EnvVar {
                key: v.key.clone(),
                value: if v.secret { None } else { v.value.clone() },
                secret: v.secret,
            })
            .collect(),
        name: r.name,
        source: r.source,
        site,
        running: r.running,
        redeploy_on_deploy: r.redeploy_on_deploy,
        services,
        routes: routes
            .into_iter()
            .map(|x| RouteView {
                upstream: upstream(x.port as u16),
                domain_id: x.domain_id,
                domain: x.domain,
                path: x.path,
                strip_prefix: x.strip_prefix,
                service: x.service,
                container_port: x.container_port,
                port: x.port,
            })
            .collect(),
        warnings,
        error,
        pod: Some(status_view(status.pod, live)),
        containers_available: available(),
        tier,
        rootful,
        container_tier: owner.tier(),
        created_at: r.created_at,
        updated_at: r.updated_at,
    })
}

/// Stacks of a subscription with their services, routes and live status.
pub async fn list(core: &Core, subscription_id: i64) -> CoreResult<Vec<StackView>> {
    let mut tx = core.db.begin().await?;
    owner(&mut tx, subscription_id).await?;
    let rows = rows_of(&mut tx, subscription_id).await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        out.push(view(core, &mut tx, r).await?);
    }
    tx.rollback().await?;
    Ok(out)
}

pub async fn get(core: &Core, id: i64) -> CoreResult<StackView> {
    let mut tx = core.db.begin().await?;
    let r = row(&mut tx, id).await?;
    let v = view(core, &mut tx, r).await?;
    tx.rollback().await?;
    Ok(v)
}

/// What a compose file would run (services, warnings) without saving: the same translation and
/// refusals as create.
pub async fn check(core: &Core, subscription_id: i64, src: StackSource) -> CoreResult<StackCheck> {
    let mut tx = core.db.begin().await?;
    let owner = owner(&mut tx, subscription_id).await?;
    let name = src.name.clone().unwrap_or_else(|| "stack".into());
    if !cp::valid_stack_name(&name) {
        return Err(CoreError::invalid(manage::NAME_RULE));
    }
    let origin = manage::origin_of(&mut tx, subscription_id, &src).await?;
    let env = manage::env_input(src.env.clone().unwrap_or_default(), &[])?;
    tx.rollback().await?;
    let t = translate(core, &owner, 1, &name, &origin, &env, &[])
        .await?
        .t;
    Ok(StackCheck {
        services: t.services,
        warnings: t.warnings,
        tier: t.wire.tier,
        container_tier: owner.tier(),
    })
}

/// The last `lines` (default 200, max 1000) journal lines of one service or the whole stack
/// (pod, services, builds and pulls).
pub async fn logs(
    core: &Core,
    id: i64,
    service: Option<String>,
    lines: Option<usize>,
) -> CoreResult<StackLogs> {
    let mut conn = core.db.acquire().await?;
    let r = row(&mut conn, id).await?;
    drop(conn);
    if let Some(s) = &service
        && !cp::valid_service_name(s)
    {
        return Err(CoreError::invalid(format!("{s} is not a service name")));
    }
    let n = lines.unwrap_or(200).clamp(1, 1000);
    let (hosting, svc) = (core.host(), service.clone());
    let lines = blocking("reading the stack log failed", move || {
        hosting.stack_logs(id, svc, n)
    })
    .await?;
    Ok(StackLogs {
        stack: r.name,
        service,
        lines,
    })
}

// --- Hooks: nginx, ports, the subscription lifecycle, deployments ---

/// Routes of stacks among the domains `names`: (domain, path, host port, strip prefix), `/`
/// before the path prefixes of a domain.
pub(crate) async fn proxied(
    conn: &mut PgConnection,
    names: &[String],
) -> CoreResult<Vec<(String, String, i32, bool)>> {
    Ok(sqlx::query_as::<_, (String, String, i32, bool)>(
        "SELECT d.name, r.path, r.port, r.strip_prefix
         FROM compose_routes r JOIN domains d ON d.id = r.domain_id
         WHERE d.name = ANY($1) ORDER BY d.name, r.path = '/' DESC, r.path",
    )
    .bind(names)
    .fetch_all(conn)
    .await?)
}

/// Whether a domain is routed to a stack (it cannot run its own app then).
pub(crate) async fn routed(conn: &mut PgConnection, domain_id: i64) -> CoreResult<Option<String>> {
    Ok(sqlx::query_scalar(
        "SELECT s.name FROM compose_routes r JOIN compose_stacks s ON s.id = r.stack_id
         WHERE r.domain_id = $1 LIMIT 1",
    )
    .bind(domain_id)
    .fetch_optional(conn)
    .await?)
}

/// Units of a stack from its stored state (for sync and redeploys).
async fn wire_of(
    core: &Core,
    conn: &mut PgConnection,
    owner: &Owner,
    r: &Row,
) -> CoreResult<cp::StackWire> {
    let routes = routes_of(conn, r.id).await?;
    let o = origin(conn, r).await?;
    Ok(translate(core, owner, r.id, &r.name, &o, &r.env(), &routes)
        .await?
        .t
        .wire)
}

/// Suspend stops every stack; resume (or a shared-variable change) rewrites the units and starts
/// those that should run.
pub(crate) async fn sync(
    core: &Core,
    conn: &mut PgConnection,
    subscription_id: i64,
    status: &str,
) -> CoreResult<()> {
    let rows = rows_of(conn, subscription_id).await?;
    if rows.is_empty() {
        return Ok(());
    }
    let mut owner = slice::lock(conn, subscription_id).await?;
    owner.status = status.to_string();
    if !owner.active() {
        for r in &rows {
            let hosting = core.host();
            let id = r.id;
            let services = match wire_of(core, conn, &owner, r).await {
                Ok(w) => w.services.into_iter().map(|s| s.name).collect(),
                Err(_) => Vec::new(),
            };
            blocking("stopping the stack failed", move || {
                hosting.stack_running(id, services, false)
            })
            .await?;
        }
        return Ok(());
    }
    if !available() {
        eprintln!(
            "subscription {subscription_id}: containers are not enabled; stacks stay as they are"
        );
        return Ok(());
    }
    for r in rows.iter().filter(|r| r.running) {
        match wire_of(core, conn, &owner, r).await {
            Ok(w) => install(core, &owner, w, Images::Keep, Run::Restart).await?,
            Err(e) => eprintln!("stack {} ({}): not started: {e}", r.name, r.id),
        }
    }
    Ok(())
}

/// Stack ids of a subscription (teardown removes their units before the user goes).
pub(crate) async fn ids_of(conn: &mut PgConnection, subscription_id: i64) -> CoreResult<Vec<i64>> {
    Ok(
        sqlx::query_scalar("SELECT id FROM compose_stacks WHERE subscription_id = $1 ORDER BY id")
            .bind(subscription_id)
            .fetch_all(conn)
            .await?,
    )
}

/// Rootful stacks installed by an earlier version have root use paths of the home directly:
/// rewrites their units (`stack.harden`; nothing is started or stopped, a running service
/// changes over at its next start). Run when the panel starts.
pub async fn harden_rootful(core: &Core) {
    let rows: Vec<(i64, i64)> =
        match sqlx::query_as("SELECT id, subscription_id FROM compose_stacks ORDER BY id")
            .fetch_all(&core.db)
            .await
        {
            Ok(rows) => rows,
            Err(e) => {
                eprintln!("cannot list the stacks to check their units: {e}");
                return;
            }
        };
    for (id, subscription_id) in rows {
        let hosting = core.host();
        match blocking("reading the stack's units failed", move || {
            hosting.stack_unstaged(id)
        })
        .await
        {
            Ok(true) => {}
            Ok(false) => continue,
            Err(e) => {
                eprintln!("stack {id}: cannot check its units: {e}");
                continue;
            }
        }
        let mut log = Entry::new("stack.harden");
        log.set_target("stack", id);
        log.set_subscription(subscription_id);
        let result = harden(core, &mut log, id).await;
        if let Err(e) = log.finish(core, &Actor::System, result).await {
            eprintln!("stack {id}: its units were not updated, rebuild the stack: {e}");
        }
    }
}

async fn harden(core: &Core, log: &mut Entry, id: i64) -> CoreResult<()> {
    let mut tx = core.db.begin().await?;
    let r: Row = row(&mut tx, id).await?;
    let owner = slice::lock(&mut tx, r.subscription_id).await?;
    log.label(&r.name);
    let wire = wire_of(core, &mut tx, &owner, &r).await?;
    tx.commit().await?;
    let hosting = core.host();
    blocking("rewriting the stack's units failed", move || {
        hosting.stack_harden(wire)
    })
    .await
}

/// After a successful deployment or rollback of a site: rebuilds and restarts the running stacks
/// whose compose file lives in that site. Logged as `stack.rebuild` by the system.
pub(crate) async fn after_deploy(
    core: &Core,
    subscription_id: i64,
    domain_id: i64,
    deployment_id: i64,
) {
    let ids: Vec<i64> = match sqlx::query_scalar(
        "SELECT c.id FROM compose_stacks c JOIN subscriptions s ON s.id = c.subscription_id
         WHERE c.subscription_id = $1 AND c.domain_id = $2 AND c.source = 'git'
           AND c.running AND c.redeploy_on_deploy AND s.status = 'active'
         ORDER BY c.id",
    )
    .bind(subscription_id)
    .bind(domain_id)
    .fetch_all(&core.db)
    .await
    {
        Ok(ids) => ids,
        Err(e) => {
            eprintln!("deployment {deployment_id}: cannot find stacks to redeploy: {e}");
            return;
        }
    };
    for id in ids {
        let mut log = Entry::new("stack.rebuild");
        log.set_target("stack", id);
        log.set_subscription(subscription_id);
        log.detail("deployment_id", deployment_id);
        let result = manage::control(core, &mut log, id, manage::Verb::Rebuild).await;
        if let Err(e) = log.finish(core, &Actor::System, result).await {
            eprintln!("deployment {deployment_id}: redeploying stack {id} failed: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compose_file_paths() {
        assert_eq!(valid_file("./compose.yaml").unwrap(), "compose.yaml");
        assert_eq!(
            valid_file("deploy/compose.prod.yaml").unwrap(),
            "deploy/compose.prod.yaml"
        );
        for bad in ["", "../x.yaml", "a/../b.yaml", "/", "a b.yaml", "a/./b"] {
            assert!(valid_file(bad).is_err(), "{bad}");
        }
    }
}
