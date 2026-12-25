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

/// Marks a unit written since unit names became unambiguous: one that sits under a site's former
/// name is then another site's (`a.test`'s process `api` under the old name of `a.test-api`).
const NAMING: &str = "X-Metrial-Naming=2";

/// Whether the unit text writes to the home named `domain` (the subscription's main domain).
fn writes_home_of(unit: &str, domain: &str) -> bool {
    unit.lines()
        .filter_map(|l| l.strip_prefix("ReadWritePaths="))
        .filter_map(|paths| paths.split_whitespace().next())
        .any(|home| Path::new(home).file_name().is_some_and(|n| n == domain))
}

/// The former id of (domain, process) while a unit an older version wrote for `user`'s
/// subscription (or for this main domain's home) is still installed under it.
pub(super) fn former_unit(
    cfg: &SystemdConfig,
    domain: &str,
    process: Option<&str>,
    user: &str,
) -> Option<String> {
    let old = former_id(domain, process)?;
    let unit = std::fs::read_to_string(cfg.unit_path(&unit_of(&old))).ok()?;
    if unit.lines().any(|l| l == NAMING) {
        return None;
    }
    let ours = unit.lines().any(|l| l.strip_prefix("User=") == Some(user))
        || writes_home_of(&unit, domain);
    ours.then_some(old)
}

/// The id to act on: [`unit_id`], or the former one while only that unit exists. A former id may
/// otherwise be another site's unit, which is left alone.
fn current_id(
    cfg: &SystemdConfig,
    domain: &str,
    process: Option<&str>,
    user: &str,
) -> io::Result<String> {
    let id = unit_id(domain, process)?;
    if cfg.unit_path(&unit_of(&id)).exists() {
        return Ok(id);
    }
    Ok(former_unit(cfg, domain, process, user).unwrap_or(id))
}

/// The name of the unit that is (domain, process) of `user`'s subscription right now: what
/// status, logs and the journal read. Another site's unit is never named.
pub fn live_unit(
    cfg: &SystemdConfig,
    domain: &str,
    process: Option<&str>,
    user: &str,
) -> io::Result<String> {
    Ok(unit_of(&current_id(cfg, domain, process, user)?))
}

/// Moves from the former unit to the new one, which is already written and loaded. Both want the
/// same port, so the old one stops only now, and comes back when the new one cannot start.
pub(super) fn replace_former(
    cfg: &SystemdConfig,
    old: &str,
    new: &str,
    start: bool,
) -> io::Result<()> {
    let (old_name, name) = (unit_of(old), unit_of(new));
    let was_running = cfg.enabled && cfg.ctl(&["is-active", "--quiet", &old_name]).is_ok();
    if start || was_running {
        let moved = cfg
            .ctl(&["stop", &old_name])
            .and_then(|()| cfg.ctl(&["restart", &name]));
        if let Err(e) = moved {
            if was_running {
                remove_unit_of(cfg, new)?;
                cfg.ctl(&["start", &old_name])?;
            } else {
                remove_unit_of(cfg, old)?;
            }
            return Err(e);
        }
    }
    remove_unit_of(cfg, old)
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
{NAMING}\n\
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
    let former = former_unit(cfg, &spec.domain, spec.process.as_deref(), &spec.user);
    write_file(&cfg.env_dir.join(env_file_name(&id)), &env, 0o600)?;
    cfg.write_unit(&name, &unit)?;
    cfg.daemon_reload()?;
    cfg.ctl(&["enable", &name])?;
    match former {
        Some(old) => replace_former(cfg, &old, &id, start),
        None if start => cfg.ctl(&["restart", &name]),
        None => Ok(()),
    }
}

/// Same as [`install`]; the name documents intent at call sites.
pub fn update(cfg: &SystemdConfig, spec: &AppSpec, start: bool) -> io::Result<()> {
    install(cfg, spec, start)
}

#[cfg_attr(not(test), allow(dead_code))] // used by the tests
pub fn start(
    cfg: &SystemdConfig,
    domain: &str,
    process: Option<&str>,
    user: &str,
) -> io::Result<()> {
    ctl_unit(cfg, "start", domain, process, user)
}

#[cfg_attr(not(test), allow(dead_code))] // used by the tests
pub fn stop(
    cfg: &SystemdConfig,
    domain: &str,
    process: Option<&str>,
    user: &str,
) -> io::Result<()> {
    ctl_unit(cfg, "stop", domain, process, user)
}

