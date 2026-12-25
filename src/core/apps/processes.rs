//! Extra processes of a node site: a worker next to the web server, or a second server that
//! nginx reaches through path routes (`/api/` -> api). Each one is its own systemd unit
//! (`metrial-app-<domain>-<name>.service`) as the subscription user in its slice, with the
//! site's environment plus its own variables, restarted on failure and together with the site.
//! A process runs only while the site's app runs (and the subscription is active).

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgConnection, Postgres, Transaction};

use super::{
    AppLogs, AppStatus, AppView, EnvVar, Settings, get, host, install, manage, mask, open_env,
    seal_env, site,
};
use crate::core::{
    Actor, Core, CoreError, CoreResult, actions::Entry, blocking, domains, slice::Owner,
};
use crate::hosting::{
    domains::{MAX_ROUTES, valid_route_path},
    runtime::{self, valid_process},
    systemd::{Limits, valid_command},
};
use crate::privsep::ops::units::AppSpecWire;

/// Most extra processes per site (the slice's CPU, memory and task limits cover them all).
pub const MAX_PROCESSES: usize = 10;

/// A path of the site proxied to a process: a prefix (`/api/`; `/api` also serves `/api`
/// itself) or one exact path (`/health` with `exact`, or written `= /health`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Route {
    /// Starts with `/`; a prefix may end with `/`. `= /health` sets `exact`.
    pub path: String,
    /// Drop the prefix before proxying (`/api/users` reaches the process as `/users`). Not
    /// for exact routes.
    #[serde(default)]
    pub strip_prefix: bool,
    /// Only this exact path (`location = /health`).
    #[serde(default)]
    pub exact: bool,
}

/// A stored process with its routes (secret values decrypted).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Proc {
    pub id: i64,
    pub name: String,
    pub command: String,
    pub workdir: String,
    pub env: Vec<EnvVar>,
    pub port: Option<i32>,
    pub running: bool,
    pub routes: Vec<Route>,
}

#[derive(Debug, Serialize)]
pub struct ProcessView {
    pub name: String,
    pub command: String,
    /// Relative to the subscription home.
    pub workdir: String,
    /// The process's own variables (added to the site's); secret values are `null`.
    pub env: Vec<EnvVar>,
    /// Own port (`$PORT`), needed for routes.
    pub port: Option<i32>,
    pub upstream: Option<String>,
    /// Desired state; it runs only while the site's app runs.
    pub running: bool,
    pub routes: Vec<Route>,
    pub unit: String,
    pub status: Option<AppStatus>,
}

/// Creates or changes a process (by name); fields left out stay as they are.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProcessChange {
    #[serde(default)]
    pub domain_id: i64,
    #[serde(default)]
    pub name: String,
    /// Shell command; required for a new process.
    pub command: Option<String>,
    /// Relative to the subscription home; a new process defaults to the site's.
    pub workdir: Option<String>,
    /// Replaces the process's own variables. A secret with `value: null` keeps its value.
    pub env: Option<Vec<EnvVar>>,
    /// Give the process its own port (`$PORT`); routes need one.
    pub port: Option<bool>,
    /// Replaces the process's routes.
    pub routes: Option<Vec<Route>>,
}

pub(super) fn unit(domain: &str, name: &str) -> String {
    let id = runtime::unit_id(domain, Some(name)).unwrap_or_else(|_| format!("{domain}-{name}"));
    format!("metrial-app-{id}.service")
}

impl Proc {
    pub(super) fn view(&self, domain: &str, status: Option<AppStatus>) -> ProcessView {
        ProcessView {
            name: self.name.clone(),
            command: self.command.clone(),
            workdir: self.workdir.clone(),
            env: mask(&self.env),
            port: self.port,
            upstream: self
                .port
                .and_then(|p| u16::try_from(p).ok())
                .map(host::upstream),
            running: self.running,
            routes: self.routes.clone(),
            unit: status
                .as_ref()
                .and_then(|s| s.unit.clone())
                .unwrap_or_else(|| unit(domain, &self.name)),
            status,
        }
    }
}

