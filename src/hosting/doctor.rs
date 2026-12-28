//! Server checks for `metrial doctor`: mode, folders and their permissions, nginx, PHP-FPM,
//! systemd, deploy tools and ACME settings. Read-only; never changes anything.

use std::{
    borrow::Cow,
    collections::BTreeMap,
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use serde::{Deserialize, Serialize};

use super::{HostingConfig, php, tls};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Pass,
    Warn,
    Fail,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Check {
    /// Stable id, e.g. `nginx.config`.
    pub id: Cow<'static, str>,
    pub status: Status,
    pub message: String,
    /// What to do about a warning or failure.
    pub hint: Option<String>,
    /// Stable message key (`panel.secure_cookie.not_secure_http`) the web UI translates; the
    /// English `message` and `hint` stay as the fallback and the CLI text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<Cow<'static, str>>,
    /// The dynamic values of the message and hint (paths, versions, counts, commands, errors).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, String>,
}

impl Check {
    pub fn pass(id: &'static str, message: impl Into<String>) -> Self {
        Self {
            id: Cow::Borrowed(id),
            status: Status::Pass,
            message: message.into(),
            hint: None,
            key: None,
            params: BTreeMap::new(),
        }
    }

    pub fn warn(id: &'static str, message: impl Into<String>, hint: impl Into<String>) -> Self {
        Self {
            id: Cow::Borrowed(id),
            status: Status::Warn,
            message: message.into(),
            hint: Some(hint.into()),
            key: None,
            params: BTreeMap::new(),
        }
    }

    pub fn fail(id: &'static str, message: impl Into<String>, hint: impl Into<String>) -> Self {
        Self {
            id: Cow::Borrowed(id),
            status: Status::Fail,
            message: message.into(),
            hint: Some(hint.into()),
            key: None,
            params: BTreeMap::new(),
        }
    }

    pub fn key(mut self, key: &'static str) -> Self {
        self.key = Some(Cow::Borrowed(key));
        self
    }

    pub fn param(mut self, name: &str, value: impl ToString) -> Self {
        self.params.insert(name.to_string(), value.to_string());
        self
    }

    /// Fail on a server (system mode), warn in dev.
    fn bad(system: bool, id: &'static str, message: String, hint: &str) -> Self {
        if system {
            Self::fail(id, message, hint)
        } else {
            Self::warn(id, message, hint)
        }
    }
}

/// Every server check, in display order.
pub fn checks(cfg: &HostingConfig) -> Vec<Check> {
    let mut out = vec![mode(cfg)];
    if cfg.system {
        out.push(root());
    }
    out.push(os_release());
    out.extend(dirs(cfg));
    out.push(env_file());
    out.extend(super::container::doctor_checks(cfg.system));
    out.extend(nginx(cfg));
    out.extend(vhost_symlinks(cfg));
    out.extend(private_sites(cfg));
    out.push(php_fpm(cfg));
    out.push(systemd());
    if cfg.system {
        out.extend(failed_units());
        out.extend(broken_packages());
    }
    out.extend(firewall(cfg));
    out.extend(loopback_isolation(cfg));
    out.extend(service_ports(cfg));
    out.push(tools(cfg));
    out.extend(acme(cfg));
    out
}

fn mode(cfg: &HostingConfig) -> Check {
    if cfg.system {
        Check::pass("system.mode", "system mode (METRIAL_SYSTEM=1)").key("system.mode.system")
    } else {
        Check::warn(
            "system.mode",
            "dev mode: no Linux users are created and nothing is reloaded",
            "set METRIAL_SYSTEM=1 on a server (the installer does)",
        )
        .key("system.mode.dev")
    }
}

fn root() -> Check {
    // SAFETY: geteuid has no preconditions.
    if unsafe { libc::geteuid() } == 0 {
        Check::pass("system.root", "running as root").key("system.root.ok")
    } else {
        Check::fail(
            "system.root",
            "system mode needs root",
            "run the panel as root (the systemd unit does)",
        )
        .key("system.root.not_root")
    }
}

fn os_release() -> Check {
    let text = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let field = |key: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(&format!("{key}=")))
            .map(|v| v.trim_matches('"').to_string())
            .unwrap_or_default()
    };
    let (id, version, name) = (field("ID"), field("VERSION_ID"), field("PRETTY_NAME"));
    let supported = matches!(
        (id.as_str(), version.as_str()),
        ("debian", "12" | "13") | ("ubuntu", "24.04")
    );
    let name = if name.is_empty() {
        "unknown".into()
    } else {
        name
    };
    if supported {
        Check::pass("system.os", name.clone())
            .key("system.os.ok")
            .param("name", name)
    } else {
        Check::warn(
            "system.os",
            format!("{name} is not a tested system"),
            "tested: Debian 12/13 and Ubuntu 24.04",
        )
        .key("system.os.untested")
        .param("name", name)
    }
}