#[cfg_attr(not(test), allow(dead_code))] // used by the tests
pub fn restart(
    cfg: &SystemdConfig,
    domain: &str,
    process: Option<&str>,
    user: &str,
) -> io::Result<()> {
    ctl_unit(cfg, "restart", domain, process, user)
}

/// Starts the service and enables it for boot, or stops and disables it, so the state survives
/// a reboot.
pub fn set_running(
    cfg: &SystemdConfig,
    domain: &str,
    process: Option<&str>,
    user: &str,
    running: bool,
) -> io::Result<()> {
    let id = current_id(cfg, domain, process, user)?;
    let former = former_unit(cfg, domain, process, user).filter(|old| *old != id);
    // A former unit next to the new one would hold the port, or keep running after a stop.
    if let Some(old) = former {
        cfg.ctl(&["disable", "--now", &unit_of(&old)])?;
    }
    let verb = if running { "enable" } else { "disable" };
    cfg.ctl(&[verb, "--now", &unit_of(&id)])
}

#[cfg_attr(not(test), allow(dead_code))] // used by the tests
fn ctl_unit(
    cfg: &SystemdConfig,
    verb: &str,
    domain: &str,
    process: Option<&str>,
    user: &str,
) -> io::Result<()> {
    let id = current_id(cfg, domain, process, user)?;
    cfg.ctl(&[verb, &unit_of(&id)])
}

