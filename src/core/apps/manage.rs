//! Writes: change a domain's runtime, start/stop/restart its app.

use std::collections::HashSet;

use serde::Deserialize;
use sqlx::{Postgres, Transaction};

use super::{
    AppView, DEFAULT_COMMAND, EnvVar, RUNTIMES, Row, Settings, Site,
    container::{self, ContainerChange},
    get, host, install, processes, seal_env, settings, site, spec,
};
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    actions::Entry,
    blocking, domains,
    slice::{self, Owner},
};
use crate::hosting::{
    domains::{
        SiteOptions,
        options::{self, AssetCache, Header, UrlMode},
    },
    systemd::valid_command,
};

/// A change of a domain's runtime; fields left out stay as they are.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuntimeChange {
    #[serde(default)]
    pub domain_id: i64,
    /// `static`, `php`, `node` or `container`.
    pub runtime: Option<String>,
    /// node: shell command (default `npm start`).
    pub command: Option<String>,
    /// node: working directory relative to the subscription home (`.` = the home).
    pub workdir: Option<String>,
    /// Replaces all variables. A secret given with `value: null` keeps its stored value.
    pub env: Option<Vec<EnvVar>>,
    pub static_fallback: Option<bool>,
    pub restart_on_deploy: Option<bool>,
    /// Per-site memory limit in MiB (16-1048576; `null` clears). node: `MemoryMax` of the app and
    /// of each extra process. container: same as `container.memory_mb`, which wins if both are given.
    #[serde(default, deserialize_with = "crate::core::some")]
    pub memory_mb: Option<Option<i32>>,
    /// container: image source, port, volumes, memory limit (fields left out stay).
    pub container: Option<ContainerChange>,
    /// `files`, `clean_urls` or `spa` (static runtime only).
    pub url_mode: Option<String>,
    /// Replaces all response headers.
    pub headers: Option<Vec<Header>>,
    /// `off` or `sensible`.
    pub asset_cache: Option<String>,
}

/// Lock id that serializes port assignment across the panel.
const PORT_LOCK: i64 = 0x6d74_7270; // "mtrp"

pub(super) fn workdir(raw: &str) -> CoreResult<String> {
    let w = raw.trim().trim_matches('/');
    let w = if w.is_empty() { "." } else { w };
    if !host::valid_workdir(std::path::Path::new(w)) || w.len() > 255 {
        return Err(CoreError::invalid(
            "working directory must be a relative path of letters, digits, '.', '_' and '-'",
        ));
    }
    Ok(w.to_string())
}

/// Merges the given variables with the stored ones (secret values without a new value keep
/// the stored one) and rejects duplicates and secrets without any value.
pub(super) fn merge_env(given: Vec<EnvVar>, stored: &[EnvVar]) -> CoreResult<Vec<EnvVar>> {
    let mut seen = HashSet::new();
    given
        .into_iter()
        .map(|v| {
            let key = v.key.trim().to_string();
            if !seen.insert(key.clone()) {
                return Err(CoreError::invalid(format!("variable {key} is given twice")));
            }
            let value = match v.value {
                Some(value) => value,
                None => {
                    let previous = stored.iter().find(|s| s.key == key).ok_or_else(|| {
                        CoreError::invalid(format!("variable {key} needs a value"))
                    })?;
                    if previous.secret && !v.secret {
                        return Err(CoreError::invalid(format!(
                            "enter the value of {key} again to make it visible"
                        )));
                    }
                    previous.value.clone().ok_or_else(|| {
                        CoreError::invalid(format!("variable {key} needs a value"))
                    })?
                }
            };
            Ok(EnvVar {
                key,
                value: Some(value),
                secret: v.secret,
            })
        })
        .collect()
}