/// Mode bits and owner of a folder, or why it cannot be used.
fn dir_check(id: &'static str, path: &Path, system: bool, what: &str) -> Check {
    let shown = path.display().to_string();
    // `what` ends with the env var that sets the path.
    let env = what.rsplit(", ").next().unwrap_or(what);
    let meta = match fs::metadata(path) {
        Ok(m) if m.is_dir() => m,
        Ok(_) => {
            return Check::fail(
                id,
                format!("{} is not a folder", path.display()),
                "fix the path in metrial.env",
            )
            .key("dirs.not_a_folder")
            .param("path", shown);
        }
        Err(_) => {
            return Check::bad(
                system,
                id,
                format!("{} ({what}) is missing", path.display()),
                "create it (the installer does) or fix the path in metrial.env",
            )
            .key("dirs.missing")
            .param("path", shown)
            .param("env", env);
        }
    };
    let mode = meta.permissions().mode() & 0o7777;
    let detail = format!("{} (mode {mode:o}, uid {})", path.display(), meta.uid());
    if mode & 0o002 != 0 && mode & 0o1000 == 0 {
        return Check::fail(
            id,
            format!("{detail} is writable by everyone"),
            format!("chmod o-w {}", path.display()),
        )
        .key("dirs.world_writable")
        .param("path", shown)
        .param("mode", format!("{mode:o}"))
        .param("uid", meta.uid());
    }
    if system && meta.uid() != 0 {
        return Check::warn(
            id,
            format!("{detail} is not owned by root"),
            format!("chown root: {}", path.display()),
        )
        .key("dirs.not_root_owned")
        .param("path", shown)
        .param("mode", format!("{mode:o}"))
        .param("uid", meta.uid());
    }
    Check::pass(id, detail)
        .key("dirs.ok")
        .param("path", shown)
        .param("mode", format!("{mode:o}"))
        .param("uid", meta.uid())
}

fn dirs(cfg: &HostingConfig) -> Vec<Check> {
    let mut out = vec![
        dir_check(
            "dirs.vhosts",
            &cfg.vhosts_root,
            cfg.system,
            "site homes, METRIAL_VHOSTS_ROOT",
        ),
        dir_check(
            "dirs.nginx_sites",
            &cfg.nginx_sites,
            cfg.system,
            "vhost files, METRIAL_NGINX_SITES",
        ),
        dir_check(
            "dirs.tls",
            &cfg.tls_dir,
            cfg.system,
            "certificates, METRIAL_TLS_DIR",
        ),
    ];
    let versions = php::installed_versions(cfg);
    let missing: Vec<String> = versions
        .iter()
        .map(|v| cfg.php_pool_dir.replace("{version}", v))
        .filter(|d| !Path::new(d).is_dir())
        .collect();
    out.push(if missing.is_empty() {
        Check::pass(
            "dirs.php_pools",
            format!("{} ({} version(s))", cfg.php_pool_dir, versions.len()),
        )
        .key("dirs.php_pools.ok")
        .param("dir", &cfg.php_pool_dir)
        .param("count", versions.len())
    } else {
        Check::bad(
            cfg.system,
            "dirs.php_pools",
            format!("PHP-FPM pool folder missing: {}", missing.join(", ")),
            "check METRIAL_PHP_POOL_DIR",
        )
        .key("dirs.php_pools.missing")
        .param("dirs", missing.join(", "))
    });
    out
}

/// The env file holds the database password: root-only.
fn env_file() -> Check {
    let path =
        std::env::var("METRIAL_ENV_FILE").unwrap_or_else(|_| "/etc/metrial/metrial.env".into());
    match fs::metadata(&path) {
        Err(_) => Check::pass("env.file", format!("{path} not used"))
            .key("env.file.unused")
            .param("path", &path),
        Ok(m) if m.permissions().mode() & 0o077 != 0 => Check::fail(
            "env.file",
            format!(
                "{path} is readable by other users (mode {:o})",
                m.permissions().mode() & 0o777
            ),
            format!("chmod 600 {path}"),
        )
        .key("env.file.readable")
        .param("path", &path)
        .param("mode", format!("{:o}", m.permissions().mode() & 0o777)),
        Ok(_) => Check::pass("env.file", format!("{path} (mode 600)"))
            .key("env.file.ok")
            .param("path", &path),
    }
}

