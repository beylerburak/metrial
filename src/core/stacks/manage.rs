//! Stack writes: create, update, up/down/restart/pull/rebuild, expose/unexpose, remove. Each is
//! one action-log entry (`stack.<verb>`). The DB change commits first; builds and starts run
//! after it (a build takes a while and may fail without losing the settings).

use std::collections::HashSet;

use serde::Deserialize;
use sqlx::PgConnection;

use super::{
    Origin, Row, StackView, available, get, install, origin, routes_of, row, source_site,
    translate, valid_file,
};
use crate::core::{
    Actor, Core, CoreError, CoreResult, access, actions::Entry, apps::EnvVar, blocking, crypto,
    domains, slice,
};
use crate::hosting::compose::{
    self as cp,
    units::{Images, Run},
    valid_stack_name,
};
use crate::hosting::domains::MAX_ROUTES;

pub(super) const NAME_RULE: &str =
    "stack name: lowercase letters, digits and '-' (max 32, starting with a letter or digit)";

/// Where a compose file comes from: pasted YAML, or a file in a site's live release.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StackSource {
    /// Only for [`super::check`] (volume folders are named after the stack).
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub yaml: Option<String>,
    /// The git-deployed site (domain id) whose release holds `file`.
    #[serde(default)]
    pub domain_id: Option<i64>,
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub env: Option<Vec<EnvVar>>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewStack {
    #[serde(default)]
    pub subscription_id: i64,
    pub name: String,
    /// Pasted compose file (source `raw`).
    #[serde(default)]
    pub yaml: Option<String>,
    /// Source `git`: the site and the file in its release (default `compose.yaml`).
    #[serde(default)]
    pub domain_id: Option<i64>,
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub env: Option<Vec<EnvVar>>,
    /// Build and start right away (default true).
    #[serde(default)]
    pub start: Option<bool>,
    #[serde(default)]
    pub redeploy_on_deploy: Option<bool>,
}

/// Fields left out stay. `yaml` switches the stack to source `raw`, `domain_id` to `git`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StackChange {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub yaml: Option<String>,
    #[serde(default)]
    pub domain_id: Option<i64>,
    #[serde(default)]
    pub file: Option<String>,
    /// Replaces all variables; a secret with value `null` keeps its stored value.
    #[serde(default)]
    pub env: Option<Vec<EnvVar>>,
    #[serde(default)]
    pub redeploy_on_deploy: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StackExpose {
    #[serde(default)]
    pub stack_id: i64,
    pub domain_id: i64,
    pub service: String,
    /// The port the service listens on inside the stack.
    pub port: i32,
    /// `/` or absent: the whole domain; a prefix like `/api/` goes to this service while `/`
    /// goes to the domain's root route (which must exist first).
    #[serde(default)]
    pub path: Option<String>,
    /// Drop the prefix before proxying (`/api/users` reaches the service as `/users`).
    #[serde(default)]
    pub strip_prefix: bool,
}

/// `/` for none, empty or `/`; otherwise a validated prefix like `/api/`.
pub(crate) fn route_path(raw: Option<&str>) -> CoreResult<String> {
    match raw.map(str::trim) {
        None | Some("") | Some("/") => Ok("/".into()),
        Some(p) => crate::core::apps::route_path(p),
    }
}

/// Validated variables: names, duplicates, secrets without a value keep the stored one.
pub(super) fn env_input(given: Vec<EnvVar>, stored: &[EnvVar]) -> CoreResult<Vec<EnvVar>> {
    if given.len() > 200 {
        return Err(CoreError::invalid("at most 200 variables"));
    }
    let mut seen = HashSet::new();
    given
        .into_iter()
        .map(|v| {
            let key = v.key.trim().to_string();
            if !cp::valid_env_key(&key) {
                return Err(CoreError::invalid(format!(
                    "variable name {key:?}: letters, digits and '_', not starting with a digit"
                )));
            }
            if !seen.insert(key.clone()) {
                return Err(CoreError::invalid(format!("variable {key} is given twice")));
            }
            let value = match v.value {
                Some(value) => value,
                None => stored
                    .iter()
                    .find(|s| s.key == key)
                    .and_then(|s| s.value.clone())
                    .ok_or_else(|| CoreError::invalid(format!("variable {key} needs a value")))?,
            };
            if value.contains('\0') || value.len() > 32 * 1024 {
                return Err(CoreError::invalid(format!(
                    "variable {key}: value too long or with NUL"
                )));
            }
            Ok(EnvVar {
                key,
                value: Some(value),
                secret: v.secret,
            })
        })
        .collect()
}