/// Response headers with canonical names and trimmed values; refuses names off the allowlist,
/// unsafe values and duplicates.
fn headers(given: Vec<Header>) -> CoreResult<Vec<Header>> {
    if given.len() > options::MAX_HEADERS {
        return Err(CoreError::invalid("at most 20 response headers"));
    }
    let mut out: Vec<Header> = Vec::with_capacity(given.len());
    for h in given {
        let Some(name) = options::canonical_header(&h.name) else {
            return Err(CoreError::invalid(format!(
                "header {} is not allowed (allowed: {})",
                h.name.trim(),
                options::ALLOWED_HEADERS.join(", ")
            )));
        };
        if out.iter().any(|o| o.name == name) {
            return Err(CoreError::invalid(format!("header {name} is given twice")));
        }
        let value = h.value.trim().to_string();
        if let Some(problem) = options::value_problem(&value) {
            return Err(CoreError::invalid(format!("value of {name} {problem}")));
        }
        out.push(Header {
            name: name.to_string(),
            value,
        });
    }
    Ok(out)
}

/// The serving options from the current ones and a change.
fn site_options(
    current: &SiteOptions,
    ch: &mut RuntimeChange,
    runtime: &str,
) -> CoreResult<SiteOptions> {
    let url_mode = match ch.url_mode.take() {
        Some(m) => UrlMode::parse(&m)
            .ok_or_else(|| CoreError::invalid("URL mode must be files, clean_urls or spa"))?,
        None => current.url_mode,
    };
    if url_mode == UrlMode::Spa && runtime != "static" {
        return Err(CoreError::invalid(
            "the SPA fallback needs the static runtime (PHP and node apps route requests themselves)",
        ));
    }
    let asset_cache = match ch.asset_cache.take() {
        Some(c) => AssetCache::parse(&c)
            .ok_or_else(|| CoreError::invalid("asset cache must be off or sensible"))?,
        None => current.asset_cache,
    };
    let headers = match ch.headers.take() {
        Some(h) => headers(h)?,
        None => current.headers.clone(),
    };
    let o = SiteOptions {
        url_mode,
        headers,
        asset_cache,
    };
    o.validate()
        .map_err(|e| CoreError::invalid(e.to_string()))?;
    Ok(o)
}

/// The new settings from the current ones and a change (no DB, no ports).
fn apply(current: &Settings, mut ch: RuntimeChange) -> CoreResult<Settings> {
    let runtime = ch
        .runtime
        .take()
        .map(|r| r.trim().to_lowercase())
        .unwrap_or_else(|| current.runtime.clone());
    if !RUNTIMES.contains(&runtime.as_str()) {
        return Err(CoreError::invalid(
            "runtime must be static, php, node or container",
        ));
    }
    let options = site_options(&current.options, &mut ch, &runtime)?;
    let command = match ch.command {
        Some(c) if c.trim().is_empty() => DEFAULT_COMMAND.to_string(),
        Some(c) => c.trim().to_string(),
        None => current.command.clone(),
    };
    valid_command(&command).map_err(|e| CoreError::invalid(e.to_string()))?;
    let workdir = match ch.workdir {
        Some(w) => workdir(&w)?,
        None => current.workdir.clone(),
    };
    let env = match ch.env {
        Some(given) => merge_env(given, &current.env)?,
        None => current.env.clone(),
    };
    let memory_mb = ch.memory_mb.unwrap_or(current.memory_mb);
    if memory_mb.is_some_and(|m| !(16..=1_048_576).contains(&m)) {
        return Err(CoreError::invalid("memory limit must be 16-1048576 MiB"));
    }
    // A container's limit lives in its settings; the node value is kept meanwhile.
    let node_memory = if runtime == "container" {
        current.memory_mb
    } else {
        memory_mb
    };
    Ok(Settings {
        port: if runtime == "node" || runtime == "container" {
            current.port
        } else {
            None
        },
        runtime,
        command,
        workdir,
        env,
        static_fallback: ch.static_fallback.unwrap_or(current.static_fallback),
        restart_on_deploy: ch.restart_on_deploy.unwrap_or(current.restart_on_deploy),
        running: current.running,
        memory_mb: node_memory,
        options,
    })
}

