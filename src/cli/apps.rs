//! `metrial app ...`: site runtimes (static / php / node / container) and app services over the
//! core.

use super::args::Args;
use super::output::{Table, fields, opt};
use super::parse::confirmed;
use super::run::show;
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    apps::{
        self, AppView, ContainerChange, EnvTarget, EnvValue, EnvVar, ProcessChange, Route,
        RuntimeChange, VolumeInput,
    },
    domains, subscriptions,
};
use crate::hosting::domains::options::Header;

#[derive(Debug, PartialEq)]
pub enum AppOp {
    List(String),
    Show(String),
    Set {
        domain: String,
        change: Box<RuntimeChange>,
        /// `KEY=VALUE` or retained secret `KEY` lines (`-` = stdin); replaces all variables.
        env_file: Option<String>,
        /// Keys from the env file whose values are secret.
        secret: Vec<String>,
        /// `Name: value` lines (`-` = stdin); replaces all response headers.
        headers_file: Option<String>,
    },
    Start(String),
    Stop(String),
    Restart(String),
    Logs(String, Option<usize>),
    /// `app process <verb> <domain> <name>`.
    Process {
        domain: String,
        name: String,
        op: ProcessOp,
    },
    Env {
        domain: String,
        process: Option<String>,
        build: bool,
        op: EnvOp,
    },
}

#[derive(Debug, PartialEq)]
pub enum EnvOp {
    List,
    Set(Vec<EnvValue>),
    SetStdin { key: String, secret: Option<bool> },
    Unset(Vec<String>),
}

#[derive(Debug, PartialEq)]
pub enum ProcessOp {
    Set {
        change: ProcessChange,
        env_file: Option<String>,
        secret: Vec<String>,
    },
    Remove,
    Start,
    Stop,
    Restart,
    Logs(Option<usize>),
}

fn secret_keys(a: &mut Args) -> Result<Vec<String>, String> {
    Ok(a.value("secret")?
        .map(|s| s.split(',').map(|k| k.trim().to_string()).collect())
        .unwrap_or_default())
}

fn parse_process(a: &mut Args) -> Result<AppOp, String> {
    let verb = a.required("process command (set, remove, start, stop, restart, logs)")?;
    let domain = a.required("domain")?;
    let name = a.required("process name")?;
    let op = match verb.as_str() {
        "set" => {
            let strip = on_off(a, "strip-prefix")?;
            let routes = a.value("routes")?.map(|r| {
                r.split(',')
                    .map(str::trim)
                    .filter(|p| !p.is_empty())
                    // `=/health` is exact; --strip-prefix applies to the prefixes only.
                    .map(|p| Route {
                        path: p.to_string(),
                        strip_prefix: strip.unwrap_or(false) && !p.starts_with('='),
                        exact: false,
                    })
                    .collect::<Vec<_>>()
            });
            if strip.is_some() && routes.is_none() {
                return Err("--strip-prefix needs --routes".into());
            }
            let change = ProcessChange {
                command: a.value("command")?,
                workdir: a.value("workdir")?,
                port: on_off(a, "port")?,
                routes,
                ..ProcessChange::default()
            };
            let env_file = a.value("env-file")?;
            let secret = secret_keys(a)?;
            if !secret.is_empty() && env_file.is_none() {
                return Err("--secret needs --env-file".into());
            }
            ProcessOp::Set {
                change,
                env_file,
                secret,
            }
        }
        "remove" => {
            confirmed(a, "app process remove")?;
            ProcessOp::Remove
        }
        "start" => ProcessOp::Start,
        "stop" => ProcessOp::Stop,
        "restart" => ProcessOp::Restart,
        "logs" => ProcessOp::Logs(a.number("lines")?),
        _ => return Err(format!("unknown command 'app process {verb}'")),
    };
    Ok(AppOp::Process { domain, name, op })
}

fn read_env(path: &str, secret: &[String]) -> CoreResult<Vec<EnvVar>> {
    parse_env_file(&read_input(path)?, secret, true).map_err(CoreError::invalid)
}