/// Runs a program, `None` when it cannot start. Output is stdout + stderr.
fn output(program: &str, args: &[&str]) -> Option<(bool, String)> {
    let out = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    Some((out.status.success(), text))
}

fn last_line(text: &str) -> String {
    text.trim()
        .lines()
        .last()
        .unwrap_or("")
        .chars()
        .take(300)
        .collect()
}

fn nginx(cfg: &HostingConfig) -> Vec<Check> {
    let Some((_, version)) = output("nginx", &["-V"]) else {
        return vec![
            Check::bad(
                cfg.system,
                "nginx.installed",
                "nginx is not installed".into(),
                "apt install nginx",
            )
            .key("nginx.installed.missing"),
        ];
    };
    let first = version
        .lines()
        .next()
        .unwrap_or("nginx")
        .replace("nginx version: ", "");
    let mut out = vec![
        Check::pass("nginx.installed", first.clone())
            .key("nginx.installed.ok")
            .param("version", first),
    ];
    out.push(if version.contains("--with-http_v3_module") {
        Check::pass("nginx.http3", "HTTP/3 (QUIC) module available").key("nginx.http3.ok")
    } else {
        Check::warn(
            "nginx.http3",
            "nginx was built without HTTP/3",
            "use nginx >= 1.25 from nginx.org or Debian 13 / Ubuntu 24.04 packages for HTTP/3",
        )
        .key("nginx.http3.missing")
    });
    if !cfg.reload_nginx {
        out.push(
            Check::bad(
                cfg.system,
                "nginx.reload",
                "METRIAL_NGINX_RELOAD is off: vhost changes are written but nginx is not reloaded"
                    .into(),
                "set METRIAL_NGINX_RELOAD=1",
            )
            .key("nginx.reload.off"),
        );
        return out;
    }
    match output("nginx", &["-t"]) {
        Some((true, _)) => out.push(
            Check::pass("nginx.config", "nginx -t: configuration is valid").key("nginx.config.ok"),
        ),
        Some((false, text)) => out.push(
            Check::fail(
                "nginx.config",
                format!("nginx -t failed: {}", last_line(&text)),
                "fix the reported file, then nginx -t",
            )
            .key("nginx.config.failed")
            .param("error", last_line(&text)),
        ),
        None => {}
    }
    if let Some((true, dump)) = output("nginx", &["-T"]) {
        let dir = cfg
            .nginx_sites
            .to_string_lossy()
            .trim_end_matches('/')
            .to_string();
        out.push(if dump.contains(&format!("include {dir}/")) || dump.contains(&format!("include {dir}/*")) {
            Check::pass("nginx.include", format!("nginx includes {dir}"))
                .key("nginx.include.ok")
                .param("dir", &dir)
        } else {
            Check::fail(
                "nginx.include",
                format!("nginx does not include {dir}"),
                format!("add `include {dir}/*.conf;` to the http block (the installer writes /etc/nginx/conf.d/metrial.conf)"),
            )
            .key("nginx.include.missing")
            .param("dir", &dir)
        });
    }
    out
}

/// Vhosts serving a customer's docroot without the current symlink protection: rendered by an
/// older version and not rendered again. `None` when the vhost folder cannot be read (the
/// `dirs.nginx_sites` check says so).
fn vhost_symlinks(cfg: &HostingConfig) -> Option<Check> {
    let mut stale: Vec<String> = fs::read_dir(&cfg.nginx_sites)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let domain = entry
                .file_name()
                .to_str()?
                .strip_suffix(".conf")?
                .to_owned();
            let conf = fs::read_to_string(entry.path()).ok()?;
            crate::hosting::nginx::lacks_symlink_protection(&conf, &cfg.webmail_root)
                .then_some(domain)
        })
        .collect();
    stale.sort();
    if stale.is_empty() {
        return Some(
            Check::pass(
                "nginx.symlinks",
                "every document root is protected against foreign symlinks",
            )
            .key("nginx.symlinks.ok"),
        );
    }
    let domains = capped_list(&stale);
    Some(
        Check::bad(
            cfg.system,
            "nginx.symlinks",
            format!("vhosts with outdated symlink protection: {domains}"),
            "restart the panel (systemctl restart metrial), which renders them again, and check its action log for errors",
        )
        .key("nginx.symlinks.stale")
        .param("domains", domains),
    )
}

