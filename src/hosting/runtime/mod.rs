//! Long-running app processes (the `node` runtime, in general any "process": command, working
//! directory, environment, port) as systemd services.
//!
//! `metrial-app-<domain>.service` runs `/bin/sh -c <command>` as the subscription user inside
//! `metrial-<user>.slice`, sandboxed (read-only system, writable home only, private /tmp, other
//! homes hidden) and restarted on failure. The app must listen on `$PORT` (injected, with
//! `HOST=127.0.0.1`); nginx reverse-proxies to [`upstream`]. A site's extra processes (a
//! worker, a second server) are `metrial-app-<domain>-<process>.service`, the same unit with
//! an optional port of their own (see [`valid_process`]); [`unit_id`] keeps the names of
//! different sites apart. Environment variables live in a
//! root-only `EnvironmentFile` (see [`SystemdConfig::env_dir`]), never in the unit.

use std::{
    collections::BTreeMap,
    io,
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use super::{
    systemd::{Limits, SystemdConfig, exec_quote, sandbox, slice_name, valid_command, write_file},
    validate::{invalid, valid_domain, valid_sys_user},
};

#[cfg(test)]
mod docker_tests;
mod port;
mod status;

pub use port::{pick_free_port, range_from_env};
pub use status::{AppStatus, PROPERTIES as STATUS_PROPERTIES, parse as parse_status};

const MAX_ENV_VARS: usize = 100;
const MAX_ENV_BYTES: usize = 64 * 1024;
/// Set by the panel; a customer's environment cannot override them.
const RESERVED_ENV: [&str; 5] = ["PORT", "HOST", "HOME", "USER", "LOGNAME"];

#[derive(Clone, Debug)]
pub struct AppSpec {
    pub domain: String,
    /// An extra process of the site (`None` = the site's main app).
    pub process: Option<String>,
    /// Linux user (`m<id>`).
    pub user: String,
    /// User's home: the only writable path of the app.
    pub home: PathBuf,
    /// Working directory relative to `home` (`.` for the home itself).
    pub workdir: PathBuf,
    /// Shell command line, run with `/bin/sh -c`, e.g. `node server.js`.
    pub command: String,
    /// Extra environment; `PORT`, `HOST`, `HOME`, `USER` and `LOGNAME` are set by the panel.
    pub env: BTreeMap<String, String>,
    /// Port from the pool (see [`pick_free_port`]), persisted by the caller. Always set for
    /// the main app; an extra process without one gets no `PORT`.
    pub port: Option<u16>,
    pub limits: Limits,
}

/// Longest process name.
pub const MAX_PROCESS_NAME: usize = 32;

/// Process names: `[a-z0-9-]`, starting with a letter, not ending with `-`, no `--`.
pub fn valid_process(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_PROCESS_NAME
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && !name.ends_with('-')
        && !name.contains("--")
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Whether `domain` reads like another domain's process: its last label is `<label>-<process
/// name>`, so `a.test-api` is also how `a.test`'s process `api` is named. No public top-level
/// domain does, except a few internationalised ones.
fn reads_as_process(domain: &str) -> bool {
    let last = domain.rsplit('.').next().unwrap_or(domain);
    last.match_indices('-')
        .any(|(i, _)| i > 0 && !last[..i].ends_with('-') && valid_process(&last[i + 1..]))
}

/// The id of the main app: the domain, with a `_` (which no domain or process name has) after
/// one that [`reads_as_process`].
pub(super) fn main_id(domain: &str) -> String {
    if reads_as_process(domain) {
        format!("{domain}_")
    } else {
        domain.to_string()
    }
}

/// The unit id of a site's main app or one of its processes, validated. No two (domain, process)
/// pairs share one: it is `<domain>` and `<domain>-<process>`, except for a domain that
/// [`reads_as_process`], whose units are `<domain>_` and `<domain>_<process>`.
pub fn unit_id(domain: &str, process: Option<&str>) -> io::Result<String> {
    if !valid_domain(domain) {
        return Err(invalid("domain", domain));
    }
    match process {
        None => Ok(main_id(domain)),
        Some(p) if valid_process(p) => {
            let separator = if reads_as_process(domain) { '_' } else { '-' };
            Ok(format!("{domain}{separator}{p}"))
        }
        Some(p) => Err(invalid("process name", p)),
    }
}

/// The id older versions gave (domain, process), where it is not [`unit_id`] any more.
fn former_id(domain: &str, process: Option<&str>) -> Option<String> {
    reads_as_process(domain).then(|| match process {
        None => domain.to_string(),
        Some(p) => format!("{domain}-{p}"),
    })
}

/// Whether the unit text writes to the home named `domain` (the subscription's main domain).
fn writes_home_of(unit: &str, domain: &str) -> bool {
    unit.lines()
        .filter_map(|l| l.strip_prefix("ReadWritePaths="))
        .filter_map(|paths| paths.split_whitespace().next())
        .any(|home| Path::new(home).file_name().is_some_and(|n| n == domain))
}

/// The id to act on: [`unit_id`], or the former one while only that unit exists and it is
/// demonstrably this domain's (a main domain's: it writes that home). A former id may otherwise
/// be another site's unit, which is left alone.
fn current_id(cfg: &SystemdConfig, domain: &str, process: Option<&str>) -> io::Result<String> {
    let id = unit_id(domain, process)?;
    if cfg.unit_path(&unit_of(&id)).exists() {
        return Ok(id);
    }
    Ok(former_id(domain, process)
        .filter(|old| {
            std::fs::read_to_string(cfg.unit_path(&unit_of(old)))
                .is_ok_and(|unit| writes_home_of(&unit, domain))
        })
        .unwrap_or(id))
}

/// Stops and removes the unit (and environment file) `user` has under the former id of (domain,
/// process), before the new one is installed: both would want the same port. Returns whether it
/// was running.
pub(super) fn retire_former(
    cfg: &SystemdConfig,
    domain: &str,
    process: Option<&str>,
    user: &str,
) -> io::Result<bool> {
    let Some(old) = former_id(domain, process) else {
        return Ok(false);
    };
    let name = unit_of(&old);
    let ours = std::fs::read_to_string(cfg.unit_path(&name))
        .is_ok_and(|unit| unit.lines().any(|l| l == format!("User={user}")));
    if !ours {
        return Ok(false);
    }
    let running = cfg.enabled && cfg.ctl(&["is-active", "--quiet", &name]).is_ok();
    remove_unit_of(cfg, &old)?;
    Ok(running)
}

/// Refuses to write over a unit that is another site's: other user and other home. (A unit left
/// behind for this very site name is replaced.)
fn refuse_foreign_unit(cfg: &SystemdConfig, spec: &AppSpec, name: &str) -> io::Result<()> {
    let Ok(unit) = std::fs::read_to_string(cfg.unit_path(name)) else {
        return Ok(());
    };
    let home = spec.home.to_string_lossy();
    let same_user = unit.lines().any(|l| l == format!("User={}", spec.user));
    let same_home = unit
        .lines()
        .filter_map(|l| l.strip_prefix("ReadWritePaths="))
        .any(|paths| paths.split_whitespace().next() == Some(&*home));
    if same_user || same_home {
        return Ok(());
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!(
            "the service name {name} is taken by another site; remove that site's app (or the leftover unit file) first"
        ),
    ))
}

pub fn unit_name(domain: &str) -> String {
    unit_of(&main_id(domain))
}

fn unit_of(id: &str) -> String {
    format!("metrial-app-{id}.service")
}

pub(super) fn env_file_name(id: &str) -> String {
    format!("metrial-app-{id}.env")
}

/// Where nginx should reverse-proxy to, as `host:port` (for `proxy_pass http://...`).
pub fn upstream(port: u16) -> String {
    format!("127.0.0.1:{port}")
}

fn check_domain_user(domain: &str, user: &str) -> io::Result<()> {
    if !valid_domain(domain) {
        return Err(invalid("domain", domain));
    }
    if !valid_sys_user(user) {
        return Err(invalid("user", user));
    }
    Ok(())
}

/// Relative path of plain components made of `[A-Za-z0-9._-]`, no `..`.
pub fn valid_workdir(p: &Path) -> bool {
    p.components().all(|c| match c {
        Component::CurDir => true,
        Component::Normal(n) => n.to_str().is_some_and(|n| {
            n.chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        }),
        _ => false,
    })
}

pub(crate) fn valid_env_key(k: &str) -> bool {
    let mut chars = k.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && k.len() <= 128
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn validate(spec: &AppSpec) -> io::Result<()> {
    check_domain_user(&spec.domain, &spec.user)?;
    unit_id(&spec.domain, spec.process.as_deref())?;
    if spec.process.is_none() && spec.port.is_none() {
        return Err(invalid("port", "the main app needs a port"));
    }
    valid_command(&spec.command)?;
    spec.limits.validate()?;
    sandbox(&spec.home)?;
    if !valid_workdir(&spec.workdir) {
        return Err(invalid(
            "working directory",
            &spec.workdir.to_string_lossy(),
        ));
    }
    if let Some(port) = spec.port.filter(|p| *p < 1024) {
        return Err(invalid("port", &port.to_string()));
    }
    if spec.env.len() > MAX_ENV_VARS {
        return Err(invalid("environment", "too many variables"));
    }
    let mut bytes = 0;
    for (k, v) in &spec.env {
        if !valid_env_key(k) || RESERVED_ENV.contains(&k.as_str()) {
            return Err(invalid("environment variable name", k));
        }
        if v.contains('\0') {
            return Err(invalid("environment value of", k));
        }
        bytes += k.len() + v.len();
    }
    if bytes > MAX_ENV_BYTES {
        return Err(invalid("environment", "too large"));
    }
    Ok(())
}

/// Content of the root-only environment file: panel variables first, then the customer's.
pub fn render_env(spec: &AppSpec) -> io::Result<String> {
    validate(spec)?;
    let quote = |v: &str| {
        let mut out = String::from("\"");
        for c in v.chars() {
            match c {
                '\\' => out.push_str("\\\\"),
                '"' => out.push_str("\\\""),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                c => out.push(c),
            }
        }
        out.push('"');
        out
    };
    let home = spec.home.to_string_lossy();
    let mut out = spec.port.map(|p| format!("PORT={p}\n")).unwrap_or_default();
    out.push_str(&format!(
        "HOST=127.0.0.1\nHOME={}\nUSER={}\nLOGNAME={}\n",
        quote(&home),
        spec.user,
        spec.user
    ));
    for (k, v) in &spec.env {
        out.push_str(&format!("{k}={}\n", quote(v)));
    }
    Ok(out)
}

pub fn render_service(cfg: &SystemdConfig, spec: &AppSpec) -> io::Result<String> {
    validate(spec)?;
    let id = unit_id(&spec.domain, spec.process.as_deref())?;
    let workdir = spec.home.join(&spec.workdir);
    let env_file = cfg.env_dir.join(env_file_name(&id));
    let env_file = env_file.to_string_lossy();
    if env_file.contains(char::is_whitespace) || env_file.contains('%') {
        return Err(invalid("environment file path", &env_file));
    }
    Ok(format!(
        "# Managed by metrial. Manual changes are overwritten.\n\
[Unit]\n\
Description=metrial app {id} ({user})\n\
After=network.target\n\
StartLimitIntervalSec=60\n\
StartLimitBurst=10\n\
\n\
[Service]\n\
Type=simple\n\
User={user}\n\
Group={user}\n\
Slice={slice}\n\
WorkingDirectory={workdir}\n\
EnvironmentFile={env_file}\n\
ExecStart=/bin/sh -c {cmd}\n\
Restart=on-failure\n\
RestartSec=2s\n\
TimeoutStopSec=15s\n\
RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6\n\
{sandbox}{limits}\n\
[Install]\n\
WantedBy=multi-user.target\n",
        user = spec.user,
        slice = slice_name(&spec.user),
        workdir = workdir.display(),
        cmd = exec_quote(&spec.command),
        sandbox = sandbox(&spec.home)?,
        limits = spec.limits.directives(),
    ))
}

/// Creates or updates the service: writes the environment file (0600) and the unit (and the
/// user's slice when missing), reloads systemd, enables the service for boot, and starts it,
/// or restarts it to apply changes when `start` is set. With `start = false` a running
/// service keeps running its old definition until the next [`restart`].
pub fn install(cfg: &SystemdConfig, spec: &AppSpec, start: bool) -> io::Result<()> {
    let unit = render_service(cfg, spec)?;
    let env = render_env(spec)?;
    if !cfg.unit_path(&slice_name(&spec.user)).exists() {
        cfg.ensure_slice(&spec.user, &Limits::default())?;
    }
    let id = unit_id(&spec.domain, spec.process.as_deref())?;
    let name = unit_of(&id);
    refuse_foreign_unit(cfg, spec, &name)?;
    let was_running = retire_former(cfg, &spec.domain, spec.process.as_deref(), &spec.user)?;
    write_file(&cfg.env_dir.join(env_file_name(&id)), &env, 0o600)?;
    cfg.write_unit(&name, &unit)?;
    cfg.daemon_reload()?;
    cfg.ctl(&["enable", &name])?;
    if start || was_running {
        cfg.ctl(&["restart", &name])?;
    }
    Ok(())
}

/// Same as [`install`]; the name documents intent at call sites.
pub fn update(cfg: &SystemdConfig, spec: &AppSpec, start: bool) -> io::Result<()> {
    install(cfg, spec, start)
}

#[cfg_attr(not(test), allow(dead_code))] // used by the tests
pub fn start(cfg: &SystemdConfig, domain: &str, process: Option<&str>) -> io::Result<()> {
    ctl_unit(cfg, "start", domain, process)
}

#[cfg_attr(not(test), allow(dead_code))] // used by the tests
pub fn stop(cfg: &SystemdConfig, domain: &str, process: Option<&str>) -> io::Result<()> {
    ctl_unit(cfg, "stop", domain, process)
}

#[cfg_attr(not(test), allow(dead_code))] // used by the tests
pub fn restart(cfg: &SystemdConfig, domain: &str, process: Option<&str>) -> io::Result<()> {
    ctl_unit(cfg, "restart", domain, process)
}

/// Starts the service and enables it for boot, or stops and disables it, so the state survives
/// a reboot.
pub fn set_running(
    cfg: &SystemdConfig,
    domain: &str,
    process: Option<&str>,
    running: bool,
) -> io::Result<()> {
    let id = current_id(cfg, domain, process)?;
    let verb = if running { "enable" } else { "disable" };
    cfg.ctl(&[verb, "--now", &unit_of(&id)])
}

#[cfg_attr(not(test), allow(dead_code))] // used by the tests
fn ctl_unit(
    cfg: &SystemdConfig,
    verb: &str,
    domain: &str,
    process: Option<&str>,
) -> io::Result<()> {
    let id = current_id(cfg, domain, process)?;
    cfg.ctl(&[verb, &unit_of(&id)])
}

/// Stops the service and removes its unit and environment file. Missing pieces are fine.
pub fn remove(cfg: &SystemdConfig, domain: &str, process: Option<&str>) -> io::Result<()> {
    remove_unit_of(cfg, &current_id(cfg, domain, process)?)
}

fn remove_unit_of(cfg: &SystemdConfig, id: &str) -> io::Result<()> {
    let name = unit_of(id);
    if cfg.unit_path(&name).exists() {
        let _ = cfg.ctl(&["disable", "--now", &name]);
    }
    let env = super::systemd::remove_file(&cfg.env_dir.join(env_file_name(id)))?;
    if cfg.remove_unit(&name)? || env {
        cfg.daemon_reload()?;
        let _ = cfg.ctl(&["reset-failed", &name]);
    }
    Ok(())
}

/// Active state, pid, memory and uptime. In dev mode only whether the unit file exists.
pub fn status(cfg: &SystemdConfig, domain: &str, process: Option<&str>) -> io::Result<AppStatus> {
    let name = unit_of(&current_id(cfg, domain, process)?);
    if !cfg.unit_path(&name).exists() {
        return Ok(AppStatus::not_installed());
    }
    let prop = format!("--property={}", status::PROPERTIES);
    let Some(show) = cfg.ctl_output(&["show", "--timestamp=unix", &prop, &name])? else {
        return Ok(AppStatus {
            installed: true,
            ..AppStatus::not_installed()
        });
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    Ok(status::parse(&show, now))
}

/// The last `lines` (1..=1000) log lines of the service, oldest first. Empty in dev mode.
pub fn logs(
    cfg: &SystemdConfig,
    domain: &str,
    process: Option<&str>,
    lines: usize,
) -> io::Result<Vec<String>> {
    let unit = unit_of(&current_id(cfg, domain, process)?);
    let n = lines.clamp(1, 1000).to_string();
    let out = cfg.journal_output(&["-u", &unit, "-n", &n, "--no-pager", "-o", "short-iso"])?;
    Ok(out.map_or_else(Vec::new, |o| {
        o.lines()
            .filter(|l| !l.starts_with("-- "))
            .map(String::from)
            .collect()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> AppSpec {
        AppSpec {
            domain: "app.example.com".into(),
            process: None,
            user: "m5".into(),
            home: "/var/www/vhosts/app.example.com".into(),
            workdir: "httpdocs".into(),
            command: "node server.js".into(),
            env: BTreeMap::from([("NODE_ENV".into(), "production".into())]),
            port: Some(20123),
            limits: Limits {
                memory_mb: Some(512),
                cpu_percent: Some(100),
                tasks_max: Some(128),
            },
        }
    }

    #[test]
    fn service_is_hardened_and_limited() {
        let cfg = SystemdConfig::dev();
        let s = render_service(&cfg, &spec()).unwrap();
        for want in [
            "User=m5\nGroup=m5\nSlice=metrial-m5.slice\n",
            "WorkingDirectory=/var/www/vhosts/app.example.com/httpdocs\n",
            "EnvironmentFile=var/systemd-env/metrial-app-app.example.com.env\n",
            "ExecStart=/bin/sh -c \"node server.js\"\n",
            "Restart=on-failure\n",
            "NoNewPrivileges=yes\n",
            "ProtectSystem=strict\n",
            "ReadWritePaths=/var/www/vhosts/app.example.com\n",
            "PrivateTmp=yes\n",
            "ProtectHome=tmpfs\n",
            "BindPaths=/var/www/vhosts/app.example.com\n",
            "MemoryMax=512M\nCPUQuota=100%\nTasksMax=128\n",
            "WantedBy=multi-user.target",
        ] {
            assert!(s.contains(want), "missing {want:?} in\n{s}");
        }
        assert_eq!(
            unit_name("app.example.com"),
            "metrial-app-app.example.com.service"
        );
        assert_eq!(upstream(20123), "127.0.0.1:20123");
    }

    #[test]
    fn env_file_holds_panel_and_customer_vars() {
        let mut sp = spec();
        sp.env
            .insert("MSG".into(), "say \"hi\" $HOME\\n 100%".into());
        sp.env.insert("MULTI".into(), "a\nb".into());
        let e = render_env(&sp).unwrap();
        assert!(e.starts_with("PORT=20123\nHOST=127.0.0.1\n"));
        assert!(e.contains("NODE_ENV=\"production\"\n"));
        assert!(e.contains("MSG=\"say \\\"hi\\\" $HOME\\\\n 100%\"\n"));
        assert!(e.contains("MULTI=\"a\\nb\"\n"));
        // Secrets stay out of the unit.
        assert!(
            !render_service(&SystemdConfig::dev(), &sp)
                .unwrap()
                .contains("production")
        );
    }

    #[test]
    fn validation() {
        let cfg = SystemdConfig::dev();
        let bad = |f: &dyn Fn(&mut AppSpec)| {
            let mut s = spec();
            f(&mut s);
            assert!(render_service(&cfg, &s).is_err());
            assert!(render_env(&s).is_err());
        };
        bad(&|s| s.domain = "bad domain".into());
        bad(&|s| s.domain = "a.test\nUser=root".into());
        bad(&|s| s.user = "root".into());
        bad(&|s| s.command = "".into());
        bad(&|s| s.port = Some(80));
        bad(&|s| s.port = None);
        bad(&|s| s.process = Some("Web".into()));
        bad(&|s| s.process = Some("a--b".into()));
        bad(&|s| s.process = Some("w.x".into()));
        bad(&|s| s.workdir = "../etc".into());
        bad(&|s| s.workdir = "/etc".into());
        bad(&|s| s.workdir = "a b".into());
        bad(&|s| s.home = "relative".into());
        bad(&|s| {
            s.env.insert("PORT".into(), "1".into());
        });
        bad(&|s| {
            s.env.insert("BAD KEY".into(), "1".into());
        });
        bad(&|s| {
            s.env.insert("1A".into(), "1".into());
        });
        bad(&|s| {
            s.env.insert("A".into(), "x\0y".into());
        });
        bad(&|s| s.limits.tasks_max = Some(0));
        let mut ok = spec();
        ok.workdir = ".".into();
        assert!(render_service(&cfg, &ok).is_ok());
    }

    #[test]
    fn dev_mode_writes_files_without_systemctl() {
        let root = std::env::temp_dir().join(format!("metrial-rt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let cfg = SystemdConfig {
            unit_dir: root.join("units"),
            env_dir: root.join("env"),
            ..SystemdConfig::dev()
        };
        assert!(!status(&cfg, "app.example.com", None).unwrap().installed);
        install(&cfg, &spec(), true).unwrap();
        for f in [
            "units/metrial-app-app.example.com.service",
            "units/metrial-m5.slice",
            "env/metrial-app-app.example.com.env",
        ] {
            assert!(root.join(f).exists(), "{f}");
        }
        let mode = std::fs::metadata(root.join("env/metrial-app-app.example.com.env"))
            .unwrap()
            .permissions();
        assert_eq!(
            std::os::unix::fs::PermissionsExt::mode(&mode) & 0o777,
            0o600
        );
        assert!(status(&cfg, "app.example.com", None).unwrap().installed);
        assert!(logs(&cfg, "app.example.com", None, 10).unwrap().is_empty());
        for f in [start, stop, restart] {
            f(&cfg, "app.example.com", None).unwrap();
        }
        // An extra process without a port: its own unit and env file, no PORT.
        let mut worker = spec();
        worker.process = Some("sim".into());
        worker.port = None;
        install(&cfg, &worker, true).unwrap();
        let env =
            std::fs::read_to_string(root.join("env/metrial-app-app.example.com-sim.env")).unwrap();
        assert!(!env.contains("PORT=") && env.contains("HOST=127.0.0.1\n"));
        let unit =
            std::fs::read_to_string(root.join("units/metrial-app-app.example.com-sim.service"))
                .unwrap();
        assert!(unit.contains("Description=metrial app app.example.com-sim (m5)\n"));
        assert!(unit.contains("User=m5\n"));
        assert!(
            status(&cfg, "app.example.com", Some("sim"))
                .unwrap()
                .installed
        );
        remove(&cfg, "app.example.com", Some("sim")).unwrap();
        assert!(
            !status(&cfg, "app.example.com", Some("sim"))
                .unwrap()
                .installed
        );
        assert!(status(&cfg, "app.example.com", None).unwrap().installed);
        remove(&cfg, "app.example.com", None).unwrap();
        remove(&cfg, "app.example.com", None).unwrap(); // idempotent
        assert!(!status(&cfg, "app.example.com", None).unwrap().installed);
        assert!(!root.join("env/metrial-app-app.example.com.env").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod process_tests {
    use super::*;

    #[test]
    fn process_names_and_unit_ids() {
        for ok in ["web", "api", "sim", "w1", "queue-worker", "a"] {
            assert!(valid_process(ok), "{ok}");
        }
        for bad in [
            "",
            "Web",
            "1st",
            "-a",
            "a-",
            "a--b",
            "a_b",
            "a.b",
            "a b",
            &"x".repeat(33),
        ] {
            assert!(!valid_process(bad), "{bad}");
        }
        assert_eq!(unit_id("a.test", None).unwrap(), "a.test");
        assert_eq!(unit_id("a.test", Some("api")).unwrap(), "a.test-api");
        assert!(unit_id("a.test", Some("../x")).is_err());
        assert!(unit_id("a test", Some("api")).is_err());
    }

    /// `a.test` + process `api` and a domain `a.test-api` must never share a unit.
    #[test]
    fn unit_ids_of_different_sites_never_collide() {
        assert_eq!(unit_id("a.test-api", None).unwrap(), "a.test-api_");
        assert_eq!(
            unit_id("a.test-api", Some("web")).unwrap(),
            "a.test-api_web"
        );
        assert_eq!(unit_name("a.test-api"), "metrial-app-a.test-api_.service");
        // Internationalised names that cannot be read as a process keep theirs.
        assert_eq!(unit_id("a.xn--p1ai", None).unwrap(), "a.xn--p1ai");
        assert_eq!(unit_id("a-b.test", Some("c")).unwrap(), "a-b.test-c");
        let domains = [
            "a.test",
            "a.test-api",
            "a.test-api-web",
            "a.test-web",
            "a.xn--p1ai",
            "a.xn--p1ai-api",
            "b.a.test",
            "a-b.test",
        ];
        let processes = [None, Some("api"), Some("web"), Some("api-web")];
        let mut seen = std::collections::BTreeMap::new();
        for d in domains {
            for p in processes {
                let id = unit_id(d, p).unwrap();
                assert_eq!(seen.insert(id.clone(), (d, p)), None, "{id}: {d} {p:?}");
            }
        }
    }

    fn spec(domain: &str, process: Option<&str>, user: &str, home: &str) -> AppSpec {
        AppSpec {
            domain: domain.into(),
            process: process.map(String::from),
            user: user.into(),
            home: home.into(),
            workdir: ".".into(),
            command: "node server.js".into(),
            env: BTreeMap::new(),
            port: Some(20123),
            limits: Limits::default(),
        }
    }

    /// Existing installs: units named by an older version are found, moved on the next install,
    /// and another site's is neither touched nor written over.
    #[test]
    fn former_unit_names_are_moved_and_foreign_units_left_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = SystemdConfig {
            unit_dir: tmp.path().join("units"),
            env_dir: tmp.path().join("env"),
            ..SystemdConfig::dev()
        };
        let unit = |id: &str| cfg.unit_path(&unit_of(id));
        let text = |id: &str| std::fs::read_to_string(unit(id)).unwrap();
        // `a.test`'s process `api`, under the name both versions use.
        let victim = spec("a.test", Some("api"), "m1", "/v/a.test");
        install(&cfg, &victim, true).unwrap();
        let before = text("a.test-api");

        // The other site: nothing of its own reaches that unit.
        assert!(!status(&cfg, "a.test-api", None).unwrap().installed);
        remove(&cfg, "a.test-api", None).unwrap();
        set_running(&cfg, "a.test-api", None, false).unwrap();
        install(&cfg, &spec("a.test-api", None, "m2", "/v/a.test-api"), true).unwrap();
        remove(&cfg, "a.test-api", None).unwrap();
        assert_eq!(text("a.test-api"), before);

        // Its unit as an older version wrote it (the victim has none here).
        remove(&cfg, "a.test", Some("api")).unwrap();
        install(&cfg, &spec("a.test-api", None, "m2", "/v/a.test-api"), true).unwrap();
        let former = text("a.test-api_").replace("a.test-api_", "a.test-api");
        remove(&cfg, "a.test-api", None).unwrap();
        std::fs::write(unit("a.test-api"), &former).unwrap();
        assert!(status(&cfg, "a.test-api", None).unwrap().installed);
        // `a.test` may not write over it.
        let e = install(&cfg, &victim, true).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(text("a.test-api"), former);
        // The next install of its owner moves it.
        install(&cfg, &spec("a.test-api", None, "m2", "/v/a.test-api"), true).unwrap();
        assert!(!unit("a.test-api").exists());
        assert!(unit("a.test-api_").exists());
        remove(&cfg, "a.test-api", None).unwrap();
        // Removing a site whose unit was never moved removes that one.
        std::fs::write(unit("a.test-api"), &former).unwrap();
        remove(&cfg, "a.test-api", None).unwrap();
        assert!(!unit("a.test-api").exists());
        // A leftover unit of the same site name (its subscription is gone) is replaced.
        install(&cfg, &victim, true).unwrap();
        install(&cfg, &spec("a.test", Some("api"), "m9", "/v/a.test"), true).unwrap();
        assert!(text("a.test-api").contains("User=m9\n"));
    }
}