fn parse_env_op(a: &mut Args) -> Result<AppOp, String> {
    let verb = a.required("env command (list, set, unset)")?;
    let domain = a.required("domain")?;
    let process = a.value("process")?;
    let build = a.switch("build")?;
    EnvTarget::select(process.as_deref(), build).map_err(|e| e.to_string())?;
    let op = match verb.as_str() {
        "list" => EnvOp::List,
        "set" => {
            let secret = a.switch("secret")?.then_some(true);
            let value_stdin = a.switch("value-stdin")?;
            let pairs: Vec<_> = std::iter::from_fn(|| a.next()).collect();
            if value_stdin {
                let [key] = pairs.as_slice() else {
                    return Err("--value-stdin needs exactly one KEY".into());
                };
                if key.contains('=') {
                    return Err("--value-stdin needs KEY without =VALUE".into());
                }
                EnvOp::SetStdin {
                    key: key.clone(),
                    secret,
                }
            } else {
                if pairs.is_empty() {
                    return Err("give at least one KEY=VALUE".into());
                }
                let vars = pairs
                    .iter()
                    .map(|pair| {
                        let (key, value) = pair.split_once('=').ok_or("expected KEY=VALUE")?;
                        Ok(EnvValue {
                            key: key.into(),
                            value: value.into(),
                            secret,
                        })
                    })
                    .collect::<Result<_, &str>>()?;
                EnvOp::Set(vars)
            }
        }
        "unset" => {
            let keys: Vec<_> = std::iter::from_fn(|| a.next()).collect();
            if keys.is_empty() {
                return Err("give at least one KEY".into());
            }
            EnvOp::Unset(keys)
        }
        _ => return Err(format!("unknown command 'app env {verb}'")),
    };
    Ok(AppOp::Env {
        domain,
        process,
        build,
        op,
    })
}

fn on_off(a: &mut Args, name: &str) -> Result<Option<bool>, String> {
    a.value(name)?
        .map(|v| match v.as_str() {
            "on" => Ok(true),
            "off" => Ok(false),
            _ => Err(format!("--{name} must be on or off")),
        })
        .transpose()
}

/// `name:/target[:folder]`, comma-separated; an empty value removes all volumes.
pub fn parse_volumes(raw: &str) -> Result<Vec<VolumeInput>, String> {
    raw.split(',')
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| {
            let mut parts = v.splitn(3, ':');
            let name = parts.next().unwrap_or_default().trim().to_string();
            let target = parts
                .next()
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
                .ok_or(format!(
                    "--volumes {v}: expected name:/container/path[:folder]"
                ))?;
            let path = parts.next().map(|p| p.trim().to_string());
            Ok(VolumeInput { name, path, target })
        })
        .collect()
}

fn list(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(String::from)
        .collect()
}

fn container_change(a: &mut Args) -> Result<Option<ContainerChange>, String> {
    let ch = ContainerChange {
        source: a.value("source")?,
        image: a.value("image")?,
        context: a.value("context")?,
        dockerfile: a.value("dockerfile")?,
        container_port: a.number("container-port")?,
        memory_mb: None,
        volumes: a.value("volumes")?.map(|v| parse_volumes(&v)).transpose()?,
        // Comma-separated; an empty value removes all.
        cap_add: a.value("cap-add")?.map(|v| list(&v)),
        devices: a.value("devices")?.map(|v| list(&v)),
        unmask: on_off(a, "unmask")?,
    };
    Ok((ch != ContainerChange::default()).then_some(ch))
}

pub fn parse(verb: &str, a: &mut Args) -> Result<AppOp, String> {
    Ok(match verb {
        "list" => AppOp::List(a.required("subscription")?),
        "show" => AppOp::Show(a.required("domain")?),
        "set" => {
            let domain = a.required("domain")?;
            let change = RuntimeChange {
                domain_id: 0,
                runtime: a.value("runtime")?,
                command: a.value("command")?,
                workdir: a.value("workdir")?,
                env: None,
                static_fallback: on_off(a, "static-fallback")?,
                restart_on_deploy: on_off(a, "restart-on-deploy")?,
                // node or container; 0 clears the per-site limit.
                memory_mb: a.number::<i32>("memory-mb")?.map(|m| (m != 0).then_some(m)),
                container: container_change(a)?,
                url_mode: a.value("url-mode")?,
                headers: a.switch("no-headers")?.then(Vec::new),
                asset_cache: a.value("asset-cache")?,
            };
            let headers_file = a.value("headers-file")?;
            if headers_file.is_some() && change.headers.is_some() {
                return Err("--headers-file and --no-headers exclude each other".into());
            }
            let env_file = a.value("env-file")?;
            let secret = secret_keys(a)?;
            if !secret.is_empty() && env_file.is_none() {
                return Err("--secret needs --env-file".into());
            }
            if change == RuntimeChange::default() && env_file.is_none() && headers_file.is_none() {
                return Err("nothing to change".into());
            }
            AppOp::Set {
                domain,
                change: Box::new(change),
                env_file,
                secret,
                headers_file,
            }
        }
        "start" => AppOp::Start(a.required("domain")?),
        "stop" => AppOp::Stop(a.required("domain")?),
        "restart" => AppOp::Restart(a.required("domain")?),
        "logs" => AppOp::Logs(a.required("domain")?, a.number("lines")?),
        "process" => parse_process(a)?,
        "env" => parse_env_op(a)?,
        _ => return Err(format!("unknown command 'app {verb}'")),
    })
}

