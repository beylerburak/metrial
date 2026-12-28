//! Site runtimes: what each domain of a subscription runs. `static` serves files, `php` adds the
//! subscription's PHP-FPM pool, `node` runs a long-lived app as a panel-managed systemd service
//! (as the subscription user, in its slice) that nginx reverse-proxies to on a pooled port;
//! `container` does the same with a rootless Podman container (`container.rs`).
//! Without a stored row a domain runs `php` when the subscription has PHP, else `static`.

mod container;
mod env;
mod manage;
mod processes;

pub(crate) use container::TRUSTED_OFF;
pub use container::{ContainerChange, ContainerSettings, VolumeInput};
pub(crate) use env::EnvEdit;
pub use env::{EnvTarget, EnvValue, env_list, env_set, env_unset};
pub(crate) use manage::assign_port;
pub use manage::{RuntimeChange, restart, set, start, stop};
pub(crate) use processes::route_path;
pub use processes::{
    ProcessChange, ProcessView, Route, process_logs, process_remove, process_restart, process_set,
    process_start, process_stop, route_label,
};

/// Podman is installed on this server (container sites and compose stacks).
pub(crate) fn containers_available() -> bool {
    container::available()
}

use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgConnection;

use super::{
    Actor, Core, CoreError, CoreResult,
    actions::Entry,
    blocking,
    slice::{self, Owner},
};
use crate::hosting::{
    domains::{
        AppProxy, DomainConf, RouteProxy, SiteOptions,
        options::{AssetCache, Header, UrlMode},
    },
    runtime::{self as host},
    systemd::Limits,
};
use crate::privsep::ops::units::AppSpecWire;

pub const RUNTIMES: [&str; 4] = ["static", "php", "node", "container"];
pub const DEFAULT_COMMAND: &str = "npm start";

/// One environment variable. Secret values are write-only: views return them as `null`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvVar {
    pub key: String,
    /// `null` for a secret in a view; in a change, `null` keeps the stored value of that key.
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub secret: bool,
}

/// Stored variables with secret values decrypted.
fn open_env(mut stored: Value) -> Vec<EnvVar> {
    crate::core::crypto::open_env(&mut stored);
    serde_json::from_value(stored).unwrap_or_default()
}

