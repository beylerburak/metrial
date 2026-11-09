//! Server services the panel may inspect and control. Only units from a fixed allowlist are
//! ever handed to `systemctl`; the name a caller sends is matched against that list, never
//! passed through. Outside system mode (`METRIAL_SYSTEM` unset) nothing is asked or changed.

use std::io;

use serde::Serialize;

use super::{HostingConfig, exec, health, php::installed_versions};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verb {
    Start,
    Stop,
    Restart,
    Reload,
}

impl Verb {
    pub fn as_str(self) -> &'static str {
        match self {
            Verb::Start => "start",
            Verb::Stop => "stop",
            Verb::Restart => "restart",
            Verb::Reload => "reload",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "start" => Some(Verb::Start),
            "stop" => Some(Verb::Stop),
            "restart" => Some(Verb::Restart),
            "reload" => Some(Verb::Reload),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct ServiceView {
    /// `nginx`, `php8.3-fpm`, `mariadb`, `postgresql`, `postfix`, `dovecot`, `ssh`.
    pub name: String,
    pub unit: String,
    pub version: Option<String>,
    /// `active`, `inactive`, `failed`, ..., `not_installed`, or `unknown` outside system mode.
    pub state: String,
    pub since: Option<chrono::DateTime<chrono::Utc>>,
    pub uptime_seconds: Option<u64>,
    /// Has a configuration test (`nginx -t`, `php-fpm -t`).
    pub testable: bool,
    pub actions: Vec<Verb>,
}

/// One allowlisted unit.
#[derive(Debug, Clone, PartialEq)]
pub struct Unit {
    pub name: String,
    pub actions: &'static [Verb],
    version_cmd: Vec<String>,
    test_cmd: Option<Vec<String>>,
}

const ALL: &[Verb] = &[Verb::Start, Verb::Stop, Verb::Restart, Verb::Reload];
const NO_STOP: &[Verb] = &[Verb::Restart, Verb::Reload];
const RESTART_ONLY: &[Verb] = &[Verb::Restart];

fn unit(name: &str, actions: &'static [Verb], version: &[&str], test: Option<&[&str]>) -> Unit {
    let own = |l: &[&str]| l.iter().map(|s| s.to_string()).collect();
    Unit {
        name: name.to_string(),
        actions,
        version_cmd: own(version),
        test_cmd: test.map(own),
    }
}

/// The fixed list. `mariadb_present` picks `mariadb` or the older `mysql` unit name.
pub fn allowlist(php_versions: &[String], mariadb_present: bool) -> Vec<Unit> {
    let mut list = vec![unit("nginx", ALL, &["nginx", "-v"], Some(&["nginx", "-t"]))];
    for v in php_versions {
        let binary = format!("php-fpm{v}");
        list.push(unit(
            &format!("php{v}-fpm"),
            ALL,
            &[&binary, "-v"],
            Some(&[&binary, "-t"]),
        ));
    }
    list.push(if mariadb_present {
        unit("mariadb", RESTART_ONLY, &["mariadb", "--version"], None)
    } else {
        unit("mysql", RESTART_ONLY, &["mysqld", "--version"], None)
    });
    // The panel's own database: never stopped from the panel.
    list.push(unit("postgresql", NO_STOP, &["psql", "--version"], None));
    list.push(unit(
        "postfix",
        ALL,
        &["postconf", "-d", "mail_version"],
        None,
    ));
    list.push(unit("dovecot", ALL, &["dovecot", "--version"], None));
    // Stopping sshd would lock the admin out.
    list.push(unit("ssh", NO_STOP, &["ssh", "-V"], None));
    list
}

fn units(cfg: &HostingConfig) -> Vec<Unit> {
    let mariadb =
        !cfg.system || health::parse_unit_state(&unit_show(cfg, "mariadb")) != "not_installed";
    allowlist(&installed_versions(cfg), mariadb)
}

fn unit_show(cfg: &HostingConfig, name: &str) -> String {
    if !cfg.system {
        return String::new();
    }
    health::command_output(&[
        "systemctl",
        "show",
        &format!("{name}.service"),
        "-p",
        "LoadState,ActiveState,ActiveEnterTimestampMonotonic",
    ])
    .unwrap_or_default()
}

/// `ActiveEnterTimestampMonotonic=<µs since boot>` -> seconds the unit has been active.
fn uptime_of(show: &str, boot_uptime_secs: f64) -> Option<u64> {
    let micros: f64 = show
        .lines()
        .find_map(|l| l.strip_prefix("ActiveEnterTimestampMonotonic="))?
        .trim()
        .parse()
        .ok()?;
    (micros > 0.0).then(|| (boot_uptime_secs - micros / 1e6).max(0.0) as u64)
}

fn boot_uptime() -> f64 {
    std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| s.split_whitespace().next()?.parse().ok())
        .unwrap_or(0.0)
}

fn view(cfg: &HostingConfig, u: &Unit) -> ServiceView {
    let mut v = ServiceView {
        name: u.name.clone(),
        unit: format!("{}.service", u.name),
        version: None,
        state: "unknown".into(),
        since: None,
        uptime_seconds: None,
        testable: u.test_cmd.is_some(),
        actions: u.actions.to_vec(),
    };
    if !cfg.system {
        return v;
    }
    let show = unit_show(cfg, &u.name);
    v.state = health::parse_unit_state(&show);
    if v.state == "not_installed" {
        v.actions.clear();
        v.testable = false;
        return v;
    }
    let cmd: Vec<&str> = u.version_cmd.iter().map(String::as_str).collect();
    v.version = health::command_output(&cmd).and_then(|o| health::parse_version(&o));
    if v.state == "active" {
        v.uptime_seconds = uptime_of(&show, boot_uptime());
        v.since = v
            .uptime_seconds
            .map(|s| chrono::Utc::now() - chrono::Duration::seconds(s as i64));
    }
    v
}

pub fn list(cfg: &HostingConfig) -> Vec<ServiceView> {
    units(cfg).iter().map(|u| view(cfg, u)).collect()
}

fn find(cfg: &HostingConfig, name: &str) -> io::Result<Unit> {
    units(cfg)
        .into_iter()
        .find(|u| u.name == name)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "unknown service"))
}