/// `Name: value` lines; blank lines and `#` comments are skipped. Names and values are
/// checked by the core.
pub fn parse_headers(text: &str) -> Result<Vec<Header>, String> {
    text.lines()
        .enumerate()
        .map(|(n, l)| (n, l.trim()))
        .filter(|(_, l)| !l.is_empty() && !l.starts_with('#'))
        .map(|(n, l)| {
            let (name, value) = l
                .split_once(':')
                .ok_or(format!("line {}: expected Name: value", n + 1))?;
            Ok(Header {
                name: name.trim().to_string(),
                value: value.trim().to_string(),
            })
        })
        .collect()
}

fn read_input(path: &str) -> CoreResult<String> {
    match path {
        "-" => std::io::read_to_string(std::io::stdin())
            .map_err(|e| CoreError::Internal(e.to_string())),
        p => std::fs::read_to_string(p).map_err(|e| CoreError::invalid(format!("{p}: {e}"))),
    }
}

pub fn parse_env(text: &str, secret: &[String]) -> Result<Vec<EnvVar>, String> {
    parse_env_file(text, secret, false)
}

fn parse_env_file(text: &str, secret: &[String], keep_keys: bool) -> Result<Vec<EnvVar>, String> {
    let out: Vec<_> = parse_dotenv(text, keep_keys)?
        .into_iter()
        .map(|(key, value)| EnvVar {
            secret: value.is_none() || secret.contains(&key),
            key,
            value,
        })
        .collect();
    if let Some(k) = secret.iter().find(|k| !out.iter().any(|v| &v.key == *k)) {
        return Err(format!("--secret {k} is not in the env file"));
    }
    Ok(out)
}

/// Parses `KEY=VALUE` lines (blank lines, comments, `export` and surrounding quotes allowed).
/// With `keep_keys`, a bare key has no value, distinct from an explicit empty value.
pub(super) fn parse_dotenv(
    text: &str,
    keep_keys: bool,
) -> Result<Vec<(String, Option<String>)>, String> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line);
        let Some((k, v)) = line.split_once('=') else {
            let key = line.trim();
            if keep_keys && crate::hosting::runtime::valid_env_key(key) {
                out.push((key.to_string(), None));
                continue;
            }
            let expected = if keep_keys {
                "KEY=VALUE or a bare KEY"
            } else {
                "KEY=VALUE"
            };
            return Err(format!("line {}: expected {expected}", n + 1));
        };
        let v = v.trim();
        let v = v
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .or_else(|| v.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
            .unwrap_or(v);
        out.push((k.trim().to_string(), Some(v.to_string())));
    }
    Ok(out)
}