fn seal_env(env: &[EnvVar]) -> CoreResult<Value> {
    let mut stored = serde_json::to_value(env).map_err(|e| CoreError::Internal(e.to_string()))?;
    crate::core::crypto::seal_env(&mut stored, false)?;
    Ok(stored)
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct Row {
    runtime: String,
    command: String,
    workdir: String,
    env: Value,
    port: Option<i32>,
    static_fallback: bool,
    restart_on_deploy: bool,
    running: bool,
    memory_mb: Option<i32>,
    updated_at: DateTime<Utc>,
    url_mode: String,
    headers: Value,
    asset_cache: String,
}

/// The domain a runtime belongs to.
#[derive(Debug, Clone, sqlx::FromRow)]
struct Site {
    id: i64,
    subscription_id: i64,
    name: String,
    /// What its units are named after (the name, unless the address was added later).
    key: String,
    kind: String,
    docroot: Option<String>,
    php_enabled: bool,
    sys_user: String,
    /// The subscription's effective container tier.
    container_tier: String,
}

impl Site {
    /// Document root relative to the subscription home.
    fn docroot_dir(&self) -> String {
        self.docroot.clone().unwrap_or_else(|| "httpdocs".into())
    }
}

/// Stored or default settings of one domain.
#[derive(Debug, Clone, PartialEq)]
struct Settings {
    runtime: String,
    command: String,
    workdir: String,
    env: Vec<EnvVar>,
    port: Option<i32>,
    static_fallback: bool,
    restart_on_deploy: bool,
    running: bool,
    /// node: per-site MemoryMax (MiB) of the app and of each extra process.
    memory_mb: Option<i32>,
    /// URL mode, response headers, asset cache.
    options: SiteOptions,
}

/// Serving options from their stored columns (unknown values fall back to the default).
fn stored_options(url_mode: &str, headers: Value, asset_cache: &str) -> SiteOptions {
    SiteOptions {
        url_mode: UrlMode::parse(url_mode).unwrap_or_default(),
        headers: serde_json::from_value(headers).unwrap_or_default(),
        asset_cache: AssetCache::parse(asset_cache).unwrap_or_default(),
    }
}

impl Settings {
    fn defaults(site: &Site) -> Self {
        Self {
            runtime: if site.php_enabled { "php" } else { "static" }.into(),
            command: DEFAULT_COMMAND.into(),
            workdir: site.docroot_dir(),
            env: vec![EnvVar {
                key: "NODE_ENV".into(),
                value: Some("production".into()),
                secret: false,
            }],
            port: None,
            static_fallback: false,
            restart_on_deploy: true,
            running: true,
            memory_mb: None,
            options: SiteOptions::default(),
        }
    }

    fn from_row(r: Row) -> Self {
        Self {
            options: stored_options(&r.url_mode, r.headers, &r.asset_cache),
            env: open_env(r.env),
            runtime: r.runtime,
            command: r.command,
            workdir: r.workdir,
            port: r.port,
            static_fallback: r.static_fallback,
            restart_on_deploy: r.restart_on_deploy,
            running: r.running,
            memory_mb: r.memory_mb,
        }
    }

    fn is_node(&self) -> bool {
        self.runtime == "node"
    }

    fn is_container(&self) -> bool {
        self.runtime == "container"
    }

    /// A long-running process behind nginx (node or container).
    fn is_app(&self) -> bool {
        self.is_node() || self.is_container()
    }

    fn env_map(&self) -> BTreeMap<String, String> {
        self.env
            .iter()
            .map(|v| (v.key.clone(), v.value.clone().unwrap_or_default()))
            .collect()
    }
}

/// Live state of an app service (systemd); without systemd only `installed` is known.
#[derive(Debug, Clone, Serialize)]
pub struct AppStatus {
    pub installed: bool,
    /// `active`, `inactive`, `activating`, `failed`, ...; `unknown` without systemd.
    pub state: String,
    pub sub_state: String,
    pub pid: Option<u32>,
    pub memory_bytes: Option<u64>,
    pub uptime_secs: Option<u64>,
    pub restarts: u32,
    /// Whether systemd was asked (false in dev mode).
    pub live: bool,
    /// The unit's name while it is still the former one.
    #[serde(skip)]
    pub(crate) unit: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct AppView {
    pub domain_id: i64,
    pub domain: String,
    pub subscription_id: i64,
    /// Domain kind (`main`, `domain`, `subdomain`, `alias`).
    pub kind: String,
    /// `static`, `php`, `node` or `container`.
    pub runtime: String,
    /// `false` while the domain runs the default (no stored runtime).
    pub configured: bool,
    pub command: String,
    /// Relative to the subscription home.
    pub workdir: String,
    /// Document root relative to the subscription home (a container's default build context).
    pub docroot: String,
    /// Secret values are `null`.
    pub env: Vec<EnvVar>,
    pub port: Option<i32>,
    /// `127.0.0.1:<port>` nginx proxies to (node only).
    pub upstream: Option<String>,
    pub static_fallback: bool,
    pub restart_on_deploy: bool,
    /// node: per-site memory limit in MiB (`MemoryMax` of the app and of each extra process).
    /// A container's limit is `container.memory_mb`.
    pub memory_mb: Option<i32>,
    /// Desired state (start/stop); a suspended subscription's apps are stopped regardless.
    pub running: bool,
    /// `files`, `clean_urls` or `spa` (static only).
    pub url_mode: String,
    /// Response headers added to every response (names from `header_names`).
    pub headers: Vec<Header>,
    /// `off` or `sensible`.
    pub asset_cache: String,
    /// Header names a site may set.
    pub header_names: Vec<&'static str>,
    /// PHP is on for the subscription (needed for runtime `php`).
    pub php_available: bool,
    /// Node and container only.
    pub status: Option<AppStatus>,
    /// Extra processes of the site (node only; kept but not run under another runtime).
    pub processes: Vec<ProcessView>,
    pub updated_at: Option<DateTime<Utc>>,
    /// Podman is installed on the server (runtime `container` can be chosen).
    pub containers_available: bool,
    /// The subscription's container tier (the ceiling for container settings).
    pub container_tier: crate::hosting::container::tier::Tier,
    /// Container settings: set while the runtime is `container` or once they were stored.
    pub container: Option<ContainerSettings>,
    /// The compose stack this domain is routed to (nginx proxies to it instead).
    pub stack: Option<StackRoute>,
}

/// A domain's route to a compose stack.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct StackRoute {
    #[serde(skip)]
    pub domain_id: i64,
    pub stack_id: i64,
    pub stack: String,
    pub service: String,
    pub container_port: i32,
    /// Path-prefix routes of the domain to other service ports (`/api/` -> api).
    pub paths: i64,
}

async fn stack_routes(
    conn: &mut PgConnection,
    ids: &[i64],
) -> CoreResult<HashMap<i64, StackRoute>> {
    let rows = sqlx::query_as::<_, StackRoute>(
        "SELECT r.domain_id, r.stack_id, s.name AS stack, r.service, r.container_port,
                (SELECT count(*) FROM compose_routes x
                 WHERE x.domain_id = r.domain_id AND x.path <> '/') AS paths
         FROM compose_routes r JOIN compose_stacks s ON s.id = r.stack_id
         WHERE r.domain_id = ANY($1) AND r.path = '/'",
    )
    .bind(ids)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().map(|r| (r.domain_id, r)).collect())
}