/// The processes of a domain, by name, with their routes.
pub(super) async fn load(conn: &mut PgConnection, domain_id: i64) -> CoreResult<Vec<Proc>> {
    let rows = sqlx::query_as::<_, (i64, String, String, String, Value, Option<i32>, bool)>(
        "SELECT id, name, command, workdir, env, port, running FROM site_processes
         WHERE domain_id = $1 ORDER BY name",
    )
    .bind(domain_id)
    .fetch_all(&mut *conn)
    .await?;
    let routes = sqlx::query_as::<_, (i64, String, bool, bool)>(
        "SELECT process_id, path, strip_prefix, exact FROM site_routes
         WHERE domain_id = $1 ORDER BY path",
    )
    .bind(domain_id)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, command, workdir, env, port, running)| Proc {
            routes: routes
                .iter()
                .filter(|r| r.0 == id)
                .map(|r| Route {
                    path: r.1.clone(),
                    strip_prefix: r.2,
                    exact: r.3,
                })
                .collect(),
            id,
            name,
            command,
            workdir,
            env: open_env(env),
            port,
            running,
        })
        .collect())
}

/// The service description of a process: the site's variables, then its own on top.
pub(super) fn spec(
    owner: &Owner,
    domain: &str,
    site: &Settings,
    p: &Proc,
) -> CoreResult<AppSpecWire> {
    // Shared subscription variables, the site's on top, then the process's own.
    let mut env: BTreeMap<String, String> =
        crate::core::git::merge_app_env(&owner.shared_env, site.env_map());
    env.extend(
        p.env
            .iter()
            .map(|v| (v.key.clone(), v.value.clone().unwrap_or_default())),
    );
    let spec = AppSpecWire {
        main: owner.domain.clone(),
        domain: domain.to_string(),
        process: Some(p.name.clone()),
        user: owner.sys_user.clone(),
        workdir: p.workdir.clone().into(),
        command: p.command.clone(),
        env,
        port: p.port.and_then(|p| u16::try_from(p).ok()),
        // The site's limit applies to each process unit.
        limits: Limits {
            memory_mb: site.memory_mb.map(|m| m as u64),
            ..Limits::default()
        },
    };
    spec.validate()
        .map_err(|e| CoreError::invalid(format!("process {}: {e}", p.name)))?;
    Ok(spec)
}

/// Whether a process should run: the site runs its node app and the process is wanted.
pub(super) fn should_run(owner: &Owner, site: &Settings, p: &Proc) -> bool {
    owner.active() && site.is_node() && site.running && p.running
}

/// (Re)writes every process unit of a node site and starts (restarts) those that should run,
/// stopping the others. Used after a site change, on start/restart and on resume.
pub(super) async fn install_all(
    core: &Core,
    owner: &Owner,
    domain: &str,
    site: &Settings,
    procs: &[Proc],
) -> CoreResult<()> {
    for p in procs {
        let spec = spec(owner, domain, site, p)?;
        install(core, owner, spec, should_run(owner, site, p)).await?;
    }
    Ok(())
}

/// Stops (`remove = false`) or removes the units of the given processes.
pub(super) async fn halt_all(
    core: &Core,
    user: &str,
    domain: &str,
    names: Vec<String>,
    remove: bool,
) -> CoreResult<()> {
    if names.is_empty() {
        return Ok(());
    }
    let (hosting, domain, user) = (core.host(), domain.to_string(), user.to_string());
    blocking("stopping the processes failed", move || {
        for n in &names {
            if remove {
                hosting.app_remove(&user, &domain, Some(n))?;
            } else {
                hosting.app_running(&user, &domain, Some(n), false)?;
            }
        }
        Ok(())
    })
    .await
}

fn normalize_route(r: Route) -> CoreResult<Route> {
    let mut path = r.path.trim().to_string();
    let mut exact = r.exact;
    if let Some(rest) = path.strip_prefix('=') {
        exact = true;
        path = rest.trim_start().to_string();
    }
    if !path.starts_with('/') {
        path.insert(0, '/');
    }
    if !valid_route_path(&path) {
        return Err(CoreError::invalid(format!(
            "route {path}: a path like /api/, /api or = /health (letters, digits, '.', '_', '~', '-'; not /.well-known/)"
        )));
    }
    if exact && r.strip_prefix {
        return Err(CoreError::invalid(format!(
            "route = {path}: an exact route cannot strip its path"
        )));
    }
    Ok(Route {
        path,
        strip_prefix: r.strip_prefix,
        exact,
    })
}