/// Private domains need a Tailscale address to be served at all, and the `listen` lines that
/// go with it. Nothing without a private domain.
fn private_sites(cfg: &HostingConfig) -> Vec<Check> {
    use super::tailnet;
    if !tailnet::has_private(&cfg.nginx_sites).unwrap_or_default() {
        return Vec::new();
    }
    let confs = tailnet::private_confs(&cfg.nginx_sites).unwrap_or_default();
    let live = tailnet::live(&super::net::interface_addresses());
    private_checks(
        cfg,
        &confs,
        live,
        &tailnet::foreign_listeners(&cfg.nginx_sites),
        &tailnet::unreadable_confs(&cfg.nginx_sites),
    )
}

fn private_checks(
    cfg: &HostingConfig,
    confs: &[(PathBuf, String)],
    live: super::tailnet::Addresses,
    foreign: &[PathBuf],
    unreadable: &[PathBuf],
) -> Vec<Check> {
    const ID: &str = "nginx.private";
    let names = |paths: Vec<&PathBuf>| {
        paths
            .iter()
            .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut out = Vec::new();
    if !unreadable.is_empty() {
        let files = unreadable
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(", ");
        out.push(
            Check::warn(
                ID,
                format!(
                    "site config file(s) that cannot be read as text, so they are left as they are: {files}"
                ),
                "restore them as readable UTF-8 files, or delete them if nothing needs them",
            )
            .key("nginx.private.unreadable")
            .param("files", files),
        );
    }
    if live.is_empty() && !confs.is_empty() {
        let sites = names(confs.iter().map(|(p, _)| p).collect());
        out.push(
            Check::bad(
                cfg.system,
                ID,
                format!(
                    "private site(s) on a server without a Tailscale address, nothing reaches them: {sites}"
                ),
                "install and start Tailscale (tailscale up); the panel picks the address up within 5 minutes",
            )
            .key("nginx.private.no_address")
            .param("sites", sites),
        );
        return out;
    }
    let stale: Vec<&PathBuf> = confs
        .iter()
        .filter(|(_, text)| {
            let listens = super::tailnet::listen_addresses(text);
            listens.is_empty() || listens.iter().any(|a| !live.contains(*a))
        })
        .map(|(p, _)| p)
        .collect();
    if !stale.is_empty() {
        let sites = names(stale);
        out.push(
            Check::warn(
                ID,
                format!("private site(s) not listening on the current Tailscale address: {sites}"),
                "the panel rewrites them within 5 minutes: systemctl restart metrial",
            )
            .key("nginx.private.stale")
            .param("sites", sites),
        );
    }
    if !foreign.is_empty() {
        let files = foreign
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(", ");
        out.push(
            Check::warn(
                ID,
                format!(
                    "while a private site exists these server blocks do not answer on the Tailscale address: {files}"
                ),
                "add a listen line with the Tailscale address to them if they should",
            )
            .key("nginx.private.foreign")
            .param("files", files),
        );
    }
    if out.is_empty() {
        out.push(
            Check::pass(
                ID,
                format!("{} private site(s) served over Tailscale only", confs.len()),
            )
            .key("nginx.private.ok")
            .param("count", confs.len()),
        );
    }
    out
}

fn php_fpm(cfg: &HostingConfig) -> Check {
    let versions = php::installed_versions(cfg);
    if versions.is_empty() {
        return Check::warn(
            "php.fpm",
            "no PHP-FPM versions found: PHP sites cannot be enabled",
            "install php<version>-fpm (the installer does) or set METRIAL_PHP_VERSIONS",
        )
        .key("php.fpm.none");
    }
    if !cfg.system || !Path::new("/run/systemd/system").is_dir() {
        return Check::pass("php.fpm", format!("versions {}", versions.join(", ")))
            .key("php.fpm.versions")
            .param("versions", versions.join(", "));
    }
    let inactive: Vec<&String> = versions
        .iter()
        .filter(|v| {
            !output(
                "systemctl",
                &["is-active", "--quiet", &format!("php{v}-fpm")],
            )
            .is_some_and(|(ok, _)| ok)
        })
        .collect();
    if inactive.is_empty() {
        Check::pass(
            "php.fpm",
            format!("versions {} running", versions.join(", ")),
        )
        .key("php.fpm.running")
        .param("versions", versions.join(", "))
    } else {
        let names: Vec<String> = inactive.iter().map(|v| format!("php{v}-fpm")).collect();
        Check::warn(
            "php.fpm",
            format!("not running: {}", names.join(", ")),
            format!("systemctl enable --now {}", names.join(" ")),
        )
        .key("php.fpm.inactive")
        .param("services", names.join(", "))
        .param(
            "command",
            format!("systemctl enable --now {}", names.join(" ")),
        )
    }
}

fn systemd() -> Check {
    if Path::new("/run/systemd/system").is_dir() {
        let version = output("systemctl", &["--version"])
            .map(|(_, t)| t.lines().next().unwrap_or("").to_string())
            .unwrap_or_default();
        Check::pass("systemd", format!("running ({version})"))
            .key("systemd.ok")
            .param("version", version)
    } else {
        Check::warn(
            "systemd",
            "systemd is not running (PID 1 is something else)",
            "cron jobs and app services need systemd",
        )
        .key("systemd.not_running")
    }
}

/// Names listed in a warning before "+N more".
const LIST_CAP: usize = 8;

/// `a, b, c (+2 more)`.
pub fn capped_list(names: &[String]) -> String {
    let shown = names
        .iter()
        .take(LIST_CAP)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    match names.len().saturating_sub(LIST_CAP) {
        0 => shown,
        more => format!("{shown} (+{more} more)"),
    }
}

/// Unit names of `systemctl --failed --plain --no-legend` (first column of each line).
fn parse_failed_units(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| {
            l.trim_start_matches(|c: char| c.is_whitespace() || c == '●' || c == '*')
                .split_whitespace()
                .next()
        })
        .map(String::from)
        .collect()
}