pub async fn run(core: &Core, op: AppOp, as_json: bool) -> CoreResult<()> {
    let actor = &Actor::Cli;
    match op {
        AppOp::List(key) => {
            let id = subscriptions::resolve(core, &key).await?;
            show(as_json, &apps::list(core, id).await?, |l| table(l));
        }
        AppOp::Show(key) => {
            let id = domains::resolve(core, &key).await?;
            show(as_json, &apps::get(core, id).await?, view);
        }
        AppOp::Set {
            domain,
            mut change,
            env_file,
            secret,
            headers_file,
        } => {
            change.domain_id = domains::resolve(core, &domain).await?;
            if env_file.as_deref() == Some("-") && headers_file.as_deref() == Some("-") {
                return Err(CoreError::invalid(
                    "only one of --env-file and --headers-file can read stdin",
                ));
            }
            if let Some(path) = env_file {
                change.env = Some(read_env(&path, &secret)?);
            }
            if let Some(path) = headers_file {
                let text = read_input(&path)?;
                change.headers = Some(parse_headers(&text).map_err(CoreError::invalid)?);
            }
            show(as_json, &apps::set(core, actor, *change).await?, view);
        }
        AppOp::Start(key) => {
            let id = domains::resolve(core, &key).await?;
            show(as_json, &apps::start(core, actor, id).await?, view);
        }
        AppOp::Stop(key) => {
            let id = domains::resolve(core, &key).await?;
            show(as_json, &apps::stop(core, actor, id).await?, view);
        }
        AppOp::Restart(key) => {
            let id = domains::resolve(core, &key).await?;
            show(as_json, &apps::restart(core, actor, id).await?, view);
        }
        AppOp::Logs(key, lines) => {
            let id = domains::resolve(core, &key).await?;
            show(as_json, &apps::logs(core, id, lines).await?, log_lines);
        }
        AppOp::Env {
            domain,
            process,
            build,
            op,
        } => {
            let target = EnvTarget::select(process.as_deref(), build)?;
            let id = domains::resolve(core, &domain).await?;
            let env = match op {
                EnvOp::List => apps::env_list(core, actor, id, target).await?,
                EnvOp::Set(env) => apps::env_set(core, actor, id, target, env).await?,
                EnvOp::SetStdin { key, secret } => {
                    let value = read_input("-")?;
                    apps::env_set(
                        core,
                        actor,
                        id,
                        target,
                        vec![EnvValue { key, value, secret }],
                    )
                    .await?
                }
                EnvOp::Unset(keys) => apps::env_unset(core, actor, id, target, keys).await?,
            };
            show(as_json, &env, |vars| env_lines(vars));
        }
        AppOp::Process { domain, name, op } => {
            let id = domains::resolve(core, &domain).await?;
            match op {
                ProcessOp::Set {
                    mut change,
                    env_file,
                    secret,
                } => {
                    (change.domain_id, change.name) = (id, name);
                    if let Some(path) = env_file {
                        change.env = Some(read_env(&path, &secret)?);
                    }
                    show(
                        as_json,
                        &apps::process_set(core, actor, change).await?,
                        view,
                    );
                }
                ProcessOp::Remove => show(
                    as_json,
                    &apps::process_remove(core, actor, id, &name).await?,
                    view,
                ),
                ProcessOp::Start => show(
                    as_json,
                    &apps::process_start(core, actor, id, &name).await?,
                    view,
                ),
                ProcessOp::Stop => show(
                    as_json,
                    &apps::process_stop(core, actor, id, &name).await?,
                    view,
                ),
                ProcessOp::Restart => show(
                    as_json,
                    &apps::process_restart(core, actor, id, &name).await?,
                    view,
                ),
                ProcessOp::Logs(lines) => show(
                    as_json,
                    &apps::process_logs(core, id, &name, lines).await?,
                    log_lines,
                ),
            }
        }
    }
    Ok(())
}

fn env_lines(vars: &[EnvVar]) -> String {
    if vars.is_empty() {
        return "no environment variables\n".into();
    }
    vars.iter()
        .map(|v| {
            let value = match (&v.value, v.secret) {
                (Some(value), false) => value.escape_debug().to_string(),
                _ => "(secret)".into(),
            };
            format!("{}={value}\n", v.key)
        })
        .collect()
}

fn log_lines(l: &apps::AppLogs) -> String {
    if l.lines.is_empty() {
        return "no log lines (journald is read only on a server with systemd)\n".into();
    }
    l.lines.iter().map(|line| format!("{line}\n")).collect()
}

fn state(v: &AppView) -> String {
    match &v.status {
        Some(s) if s.live => format!("{} ({})", s.state, s.sub_state),
        Some(s) if s.installed => "installed".into(),
        Some(_) => "not installed".into(),
        None => "-".into(),
    }
}

/// What a node app runs, or where a container's image comes from.
fn what(v: &AppView) -> String {
    match (v.runtime.as_str(), &v.container) {
        ("node", _) => v.command.clone(),
        ("container", Some(c)) if c.source == "image" => c.image.clone(),
        ("container", Some(c)) => format!("build {}/{}", c.context, c.dockerfile),
        _ => "-".into(),
    }
}