/// How a route reads (`= /health`, `/api/`).
pub fn route_label(r: &Route) -> String {
    if r.exact {
        format!("= {}", r.path)
    } else {
        r.path.clone()
    }
}

/// No nginx location twice among the routes (`/api` also claims `/api/`).
fn duplicate_route<'a>(routes: impl Iterator<Item = &'a Route>) -> Option<&'a Route> {
    let mut seen = HashSet::new();
    let mut routes = routes;
    routes.find(|r| {
        !crate::hosting::domains::route_locations(&r.path, r.exact)
            .into_iter()
            .all(|l| seen.insert(l))
    })
}

/// A path-prefix route of a domain to a compose stack service: `api` -> `/api/`, validated with
/// [`valid_route_path`]. Stack routes are prefixes (nginx `location /api/`).
pub(crate) fn route_path(raw: &str) -> CoreResult<String> {
    let mut path = raw.trim().to_string();
    if !path.starts_with('/') {
        path.insert(0, '/');
    }
    if !path.ends_with('/') {
        path.push('/');
    }
    if !valid_route_path(&path) {
        return Err(CoreError::invalid(format!(
            "route {path}: a path like /api/ (letters, digits, '.', '_', '~', '-'; not /.well-known/)"
        )));
    }
    Ok(path)
}

/// The new state of a process from the current one (or a new one) and a change. No DB.
fn apply(
    current: Option<&Proc>,
    site_workdir: &str,
    ch: ProcessChange,
) -> CoreResult<(Proc, bool)> {
    let command = match (ch.command, current) {
        (Some(c), _) if !c.trim().is_empty() => c.trim().to_string(),
        (Some(_), _) | (None, None) => {
            return Err(CoreError::invalid("a process needs a command"));
        }
        (None, Some(p)) => p.command.clone(),
    };
    valid_command(&command).map_err(|e| CoreError::invalid(e.to_string()))?;
    let workdir = match (ch.workdir, current) {
        (Some(w), _) => manage::workdir(&w)?,
        (None, Some(p)) => p.workdir.clone(),
        (None, None) => site_workdir.to_string(),
    };
    let stored = current.map(|p| p.env.as_slice()).unwrap_or_default();
    let env = match ch.env {
        Some(given) => manage::merge_env(given, stored)?,
        None => stored.to_vec(),
    };
    let want_port = ch
        .port
        .unwrap_or_else(|| current.is_some_and(|p| p.port.is_some()));
    let routes = match ch.routes {
        Some(rs) => {
            if rs.len() > MAX_ROUTES {
                return Err(CoreError::invalid(format!(
                    "at most {MAX_ROUTES} routes per site"
                )));
            }
            let rs = rs
                .into_iter()
                .map(normalize_route)
                .collect::<CoreResult<Vec<_>>>()?;
            if let Some(r) = duplicate_route(rs.iter()) {
                return Err(CoreError::invalid(format!(
                    "route {} is given twice",
                    route_label(r)
                )));
            }
            rs
        }
        None => current.map(|p| p.routes.clone()).unwrap_or_default(),
    };
    if !routes.is_empty() && !want_port {
        return Err(CoreError::invalid(
            "routes need a process with its own port",
        ));
    }
    Ok((
        Proc {
            id: current.map_or(0, |p| p.id),
            name: ch.name,
            command,
            workdir,
            env,
            port: if want_port {
                current.and_then(|p| p.port)
            } else {
                None
            },
            running: current.is_none_or(|p| p.running),
            routes,
        },
        want_port,
    ))
}

