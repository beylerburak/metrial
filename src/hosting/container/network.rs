//! The rootless network backend: `pasta` or `slirp4netns`, chosen per host.
//!
//! metrial keeps every user's runtime folder (and with it the network namespace files Podman
//! creates there) under `/run/metrial-containers/<user>`, not `/run/user/<uid>`. Debian 13's
//! AppArmor profile for pasta (`/etc/apparmor.d/usr.bin.pasta`) only lets pasta open namespaces
//! under `/run/user/<uid>`, so pasta fails with "Couldn't open network namespace ...: Permission
//! denied" and every pod and container fails to start. The profile is package-owned and has no
//! local include, so metrial does not edit it: on such hosts it uses slirp4netns, which has no
//! profile there.
//!
//! `METRIAL_CONTAINER_NETWORK` = `auto` (default) | `pasta` | `slirp4netns`. `auto` picks pasta
//! unless AppArmor is enabled and a `pasta` profile is loaded in enforce mode (or pasta is not
//! installed), then slirp4netns. The backend is passed explicitly (`--network <backend>`) to every
//! rootless `pod create`, `run` and `build`, so a user's own `containers.conf` cannot change it.
//!
//! Podman 4.3 (Debian 12) has no pasta support, and its `build` takes no backend names: there the
//! backend is slirp4netns and builds get `--network private`, which is slirp4netns too.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// The rootless network backend.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Backend {
    Pasta,
    Slirp4netns,
}

impl Backend {
    pub fn as_str(self) -> &'static str {
        match self {
            Backend::Pasta => "pasta",
            Backend::Slirp4netns => "slirp4netns",
        }
    }

    /// The Podman flag (` --network <backend>`, with the leading space).
    pub fn flag(self) -> String {
        format!(" --network {}", self.as_str())
    }
}

/// `METRIAL_CONTAINER_NETWORK`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Auto,
    Fixed(Backend),
}

impl Setting {
    /// `None` for a value that is not `auto`, `pasta` or `slirp4netns` (empty means `auto`).
    pub fn parse(v: &str) -> Option<Self> {
        match v.trim() {
            "" | "auto" => Some(Setting::Auto),
            "pasta" => Some(Setting::Fixed(Backend::Pasta)),
            "slirp4netns" => Some(Setting::Fixed(Backend::Slirp4netns)),
            _ => None,
        }
    }
}

/// The first Podman (of those the supported distributions ship) that knows `pasta` and takes the
/// backend's name for `build`: Ubuntu 24.04's. Debian 12 has 4.3.
const PODMAN_WITH_BACKENDS: (u32, u32) = (4, 9);

/// Whether `podman --version` prints a Podman older than [`PODMAN_WITH_BACKENDS`]. Not installed
/// or unreadable: no (the doctor reports a missing Podman).
fn is_old(version: &str) -> bool {
    let Some(v) = version.trim().strip_prefix("podman version ") else {
        return false;
    };
    let mut parts = v.split('.').map(str::parse::<u32>);
    match (parts.next(), parts.next()) {
        (Some(Ok(major)), Some(Ok(minor))) => (major, minor) < PODMAN_WITH_BACKENDS,
        _ => false,
    }
}

/// [`is_old`] for the Podman binary `podman`, asked once per process.
pub fn old_podman(podman: &str) -> bool {
    static CELL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CELL.get_or_init(|| {
        std::process::Command::new(podman)
            .arg("--version")
            .output()
            .is_ok_and(|o| is_old(&String::from_utf8_lossy(&o.stdout)))
    })
}

/// What the host offers (read by [`Host::probe`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Host {
    /// Podman without pasta support (see [`old_podman`]).
    pub old_podman: bool,
    /// `/sys/module/apparmor/parameters/enabled` is `Y`.
    pub apparmor: bool,
    /// The `pasta` profile is loaded in enforce mode (`/sys/kernel/security/apparmor/profiles`).
    pub pasta_enforced: bool,
    pub have_pasta: bool,
    pub have_slirp: bool,
}

/// `true` when the profile list (`name (mode)` per line) has `pasta` in enforce mode.
pub fn pasta_enforced(profiles: &str) -> bool {
    profiles
        .lines()
        .any(|l| l.trim() == "pasta (enforce)" || l.trim() == "/usr/bin/pasta (enforce)")
}