/// Stops the service and removes its unit and environment file. Missing pieces are fine.
pub fn remove(
    cfg: &SystemdConfig,
    domain: &str,
    process: Option<&str>,
    user: &str,
) -> io::Result<()> {
    // Both names, also an environment file already written for a unit that never was.
    if let Some(old) = former_unit(cfg, domain, process, user) {
        remove_unit_of(cfg, &old)?;
    }
    remove_unit_of(cfg, &unit_id(domain, process)?)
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
pub fn status(
    cfg: &SystemdConfig,
    domain: &str,
    process: Option<&str>,
    user: &str,
) -> io::Result<AppStatus> {
    let name = live_unit(cfg, domain, process, user)?;
    if !cfg.unit_path(&name).exists() {
        return Ok(AppStatus::not_installed());
    }
    let former = (name != unit_of(&unit_id(domain, process)?)).then(|| name.clone());
    let prop = format!("--property={}", status::PROPERTIES);
    let Some(show) = cfg.ctl_output(&["show", "--timestamp=unix", &prop, &name])? else {
        return Ok(AppStatus {
            installed: true,
            unit: former,
            ..AppStatus::not_installed()
        });
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    Ok(AppStatus {
        unit: former,
        ..status::parse(&show, now)
    })
}

/// The last `lines` (1..=1000) log lines of the service, oldest first. Empty in dev mode.
pub fn logs(
    cfg: &SystemdConfig,
    domain: &str,
    process: Option<&str>,
    user: &str,
    lines: usize,
) -> io::Result<Vec<String>> {
    let unit = live_unit(cfg, domain, process, user)?;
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
        assert!(
            !status(&cfg, "app.example.com", None, "m5")
                .unwrap()
                .installed
        );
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
        assert!(
            status(&cfg, "app.example.com", None, "m5")
                .unwrap()
                .installed
        );
        assert!(
            logs(&cfg, "app.example.com", None, "m5", 10)
                .unwrap()
                .is_empty()
        );
        for f in [start, stop, restart] {
            f(&cfg, "app.example.com", None, "m5").unwrap();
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
            status(&cfg, "app.example.com", Some("sim"), "m5")
                .unwrap()
                .installed
        );
        remove(&cfg, "app.example.com", Some("sim"), "m5").unwrap();
        assert!(
            !status(&cfg, "app.example.com", Some("sim"), "m5")
                .unwrap()
                .installed
        );
        assert!(
            status(&cfg, "app.example.com", None, "m5")
                .unwrap()
                .installed
        );
        remove(&cfg, "app.example.com", None, "m5").unwrap();
        remove(&cfg, "app.example.com", None, "m5").unwrap(); // idempotent
        assert!(
            !status(&cfg, "app.example.com", None, "m5")
                .unwrap()
                .installed
        );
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

    fn dev_cfg(tmp: &Path) -> SystemdConfig {
        SystemdConfig {
            unit_dir: tmp.join("units"),
            env_dir: tmp.join("env"),
            ..SystemdConfig::dev()
        }
    }

    /// Writes (domain, process) the way an older version did: under the former id, unmarked.
    fn write_former(cfg: &SystemdConfig, spec: &AppSpec) -> (String, String) {
        let process = spec.process.as_deref();
        let new = unit_id(&spec.domain, process).unwrap();
        let old = former_id(&spec.domain, process).unwrap();
        let text = render_service(cfg, spec)
            .unwrap()
            .replace(&format!("{NAMING}\n"), "")
            .replace(
                &format!("metrial app {new} "),
                &format!("metrial app {old} "),
            );
        cfg.write_unit(&unit_of(&old), &text).unwrap();
        (old, text)
    }

    /// Existing installs: units named by an older version are found, moved on the next install,
    /// and another site's is neither touched nor written over.
    #[test]
    fn former_unit_names_are_moved_and_foreign_units_left_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = dev_cfg(tmp.path());
        let unit = |id: &str| cfg.unit_path(&unit_of(id));
        let text = |id: &str| std::fs::read_to_string(unit(id)).unwrap();
        // `a.test`'s process `api`, under the name both versions use.
        let victim = spec("a.test", Some("api"), "m1", "/v/a.test");
        install(&cfg, &victim, true).unwrap();
        let before = text("a.test-api");

        // The other site: nothing of its own reaches that unit, also when it belongs to the same
        // subscription (an addon domain).
        for user in ["m2", "m1"] {
            let other = spec("a.test-api", None, user, "/v/other.test");
            assert!(!status(&cfg, "a.test-api", None, user).unwrap().installed);
            remove(&cfg, "a.test-api", None, user).unwrap();
            set_running(&cfg, "a.test-api", None, user, false).unwrap();
            install(&cfg, &other, true).unwrap();
            remove(&cfg, "a.test-api", None, user).unwrap();
            assert_eq!(text("a.test-api"), before);
        }

        // Its unit as an older version wrote it (the victim has none here).
        remove(&cfg, "a.test", Some("api"), "m1").unwrap();
        let owner = spec("a.test-api", None, "m2", "/v/a.test-api");
        let (_, former) = write_former(&cfg, &owner);
        assert!(status(&cfg, "a.test-api", None, "m2").unwrap().installed);
        // `a.test` may not write over it.
        let e = install(&cfg, &victim, true).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(text("a.test-api"), former);
        // The next install of its owner moves it.
        install(&cfg, &owner, true).unwrap();
        assert!(!unit("a.test-api").exists());
        assert!(unit("a.test-api_").exists());
        remove(&cfg, "a.test-api", None, "m2").unwrap();
        // Removing a site whose unit was never moved removes that one.
        write_former(&cfg, &owner);
        remove(&cfg, "a.test-api", None, "m2").unwrap();
        assert!(!unit("a.test-api").exists());
        // A leftover unit of the same site name (its subscription is gone) is replaced.
        install(&cfg, &victim, true).unwrap();
        install(&cfg, &spec("a.test", Some("api"), "m9", "/v/a.test"), true).unwrap();
        assert!(text("a.test-api").contains("User=m9\n"));
    }

    /// An addon domain writes its subscription's main home: its former unit is found by the
    /// subscription's user, and removed together with a new one left next to it.
    #[test]
    fn former_units_of_addon_domains_belong_to_their_subscription() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = dev_cfg(tmp.path());
        let addon = spec("b.test-api", None, "m3", "/v/main.test");
        let (old, _) = write_former(&cfg, &addon);
        let exists = |id: &str| cfg.unit_path(&unit_of(id)).exists();

        assert!(!status(&cfg, "b.test-api", None, "m4").unwrap().installed);
        remove(&cfg, "b.test-api", None, "m4").unwrap();
        assert!(exists(&old));
        assert!(status(&cfg, "b.test-api", None, "m3").unwrap().installed);
        remove(&cfg, "b.test-api", None, "m3").unwrap();
        assert!(!exists(&old));

        write_former(&cfg, &addon);
        let new = unit_id("b.test-api", None).unwrap();
        let written = render_service(&cfg, &addon).unwrap();
        cfg.write_unit(&unit_of(&new), &written).unwrap();
        remove(&cfg, "b.test-api", None, "m3").unwrap();
        assert!(!exists(&old) && !exists(&new));

        // An environment file written for a new unit that never was goes too.
        write_former(&cfg, &addon);
        let env = cfg.env_dir.join(env_file_name(&new));
        write_file(&env, "SECRET=1\n", 0o600).unwrap();
        remove(&cfg, "b.test-api", None, "m3").unwrap();
        assert!(!exists(&old) && !env.exists());
    }

    /// Status, the app log, the followed journal and container logs read the unit that is this
    /// site's now, under whichever name, and never another subscription's.
    #[test]
    fn logs_and_status_read_the_unit_under_its_former_name() {
        use crate::hosting::{container, observability};
        let tmp = tempfile::tempdir().unwrap();
        let log = tmp.path().join("log");
        let fake = tmp.path().join("journalctl");
        std::fs::write(&fake, format!("echo \"$*\" >> {}\n", log.display())).unwrap();
        let cfg = dev_cfg(tmp.path());
        let reading = SystemdConfig {
            enabled: true,
            journalctl: format!("sh {}", fake.display()),
            systemctl: "true".into(),
            ..dev_cfg(tmp.path())
        };
        let read = |user: &str| {
            let _ = std::fs::remove_file(&log);
            self::logs(&reading, "a.test-api", None, user, 10).unwrap();
            observability::journal(&reading, "a.test-api", user, "", 10).unwrap();
            container::logs(&reading, "a.test-api", user, 10).unwrap();
            std::fs::read_to_string(&log).unwrap()
        };
        let (former, new) = (
            "metrial-app-a.test-api.service",
            "metrial-app-a.test-api_.service",
        );
        write_former(&cfg, &spec("a.test-api", None, "m2", "/v/main.test"));
        assert_eq!(
            status(&reading, "a.test-api", None, "m2").unwrap().unit,
            Some(former.into())
        );
        let seen = read("m2");
        assert_eq!(seen.matches(former).count(), 3, "{seen}");
        assert!(!seen.contains(new), "{seen}");
        // Another subscription asks for the same name: not that unit.
        assert!(
            !status(&reading, "a.test-api", None, "m3")
                .unwrap()
                .installed
        );
        let seen = read("m3");
        assert!(!seen.contains(former), "{seen}");
        assert_eq!(seen.matches(new).count(), 3, "{seen}");
        // Set up again: the new name everywhere.
        install(&cfg, &spec("a.test-api", None, "m2", "/v/main.test"), true).unwrap();
        assert_eq!(
            status(&reading, "a.test-api", None, "m2").unwrap().unit,
            None
        );
        assert!(!read("m2").contains(former));
    }

    /// The old unit stops only once the new one is in place, and comes back if that fails to
    /// start.
    #[test]
    fn former_unit_runs_again_when_the_new_one_cannot_start() {
        let tmp = tempfile::tempdir().unwrap();
        let log = tmp.path().join("log");
        let fake = tmp.path().join("systemctl");
        std::fs::write(
            &fake,
            format!(
                "echo \"$*\" >> {}\n[ \"$1 $2\" != \"restart metrial-app-a.test-api_.service\" ]\n",
                log.display()
            ),
        )
        .unwrap();
        let cfg = SystemdConfig {
            enabled: true,
            systemctl: format!("sh {}", fake.display()),
            ..dev_cfg(tmp.path())
        };
        let site = spec("a.test-api", None, "m2", "/v/a.test-api");
        let (old, former) = write_former(&cfg, &site);

        assert!(install(&cfg, &site, true).is_err());
        assert_eq!(
            std::fs::read_to_string(cfg.unit_path(&unit_of(&old))).unwrap(),
            former
        );
        assert!(!cfg.unit_path("metrial-app-a.test-api_.service").exists());
        let calls = std::fs::read_to_string(&log).unwrap();
        let at = |call: &str| {
            calls
                .find(call)
                .unwrap_or_else(|| panic!("no `{call}` in:\n{calls}"))
        };
        let stop = at("stop metrial-app-a.test-api.service");
        assert!(at("enable metrial-app-a.test-api_.service") < stop);
        assert!(stop < at("restart metrial-app-a.test-api_.service"));
        assert!(
            at("restart metrial-app-a.test-api_.service")
                < at("\nstart metrial-app-a.test-api.service")
        );
    }
}