fn failed_units_check(units: &[String]) -> Check {
    if units.is_empty() {
        return Check::pass("systemd.failed_units", "no failed units")
            .key("systemd.failed_units.ok");
    }
    Check::warn(
        "systemd.failed_units",
        format!("{} failed unit(s): {}", units.len(), capped_list(units)),
        "systemctl status <unit> and journalctl -u <unit>, then fix it or `systemctl reset-failed`",
    )
    .key("systemd.failed_units.some")
    .param("count", units.len())
    .param("units", capped_list(units))
}

fn failed_units() -> Option<Check> {
    if !Path::new("/run/systemd/system").is_dir() {
        return None;
    }
    let (ok, text) = output("systemctl", &["--failed", "--plain", "--no-legend"])?;
    ok.then(|| failed_units_check(&parse_failed_units(&text)))
}

/// Package names of `dpkg --audit`: the report lists one package per indented line, after
/// unindented explanation lines.
fn parse_broken_packages(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| l.starts_with([' ', '\t']))
        .filter_map(|l| l.split_whitespace().next())
        .map(String::from)
        .collect()
}

fn broken_packages_check(packages: &[String]) -> Check {
    if packages.is_empty() {
        return Check::pass("packages.broken", "no half-configured packages")
            .key("packages.broken.ok");
    }
    Check::warn(
        "packages.broken",
        format!(
            "{} broken package(s): {}",
            packages.len(),
            capped_list(packages)
        ),
        "dpkg --configure -a, then apt-get -f install (a half-configured package blocks upgrades)",
    )
    .key("packages.broken.some")
    .param("count", packages.len())
    .param("packages", capped_list(packages))
}

/// Debian and Ubuntu only: skipped where there is no `dpkg`.
fn broken_packages() -> Option<Check> {
    let (ok, text) = output("dpkg", &["--audit"])?;
    ok.then(|| broken_packages_check(&parse_broken_packages(&text)))
}

/// A firewall the panel applied must be loaded now and must come back after a reboot.
fn firewall(cfg: &HostingConfig) -> Option<Check> {
    if !cfg.system {
        return None;
    }
    let dir = super::security::security_dir(true);
    let policy: super::security::Firewall =
        serde_json::from_slice(&fs::read(dir.join("active-policy.json")).ok()?).ok()?;
    if !policy.enabled {
        return Some(
            Check::pass("firewall.boot", "firewall not enabled in the panel")
                .key("firewall.boot.disabled"),
        );
    }
    let loaded = output("nft", &["list", "chain", "inet", "metrial", "input"])
        .is_some_and(|(ok, text)| ok && text.contains("drop"));
    if !loaded {
        return Some(Check::fail(
            "firewall.boot",
            "the panel's firewall policy is enabled but its rules are not loaded",
            "systemctl restart metrial-firewall (loads the last confirmed policy); run the installer again if the unit is missing",
        )
        .key("firewall.boot.not_loaded"));
    }
    let enabled =
        output("systemctl", &["is-enabled", "metrial-firewall.service"]).is_some_and(|(ok, _)| ok);
    Some(if enabled {
        Check::pass(
            "firewall.boot",
            "rules loaded; metrial-firewall.service restores them at boot",
        )
        .key("firewall.boot.ok")
    } else {
        Check::fail(
            "firewall.boot",
            "rules are loaded but nothing restores them after a reboot",
            "run the installer again (it enables metrial-firewall.service)",
        )
        .key("firewall.boot.not_persistent")
    })
}