fn have(bin: &str) -> bool {
    ["/usr/bin", "/usr/sbin", "/bin", "/sbin", "/usr/local/bin"]
        .iter()
        .any(|d| Path::new(d).join(bin).exists())
}

impl Host {
    pub fn probe(podman: &str) -> Self {
        let apparmor = std::fs::read_to_string("/sys/module/apparmor/parameters/enabled")
            .is_ok_and(|v| v.trim() == "Y");
        let pasta_enforced = apparmor
            && std::fs::read_to_string("/sys/kernel/security/apparmor/profiles")
                .is_ok_and(|p| pasta_enforced(&p));
        Self {
            old_podman: old_podman(podman),
            apparmor,
            pasta_enforced,
            have_pasta: have("pasta"),
            have_slirp: have("slirp4netns"),
        }
    }
}

/// The chosen backend and why (shown by `metrial doctor`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub backend: Backend,
    pub reason: String,
    /// The choice will probably not work (shown as a doctor warning).
    pub doubtful: bool,
}

/// The backend for a setting on a host. `None` setting = an invalid `METRIAL_CONTAINER_NETWORK`
/// (treated as `auto`, reported).
pub fn choose(setting: Option<Setting>, host: &Host) -> Choice {
    let invalid = if setting.is_none() {
        "METRIAL_CONTAINER_NETWORK is invalid (auto, pasta or slirp4netns), using auto: "
    } else {
        ""
    };
    match setting.unwrap_or(Setting::Auto) {
        Setting::Fixed(b) => {
            let installed = match b {
                Backend::Pasta => host.have_pasta,
                Backend::Slirp4netns => host.have_slirp,
            };
            let mut reason = format!("METRIAL_CONTAINER_NETWORK={}", b.as_str());
            let mut doubtful = !installed;
            if !installed {
                reason.push_str(&format!(", but {} is not installed", b.as_str()));
            } else if b == Backend::Pasta && host.old_podman {
                reason.push_str(", but this Podman does not support pasta");
                doubtful = true;
            } else if b == Backend::Pasta && host.pasta_enforced {
                reason
                    .push_str(", but AppArmor's pasta profile may block metrial's runtime folders");
                doubtful = true;
            }
            Choice {
                backend: b,
                reason,
                doubtful,
            }
        }
        Setting::Auto => {
            let (backend, why, doubtful) = if host.old_podman {
                if host.have_slirp {
                    (
                        Backend::Slirp4netns,
                        "this Podman does not support pasta",
                        false,
                    )
                } else {
                    (
                        Backend::Slirp4netns,
                        "this Podman does not support pasta and slirp4netns is not installed",
                        true,
                    )
                }
            } else if host.pasta_enforced {
                if host.have_slirp {
                    (
                        Backend::Slirp4netns,
                        "AppArmor's pasta profile (enforce) only allows /run/user/<uid>, not metrial's runtime folders",
                        false,
                    )
                } else {
                    (
                        Backend::Pasta,
                        "AppArmor's pasta profile (enforce) blocks metrial's runtime folders and slirp4netns is not installed",
                        true,
                    )
                }
            } else if !host.have_pasta && host.have_slirp {
                (Backend::Slirp4netns, "pasta is not installed", false)
            } else if host.have_pasta {
                (
                    Backend::Pasta,
                    if host.apparmor {
                        "no pasta AppArmor profile in enforce mode"
                    } else {
                        "AppArmor is off"
                    },
                    false,
                )
            } else {
                (
                    Backend::Pasta,
                    "neither pasta nor slirp4netns is installed",
                    true,
                )
            };
            Choice {
                backend,
                reason: format!("{invalid}auto: {why}"),
                doubtful: doubtful || setting.is_none(),
            }
        }
    }
}