fn table(list: &[AppView]) -> String {
    let mut t = Table::new(&["DOMAIN", "RUNTIME", "RUNS", "PORT", "STATE"]);
    for v in list {
        t.row(vec![
            v.domain.clone(),
            v.runtime.clone(),
            what(v),
            v.port.map_or("-".into(), |p| p.to_string()),
            state(v),
        ]);
    }
    t.render()
}

fn view(v: &AppView) -> String {
    let on = |b: bool| if b { "on" } else { "off" }.to_string();
    let mut rows = vec![("domain", v.domain.clone()), ("runtime", v.runtime.clone())];
    let app = v.runtime == "node" || v.runtime == "container";
    if v.runtime == "node" {
        rows.extend([
            ("command", v.command.clone()),
            ("workdir", v.workdir.clone()),
            (
                "memory limit",
                v.memory_mb.map_or("-".into(), |m| format!("{m} MiB")),
            ),
        ]);
    }
    if let (true, Some(c)) = (v.runtime == "container", &v.container) {
        rows.push(("source", what(v)));
        rows.push(("container port", c.container_port.to_string()));
        for vol in &c.volumes {
            rows.push((
                "volume",
                format!("{}: ~/{} -> {}", vol.name, vol.path.display(), vol.target),
            ));
        }
        rows.push((
            "memory limit",
            c.memory_mb.map_or("-".into(), |m| format!("{m} MiB")),
        ));
        if !c.cap_add.is_empty() {
            rows.push(("cap add", c.cap_add.join(", ")));
        }
        if !c.devices.is_empty() {
            rows.push(("devices", c.devices.join(", ")));
        }
        if c.unmask {
            rows.push(("unmask", on(true)));
        }
        rows.push((
            "tier",
            format!("{} (subscription: {})", c.tier, v.container_tier),
        ));
    }
    if app {
        let s = v.status.as_ref();
        rows.extend([
            ("upstream", opt(&v.upstream)),
            (
                "wanted",
                if v.running { "running" } else { "stopped" }.into(),
            ),
            ("state", state(v)),
            (
                "pid",
                s.and_then(|s| s.pid).map_or("-".into(), |p| p.to_string()),
            ),
            (
                "memory",
                s.and_then(|s| s.memory_bytes)
                    .map_or("-".into(), |b| format!("{} MiB", b / (1024 * 1024))),
            ),
            (
                "uptime",
                s.and_then(|s| s.uptime_secs)
                    .map_or("-".into(), |u| format!("{u}s")),
            ),
            ("restarts", s.map_or("0".into(), |s| s.restarts.to_string())),
            ("static fallback", on(v.static_fallback)),
            ("restart on deploy", on(v.restart_on_deploy)),
        ]);
    }
    if !app || v.static_fallback {
        rows.push(("url mode", v.url_mode.clone()));
        rows.push(("asset cache", v.asset_cache.clone()));
    }
    if v.runtime == "php" && !v.php_available {
        rows.push(("note", "PHP is off for this subscription".into()));
    }
    let mut out = fields(&rows);
    if !v.headers.is_empty() {
        out.push_str("headers:\n");
        for h in &v.headers {
            out.push_str(&format!("  {}: {}\n", h.name, h.value));
        }
    }
    if app && !v.env.is_empty() {
        out.push_str("environment:\n");
        for e in &v.env {
            let value = e.value.clone().unwrap_or_else(|| "******".into());
            out.push_str(&format!("  {}={value}\n", e.key));
        }
    }
    if !v.processes.is_empty() {
        out.push_str("processes:\n");
        let mut t = Table::new(&["NAME", "COMMAND", "PORT", "ROUTES", "WANTED", "STATE"]);
        for p in &v.processes {
            let routes: Vec<String> = p
                .routes
                .iter()
                .map(|r| {
                    let strip = if r.strip_prefix { " (strip)" } else { "" };
                    format!("{}{strip}", apps::route_label(r))
                })
                .collect();
            let state = match &p.status {
                Some(s) if s.live => format!("{} ({})", s.state, s.sub_state),
                Some(s) if s.installed => "installed".into(),
                Some(_) => "not installed".into(),
                None => "-".into(),
            };
            t.row(vec![
                p.name.clone(),
                p.command.clone(),
                p.port.map_or("-".into(), |p| p.to_string()),
                if routes.is_empty() {
                    "-".into()
                } else {
                    routes.join(", ")
                },
                if p.running { "running" } else { "stopped" }.into(),
                state,
            ]);
        }
        out.push_str(&t.render());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_args(verb: &str, raw: &[&str]) -> Result<AppOp, String> {
        let raw: Vec<String> = raw.iter().map(|s| s.to_string()).collect();
        let mut a = Args::parse(&raw).unwrap();
        let op = parse(verb, &mut a)?;
        a.finish().map(|_| op)
    }

    #[test]
    fn app_commands() {
        let Ok(AppOp::Set { change, secret, .. }) = parse_args(
            "set",
            &[
                "a.test",
                "--runtime",
                "node",
                "--command",
                "node server.js",
                "--env-file",
                ".env",
                "--secret",
                "TOKEN, KEY",
            ],
        ) else {
            panic!()
        };
        assert_eq!(change.runtime.as_deref(), Some("node"));
        assert_eq!(secret, vec!["TOKEN", "KEY"]);
        assert!(parse_args("set", &["a.test"]).is_err());
        assert!(parse_args("set", &["a.test", "--secret", "X"]).is_err());
        assert!(parse_args("set", &["a.test", "--static-fallback", "maybe"]).is_err());
        let Ok(AppOp::Set {
            change,
            headers_file,
            ..
        }) = parse_args(
            "set",
            &[
                "a.test",
                "--url-mode",
                "spa",
                "--asset-cache",
                "sensible",
                "--headers-file",
                "-",
            ],
        )
        else {
            panic!()
        };
        assert_eq!(change.url_mode.as_deref(), Some("spa"));
        assert_eq!(change.asset_cache.as_deref(), Some("sensible"));
        assert_eq!(headers_file.as_deref(), Some("-"));
        let Ok(AppOp::Set { change, .. }) = parse_args("set", &["a.test", "--no-headers"]) else {
            panic!()
        };
        assert_eq!(change.headers, Some(vec![]));
        assert!(
            parse_args(
                "set",
                &["a.test", "--no-headers", "--headers-file", "h.txt"]
            )
            .is_err()
        );
        assert_eq!(
            parse_args("logs", &["a.test", "--lines", "50"]),
            Ok(AppOp::Logs("a.test".into(), Some(50)))
        );
        assert!(parse_args("restart", &[]).is_err());
        let Ok(AppOp::Set { change, .. }) = parse_args(
            "set",
            &[
                "a.test",
                "--runtime",
                "container",
                "--image",
                "nginx:alpine",
                "--source",
                "image",
                "--container-port",
                "80",
                "--volumes",
                "data:/data, up:/app/up:httpdocs/up",
                "--memory-mb",
                "0",
            ],
        ) else {
            panic!()
        };
        assert_eq!(
            change.memory_mb,
            Some(None),
            "routed by the runtime in the core"
        );
        let c = change.container.unwrap();
        assert_eq!(c.image.as_deref(), Some("nginx:alpine"));
        assert_eq!(c.container_port, Some(80));
        let v = c.volumes.unwrap();
        assert_eq!(
            (
                v[0].name.as_str(),
                v[0].target.as_str(),
                v[0].path.as_deref()
            ),
            ("data", "/data", None)
        );
        assert_eq!(v[1].path.as_deref(), Some("httpdocs/up"));
        assert!(parse_args("set", &["a.test", "--volumes", "data"]).is_err());
        assert!(parse_args("set", &["a.test", "--container-port", "x"]).is_err());
    }

    #[test]
    fn header_files() {
        let h = parse_headers("# c\nX-Robots-Tag: noindex, nofollow\n\nContent-Security-Policy: default-src 'self'; img-src https://a.test\n").unwrap();
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].value, "noindex, nofollow");
        assert_eq!(h[1].value, "default-src 'self'; img-src https://a.test");
        assert!(parse_headers("nonsense").is_err());
    }

    #[test]
    fn process_commands() {
        let Ok(AppOp::Process { domain, name, op }) = parse_args(
            "process",
            &[
                "set",
                "nook.test",
                "api",
                "--command",
                "node api.js",
                "--port",
                "on",
                "--routes",
                "/api/, /ws/, =/health",
                "--strip-prefix",
                "on",
            ],
        ) else {
            panic!()
        };
        assert_eq!((domain.as_str(), name.as_str()), ("nook.test", "api"));
        let ProcessOp::Set { change, .. } = op else {
            panic!()
        };
        assert_eq!(change.port, Some(true));
        let routes = change.routes.unwrap();
        assert_eq!(routes.len(), 3);
        assert!(routes[..2].iter().all(|r| r.strip_prefix));
        assert_eq!(routes[1].path, "/ws/");
        assert_eq!(routes[2].path, "=/health");
        assert!(!routes[2].strip_prefix, "exact routes never strip");
        // An empty --routes clears them.
        let Ok(AppOp::Process {
            op: ProcessOp::Set { change, .. },
            ..
        }) = parse_args("process", &["set", "a.test", "w", "--routes", ""])
        else {
            panic!()
        };
        assert_eq!(change.routes, Some(vec![]));
        assert!(parse_args("process", &["set", "a.test", "w", "--strip-prefix", "on"]).is_err());
        assert!(parse_args("process", &["remove", "a.test", "w"]).is_err());
        assert!(parse_args("process", &["remove", "a.test", "w", "--yes"]).is_ok());
        assert_eq!(
            parse_args("process", &["logs", "a.test", "sim", "--lines", "5"]),
            Ok(AppOp::Process {
                domain: "a.test".into(),
                name: "sim".into(),
                op: ProcessOp::Logs(Some(5)),
            })
        );
        assert!(parse_args("process", &["start", "a.test"]).is_err());
        assert!(parse_args("process", &["bogus", "a.test", "w"]).is_err());
    }

    #[test]
    fn env_files() {
        let env = parse_env(
            "# c\nNODE_ENV=production\nexport TOKEN=\"a b\"\n\nQ='x=y'\n",
            &["TOKEN".into()],
        )
        .unwrap();
        assert_eq!(env.len(), 3);
        assert_eq!(env[1].value.as_deref(), Some("a b"));
        assert!(env[1].secret && !env[0].secret);
        assert_eq!(env[2].value.as_deref(), Some("x=y"));
        assert!(parse_env("nonsense", &[]).is_err());
        assert!(parse_env("A=1", &["B".into()]).is_err());

        let app =
            parse_env_file("export TOKEN\nEMPTY=\nPLAIN=one\n", &["EMPTY".into()], true).unwrap();
        assert!(app[0].secret && app[0].value.is_none());
        assert!(app[1].secret && app[1].value.as_deref() == Some(""));
        assert!(!app[2].secret && app[2].value.as_deref() == Some("one"));
    }

    #[test]
    fn per_key_env_cli() {
        use crate::cli::parse::{Command, Op, parse};

        let command = |raw: &[&str]| parse(&raw.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        let Ok(Command::Run {
            op:
                Op::App(AppOp::Env {
                    process,
                    op: EnvOp::Set(vars),
                    ..
                }),
            json: true,
        }) = command(&[
            "--json",
            "app",
            "env",
            "set",
            "a.test",
            "--process",
            "worker",
            "--secret",
            "A=with=equals",
            "B=",
        ])
        else {
            panic!("expected process env set");
        };
        assert_eq!(process.as_deref(), Some("worker"));
        assert_eq!(vars[0].value, "with=equals");
        assert_eq!(vars[1].value, "");
        assert!(vars.iter().all(|v| v.secret == Some(true)));
        assert!(matches!(
            command(&[
                "app",
                "env",
                "set",
                "a.test",
                "--build",
                "TOKEN",
                "--value-stdin"
            ]),
            Ok(Command::Run {
                op: Op::App(AppOp::Env {
                    build: true,
                    op: EnvOp::SetStdin { secret: None, .. },
                    ..
                }),
                ..
            })
        ));
        for args in [
            &["set", "a.test", "--value-stdin", "A=value"][..],
            &["set", "a.test", "--value-stdin", "A", "B"],
            &["set", "a.test", "TOKEN"],
            &["unset", "a.test"],
            &["list", "a.test", "--build", "--process", "worker"],
        ] {
            let mut raw = vec!["app", "env"];
            raw.extend(args);
            assert!(command(&raw).is_err(), "{raw:?}");
        }
    }

    #[test]
    fn env_rendering_masks_secrets_and_keeps_one_line_per_key() {
        let env = vec![
            EnvVar {
                key: "SECRET".into(),
                value: Some("hidden".into()),
                secret: true,
            },
            EnvVar {
                key: "PLAIN".into(),
                value: Some("line\nnext".into()),
                secret: false,
            },
        ];
        assert_eq!(env_lines(&env), "SECRET=(secret)\nPLAIN=line\\nnext\n");
    }
}