/// Tenants' app ports on loopback (docs/security.md): the helper's last sync and the table.
fn loopback_isolation(cfg: &HostingConfig) -> Option<Check> {
    if !cfg.system {
        return None;
    }
    let status = super::security::loopback::status(&super::security::security_dir(true));
    Some(loopback_check(
        status.as_ref(),
        status.is_some() && super::security::loopback::loaded(),
    ))
}

/// The server's own loopback ports (docs/security.md): customers' processes cannot answer on them.
fn service_ports(cfg: &HostingConfig) -> Option<Check> {
    cfg.system
        .then(|| service_ports_check(super::security::ports::loaded()))
}

fn service_ports_check(loaded: bool) -> Check {
    const ID: &str = "network.service_ports";
    if loaded {
        Check::pass(
            ID,
            "customers' processes cannot stand in for the panel or the database servers",
        )
        .key("network.service_ports.ok")
    } else {
        Check::warn(
            ID,
            "the rules that keep customers' processes off the panel's own ports are not loaded",
            "systemctl restart metrial; the reason is in journalctl -u metrial-helper",
        )
        .key("network.service_ports.not_loaded")
    }
}

fn loopback_check(status: Option<&super::security::loopback::Status>, loaded: bool) -> Check {
    const ID: &str = "network.loopback_isolation";
    let Some(status) = status else {
        return Check::warn(
            ID,
            "tenants' app ports on loopback are not isolated yet",
            "the panel applies it at start: systemctl restart metrial",
        )
        .key("network.loopback_isolation.not_applied");
    };
    if !status.enabled {
        return Check::warn(
            ID,
            "off: every tenant's code can connect to the other tenants' app ports on loopback",
            "metrial settings set loopback_isolation on",
        )
        .key("network.loopback_isolation.disabled");
    }
    if let Some(error) = &status.error {
        return Check::warn(
            ID,
            format!("tenants' app ports could not be isolated: {error}"),
            "check the panel's log (journalctl -u metrial); apps keep running, unisolated",
        )
        .key("network.loopback_isolation.failed")
        .param("error", error);
    }
    if !loaded {
        return Check::warn(
            ID,
            "tenants' app port rules are not loaded",
            "the panel reloads them within 5 minutes and at start: systemctl restart metrial",
        )
        .key("network.loopback_isolation.not_loaded");
    }
    Check::pass(
        ID,
        format!(
            "{} app port(s) on loopback reachable only by their project, nginx and the panel",
            status.ports
        ),
    )
    .key("network.loopback_isolation.ok")
    .param("ports", status.ports)
}

fn tools(cfg: &HostingConfig) -> Check {
    let mut wanted = vec!["git", "rsync", "ssh-keygen"];
    if cfg.system {
        wanted.extend(["runuser", "useradd", "userdel"]);
    }
    let missing: Vec<&str> = wanted
        .into_iter()
        .filter(|t| {
            Command::new("sh")
                .args(["-c", "command -v \"$1\" >/dev/null", "sh", t])
                .status()
                .map(|s| !s.success())
                .unwrap_or(true)
        })
        .collect();
    if missing.is_empty() {
        Check::pass("tools", "git, rsync, ssh-keygen found").key("tools.ok")
    } else {
        Check::warn(
            "tools",
            format!("missing: {}", missing.join(", ")),
            "apt install git rsync openssh-client (git deploy needs them)",
        )
        .key("tools.missing")
        .param("tools", missing.join(", "))
    }
}