/// Lines of the app's journal, oldest first (empty without systemd).
#[derive(Debug, Serialize)]
pub struct AppLogs {
    pub domain: String,
    pub lines: Vec<String>,
}

fn mask(env: &[EnvVar]) -> Vec<EnvVar> {
    env.iter()
        .map(|v| EnvVar {
            key: v.key.clone(),
            value: if v.secret { None } else { v.value.clone() },
            secret: v.secret,
        })
        .collect()
}

macro_rules! site {
    () => {
        "SELECT d.id, d.subscription_id, d.name, COALESCE(d.site_key, d.name) AS key, d.kind,
                d.docroot, s.php_enabled, s.sys_user,
                CASE WHEN s.customer_id IS NOT NULL
                          AND COALESCE(s.container_tier, p.container_tier) = 'trusted'
                     THEN 'standard'
                     ELSE COALESCE(s.container_tier, p.container_tier) END AS container_tier
         FROM domains d JOIN subscriptions s ON s.id = d.subscription_id
         JOIN effective_limits p ON p.subscription_id = s.id"
    };
}

mod links;
pub(crate) use links::envs;

async fn site(conn: &mut PgConnection, domain_id: i64) -> CoreResult<Site> {
    sqlx::query_as::<_, Site>(concat!(site!(), " WHERE d.id = $1"))
        .bind(domain_id)
        .fetch_optional(conn)
        .await?
        .ok_or_else(|| CoreError::not_found("domain"))
}

async fn settings(conn: &mut PgConnection, site: &Site) -> CoreResult<(Settings, Option<Row>)> {
    let row = sqlx::query_as::<_, Row>("SELECT * FROM site_runtimes WHERE domain_id = $1")
        .bind(site.id)
        .fetch_optional(conn)
        .await?;
    Ok(match row {
        Some(r) => (Settings::from_row(r.clone()), Some(r)),
        None => (Settings::defaults(site), None),
    })
}