async fn save(tx: &mut Transaction<'_, Postgres>, domain_id: i64, p: &Proc) -> CoreResult<i64> {
    let env = seal_env(&p.env)?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO site_processes (domain_id, name, command, workdir, env, port, running)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         ON CONFLICT (domain_id, name) DO UPDATE SET
             command = EXCLUDED.command, workdir = EXCLUDED.workdir, env = EXCLUDED.env,
             port = EXCLUDED.port, running = EXCLUDED.running, updated_at = now()
         RETURNING id",
    )
    .bind(domain_id)
    .bind(&p.name)
    .bind(&p.command)
    .bind(&p.workdir)
    .bind(env)
    .bind(p.port)
    .bind(p.running)
    .fetch_one(&mut **tx)
    .await?;
    sqlx::query("DELETE FROM site_routes WHERE process_id = $1")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    for r in &p.routes {
        sqlx::query(
            "INSERT INTO site_routes (domain_id, process_id, path, strip_prefix, exact)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(domain_id)
        .bind(id)
        .bind(&r.path)
        .bind(r.strip_prefix)
        .bind(r.exact)
        .execute(&mut **tx)
        .await
        .map_err(|e| match CoreError::from(e) {
            CoreError::Conflict(_) => {
                CoreError::conflict(format!("route {} already goes to another process", r.path))
            }
            other => other,
        })?;
    }
    Ok(id)
}

/// Locks the subscription and loads the node site, its settings and its processes.
async fn lock_site(
    tx: &mut Transaction<'_, Postgres>,
    domain_id: i64,
    log: &mut Entry,
) -> CoreResult<(Owner, super::Site, Settings, Vec<Proc>)> {
    let (owner, d, s, _) = manage::lock(tx, domain_id).await?;
    log.label(&d.name);
    log.set_subscription(owner.id);
    if !s.is_node() {
        return Err(CoreError::conflict(
            "processes need the node runtime on this domain",
        ));
    }
    let procs = load(tx, d.id).await?;
    Ok((owner, d, s, procs))
}

pub(super) fn find<'a>(procs: &'a [Proc], name: &str) -> CoreResult<&'a Proc> {
    procs
        .iter()
        .find(|p| p.name == name)
        .ok_or_else(|| CoreError::not_found("process"))
}

/// Creates or changes a process of a node site (`app.process_set`). The unit is (re)written
/// and restarted while it should run; nginx is re-rendered for its routes. Environment values
/// never reach the action log.
pub async fn process_set(core: &Core, actor: &Actor, change: ProcessChange) -> CoreResult<AppView> {
    crate::core::access::domain(core, actor, change.domain_id).await?;
    let mut log = Entry::new("app.process_set");
    log.set_target("domain", change.domain_id);
    log.detail("process", &change.name);
    if let Some(env) = &change.env {
        log.detail("env_vars", env.len());
    }
    let id = change.domain_id;
    let result = set_process(core, &mut log, change).await;
    crate::core::security::loopback_changed();
    log.finish(core, actor, result).await?;
    get(core, id).await
}

async fn set_process(core: &Core, log: &mut Entry, mut change: ProcessChange) -> CoreResult<()> {
    change.name = change.name.trim().to_string();
    if !valid_process(&change.name) {
        return Err(CoreError::invalid(
            "process name: lowercase letters, digits and '-', starting with a letter (max 32)",
        ));
    }
    let mut tx = core.db.begin().await?;
    let (owner, d, site, procs) = lock_site(&mut tx, change.domain_id, log).await?;
    let current = procs.iter().find(|p| p.name == change.name);
    if current.is_none() {
        if procs.len() >= MAX_PROCESSES {
            return Err(CoreError::conflict(format!(
                "a site has at most {MAX_PROCESSES} processes"
            )));
        }
        // `<domain>-<name>` must not also be another site's unit.
        let clash: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM domains WHERE name = $1)")
                .bind(format!("{}-{}", d.name, change.name))
                .fetch_one(&mut *tx)
                .await?;
        if clash {
            return Err(CoreError::conflict(
                "the process name clashes with another domain's app",
            ));
        }
    }
    let (mut next, want_port) = apply(current, &site.workdir, change)?;
    // `/api` of one process and `/api/` of another would be the same nginx location.
    let others = procs.iter().filter(|p| p.name != next.name);
    if let Some(r) = duplicate_route(others.flat_map(|p| &p.routes).chain(&next.routes)) {
        return Err(CoreError::conflict(format!(
            "route {} already goes to another process",
            route_label(r)
        )));
    }
    if want_port && next.port.is_none() {
        next.port = Some(manage::assign_port(&mut tx).await?);
    }
    log.detail("port", next.port);
    log.detail("routes", next.routes.len());
    next.id = save(&mut tx, d.id, &next).await?;
    let spec = spec(&owner, &d.name, &site, &next)?;
    install(core, &owner, spec, should_run(&owner, &site, &next)).await?;
    domains::sync(core, &mut tx, owner.id, &owner.status).await?;
    tx.commit().await?;
    Ok(())
}