fn sealed(env: &[EnvVar]) -> CoreResult<serde_json::Value> {
    let mut v = serde_json::to_value(env).map_err(|e| CoreError::Internal(e.to_string()))?;
    crypto::seal_env(&mut v, false)?;
    Ok(v)
}

fn yaml_input(y: &str) -> CoreResult<String> {
    if y.trim().is_empty() {
        return Err(CoreError::invalid("the compose file is empty"));
    }
    if y.len() > cp::parse::MAX_YAML {
        return Err(CoreError::invalid(
            "the compose file is larger than 256 KiB",
        ));
    }
    Ok(y.to_string())
}

pub(super) async fn origin_of(
    conn: &mut PgConnection,
    subscription_id: i64,
    src: &StackSource,
) -> CoreResult<Origin> {
    match (&src.yaml, src.domain_id) {
        (Some(_), Some(_)) => Err(CoreError::invalid(
            "give either the compose file (yaml) or a site with a file, not both",
        )),
        (Some(y), None) => Ok(Origin::Raw(yaml_input(y)?)),
        (None, Some(id)) => {
            let (domain, docroot) = source_site(conn, subscription_id, id).await?;
            Ok(Origin::Git {
                domain_id: id,
                domain,
                docroot,
                file: valid_file(src.file.as_deref().unwrap_or("compose.yaml"))?,
            })
        }
        (None, None) => Err(CoreError::invalid(
            "a stack needs a compose file: paste it (yaml) or name a git-deployed site (domain) and its file",
        )),
    }
}

fn store_fields(o: &Origin) -> (&'static str, String, Option<i64>, String) {
    match o {
        Origin::Raw(y) => ("raw", y.clone(), None, "compose.yaml".into()),
        Origin::Git {
            domain_id, file, ..
        } => ("git", String::new(), Some(*domain_id), file.clone()),
    }
}

/// Creates a stack (`stack.create`); with `start` (default) builds, pulls and starts it.
pub async fn create(core: &Core, actor: &Actor, input: NewStack) -> CoreResult<StackView> {
    access::subscription(core, actor, input.subscription_id).await?;
    let mut log = Entry::new("stack.create");
    log.set_subscription(input.subscription_id);
    log.label(input.name.trim());
    let result = create_in(core, &mut log, input).await;
    let id = log.finish(core, actor, result).await?;
    get(core, id).await
}

async fn create_in(core: &Core, log: &mut Entry, input: NewStack) -> CoreResult<i64> {
    let name = input.name.trim().to_string();
    if !valid_stack_name(&name) {
        return Err(CoreError::invalid(NAME_RULE));
    }
    if !available() {
        return Err(CoreError::conflict(
            "containers are not enabled on this server (run the installer again with --containers)",
        ));
    }
    let mut tx = core.db.begin().await?;
    let owner = slice::lock(&mut tx, input.subscription_id).await?;
    let src = StackSource {
        name: None,
        yaml: input.yaml,
        domain_id: input.domain_id,
        file: input.file,
        env: None,
    };
    let origin = origin_of(&mut tx, owner.id, &src).await?;
    let env = env_input(input.env.unwrap_or_default(), &[])?;
    let (source, yaml, domain_id, file) = store_fields(&origin);
    log.detail("source", source);
    if let Origin::Git { domain, file, .. } = &origin {
        log.detail("site", domain);
        log.detail("file", file);
    }
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO compose_stacks (subscription_id, name, source, yaml, domain_id, file, env,
                                     redeploy_on_deploy)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING id",
    )
    .bind(owner.id)
    .bind(&name)
    .bind(source)
    .bind(&yaml)
    .bind(domain_id)
    .bind(&file)
    .bind(sealed(&env)?)
    .bind(input.redeploy_on_deploy.unwrap_or(true))
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(d) if d.is_unique_violation() => {
            CoreError::conflict(format!("a stack named {name} already exists"))
        }
        other => other.into(),
    })?;
    log.set_target("stack", id);
    let t = translate(core, &owner, id, &name, &origin, &env, &[])
        .await?
        .t;
    log.detail("services", t.wire.services.len());
    let start = input.start.unwrap_or(true) && owner.active();
    if !start {
        sqlx::query("UPDATE compose_stacks SET running = $2 WHERE id = $1")
            .bind(id)
            .bind(false)
            .execute(&mut *tx)
            .await?;
    }
    // Units are written before the commit (a bad stack is refused by the helper too).
    install(core, &owner, t.wire.clone(), Images::Keep, Run::Keep).await?;
    tx.commit().await?;
    if start {
        install(core, &owner, t.wire, Images::Build, Run::Start).await?;
    }
    Ok(id)
}