fn acme(cfg: &HostingConfig) -> Vec<Check> {
    let mut out = Vec::new();
    let raw = std::env::var("METRIAL_ACME_EMAIL").unwrap_or_default();
    out.push(match &cfg.acme_contact {
        Some(email) => Check::pass("acme.email", email.clone())
            .key("acme.email.ok")
            .param("email", email),
        None if raw.trim().is_empty() => Check::warn(
            "acme.email",
            "METRIAL_ACME_EMAIL is not set",
            "set it so Let's Encrypt can warn you about expiring certificates",
        )
        .key("acme.email.unset"),
        None => Check::fail(
            "acme.email",
            format!("METRIAL_ACME_EMAIL is not a valid address: {raw}"),
            "fix METRIAL_ACME_EMAIL",
        )
        .key("acme.email.invalid")
        .param("value", &raw),
    });
    let url = &cfg.acme_directory_url;
    out.push(if url == tls::LE_PRODUCTION {
        Check::pass("acme.directory", "Let's Encrypt production").key("acme.directory.production")
    } else if url == tls::LE_STAGING {
        Check::bad(
            cfg.system,
            "acme.directory",
            "Let's Encrypt staging: certificates are not trusted by browsers".into(),
            "unset METRIAL_ACME_DIRECTORY_URL on a server",
        )
        .key("acme.directory.staging")
    } else if url.starts_with("https://") {
        Check::pass("acme.directory", format!("custom ACME server {url}"))
            .key("acme.directory.custom")
            .param("url", url)
    } else {
        Check::fail(
            "acme.directory",
            format!("ACME directory must be https: {url}"),
            "fix METRIAL_ACME_DIRECTORY_URL",
        )
        .key("acme.directory.invalid")
        .param("url", url)
    });
    if let Some(root) = &cfg.acme_ca_root {
        out.push(if root.is_file() {
            Check::pass("acme.ca_root", root.display().to_string())
                .key("acme.ca_root.ok")
                .param("path", root.display())
        } else {
            Check::fail(
                "acme.ca_root",
                format!("{} not found", root.display()),
                "fix METRIAL_ACME_CA_ROOT",
            )
            .key("acme.ca_root.missing")
            .param("path", root.display())
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_permissions() {
        let base = std::env::temp_dir().join(format!("metrial-doctor-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        fs::set_permissions(&base, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(dir_check("x", &base, false, "t").status, Status::Pass);
        fs::set_permissions(&base, fs::Permissions::from_mode(0o777)).unwrap();
        assert_eq!(dir_check("x", &base, false, "t").status, Status::Fail);
        fs::set_permissions(&base, fs::Permissions::from_mode(0o1777)).unwrap();
        assert_eq!(dir_check("x", &base, false, "t").status, Status::Pass);
        let missing = base.join("nope");
        assert_eq!(dir_check("x", &missing, false, "t").status, Status::Warn);
        assert_eq!(dir_check("x", &missing, true, "t").status, Status::Fail);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn failed_units_parse() {
        let sample = "metrial-helper.service loaded failed failed Metrial helper\n\
                      ● apt-daily.service    loaded failed failed Daily apt\n";
        let units = parse_failed_units(sample);
        assert_eq!(units, ["metrial-helper.service", "apt-daily.service"]);
        assert!(parse_failed_units("").is_empty());
        assert_eq!(failed_units_check(&[]).status, Status::Pass);
        let c = failed_units_check(&units);
        assert_eq!(c.status, Status::Warn);
        assert!(c.message.contains("apt-daily.service"));
        let many: Vec<String> = (0..12).map(|i| format!("u{i}.service")).collect();
        let c = failed_units_check(&many);
        assert!(c.message.contains("(+4 more)") && !c.message.contains("u11"));
    }

    #[test]
    fn broken_packages_parse() {
        let sample = "The following packages are only half configured, probably due to problems\n\
configuring them the first time. The configuration should be retried using\n\
dpkg --configure <package> or the configure menu option in dselect:\n \
roundcube-core       webmail\n postfix   mail server\n";
        let pk = parse_broken_packages(sample);
        assert_eq!(pk, ["roundcube-core", "postfix"]);
        assert!(parse_broken_packages("").is_empty());
        assert_eq!(broken_packages_check(&[]).status, Status::Pass);
        let c = broken_packages_check(&pk);
        assert_eq!(c.status, Status::Warn);
        assert!(c.message.contains("roundcube-core"));
    }

    #[test]
    fn vhosts_with_the_former_symlink_setting_are_reported() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = HostingConfig {
            nginx_sites: tmp.path().to_path_buf(),
            ..HostingConfig::dev()
        };
        let guard = crate::hosting::nginx::disable_symlinks(Path::new("/v/a.test"));
        fs::write(
            tmp.path().join("a.test.conf"),
            format!("server {{\n    root /v/a.test/httpdocs;\n    {guard}\n}}\n"),
        )
        .unwrap();
        assert_eq!(vhost_symlinks(&cfg).unwrap().status, Status::Pass);
        fs::write(
            tmp.path().join("old.test.conf"),
            "server {\n    root /v/old.test/httpdocs;\n    disable_symlinks if_not_owner from=$document_root;\n}\n",
        )
        .unwrap();
        let check = vhost_symlinks(&cfg).unwrap();
        assert_ne!(check.status, Status::Pass);
        assert_eq!(
            check.params.get("domains").map(String::as_str),
            Some("old.test")
        );
        assert_eq!(check.key.as_deref(), Some("nginx.symlinks.stale"));
    }

    #[test]
    fn every_check_has_a_key() {
        let mut all = checks(&HostingConfig::dev());
        all.extend(acme(&HostingConfig::dev()));
        let base = std::env::temp_dir().join(format!("metrial-doctor-key-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        all.push(failed_units_check(&[]));
        all.push(failed_units_check(&["a.service".into()]));
        all.push(broken_packages_check(&[]));
        all.push(broken_packages_check(&["p".into()]));
        all.push(dir_check("x", &base, true, "t, ENV"));
        all.extend(loopback_cases().into_iter().map(|(_, c)| c));
        all.extend([true, false].map(service_ports_check));
        all.push(dir_check("x", &base.join("nope"), true, "t, ENV"));
        let _ = fs::remove_dir_all(&base);
        for c in &all {
            assert!(c.key.is_some(), "check {} has no key", c.id);
        }
    }

    fn loopback_cases() -> Vec<(&'static str, Check)> {
        use crate::hosting::security::loopback::Status;
        let ok = Status {
            enabled: true,
            ports: 3,
            unowned: 0,
            error: None,
        };
        let off = Status {
            enabled: false,
            ..Default::default()
        };
        let failed = Status {
            error: Some("no www-data".into()),
            ..ok.clone()
        };
        vec![
            ("not_applied", loopback_check(None, false)),
            ("disabled", loopback_check(Some(&off), false)),
            ("failed", loopback_check(Some(&failed), true)),
            ("not_loaded", loopback_check(Some(&ok), false)),
            ("ok", loopback_check(Some(&ok), true)),
        ]
    }

    #[test]
    fn loopback_isolation_states() {
        for (name, c) in loopback_cases() {
            assert_eq!(c.id, "network.loopback_isolation");
            assert_eq!(
                c.key.as_deref(),
                Some(format!("network.loopback_isolation.{name}").as_str())
            );
            let want = if name == "ok" {
                Status::Pass
            } else {
                Status::Warn
            };
            assert_eq!(c.status, want, "{name}");
        }
    }

    #[test]
    fn key_and_params_round_trip() {
        let c = Check::warn("a", "m", "h").key("a.warn").param("path", "/x");
        let back: Check = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(back.key.as_deref(), Some("a.warn"));
        assert_eq!(back.params.get("path").map(String::as_str), Some("/x"));
        // Old payloads without key and params still read.
        let old: Check =
            serde_json::from_str(r#"{"id":"a","status":"pass","message":"m","hint":null}"#)
                .unwrap();
        assert!(old.key.is_none() && old.params.is_empty());
        let plain = serde_json::to_string(&Check::pass("a", "m")).unwrap();
        assert!(!plain.contains("key") && !plain.contains("params"));
    }

    #[test]
    fn dev_config_never_fails_on_mode() {
        let cfg = HostingConfig::dev();
        assert_eq!(mode(&cfg).status, Status::Warn);
        let acme = acme(&cfg);
        assert!(
            acme.iter()
                .any(|c| c.id == "acme.directory" && c.status == Status::Warn)
        );
    }

    #[test]
    fn private_sites_need_a_tailscale_address() {
        use crate::hosting::tailnet::{Addresses, privatize};
        let cfg = HostingConfig::dev();
        let live = Addresses {
            ipv4: Some("100.64.0.1".parse().unwrap()),
            ipv6: None,
        };
        let conf = privatize("    listen 80;\n    server_name a.test;\n", live);
        let confs = [(PathBuf::from("/x/a.test.conf"), conf)];
        let keys = |checks: Vec<Check>| {
            checks
                .iter()
                .map(|c| (c.key.clone().unwrap(), c.status))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            keys(private_checks(&cfg, &confs, live, &[], &[])),
            [("nginx.private.ok".into(), Status::Pass)]
        );
        // Dev warns where a server fails.
        assert_eq!(
            keys(private_checks(&cfg, &confs, Addresses::default(), &[], &[])),
            [("nginx.private.no_address".into(), Status::Warn)]
        );
        let moved = Addresses {
            ipv4: Some("100.64.0.2".parse().unwrap()),
            ipv6: None,
        };
        assert_eq!(
            keys(private_checks(
                &cfg,
                &confs,
                moved,
                &["/etc/x.conf".into()],
                &[]
            )),
            [
                ("nginx.private.stale".into(), Status::Warn),
                ("nginx.private.foreign".into(), Status::Warn)
            ]
        );
        // A file nobody can read is reported, and never as "ok".
        assert_eq!(
            keys(private_checks(
                &cfg,
                &confs,
                live,
                &[],
                &["/x/b.test.conf".into()]
            )),
            [("nginx.private.unreadable".into(), Status::Warn)]
        );
    }
}