fn status_view(s: host::AppStatus, live: bool) -> AppStatus {
    AppStatus {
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
        unit: s.unit,
    }
}

/// Live status of units: (user, domain, process).
async fn statuses(
    core: &Core,
    units: Vec<(String, String, Option<String>)>,
) -> CoreResult<Vec<AppStatus>> {
    let (cfg, hosting) = (core.systemd.clone(), core.host());
    blocking("reading the app status failed", move || {
        units
            .iter()
            .map(|(user, d, p)| {
                hosting
                    .app_status(user, d, p.as_deref())
                    .map(|s| status_view(s, cfg.enabled))
            })
            .collect()
    })
    .await
}

type Item = (Site, Settings, Option<Row>, Vec<processes::Proc>);

async fn views(
    core: &Core,
    items: Vec<Item>,
    mut containers: HashMap<i64, ContainerSettings>,
    mut routes: HashMap<i64, StackRoute>,
) -> CoreResult<Vec<AppView>> {
    let available = container::available();
    let mut units = Vec::new();
    for (d, s, _, procs) in &items {
        if s.is_app() {
            units.push((d.sys_user.clone(), d.key.clone(), None));
        }
        // Extra processes run only under node.
        if s.is_node() {
            let (user, domain) = (&d.sys_user, &d.key);
            units.extend(
                procs
                    .iter()
                    .map(|p| (user.clone(), domain.clone(), Some(p.name.clone()))),
            );
        }
    }
    let mut live = statuses(core, units).await?.into_iter();
    Ok(items
        .into_iter()
        .map(|(d, s, row, procs)| {
            let status = if s.is_app() { live.next() } else { None };
            let processes = procs
                .iter()
                .map(|p| p.view(&d.key, if s.is_node() { live.next() } else { None }))
                .collect();
            AppView {
                stack: routes.remove(&d.id),
                domain_id: d.id,
                docroot: d.docroot_dir(),
                domain: d.name,
                subscription_id: d.subscription_id,
                kind: d.kind,
                status,
                processes,
                container: match containers.remove(&d.id) {
                    None if s.is_container() => Some(ContainerSettings::default()),
                    c => c,
                },
                containers_available: available,
                container_tier: crate::hosting::container::tier::Tier::parse(&d.container_tier)
                    .unwrap_or_default(),
                upstream: s
                    .port
                    .filter(|_| s.is_app())
                    .map(|p| host::upstream(p as u16)),
                configured: row.is_some(),
                updated_at: row.map(|r| r.updated_at),
                env: mask(&s.env),
                php_available: d.php_enabled,
                runtime: s.runtime,
                command: s.command,
                workdir: s.workdir,
                port: s.port,
                static_fallback: s.static_fallback,
                restart_on_deploy: s.restart_on_deploy,
                running: s.running,
                memory_mb: s.memory_mb,
                url_mode: s.options.url_mode.as_str().into(),
                asset_cache: s.options.asset_cache.as_str().into(),
                headers: s.options.headers,
                header_names: crate::hosting::domains::options::ALLOWED_HEADERS.to_vec(),
            }
        })
        .collect())
}

/// Runtimes of every domain of a subscription that serves files (redirects have none).
pub async fn list(core: &Core, subscription_id: i64) -> CoreResult<Vec<AppView>> {
    let mut conn = core.db.acquire().await?;
    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM subscriptions WHERE id = $1)")
            .bind(subscription_id)
            .fetch_one(&mut *conn)
            .await?;
    if !exists {
        return Err(CoreError::not_found("subscription"));
    }
    let sites = sqlx::query_as::<_, Site>(concat!(
        site!(),
        " WHERE d.subscription_id = $1 AND d.kind <> 'redirect' ORDER BY d.kind <> 'main', d.name"
    ))
    .bind(subscription_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut items = Vec::new();
    for d in sites {
        let (s, row) = settings(&mut conn, &d).await?;
        let procs = processes::load(&mut conn, d.id).await?;
        items.push((d, s, row, procs));
    }
    let ids: Vec<i64> = items.iter().map(|(d, _, _, _)| d.id).collect();
    let containers = container::load_many(&mut conn, &ids).await?;
    let routes = stack_routes(&mut conn, &ids).await?;
    drop(conn);
    views(core, items, containers, routes).await
}