/// Removes a process, its unit and its routes (`app.process_remove`).
pub async fn process_remove(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
    name: &str,
) -> CoreResult<AppView> {
    crate::core::access::domain(core, actor, domain_id).await?;
    let mut log = Entry::new("app.process_remove");
    log.set_target("domain", domain_id);
    log.detail("process", name);
    let result = remove_process(core, &mut log, domain_id, name).await;
    crate::core::security::loopback_changed();
    log.finish(core, actor, result).await?;
    get(core, domain_id).await
}

async fn remove_process(
    core: &Core,
    log: &mut Entry,
    domain_id: i64,
    name: &str,
) -> CoreResult<()> {
    let mut tx = core.db.begin().await?;
    let (owner, d, _, _) = manage::lock(&mut tx, domain_id).await?;
    log.label(&d.name);
    log.set_subscription(owner.id);
    // Removal also works after the site left node (rows are kept then).
    let procs = load(&mut tx, d.id).await?;
    let p = find(&procs, name)?;
    sqlx::query("DELETE FROM site_processes WHERE id = $1")
        .bind(p.id)
        .execute(&mut *tx)
        .await?;
    halt_all(core, &owner.sys_user, &d.name, vec![p.name.clone()], true).await?;
    domains::sync(core, &mut tx, owner.id, &owner.status).await?;
    tx.commit().await?;
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum Verb {
    Start,
    Stop,
    Restart,
}

async fn control(
    core: &Core,
    log: &mut Entry,
    domain_id: i64,
    name: &str,
    verb: Verb,
) -> CoreResult<()> {
    let mut tx = core.db.begin().await?;
    let (owner, d, site, procs) = lock_site(&mut tx, domain_id, log).await?;
    let mut p = find(&procs, name)?.clone();
    if verb != Verb::Stop {
        if !owner.active() {
            return Err(CoreError::conflict("the subscription is suspended"));
        }
        if !site.running {
            return Err(CoreError::conflict(
                "the site's app is stopped; start it first",
            ));
        }
    }
    p.running = verb != Verb::Stop;
    sqlx::query("UPDATE site_processes SET running = $2, updated_at = now() WHERE id = $1")
        .bind(p.id)
        .bind(p.running)
        .execute(&mut *tx)
        .await?;
    if verb == Verb::Stop {
        halt_all(core, &owner.sys_user, &d.name, vec![p.name.clone()], false).await?;
    } else {
        // Units may be missing (restored database, manual cleanup): rewrite them first.
        let spec = spec(&owner, &d.name, &site, &p)?;
        crate::core::slice::ensure(core, &owner).await?;
        let (hosting, restart) = (core.host(), verb == Verb::Restart);
        blocking("starting the process failed", move || {
            let (user, domain) = (spec.user.clone(), spec.domain.clone());
            let process = spec.process.clone();
            hosting.app_install(spec, restart)?;
            hosting.app_running(&user, &domain, process.as_deref(), true)
        })
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

async fn run_verb(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
    name: &str,
    action: &'static str,
    verb: Verb,
) -> CoreResult<AppView> {
    crate::core::access::domain(core, actor, domain_id).await?;
    let mut log = Entry::new(action);
    log.set_target("domain", domain_id);
    log.detail("process", name);
    let result = control(core, &mut log, domain_id, name, verb).await;
    log.finish(core, actor, result).await?;
    get(core, domain_id).await
}

/// Starts a process (it then runs whenever the site's app runs).
pub async fn process_start(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
    name: &str,
) -> CoreResult<AppView> {
    run_verb(
        core,
        actor,
        domain_id,
        name,
        "app.process_start",
        Verb::Start,
    )
    .await
}

/// Stops a process; it stays stopped (also when the site restarts) until started again.
pub async fn process_stop(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
    name: &str,
) -> CoreResult<AppView> {
    run_verb(core, actor, domain_id, name, "app.process_stop", Verb::Stop).await
}

pub async fn process_restart(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
    name: &str,
) -> CoreResult<AppView> {
    run_verb(
        core,
        actor,
        domain_id,
        name,
        "app.process_restart",
        Verb::Restart,
    )
    .await
}

/// The last `lines` (default 200, max 1000) log lines of a process.
pub async fn process_logs(
    core: &Core,
    domain_id: i64,
    name: &str,
    lines: Option<usize>,
) -> CoreResult<AppLogs> {
    let mut conn = core.db.acquire().await?;
    let d = site(&mut conn, domain_id).await?;
    let procs = load(&mut conn, d.id).await?;
    drop(conn);
    let name = find(&procs, name)?.name.clone();
    let (hosting, domain, user) = (core.host(), d.name.clone(), d.sys_user.clone());
    let n = lines.unwrap_or(200).clamp(1, 1000);
    let lines = blocking("reading the process log failed", move || {
        hosting.app_logs(&user, &domain, Some(&name), n)
    })
    .await?;
    Ok(AppLogs {
        domain: d.name,
        lines,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn existing() -> Proc {
        Proc {
            id: 3,
            name: "api".into(),
            command: "node api.js".into(),
            workdir: "httpdocs/api".into(),
            env: vec![EnvVar {
                key: "TOKEN".into(),
                value: Some("old".into()),
                secret: true,
            }],
            port: Some(20005),
            running: false,
            routes: vec![Route {
                path: "/api/".into(),
                strip_prefix: false,
                exact: false,
            }],
        }
    }

    fn change(name: &str) -> ProcessChange {
        ProcessChange {
            name: name.into(),
            ..ProcessChange::default()
        }
    }

    #[test]
    fn new_process_needs_a_command_and_takes_the_site_workdir() {
        assert!(apply(None, "httpdocs", change("sim")).is_err());
        let (p, port) = apply(
            None,
            "httpdocs",
            ProcessChange {
                command: Some(" node sim.js ".into()),
                ..change("sim")
            },
        )
        .unwrap();
        assert_eq!(
            (p.command.as_str(), p.workdir.as_str(), port, p.running),
            ("node sim.js", "httpdocs", false, true)
        );
        assert!(p.routes.is_empty() && p.port.is_none());
    }

    #[test]
    fn update_keeps_fields_secrets_port_and_state() {
        let cur = existing();
        let (p, port) = apply(
            Some(&cur),
            "httpdocs",
            ProcessChange {
                env: Some(vec![EnvVar {
                    key: "TOKEN".into(),
                    value: None,
                    secret: true,
                }]),
                ..change("api")
            },
        )
        .unwrap();
        assert!(port);
        assert_eq!(p.port, Some(20005));
        assert_eq!(p.env[0].value.as_deref(), Some("old"));
        assert_eq!((p.command.as_str(), p.running), ("node api.js", false));
        assert_eq!(p.routes, cur.routes);
    }

    #[test]
    fn routes_are_normalized_validated_and_need_a_port() {
        let (p, _) = apply(
            Some(&existing()),
            "httpdocs",
            ProcessChange {
                routes: Some(vec![
                    Route {
                        path: "api".into(),
                        strip_prefix: true,
                        exact: false,
                    },
                    Route {
                        path: "/ws/v1/".into(),
                        strip_prefix: false,
                        exact: false,
                    },
                    Route {
                        path: "= /health".into(),
                        strip_prefix: false,
                        exact: false,
                    },
                    Route {
                        path: "/ready".into(),
                        strip_prefix: false,
                        exact: true,
                    },
                ]),
                ..change("api")
            },
        )
        .unwrap();
        // No trailing slash is added any more: `/api` serves `/api` and `/api/...`.
        assert_eq!(p.routes[0].path, "/api");
        assert!(p.routes[0].strip_prefix && !p.routes[0].exact);
        assert_eq!(p.routes[1].path, "/ws/v1/");
        assert_eq!(
            (p.routes[2].path.as_str(), p.routes[2].exact),
            ("/health", true)
        );
        assert_eq!(route_label(&p.routes[2]), "= /health");
        assert_eq!(
            (p.routes[3].path.as_str(), p.routes[3].exact),
            ("/ready", true)
        );
        let bad = |routes: Vec<&str>, port: Option<bool>| {
            apply(
                Some(&existing()),
                "httpdocs",
                ProcessChange {
                    routes: Some(
                        routes
                            .into_iter()
                            .map(|r| Route {
                                path: r.into(),
                                strip_prefix: false,
                                exact: false,
                            })
                            .collect(),
                    ),
                    port,
                    ..change("api")
                },
            )
            .is_err()
        };
        for r in [
            "/",
            "",
            "/a b/",
            "/../",
            "/a;b/",
            "/.well-known/acme/",
            "/a{/",
        ] {
            assert!(bad(vec![r], None), "{r}");
        }
        assert!(bad(vec!["/a/", "/a/"], None), "duplicate");
        assert!(bad(vec!["/a/", "a"], None), "/a also claims /a/");
        assert!(bad(vec!["=/a", "/a"], None), "/a also claims = /a");
        assert!(
            !bad(vec!["=/a", "/a/"], None),
            "exact /a and prefix /a/ differ"
        );
        assert!(bad(vec!["=/.well-known"], None));
        assert!(bad(vec!["= "], None));
        // An exact route cannot strip its path.
        assert!(
            apply(
                Some(&existing()),
                "httpdocs",
                ProcessChange {
                    routes: Some(vec![Route {
                        path: "=/health".into(),
                        strip_prefix: true,
                        exact: false,
                    }]),
                    ..change("api")
                }
            )
            .is_err()
        );
        assert!(bad(vec!["/api/"], Some(false)), "routes need a port");
        // Turning the port off without dropping the routes is refused too.
        assert!(
            apply(
                Some(&existing()),
                "httpdocs",
                ProcessChange {
                    port: Some(false),
                    ..change("api")
                }
            )
            .is_err()
        );
    }

    #[test]
    fn spec_merges_the_site_env_under_the_process_env() {
        let owner = Owner {
            id: 1,
            domain: "a.test".into(),
            sys_user: "m1".into(),
            status: "active".into(),
            cpu_percent: 100,
            memory_mb: 1024,
            tasks_max: 512,
            shared_env: serde_json::json!([
                {"key": "SHARED", "value": "sub", "secret": false},
                {"key": "DB", "value": "shared", "secret": false}
            ]),
            customer_id: None,
            container_tier: "standard".into(),
        };
        let site = Settings {
            runtime: "node".into(),
            command: "npm start".into(),
            workdir: "httpdocs".into(),
            env: vec![
                EnvVar {
                    key: "DB".into(),
                    value: Some("site".into()),
                    secret: true,
                },
                EnvVar {
                    key: "MODE".into(),
                    value: Some("web".into()),
                    secret: false,
                },
            ],
            port: Some(20001),
            static_fallback: false,
            restart_on_deploy: true,
            running: true,
            memory_mb: Some(256),
            options: Default::default(),
        };
        let mut p = existing();
        p.env = vec![EnvVar {
            key: "MODE".into(),
            value: Some("worker".into()),
            secret: false,
        }];
        let s = spec(&owner, "a.test", &site, &p).unwrap();
        assert_eq!(s.process.as_deref(), Some("api"));
        assert_eq!(s.port, Some(20005));
        assert_eq!(s.env["DB"], "site");
        assert_eq!(s.env["SHARED"], "sub");
        assert_eq!(s.env["MODE"], "worker");
        assert_eq!(
            s.limits.memory_mb,
            Some(256),
            "the site's limit applies to each process"
        );
        let main = super::super::spec(&owner, "a.test", &site).unwrap();
        assert_eq!(main.limits.memory_mb, Some(256));
        assert!(main.limits.directives().contains("MemoryMax=256M\n"));
        assert!(!should_run(&owner, &site, &p), "the process is stopped");
        p.running = true;
        assert!(should_run(&owner, &site, &p));
        let stopped = Settings {
            running: false,
            ..site
        };
        assert!(!should_run(&owner, &stopped, &p));
    }
}