/// Picks a free port from the pool that no other site holds. Serialized by an advisory lock
/// held until the transaction ends; the unique constraint backs it up.
pub(crate) async fn assign_port(tx: &mut Transaction<'_, Postgres>) -> CoreResult<i32> {
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(PORT_LOCK)
        .execute(&mut **tx)
        .await?;
    let used: Vec<i32> = sqlx::query_scalar(
        "SELECT port FROM site_runtimes WHERE port IS NOT NULL
         UNION SELECT port FROM site_processes WHERE port IS NOT NULL
         UNION SELECT port FROM compose_routes",
    )
    .fetch_all(&mut **tx)
    .await?;
    let used: HashSet<u16> = used
        .into_iter()
        .filter_map(|p| u16::try_from(p).ok())
        .collect();
    let port = blocking("no free app port", move || {
        host::pick_free_port(host::range_from_env(), &used)
    })
    .await?;
    Ok(i32::from(port))
}

/// Locks the domain's subscription and loads the domain and its settings.
pub(super) async fn lock(
    tx: &mut Transaction<'_, Postgres>,
    domain_id: i64,
) -> CoreResult<(Owner, Site, Settings, Option<Row>)> {
    let d = site(tx, domain_id).await?;
    let owner = slice::lock(tx, d.subscription_id).await?;
    if d.kind == "redirect" {
        return Err(CoreError::invalid("a redirect has no runtime"));
    }
    let (s, row) = settings(tx, &d).await?;
    Ok((owner, d, s, row))
}

async fn save(tx: &mut Transaction<'_, Postgres>, domain_id: i64, s: &Settings) -> CoreResult<()> {
    let env = seal_env(&s.env)?;
    let headers =
        serde_json::to_value(&s.options.headers).map_err(|e| CoreError::Internal(e.to_string()))?;
    sqlx::query(
        "INSERT INTO site_runtimes (domain_id, runtime, command, workdir, env, port,
                                    static_fallback, restart_on_deploy, running,
                                    url_mode, headers, asset_cache, memory_mb)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
         ON CONFLICT (domain_id) DO UPDATE SET
             runtime = EXCLUDED.runtime, command = EXCLUDED.command,
             workdir = EXCLUDED.workdir, env = EXCLUDED.env, port = EXCLUDED.port,
             static_fallback = EXCLUDED.static_fallback,
             restart_on_deploy = EXCLUDED.restart_on_deploy, running = EXCLUDED.running,
             url_mode = EXCLUDED.url_mode, headers = EXCLUDED.headers,
             asset_cache = EXCLUDED.asset_cache, memory_mb = EXCLUDED.memory_mb,
             updated_at = now()",
    )
    .bind(domain_id)
    .bind(&s.runtime)
    .bind(&s.command)
    .bind(&s.workdir)
    .bind(env)
    .bind(s.port)
    .bind(s.static_fallback)
    .bind(s.restart_on_deploy)
    .bind(s.running)
    .bind(s.options.url_mode.as_str())
    .bind(headers)
    .bind(s.options.asset_cache.as_str())
    .bind(s.memory_mb)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Changes the runtime and/or the app settings of a domain (`app.set`). For `node` a port is