/// The runtime of one domain.
pub async fn get(core: &Core, domain_id: i64) -> CoreResult<AppView> {
    let mut conn = core.db.acquire().await?;
    let d = site(&mut conn, domain_id).await?;
    if d.kind == "redirect" {
        return Err(CoreError::invalid("a redirect has no runtime"));
    }
    let (s, row) = settings(&mut conn, &d).await?;
    let procs = processes::load(&mut conn, d.id).await?;
    let containers = container::load_many(&mut conn, &[d.id]).await?;
    let routes = stack_routes(&mut conn, &[d.id]).await?;
    drop(conn);
    Ok(views(core, vec![(d, s, row, procs)], containers, routes)
        .await?
        .remove(0))
}

/// The last `lines` (default 200, max 1000) log lines of a domain's app (for a container also
/// its builds).
pub async fn logs(core: &Core, domain_id: i64, lines: Option<usize>) -> CoreResult<AppLogs> {
    let mut conn = core.db.acquire().await?;
    let d = site(&mut conn, domain_id).await?;
    let (s, _) = settings(&mut conn, &d).await?;
    drop(conn);
    let (hosting, name, user) = (core.host(), d.key.clone(), d.sys_user.clone());
    let n = lines.unwrap_or(200).clamp(1, 1000);
    let is_container = s.is_container();
    let lines = blocking("reading the app log failed", move || {
        if is_container {
            hosting.container_logs(&user, &name, n)
        } else {
            hosting.app_logs(&user, &name, None, n)
        }
    })
    .await?;
    Ok(AppLogs {
        domain: d.name,
        lines,
    })
}

/// The service description of a node runtime. Invalid values answer `Invalid`.
fn spec(owner: &Owner, domain: &str, s: &Settings) -> CoreResult<AppSpecWire> {
    let port = s
        .port
        .and_then(|p| u16::try_from(p).ok())
        .ok_or_else(|| CoreError::Internal(format!("{domain}: node runtime without a port")))?;
    let spec = AppSpecWire {
        main: owner.domain.clone(),
        domain: domain.to_string(),
        process: None,
        user: owner.sys_user.clone(),
        workdir: s.workdir.clone().into(),
        command: s.command.clone(),
        env: crate::core::git::merge_app_env(&owner.shared_env, s.env_map()),
        port: Some(port),
        limits: Limits {
            memory_mb: s.memory_mb.map(|m| m as u64),
            ..Limits::default()
        },
    };
    spec.validate()
        .map_err(|e| CoreError::invalid(e.to_string()))?;
    Ok(spec)
}

/// Writes the slice and the service; starts it when it should run, else stops it.
async fn install(core: &Core, owner: &Owner, spec: AppSpecWire, run: bool) -> CoreResult<()> {
    slice::ensure(core, owner).await?;
    let hosting = core.host();
    blocking("installing the app service failed", move || {
        let (user, domain) = (spec.user.clone(), spec.domain.clone());
        let process = spec.process.clone();
        hosting.app_install(spec, run)?;
        if !run {
            hosting.app_running(&user, &domain, process.as_deref(), false)?;
        }
        Ok(())
    })
    .await
}