/// The choice for this host from the environment.
pub fn from_env(podman: &str) -> Choice {
    let setting = Setting::parse(&std::env::var("METRIAL_CONTAINER_NETWORK").unwrap_or_default());
    choose(setting, &Host::probe(podman))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(pasta_enforced: bool, have_pasta: bool, have_slirp: bool) -> Host {
        Host {
            old_podman: false,
            apparmor: pasta_enforced,
            pasta_enforced,
            have_pasta,
            have_slirp,
        }
    }

    #[test]
    fn parses_setting() {
        assert_eq!(Setting::parse(""), Some(Setting::Auto));
        assert_eq!(Setting::parse("auto"), Some(Setting::Auto));
        assert_eq!(
            Setting::parse(" pasta\n"),
            Some(Setting::Fixed(Backend::Pasta))
        );
        assert_eq!(
            Setting::parse("slirp4netns"),
            Some(Setting::Fixed(Backend::Slirp4netns))
        );
        assert_eq!(Setting::parse("bridge"), None);
        assert_eq!(Setting::parse("slirp4netns:port_handler=slirp4netns"), None);
    }

    #[test]
    fn reads_profiles() {
        let debian = "docker-default (enforce)\npasta (enforce)\npasst (enforce)\nslirp4netns (unconfined)\n";
        assert!(pasta_enforced(debian));
        assert!(!pasta_enforced("pasta (complain)\npasst (enforce)\n"));
        assert!(!pasta_enforced("passt (enforce)\n"));
        assert!(!pasta_enforced(""));
    }

    #[test]
    fn auto_avoids_enforced_pasta() {
        let c = choose(Some(Setting::Auto), &host(true, true, true));
        assert_eq!(c.backend, Backend::Slirp4netns);
        assert!(!c.doubtful);
        assert!(c.reason.contains("AppArmor"), "{}", c.reason);
        // Without slirp4netns there is nothing better: pasta, flagged.
        let c = choose(Some(Setting::Auto), &host(true, true, false));
        assert_eq!(c.backend, Backend::Pasta);
        assert!(c.doubtful);
    }

    #[test]
    fn auto_prefers_pasta() {
        let c = choose(Some(Setting::Auto), &host(false, true, true));
        assert_eq!(c.backend, Backend::Pasta);
        assert!(!c.doubtful);
        assert_eq!(c.reason, "auto: AppArmor is off");
        let h = Host {
            apparmor: true,
            ..host(false, true, true)
        };
        assert_eq!(choose(Some(Setting::Auto), &h).backend, Backend::Pasta);
        let c = choose(Some(Setting::Auto), &host(false, false, true));
        assert_eq!(c.backend, Backend::Slirp4netns);
        assert!(choose(Some(Setting::Auto), &host(false, false, false)).doubtful);
    }

    #[test]
    fn old_podman_never_gets_pasta_by_itself() {
        assert!(is_old("podman version 4.3.1\n"));
        assert!(!is_old("podman version 4.9.3\n"));
        assert!(!is_old("podman version 5.4.2\n"));
        assert!(!is_old(""));
        let h = Host {
            old_podman: true,
            ..host(false, true, true)
        };
        let c = choose(Some(Setting::Auto), &h);
        assert_eq!(c.backend, Backend::Slirp4netns);
        assert!(!c.doubtful, "{}", c.reason);
        assert!(choose(Some(Setting::Fixed(Backend::Pasta)), &h).doubtful);
    }

    #[test]
    fn fixed_setting_wins() {
        let c = choose(
            Some(Setting::Fixed(Backend::Pasta)),
            &host(true, true, true),
        );
        assert_eq!(c.backend, Backend::Pasta);
        assert!(c.doubtful, "pasta under an enforced profile");
        let c = choose(
            Some(Setting::Fixed(Backend::Slirp4netns)),
            &host(false, true, true),
        );
        assert_eq!(c.backend, Backend::Slirp4netns);
        assert!(!c.doubtful);
        assert_eq!(c.reason, "METRIAL_CONTAINER_NETWORK=slirp4netns");
        assert!(
            choose(
                Some(Setting::Fixed(Backend::Slirp4netns)),
                &host(false, true, false)
            )
            .doubtful
        );
    }

    #[test]
    fn invalid_setting_falls_back_to_auto() {
        let c = choose(None, &host(true, true, true));
        assert_eq!(c.backend, Backend::Slirp4netns);
        assert!(c.doubtful);
        assert!(c.reason.starts_with("METRIAL_CONTAINER_NETWORK is invalid"));
    }

    #[test]
    fn flag() {
        assert_eq!(Backend::Slirp4netns.flag(), " --network slirp4netns");
        assert_eq!(Backend::Pasta.flag(), " --network pasta");
    }
}