/// assigned on first use, the service is (re)written and restarted while it should run, and
/// nginx proxies to it; leaving `node` removes the service and frees the port. Environment
/// values never reach the action log.
pub async fn set(core: &Core, actor: &Actor, change: RuntimeChange) -> CoreResult<AppView> {
    crate::core::access::domain(core, actor, change.domain_id).await?;
    let mut log = Entry::new("app.set");
    log.set_target("domain", change.domain_id);
    if let Some(r) = &change.runtime {
        log.detail("runtime", r.trim());
    }
    if let Some(env) = &change.env {
        log.detail("env_vars", env.len());
    }
    if let Some(c) = &change.container {
        if let Some(src) = &c.source {
            log.detail("source", src.trim());
        }
        if let Some(i) = &c.image {
            log.detail("image", i.trim());
        }
    }
    if let Some(m) = change.memory_mb {
        log.detail("memory_mb", m);
    }
    if let Some(m) = &change.url_mode {
        log.detail("url_mode", m.trim());
    }
    if let Some(h) = &change.headers {
        // Names only: values may be long policies.
        let names: Vec<&str> = h.iter().map(|h| h.name.trim()).collect();
        log.detail("headers", names.join(", "));
    }
    if let Some(c) = &change.asset_cache {
        log.detail("asset_cache", c.trim());
    }
    let id = change.domain_id;
    let result = configure(core, &mut log, change).await;
    crate::core::security::loopback_changed();
    log.finish(core, actor, result).await?;
    get(core, id).await
}