/// Changes the compose file, its source, the variables or the redeploy flag (`stack.update`);
/// a running stack is rebuilt and restarted.
pub async fn update(core: &Core, actor: &Actor, ch: StackChange) -> CoreResult<StackView> {
    let sub = super::subscription_of(core, ch.id).await?;
    access::subscription(core, actor, sub).await?;
    let mut log = Entry::new("stack.update");
    log.set_target("stack", ch.id);
    log.set_subscription(sub);
    if let Some(env) = &ch.env {
        log.detail("env_vars", env.len());
    }
    let id = ch.id;
    let result = update_in(core, &mut log, ch).await;
    log.finish(core, actor, result).await?;
    get(core, id).await
}

async fn update_in(core: &Core, log: &mut Entry, ch: StackChange) -> CoreResult<()> {
    let mut tx = core.db.begin().await?;
    let current = row(&mut tx, ch.id).await?;
    let owner = slice::lock(&mut tx, current.subscription_id).await?;
    let current = row(&mut tx, ch.id).await?;
    log.label(&current.name);
    let origin = if ch.yaml.is_some() || ch.domain_id.is_some() {
        let src = StackSource {
            yaml: ch.yaml.clone(),
            domain_id: ch.domain_id,
            file: ch.file.clone().or_else(|| Some(current.file.clone())),
            ..Default::default()
        };
        origin_of(&mut tx, owner.id, &src).await?
    } else if let Some(f) = &ch.file {
        if current.source != "git" {
            return Err(CoreError::invalid(
                "file is for stacks from a site's git release",
            ));
        }
        let mut o = origin(&mut tx, &current).await?;
        if let Origin::Git { file, .. } = &mut o {
            *file = valid_file(f)?;
        }
        o
    } else {
        origin(&mut tx, &current).await?
    };
    let env = match ch.env {
        Some(given) => env_input(given, &current.env())?,
        None => current.env(),
    };
    let (source, yaml, domain_id, file) = store_fields(&origin);
    log.detail("source", source);
    let routes = routes_of(&mut tx, current.id).await?;
    let t = translate(
        core,
        &owner,
        current.id,
        &current.name,
        &origin,
        &env,
        &routes,
    )
    .await?
    .t;
    sqlx::query(
        "UPDATE compose_stacks SET source = $2, yaml = $3, domain_id = $4, file = $5, env = $6,
                redeploy_on_deploy = $7, updated_at = now() WHERE id = $1",
    )
    .bind(current.id)
    .bind(source)
    .bind(&yaml)
    .bind(domain_id)
    .bind(&file)
    .bind(sealed(&env)?)
    .bind(ch.redeploy_on_deploy.unwrap_or(current.redeploy_on_deploy))
    .execute(&mut *tx)
    .await?;
    let run = current.running && owner.active();
    install(core, &owner, t.wire.clone(), Images::Keep, Run::Keep).await?;
    tx.commit().await?;
    if run {
        install(core, &owner, t.wire, Images::Build, Run::Restart).await?;
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Verb {
    Up,
    Down,
    Restart,
    Pull,
    Rebuild,
}

impl Verb {
    fn action(self) -> &'static str {
        match self {
            Verb::Up => "stack.up",
            Verb::Down => "stack.down",
            Verb::Restart => "stack.restart",
            Verb::Pull => "stack.pull",
            Verb::Rebuild => "stack.rebuild",
        }
    }
}

async fn verb(core: &Core, actor: &Actor, id: i64, v: Verb) -> CoreResult<StackView> {
    let sub = super::subscription_of(core, id).await?;
    access::subscription(core, actor, sub).await?;
    let mut log = Entry::new(v.action());
    log.set_target("stack", id);
    log.set_subscription(sub);
    let result = control(core, &mut log, id, v).await;
    log.finish(core, actor, result).await?;
    get(core, id).await
}

/// Starts the stack (builds missing images); it stays up across reboots.
pub async fn up(core: &Core, actor: &Actor, id: i64) -> CoreResult<StackView> {
    verb(core, actor, id, Verb::Up).await
}

/// Stops the stack; it stays down until `up`.
pub async fn down(core: &Core, actor: &Actor, id: i64) -> CoreResult<StackView> {
    verb(core, actor, id, Verb::Down).await
}

/// Restarts every service (and the pod) with the current compose file, without building.
pub async fn restart(core: &Core, actor: &Actor, id: i64) -> CoreResult<StackView> {
    verb(core, actor, id, Verb::Restart).await
}

/// Pulls every image again (and builds on fresh base images), then restarts.
pub async fn pull(core: &Core, actor: &Actor, id: i64) -> CoreResult<StackView> {
    verb(core, actor, id, Verb::Pull).await
}

/// Builds the services' images (cached layers), pulls missing ones, then restarts.
pub async fn rebuild(core: &Core, actor: &Actor, id: i64) -> CoreResult<StackView> {
    verb(core, actor, id, Verb::Rebuild).await
}

pub(crate) async fn control(core: &Core, log: &mut Entry, id: i64, v: Verb) -> CoreResult<()> {
    let mut tx = core.db.begin().await?;
    let r: Row = row(&mut tx, id).await?;
    let owner = slice::lock(&mut tx, r.subscription_id).await?;
    log.label(&r.name);
    if v != Verb::Down && !owner.active() {
        return Err(CoreError::conflict("the subscription is suspended"));
    }
    sqlx::query("UPDATE compose_stacks SET running = $2 WHERE id = $1")
        .bind(id)
        .bind(v != Verb::Down)
        .execute(&mut *tx)
        .await?;
    if v == Verb::Down {
        let names = match super::wire_of(core, &mut tx, &owner, &r).await {
            Ok(w) => w.services.into_iter().map(|s| s.name).collect(),
            Err(_) => Vec::new(),
        };
        tx.commit().await?;
        let hosting = core.host();
        return blocking("stopping the stack failed", move || {
            hosting.stack_running(id, names, false)
        })
        .await;
    }
    let wire = super::wire_of(core, &mut tx, &owner, &r).await?;
    tx.commit().await?;
    let (images, run) = match v {
        Verb::Up => (Images::Build, Run::Start),
        Verb::Restart => (Images::Keep, Run::Restart),
        Verb::Pull => (Images::Pull, Run::Restart),
        Verb::Rebuild | Verb::Down => (Images::Build, Run::Restart),
    };
    install(core, &owner, wire, images, run).await
}

/// Routes a domain of the subscription to a service port of the stack (`stack.expose`): nginx
/// proxies the domain to a pooled port the stack's pod publishes. A running stack restarts (the
/// pod's published ports are fixed when it is created).
pub async fn expose(core: &Core, actor: &Actor, input: StackExpose) -> CoreResult<StackView> {
    let sub = super::subscription_of(core, input.stack_id).await?;
    access::subscription(core, actor, sub).await?;
    access::domain(core, actor, input.domain_id).await?;
    let mut log = Entry::new("stack.expose");
    log.set_target("stack", input.stack_id);
    log.set_subscription(sub);
    log.detail("service", input.service.trim());
    log.detail("port", input.port);
    let path = route_path(input.path.as_deref())?;
    log.detail("path", &path);
    let id = input.stack_id;
    let result = expose_in(core, &mut log, input).await;
    crate::core::security::loopback_changed();
    log.finish(core, actor, result).await?;
    get(core, id).await
}

async fn expose_in(core: &Core, log: &mut Entry, input: StackExpose) -> CoreResult<()> {
    let service = input.service.trim().to_string();
    if !(1..=65535).contains(&input.port) {
        return Err(CoreError::invalid("port must be 1-65535"));
    }
    let mut tx = core.db.begin().await?;
    let r = row(&mut tx, input.stack_id).await?;
    let owner = slice::lock(&mut tx, r.subscription_id).await?;
    log.label(&r.name);
    let (domain, kind, sub): (String, String, i64) =
        sqlx::query_as("SELECT name, kind, subscription_id FROM domains WHERE id = $1")
            .bind(input.domain_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| CoreError::not_found("domain"))?;
    log.detail("domain", &domain);
    if sub != owner.id {
        return Err(CoreError::invalid(format!(
            "{domain} belongs to another subscription"
        )));
    }
    if kind == "redirect" {
        return Err(CoreError::invalid(format!("{domain} is a redirect")));
    }
    let runtime: Option<String> =
        sqlx::query_scalar("SELECT runtime FROM site_runtimes WHERE domain_id = $1")
            .bind(input.domain_id)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some(rt) = runtime.filter(|r| r == "node" || r == "container") {
        return Err(CoreError::conflict(format!(
            "{domain} runs a {rt} app; set its runtime to static first"
        )));
    }
    let path = route_path(input.path.as_deref())?;
    let strip_prefix = input.strip_prefix && path != "/";
    let others: Vec<(i64, String)> =
        sqlx::query_as("SELECT stack_id, path FROM compose_routes WHERE domain_id = $1")
            .bind(input.domain_id)
            .fetch_all(&mut *tx)
            .await?;
    if others.iter().any(|(stack, _)| *stack != r.id) {
        return Err(CoreError::conflict(format!(
            "{domain} is already routed to another stack; unexpose it there first"
        )));
    }
    if path != "/" && !others.iter().any(|(_, p)| p == "/") {
        return Err(CoreError::conflict(format!(
            "route {domain} (path /) to a service of the stack before adding path routes"
        )));
    }
    if !others.iter().any(|(_, p)| *p == path) && others.len() > MAX_ROUTES {
        return Err(CoreError::invalid(format!(
            "{domain} has the most path routes ({MAX_ROUTES})"
        )));
    }
    // Routes of the stack to the same container port share one published host port.
    let shared: Option<i32> = sqlx::query_scalar(
        "SELECT port FROM compose_routes WHERE stack_id = $1 AND container_port = $2 LIMIT 1",
    )
    .bind(r.id)
    .bind(input.port)
    .fetch_optional(&mut *tx)
    .await?;
    let port = match shared {
        Some(p) => p,
        None => crate::core::apps::assign_port(&mut tx).await?,
    };
    sqlx::query(
        "INSERT INTO compose_routes
             (domain_id, stack_id, path, strip_prefix, service, container_port, port)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         ON CONFLICT (domain_id, path) DO UPDATE SET service = EXCLUDED.service,
             strip_prefix = EXCLUDED.strip_prefix, container_port = EXCLUDED.container_port,
             port = EXCLUDED.port",
    )
    .bind(input.domain_id)
    .bind(r.id)
    .bind(&path)
    .bind(strip_prefix)
    .bind(&service)
    .bind(input.port)
    .bind(port)
    .execute(&mut *tx)
    .await?;
    let routes = routes_of(&mut tx, r.id).await?;
    let o = origin(&mut tx, &r).await?;
    let wire = translate(core, &owner, r.id, &r.name, &o, &r.env(), &routes)
        .await
        .map_err(|e| match e {
            CoreError::Invalid(m) if m.contains("no longer in the compose file") => {
                CoreError::invalid(format!("{service} is not a service of the stack"))
            }
            other => other,
        })?
        .t
        .wire;
    log.detail("upstream_port", port);
    domains::sync(core, &mut tx, owner.id, &owner.status).await?;
    let run = r.running && owner.active();
    install(core, &owner, wire.clone(), Images::Keep, Run::Keep).await?;
    tx.commit().await?;
    if run {
        install(core, &owner, wire, Images::Keep, Run::Restart).await?;
    }
    Ok(())
}

/// Removes a domain's routes to a stack (`stack.unexpose`), so the domain serves its files again;
/// with `path` only that route (`/` only once no path routes are left).
pub async fn unexpose(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
    path: Option<String>,
) -> CoreResult<StackView> {
    access::domain(core, actor, domain_id).await?;
    let path = match path.as_deref() {
        None => None,
        Some(p) => Some(route_path(Some(p))?),
    };
    let stack_id: i64 =
        sqlx::query_scalar("SELECT stack_id FROM compose_routes WHERE domain_id = $1 LIMIT 1")
            .bind(domain_id)
            .fetch_optional(&core.db)
            .await?
            .ok_or_else(|| CoreError::not_found("route"))?;
    let sub = super::subscription_of(core, stack_id).await?;
    let mut log = Entry::new("stack.unexpose");
    log.set_target("stack", stack_id);
    log.set_subscription(sub);
    if let Some(p) = &path {
        log.detail("path", p);
    }
    let result = unexpose_in(core, &mut log, stack_id, domain_id, path.as_deref()).await;
    crate::core::security::loopback_changed();
    log.finish(core, actor, result).await?;
    get(core, stack_id).await
}

async fn unexpose_in(
    core: &Core,
    log: &mut Entry,
    stack_id: i64,
    domain_id: i64,
    path: Option<&str>,
) -> CoreResult<()> {
    let mut tx = core.db.begin().await?;
    let r = row(&mut tx, stack_id).await?;
    let owner = slice::lock(&mut tx, r.subscription_id).await?;
    log.label(&r.name);
    let domain: String = sqlx::query_scalar("SELECT name FROM domains WHERE id = $1")
        .bind(domain_id)
        .fetch_one(&mut *tx)
        .await?;
    log.detail("domain", &domain);
    if path == Some("/") {
        let paths: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM compose_routes WHERE domain_id = $1 AND path <> '/'",
        )
        .bind(domain_id)
        .fetch_one(&mut *tx)
        .await?;
        if paths > 0 {
            return Err(CoreError::conflict(format!(
                "{domain} still has path routes; remove them first (or unexpose the whole domain)"
            )));
        }
    }
    let removed = sqlx::query(
        "DELETE FROM compose_routes WHERE domain_id = $1 AND ($2::text IS NULL OR path = $2)",
    )
    .bind(domain_id)
    .bind(path)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if removed == 0 {
        return Err(CoreError::not_found("route"));
    }
    domains::sync(core, &mut tx, owner.id, &owner.status).await?;
    let wire = super::wire_of(core, &mut tx, &owner, &r).await.ok();
    tx.commit().await?;
    if let Some(w) = wire.filter(|_| r.running && owner.active()) {
        install(core, &owner, w, Images::Keep, Run::Restart).await?;
    }
    Ok(())
}