/// Node runtimes of a subscription: (site key, settings, processes).
async fn node_apps(
    conn: &mut PgConnection,
    subscription_id: i64,
) -> CoreResult<Vec<(String, Settings, Vec<processes::Proc>)>> {
    let rows = sqlx::query_as::<
        _,
        (
            i64,
            String,
            Value,
            String,
            String,
            Option<i32>,
            bool,
            bool,
            bool,
            Option<i32>,
        ),
    >(
        "SELECT d.id, COALESCE(d.site_key, d.name), r.env, r.command, r.workdir, r.port, r.static_fallback,
                r.restart_on_deploy, r.running, r.memory_mb
         FROM site_runtimes r JOIN domains d ON d.id = r.domain_id
         WHERE d.subscription_id = $1 AND r.runtime = 'node' ORDER BY d.id",
    )
    .bind(subscription_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::new();
    for (
        id,
        name,
        env,
        command,
        workdir,
        port,
        static_fallback,
        restart_on_deploy,
        running,
        memory_mb,
    ) in rows
    {
        let procs = processes::load(conn, id).await?;
        let s = Settings {
            runtime: "node".into(),
            command,
            workdir,
            env: open_env(env),
            port,
            static_fallback,
            restart_on_deploy,
            running,
            memory_mb,
            // Not needed for the service.
            options: SiteOptions::default(),
        };
        out.push((name, s, procs));
    }
    Ok(out)
}

/// (domain, process name) of every extra process of the given node apps.
fn process_units(apps: &[(String, Settings, Vec<processes::Proc>)]) -> Vec<(String, String)> {
    apps.iter()
        .flat_map(|(d, _, procs)| procs.iter().map(move |p| (d.clone(), p.name.clone())))
        .collect()
}

/// Container runtimes of a subscription: (domain, settings, container settings).
async fn container_apps(
    conn: &mut PgConnection,
    subscription_id: i64,
) -> CoreResult<Vec<(Site, Settings, ContainerSettings)>> {
    let sites = sqlx::query_as::<_, Site>(concat!(
        site!(),
        " JOIN site_runtimes r ON r.domain_id = d.id
          WHERE d.subscription_id = $1 AND r.runtime = 'container' ORDER BY d.id"
    ))
    .bind(subscription_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::new();
    for d in sites {
        let (s, _) = settings(conn, &d).await?;
        let c = container::load(conn, d.id).await?.unwrap_or_default();
        out.push((d, s, c));
    }
    Ok(out)
}

// --- Hooks for domains (nginx), the subscription lifecycle and deployments ---

/// Applies the stored runtimes to vhost descriptions: `static` turns PHP off, `node` proxies;
/// the serving options (URL mode, headers, asset cache) come along.
pub(crate) async fn patch_confs(
    conn: &mut PgConnection,
    confs: &mut [DomainConf],
) -> CoreResult<()> {
    let names: Vec<String> = confs.iter().map(|c| c.name.clone()).collect();
    type PatchRow = (String, String, Option<i32>, bool, String, Value, String);
    let rows = sqlx::query_as::<_, PatchRow>(
        "SELECT d.name, r.runtime, r.port, r.static_fallback, r.url_mode, r.headers, r.asset_cache
         FROM site_runtimes r JOIN domains d ON d.id = r.domain_id WHERE d.name = ANY($1)",
    )
    .bind(&names)
    .fetch_all(&mut *conn)
    .await?;
    for (name, runtime, port, static_fallback, url_mode, headers, asset_cache) in rows {
        let Some(c) = confs.iter_mut().find(|c| c.name == name) else {
            continue;
        };
        c.site = stored_options(&url_mode, headers, &asset_cache);
        match (runtime.as_str(), port.and_then(|p| u16::try_from(p).ok())) {
            ("static", _) => c.php = false,
            ("node" | "container", Some(port)) => {
                c.php = false;
                c.app = Some(AppProxy {
                    port,
                    static_fallback,
                    routes: Vec::new(),
                });
            }
            _ => {}
        }
    }
    // Domains routed to a compose stack proxy `/` to the port its pod publishes, path prefixes
    // to other published ports.
    for (name, path, port, strip_prefix) in crate::core::stacks::proxied(conn, &names).await? {
        let (Some(c), Ok(port)) = (
            confs.iter_mut().find(|c| c.name == name),
            u16::try_from(port),
        ) else {
            continue;
        };
        if path == "/" {
            c.php = false;
            c.app = Some(AppProxy {
                port,
                static_fallback: false,
                routes: Vec::new(),
            });
        } else if let Some(app) = c.app.as_mut() {
            app.routes.push(RouteProxy {
                path,
                port,
                strip_prefix,
                exact: false,
            });
        }
    }
    let routes = sqlx::query_as::<_, (String, String, i32, bool, bool)>(
        "SELECT d.name, r.path, p.port, r.strip_prefix, r.exact
         FROM site_routes r JOIN site_processes p ON p.id = r.process_id
         JOIN domains d ON d.id = r.domain_id
         JOIN site_runtimes rt ON rt.domain_id = d.id AND rt.runtime = 'node'
         WHERE d.name = ANY($1) AND p.port IS NOT NULL ORDER BY r.path",
    )
    .bind(&names)
    .fetch_all(&mut *conn)
    .await?;
    for (name, path, port, strip_prefix, exact) in routes {
        let Some(app) = confs
            .iter_mut()
            .find(|c| c.name == name)
            .and_then(|c| c.app.as_mut())
        else {
            continue;
        };
        if let Ok(port) = u16::try_from(port) {
            app.routes.push(RouteProxy {
                path,
                port,
                strip_prefix,
                exact,
            });
        }
    }
    Ok(())
}

/// Suspend stops every app; resume reinstalls them and starts those that should run.
pub(crate) async fn sync(
    core: &Core,
    conn: &mut PgConnection,
    subscription_id: i64,
    status: &str,
) -> CoreResult<()> {
    crate::core::stacks::sync(core, conn, subscription_id, status).await?;
    let apps = node_apps(conn, subscription_id).await?;
    let containers = container_apps(conn, subscription_id).await?;
    if apps.is_empty() && containers.is_empty() {
        return Ok(());
    }
    let mut owner = slice::lock(conn, subscription_id).await?;
    owner.status = status.to_string();
    if !owner.active() {
        let hosting = core.host();
        let domains: Vec<String> = apps
            .iter()
            .map(|(d, _, _)| d.clone())
            .chain(containers.iter().map(|(d, _, _)| d.key.clone()))
            .collect();
        let procs = process_units(&apps);
        let user = owner.sys_user.clone();
        return blocking("stopping apps failed", move || {
            for domain in &domains {
                hosting.app_running(&user, domain, None, false)?;
            }
            for (domain, p) in &procs {
                hosting.app_running(&user, domain, Some(p), false)?;
            }
            Ok(())
        })
        .await;
    }
    for (domain, s, procs) in &apps {
        let spec = spec(&owner, domain, s)?;
        install(core, &owner, spec, s.running).await?;
        processes::install_all(core, &owner, domain, s, procs).await?;
    }
    if !containers.is_empty() && !container::available() {
        eprintln!(
            "project {subscription_id}: containers are not enabled; container apps stay as they are"
        );
        return Ok(());
    }
    for (d, s, c) in &containers {
        let wire = container::spec(&owner, &d.key, &d.docroot_dir(), s, c)?;
        container::install(core, &owner, wire, false, s.running).await?;
    }
    Ok(())
}

/// Removes every app service of a subscription (before its user is deleted). Idempotent.
pub(crate) async fn teardown(
    core: &Core,
    conn: &mut PgConnection,
    subscription_id: i64,
) -> CoreResult<()> {
    let apps = node_apps(conn, subscription_id).await?;
    let procs = process_units(&apps);
    let mut domains: Vec<String> = apps.into_iter().map(|(d, _, _)| d).collect();
    domains.extend(
        container_apps(conn, subscription_id)
            .await?
            .into_iter()
            .map(|(d, _, _)| d.key),
    );
    let user: Option<String> =
        sqlx::query_scalar("SELECT sys_user FROM subscriptions WHERE id = $1")
            .bind(subscription_id)
            .fetch_optional(&mut *conn)
            .await?;
    let stacks = crate::core::stacks::ids_of(conn, subscription_id).await?;
    let hosting = core.host();
    blocking("removing apps failed", move || {
        let owner = user.as_deref().unwrap_or_default();
        for (domain, p) in &procs {
            hosting.app_remove(owner, domain, Some(p))?;
        }
        for domain in &domains {
            hosting.app_remove(owner, domain, None)?;
        }
        for id in stacks {
            hosting.stack_remove(id)?;
        }
        // The user's Podman and image storage (no-op without containers).
        if let Some(user) = user.filter(|u| !u.is_empty()) {
            hosting.container_purge(&user)?;
        }
        Ok(())
    })
    .await
}

/// Removes the app service and the process units of a domain that is being deleted (no-op
/// without them). `name` is the site's key. Call before its rows are deleted.
pub(crate) async fn remove_domain(
    core: &Core,
    conn: &mut PgConnection,
    domain_id: i64,
    name: &str,
) -> CoreResult<()> {
    let names = processes::load(conn, domain_id)
        .await?
        .into_iter()
        .map(|p| p.name)
        .collect();
    let user: String = sqlx::query_scalar(
        "SELECT s.sys_user FROM domains d JOIN subscriptions s ON s.id = d.subscription_id
          WHERE d.id = $1",
    )
    .bind(domain_id)
    .fetch_one(&mut *conn)
    .await?;
    processes::halt_all(core, &user, name, names, true).await?;
    let (hosting, name) = (core.host(), name.to_string());
    blocking("removing the app failed", move || {
        hosting.app_remove(&user, &name, None)
    })
    .await
}

/// After a successful deployment or rollback of a site: restarts its node or container app when
/// it runs and asks for it (a container is rebuilt from the new release first). Logged as
/// `app.restart` by the system.
pub(crate) async fn after_deploy(
    core: &Core,
    subscription_id: i64,
    domain_id: i64,
    deployment_id: i64,
) {
    let ids: Vec<i64> = match sqlx::query_scalar(
        "SELECT r.domain_id FROM site_runtimes r
         JOIN domains d ON d.id = r.domain_id
         JOIN subscriptions s ON s.id = d.subscription_id
         WHERE d.subscription_id = $1 AND r.domain_id = $2 AND r.runtime IN ('node', 'container')
           AND r.restart_on_deploy AND r.running AND s.status = 'active'
         ORDER BY r.domain_id",
    )
    .bind(subscription_id)
    .bind(domain_id)
    .fetch_all(&core.db)
    .await
    {
        Ok(ids) => ids,
        Err(e) => {
            eprintln!("deployment {deployment_id}: cannot find apps to restart: {e}");
            return;
        }
    };
    for id in ids {
        let mut log = Entry::new("app.restart");
        log.set_target("domain", id);
        log.set_subscription(subscription_id);
        log.detail("deployment_id", deployment_id);
        let result = manage::restart_app(core, &mut log, id).await;
        if let Err(e) = log.finish(core, &Actor::System, result).await {
            eprintln!("deployment {deployment_id}: restarting app {id} failed: {e}");
        }
    }
    crate::core::stacks::after_deploy(core, subscription_id, domain_id, deployment_id).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_masked() {
        let env = vec![
            EnvVar {
                key: "NODE_ENV".into(),
                value: Some("production".into()),
                secret: false,
            },
            EnvVar {
                key: "TOKEN".into(),
                value: Some("s3cret".into()),
                secret: true,
            },
        ];
        let m = mask(&env);
        assert_eq!(m[0].value.as_deref(), Some("production"));
        assert_eq!(m[1].value, None);
        assert!(m[1].secret);
        assert!(!serde_json::to_string(&m).unwrap().contains("s3cret"));
    }
}