async fn configure(core: &Core, log: &mut Entry, mut change: RuntimeChange) -> CoreResult<()> {
    let mut tx = core.db.begin().await?;
    let (owner, d, current, _) = lock(&mut tx, change.domain_id).await?;
    log.label(&d.name);
    log.set_subscription(owner.id);
    let mut container_change = change.container.take();
    let limit = change.memory_mb;
    let mut next = apply(&current, change)?;
    if next.is_container()
        && let Some(m) = limit
    {
        // A container's limit lives with its settings; an explicit container.memory_mb wins.
        let c = container_change.get_or_insert_with(Default::default);
        c.memory_mb.get_or_insert(m);
    }
    log.detail("runtime", &next.runtime);
    if next.is_app()
        && let Some(stack) = crate::core::stacks::routed(&mut tx, d.id).await?
    {
        return Err(CoreError::conflict(format!(
            "{} is served by the stack {stack}; unexpose it there first",
            d.name
        )));
    }
    if next.is_container() && !current.is_container() && !container::available() {
        return Err(CoreError::conflict(
            "containers are not enabled on this server (run the installer again with --containers)",
        ));
    }
    if next.is_app() && next.port.is_none() {
        next.port = Some(assign_port(&mut tx).await?);
    }
    if next.is_app() {
        log.detail("port", next.port);
    }
    save(&mut tx, d.id, &next).await?;
    let stored = container::load(&mut tx, d.id).await?;
    let containers = match (container_change, &stored) {
        (Some(ch), _) => Some(container::apply(&stored.clone().unwrap_or_default(), ch)?),
        (None, None) if next.is_container() => Some(Default::default()),
        _ => None,
    };
    if let Some(c) = &containers {
        container::save(&mut tx, d.id, c).await?;
    }

    // The container is built and started after the commit (a build takes a while and may fail
    // without losing the settings); here only its units are written and checked.
    let mut build = None;
    if next.is_node() {
        let spec = spec(&owner, &d.name, &next)?;
        install(core, &owner, spec, next.running && owner.active()).await?;
        // Extra processes share the site's environment: rewrite and restart them with it.
        let procs = processes::load(&mut tx, d.id).await?;
        processes::install_all(core, &owner, &d.name, &next, &procs).await?;
    } else if next.is_container() {
        let c = containers.or(stored).unwrap_or_default();
        let wire = container::spec(&owner, &d.name, &d.docroot_dir(), &next, &c)?;
        if current.is_node() {
            // Process rows stay (and come back with node); their units go.
            super::remove_domain(core, &mut tx, d.id, &d.name).await?;
        }
        container::install(core, &owner, wire.clone(), false, false).await?;
        if next.running && owner.active() {
            build = Some(wire);
        }
    } else if current.is_app() {
        super::remove_domain(core, &mut tx, d.id, &d.name).await?;
    }
    // Re-render the vhosts (sees this transaction's runtime row).
    domains::sync(core, &mut tx, owner.id, &owner.status).await?;
    tx.commit().await?;
    if let Some(wire) = build {
        container::install(core, &owner, wire, true, true).await?;
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum Verb {
    Start,
    Stop,
    Restart,
}

async fn control(core: &Core, log: &mut Entry, domain_id: i64, verb: Verb) -> CoreResult<()> {
    let mut tx = core.db.begin().await?;
    let (owner, d, mut s, _) = lock(&mut tx, domain_id).await?;
    log.label(&d.name);
    log.set_subscription(owner.id);
    if !s.is_app() {
        return Err(CoreError::conflict("the domain does not run an app"));
    }
    if verb != Verb::Stop && !owner.active() {
        return Err(CoreError::conflict("the subscription is suspended"));
    }
    s.running = verb != Verb::Stop;
    save(&mut tx, d.id, &s).await?;
    let procs = processes::load(&mut tx, d.id).await?;
    let hosting = core.host();
    match verb {
        Verb::Stop => {
            let (user, name) = (owner.sys_user.clone(), d.name.clone());
            blocking("stopping the app failed", move || {
                hosting.app_running(&user, &name, None, false)
            })
            .await?;
            if s.is_node() {
                let names = procs.iter().map(|p| p.name.clone()).collect();
                processes::halt_all(core, &owner.sys_user, &d.name, names, false).await?;
            }
        }
        Verb::Start | Verb::Restart if s.is_container() => {
            // Rebuild (or pull) first: the old container keeps serving until the build is done.
            let c = container::load(&mut tx, d.id).await?.unwrap_or_default();
            let wire = container::spec(&owner, &d.name, &d.docroot_dir(), &s, &c)?;
            tx.commit().await?;
            return container::install(core, &owner, wire, true, true).await;
        }
        Verb::Start | Verb::Restart => {
            // Units may be missing (restored database, manual cleanup): rewrite them first.
            let spec = spec(&owner, &d.name, &s)?;
            slice::ensure(core, &owner).await?;
            let restart = verb == Verb::Restart;
            blocking("starting the app failed", move || {
                let (user, domain) = (spec.user.clone(), spec.domain.clone());
                hosting.app_install(spec, restart)?;
                hosting.app_running(&user, &domain, None, true)
            })
            .await?;
            // The site's processes start (restart) with it; stopped ones stay stopped.
            processes::install_all(core, &owner, &d.name, &s, &procs).await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

async fn run_verb(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
    action: &'static str,
    verb: Verb,
) -> CoreResult<AppView> {
    let mut log = Entry::new(action);
    log.set_target("domain", domain_id);
    let result = control(core, &mut log, domain_id, verb).await;
    log.finish(core, actor, result).await?;
    get(core, domain_id).await
}

/// Starts the app (and keeps it running across reboots).
pub async fn start(core: &Core, actor: &Actor, domain_id: i64) -> CoreResult<AppView> {
    crate::core::access::domain(core, actor, domain_id).await?;
    run_verb(core, actor, domain_id, "app.start", Verb::Start).await
}

/// Stops the app; it stays stopped (also after resume) until started again.
pub async fn stop(core: &Core, actor: &Actor, domain_id: i64) -> CoreResult<AppView> {
    crate::core::access::domain(core, actor, domain_id).await?;
    run_verb(core, actor, domain_id, "app.stop", Verb::Stop).await
}

pub async fn restart(core: &Core, actor: &Actor, domain_id: i64) -> CoreResult<AppView> {
    crate::core::access::domain(core, actor, domain_id).await?;
    run_verb(core, actor, domain_id, "app.restart", Verb::Restart).await
}

/// Restart with a caller-built log entry (deploy hook).
pub(super) async fn restart_app(core: &Core, log: &mut Entry, domain_id: i64) -> CoreResult<()> {
    control(core, log, domain_id, Verb::Restart).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn current() -> Settings {
        Settings {
            runtime: "php".into(),
            command: DEFAULT_COMMAND.into(),
            workdir: "httpdocs".into(),
            env: vec![EnvVar {
                key: "TOKEN".into(),
                value: Some("old".into()),
                secret: true,
            }],
            port: Some(20001),
            static_fallback: false,
            restart_on_deploy: true,
            running: true,
            memory_mb: None,
            options: SiteOptions::default(),
        }
    }

    fn change() -> RuntimeChange {
        RuntimeChange::default()
    }

    #[test]
    fn runtime_and_fields() {
        let s = apply(
            &current(),
            RuntimeChange {
                runtime: Some(" Node ".into()),
                command: Some(" node server.js ".into()),
                workdir: Some("/apps/api/".into()),
                ..change()
            },
        )
        .unwrap();
        assert_eq!(s.runtime, "node");
        assert_eq!(s.command, "node server.js");
        assert_eq!(s.workdir, "apps/api");
        assert_eq!(s.port, Some(20001));
        let off = apply(
            &current(),
            RuntimeChange {
                runtime: Some("static".into()),
                ..change()
            },
        )
        .unwrap();
        assert_eq!(off.port, None, "leaving node frees the port");
        let blank = apply(
            &current(),
            RuntimeChange {
                command: Some("  ".into()),
                workdir: Some("".into()),
                ..change()
            },
        )
        .unwrap();
        assert_eq!(
            (blank.command.as_str(), blank.workdir.as_str()),
            ("npm start", ".")
        );
    }

    #[test]
    fn memory_limit_of_a_node_site() {
        let node = |m| RuntimeChange {
            runtime: Some("node".into()),
            memory_mb: m,
            ..change()
        };
        let s = apply(&current(), node(Some(Some(256)))).unwrap();
        assert_eq!(s.memory_mb, Some(256));
        let kept = apply(&s, RuntimeChange::default()).unwrap();
        assert_eq!(kept.memory_mb, Some(256), "left out stays");
        let cleared = apply(&s, node(Some(None))).unwrap();
        assert_eq!(cleared.memory_mb, None, "null clears");
        for bad in [0, 15, 1_048_577, -1] {
            assert!(apply(&current(), node(Some(Some(bad)))).is_err(), "{bad}");
        }
        assert!(apply(&current(), node(Some(Some(16)))).is_ok());
        assert!(apply(&current(), node(Some(Some(1_048_576)))).is_ok());
        // The container keeps its own limit; the node value stays for a later switch back.
        let c = apply(
            &s,
            RuntimeChange {
                runtime: Some("container".into()),
                memory_mb: Some(Some(900)),
                ..change()
            },
        )
        .unwrap();
        assert_eq!(c.memory_mb, Some(256));
    }

    #[test]
    fn memory_limit_deserializes_null_as_clear() {
        let ch: RuntimeChange = serde_json::from_str(r#"{"memory_mb": null}"#).unwrap();
        assert_eq!(ch.memory_mb, Some(None));
        let ch: RuntimeChange = serde_json::from_str(r#"{"memory_mb": 512}"#).unwrap();
        assert_eq!(ch.memory_mb, Some(Some(512)));
        let ch: RuntimeChange = serde_json::from_str("{}").unwrap();
        assert_eq!(ch.memory_mb, None);
    }

    #[test]
    fn rejects_bad_values() {
        let bad = |ch: RuntimeChange| assert!(apply(&current(), ch).is_err());
        bad(RuntimeChange {
            runtime: Some("python".into()),
            ..change()
        });
        for w in ["../etc", "a/../b", "a b", "a;b", "~"] {
            bad(RuntimeChange {
                workdir: Some(w.into()),
                ..change()
            });
        }
        bad(RuntimeChange {
            command: Some("a\0b".into()),
            ..change()
        });
    }

    #[test]
    fn serving_options() {
        let h = |name: &str, value: &str| Header {
            name: name.into(),
            value: value.into(),
        };
        let s = apply(
            &current(),
            RuntimeChange {
                runtime: Some("static".into()),
                url_mode: Some("spa".into()),
                asset_cache: Some("sensible".into()),
                headers: Some(vec![
                    h(" x-robots-tag ", " noindex, nofollow "),
                    h(
                        "Content-Security-Policy",
                        "default-src 'self'; img-src data:",
                    ),
                ]),
                ..change()
            },
        )
        .unwrap();
        assert_eq!(s.options.url_mode, UrlMode::Spa);
        assert_eq!(s.options.asset_cache, AssetCache::Sensible);
        assert_eq!(s.options.headers[0], h("X-Robots-Tag", "noindex, nofollow"));
        // Unchanged fields keep their values.
        let kept = apply(&s, change()).unwrap();
        assert_eq!(kept.options, s.options);
        // SPA needs the static runtime (also when only the runtime changes).
        assert!(
            apply(
                &s,
                RuntimeChange {
                    runtime: Some("php".into()),
                    ..change()
                }
            )
            .is_err()
        );
        let bad = |ch: RuntimeChange| {
            let shown = format!("{ch:?}");
            assert!(apply(&current(), ch).is_err(), "{shown}");
        };
        bad(RuntimeChange {
            url_mode: Some("spa".into()),
            ..change()
        });
        bad(RuntimeChange {
            url_mode: Some("pretty".into()),
            ..change()
        });
        bad(RuntimeChange {
            asset_cache: Some("forever".into()),
            ..change()
        });
        for (name, value) in [
            ("Set-Cookie", "a=b"),
            ("Connection", "close"),
            ("Cache-Control", "no-store"),
            ("X-Robots-Tag", "noindex\nadd_header Set-Cookie a=b"),
            (
                "X-Robots-Tag",
                "noindex\\\" always; add_header Set-Cookie \"a",
            ),
            ("X-Robots-Tag", "$cookie_session"),
            ("X-Robots-Tag", ""),
        ] {
            bad(RuntimeChange {
                headers: Some(vec![h(name, value)]),
                ..change()
            });
        }
        bad(RuntimeChange {
            headers: Some(vec![h("X-Robots-Tag", "a"), h("x-robots-tag", "b")]),
            ..change()
        });
        let quoted = apply(
            &current(),
            RuntimeChange {
                headers: Some(vec![h(
                    "X-Robots-Tag",
                    "a\" always; add_header Set-Cookie \"b",
                )]),
                ..change()
            },
        )
        .unwrap();
        assert_eq!(
            quoted.options.headers.len(),
            1,
            "quotes are escaped when rendered"
        );
    }

    #[test]
    fn env_merge_keeps_secrets() {
        let stored = current().env;
        let merged = merge_env(
            vec![
                EnvVar {
                    key: "TOKEN".into(),
                    value: None,
                    secret: true,
                },
                EnvVar {
                    key: " PORT_X ".into(),
                    value: Some("1".into()),
                    secret: false,
                },
            ],
            &stored,
        )
        .unwrap();
        assert_eq!(merged[0].value.as_deref(), Some("old"));
        assert_eq!(merged[1].key, "PORT_X");
        let expose_without_value = vec![EnvVar {
            key: "TOKEN".into(),
            value: None,
            secret: false,
        }];
        assert!(merge_env(expose_without_value, &stored).is_err());
        let missing = vec![EnvVar {
            key: "NEW".into(),
            value: None,
            secret: true,
        }];
        assert!(merge_env(missing, &stored).is_err());
        let twice = vec![
            EnvVar {
                key: "A".into(),
                value: Some("1".into()),
                secret: false,
            },
            EnvVar {
                key: "A".into(),
                value: Some("2".into()),
                secret: false,
            },
        ];
        assert!(merge_env(twice, &stored).is_err());
    }
}