/// Stops the stack, removes its units and routes (`stack.remove`). Its folder in the home
/// (volumes) stays; `confirm` must be the stack's name.
pub async fn remove(core: &Core, actor: &Actor, id: i64, confirm: &str) -> CoreResult<()> {
    let sub = super::subscription_of(core, id).await?;
    access::subscription(core, actor, sub).await?;
    let mut log = Entry::new("stack.remove");
    log.set_target("stack", id);
    log.set_subscription(sub);
    let result = remove_in(core, &mut log, id, confirm).await;
    crate::core::security::loopback_changed();
    log.finish(core, actor, result).await
}

async fn remove_in(core: &Core, log: &mut Entry, id: i64, confirm: &str) -> CoreResult<()> {
    let mut tx = core.db.begin().await?;
    let r = row(&mut tx, id).await?;
    let owner = slice::lock(&mut tx, r.subscription_id).await?;
    log.label(&r.name);
    if confirm.trim() != r.name {
        return Err(CoreError::invalid(format!(
            "confirm with the stack's name ({})",
            r.name
        )));
    }
    let hosting = core.host();
    blocking("removing the stack failed", move || {
        hosting.stack_remove(id)
    })
    .await?;
    sqlx::query("DELETE FROM compose_stacks WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    domains::sync(core, &mut tx, owner.id, &owner.status).await?;
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(k: &str, v: Option<&str>, secret: bool) -> EnvVar {
        EnvVar {
            key: k.into(),
            value: v.map(Into::into),
            secret,
        }
    }

    #[test]
    fn route_paths() {
        for root in [None, Some(""), Some("/"), Some(" / ")] {
            assert_eq!(route_path(root).unwrap(), "/");
        }
        assert_eq!(route_path(Some("api")).unwrap(), "/api/");
        assert_eq!(route_path(Some("/api/v1")).unwrap(), "/api/v1/");
        for bad in ["/.well-known/", "/../", "/a b/", "/a;b/", "//"] {
            assert!(route_path(Some(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn variables() {
        let stored = vec![var("PG_PASSWORD", Some("s3cret"), true)];
        let out = env_input(
            vec![
                var(" PG_PASSWORD ", None, true),
                var("TAG", Some("v2"), false),
            ],
            &stored,
        )
        .unwrap();
        assert_eq!(out[0].value.as_deref(), Some("s3cret"), "kept");
        assert_eq!(out[1].key, "TAG");
        assert!(env_input(vec![var("NEW", None, true)], &stored).is_err());
        assert!(
            env_input(
                vec![var("A", Some("1"), false), var("A", Some("2"), false)],
                &[]
            )
            .is_err()
        );
        assert!(env_input(vec![var("1A", Some("1"), false)], &[]).is_err());
        assert!(env_input(vec![var("A-B", Some("1"), false)], &[]).is_err());
    }
}