/// Result of a configuration test.
#[derive(Debug, Serialize, serde::Deserialize)]
pub struct ConfigTest {
    pub name: String,
    pub ok: bool,
    pub output: String,
}

pub fn test_config(cfg: &HostingConfig, name: &str) -> io::Result<ConfigTest> {
    let u = find(cfg, name)?;
    let Some(cmd) = &u.test_cmd else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "this service has no configuration test",
        ));
    };
    if !cfg.system {
        return Ok(ConfigTest {
            name: u.name,
            ok: true,
            output: "simulated (not in system mode)".into(),
        });
    }
    let out = std::process::Command::new(&cmd[0])
        .args(&cmd[1..])
        .output()?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    Ok(ConfigTest {
        name: u.name,
        ok: out.status.success(),
        output: text.trim().chars().take(4000).collect(),
    })
}

/// Outcome of an action: the view after it, and whether it was only simulated.
#[derive(Debug, Serialize, serde::Deserialize)]
pub struct Done {
    pub view: ServiceView,
    pub simulated: bool,
}

pub fn act(cfg: &HostingConfig, name: &str, verb: Verb) -> io::Result<Done> {
    let u = find(cfg, name)?;
    if !u.actions.contains(&verb) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} is not allowed for {}", verb.as_str(), u.name),
        ));
    }
    if !cfg.system {
        return Ok(Done {
            view: view(cfg, &u),
            simulated: true,
        });
    }
    if matches!(verb, Verb::Restart | Verb::Reload) && u.test_cmd.is_some() {
        let t = test_config(cfg, name)?;
        if !t.ok {
            return Err(io::Error::other(format!(
                "configuration test failed, not touching the running service: {}",
                t.output
            )));
        }
    }
    exec::run(
        "systemctl",
        &[verb.as_str(), &format!("{}.service", u.name)],
    )?;
    Ok(Done {
        view: view(cfg, &u),
        simulated: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlist_is_fixed() {
        let l = allowlist(&["8.3".into(), "8.2".into()], true);
        let names: Vec<_> = l.iter().map(|u| u.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "nginx",
                "php8.3-fpm",
                "php8.2-fpm",
                "mariadb",
                "postgresql",
                "postfix",
                "dovecot",
                "ssh"
            ]
        );
        let ssh = l.iter().find(|u| u.name == "ssh").unwrap();
        assert!(!ssh.actions.contains(&Verb::Stop));
        assert!(allowlist(&[], false).iter().any(|u| u.name == "mysql"));
    }

    #[test]
    fn anything_else_is_refused_in_dev_mode_too() {
        let cfg = HostingConfig::dev();
        for bad in ["sshd; reboot", "../x", "cron", "nginx.service", ""] {
            assert!(act(&cfg, bad, Verb::Restart).is_err(), "{bad}");
        }
        let done = act(&cfg, "nginx", Verb::Reload).unwrap();
        assert!(done.simulated && done.view.state == "unknown");
        assert!(act(&cfg, "ssh", Verb::Stop).is_err());
        assert!(act(&cfg, "postgresql", Verb::Stop).is_err());
    }

    #[test]
    fn uptime_from_monotonic() {
        let show = "LoadState=loaded\nActiveEnterTimestampMonotonic=1000000000\n";
        assert_eq!(uptime_of(show, 1500.0), Some(500));
        assert_eq!(uptime_of("ActiveEnterTimestampMonotonic=0\n", 10.0), None);
    }

    #[test]
    fn verbs_parse() {
        assert_eq!(Verb::parse("reload"), Some(Verb::Reload));
        assert_eq!(Verb::parse("disable"), None);
    }
}
