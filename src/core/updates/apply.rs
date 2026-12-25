//! The root side of an upgrade to a released version: what may be installed is decided here, from
//! a manifest this process fetched and verified itself, never from anything the panel sent but the
//! version number. The panel's requests reach [`start`], which launches the upgrade in its own
//! transient systemd unit, so it survives the restart of both of the panel's units.

use std::{
    path::Path,
    process::{Command, Stdio},
};

use super::{
    fetch,
    manifest::{Asset, KEY_OVERRIDE, Manifest, Source, URL_OVERRIDE, Version, current_version},
    state::{self, Run},
};

pub const UNIT: &str = "metrial-update";
/// The hidden command the transient unit runs.
pub const APPLY_COMMAND: &str = "__update-apply";
const INSTALLED_BINARY: &str = "/usr/local/lib/metrial/metrial";
const ENV_FILE: &str = "/etc/metrial/metrial.env";

/// What the root side agreed to install.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub version: Version,
    pub from: Version,
    pub asset: Asset,
}

#[derive(Debug, PartialEq)]
pub enum StartError {
    /// An upgrade is running.
    Busy,
    /// The request is not one the signed release list allows.
    Refused(String),
    Failed(String),
}

/// Only the newest release of the verified list, and only when it is newer than what is
/// installed (`requested`: the version asked for, `None` for "the newest").
pub fn decide(
    manifest: &Manifest,
    requested: Option<Version>,
    installed: Version,
    arch: &str,
) -> Result<Plan, String> {
    let newest = manifest.newest();
    if let Some(requested) = requested {
        if requested <= installed {
            return Err(format!(
                "{requested} is not newer than the installed {installed}; updates never downgrade"
            ));
        }
        if requested != newest.version {
            return Err(format!(
                "{requested} is not the newest release ({})",
                newest.version
            ));
        }
    }
    if newest.version <= installed {
        return Err(format!("{installed} is already the newest release"));
    }
    let asset = newest
        .assets
        .get(arch)
        .ok_or_else(|| format!("release {} has no download for {arch}", newest.version))?;
    Ok(Plan {
        version: newest.version,
        from: installed,
        asset: asset.clone(),
    })
}

/// The version of the installed executable, never below this process's own.
pub fn installed_version() -> Version {
    let reported = Command::new(INSTALLED_BINARY)
        .arg("--version")
        .env_clear()
        .current_dir("/")
        .stdin(Stdio::null())
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| parse_version_line(&String::from_utf8_lossy(&out.stdout)));
    reported.map_or_else(current_version, |v| v.max(current_version()))
}

/// `metrial 1.2.3 (commit ..., built ...)` → 1.2.3.
pub fn parse_version_line(line: &str) -> Option<Version> {
    line.strip_prefix("metrial ")?
        .split_whitespace()
        .next()?
        .split(['-', '+'])
        .next()?
        .parse()
        .ok()
}

/// Fetches and verifies the release list and decides. Records the newest release seen, so an
/// older list is refused from then on.
pub async fn authorize(
    source: &Source,
    dir: &Path,
    requested: Option<Version>,
) -> Result<Plan, String> {
    let seen = |state: &state::State| -> Option<Version> {
        state.highest_seen.as_deref().and_then(|v| v.parse().ok())
    };
    let fetched = fetch::manifest(source, seen(&state::read(dir))).await?;
    let newest = fetched.manifest.newest().version;
    state::update(dir, state::panel_gid(), |recorded| {
        if Some(newest) > seen(recorded) {
            recorded.highest_seen = Some(newest.to_string());
        }
    })
    .map_err(|e| e.to_string())?;
    decide(
        &fetched.manifest,
        requested,
        installed_version(),
        std::env::consts::ARCH,
    )
}

/// Checks the request and launches the upgrade in [`UNIT`].
pub async fn start(version: Version) -> Result<Run, StartError> {
    let failed = |e: std::io::Error| StartError::Failed(e.to_string());
    let dir = state::dir();
    let gid = state::panel_gid();
    state::ensure_dir(&dir, gid).map_err(failed)?;
    if state::busy(&dir).map_err(failed)? {
        return Err(StartError::Busy);
    }
    let plan = authorize(&Source::from_env(), &dir, Some(version))
        .await
        .map_err(StartError::Refused)?;

    // Checked again under the lock: two requests may have been authorizing side by side.
    let _lock = state::state_lock(&dir).map_err(failed)?;
    if state::busy(&dir).map_err(failed)? {
        return Err(StartError::Busy);
    }
    let mut recorded = state::read(&dir);
    let mut run = Run::started(plan.version, plan.from);
    recorded.run = Some(run.clone());
    state::write(&dir, gid, &recorded).map_err(failed)?;
    if let Err(e) = launch(plan.version) {
        run.finish(Err(e.clone()));
        recorded.run = Some(run);
        state::write(&dir, gid, &recorded).map_err(failed)?;
        return Err(StartError::Failed(e));
    }
    Ok(run)
}

/// The `systemd-run` arguments. The unit takes its configuration from the same root-owned file as
/// the panel's units; only the root-owned test overrides of the caller are passed on.
fn unit_args(version: Version, env: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let env_file = env("METRIAL_ENV_FILE").unwrap_or_else(|| ENV_FILE.into());
    let mut args = vec![
        format!("--unit={UNIT}"),
        format!("--description=metrial update to {version}"),
        "--collect".into(),
        "--quiet".into(),
        format!("--property=EnvironmentFile=-{env_file}"),
        "--property=RuntimeMaxSec=1800".into(),
        "--property=WorkingDirectory=/".into(),
        format!("--setenv=METRIAL_ENV_FILE={env_file}"),
    ];
    for name in [
        URL_OVERRIDE,
        KEY_OVERRIDE,
        "METRIAL_UPDATE_DIR",
        "METRIAL_HELPER_CLIENT",
    ] {
        if let Some(value) = env(name) {
            args.push(format!("--setenv={name}={value}"));
        }
    }
    args.extend([
        "--".into(),
        INSTALLED_BINARY.into(),
        APPLY_COMMAND.into(),
        version.to_string(),
    ]);
    args
}

fn launch(version: Version) -> Result<(), String> {
    let out = Command::new("/usr/bin/systemd-run")
        .args(unit_args(version, |name| {
            std::env::var(name).ok().filter(|v| !v.is_empty())
        }))
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot start the update: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "cannot start the update: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::updates::manifest::Release;

    fn manifest(versions: &[&str]) -> Manifest {
        Manifest {
            releases: versions
                .iter()
                .map(|v| Release {
                    version: v.parse().unwrap(),
                    date: "2027-01-10".into(),
                    notes: String::new(),
                    assets: [(
                        "x86_64".to_string(),
                        Asset {
                            url: "https://example.test/m".into(),
                            sha256: "a".repeat(64),
                        },
                    )]
                    .into(),
                })
                .collect(),
        }
    }

    #[test]
    fn installs_only_the_newest_and_never_downgrades() {
        let list = manifest(&["0.3.0", "0.2.0", "0.1.0"]);
        let v = |s: &str| s.parse::<Version>().unwrap();
        let ask = |requested: Option<&str>, installed: &str| {
            decide(&list, requested.map(v), v(installed), "x86_64")
        };
        assert_eq!(ask(Some("0.3.0"), "0.1.0").unwrap().version, v("0.3.0"));
        assert_eq!(ask(None, "0.2.0").unwrap().version, v("0.3.0"));
        assert!(
            ask(Some("0.2.0"), "0.1.0")
                .unwrap_err()
                .contains("not the newest")
        );
        assert!(
            ask(Some("0.1.0"), "0.2.0")
                .unwrap_err()
                .contains("never downgrade")
        );
        assert!(
            ask(Some("0.3.0"), "0.3.0")
                .unwrap_err()
                .contains("never downgrade")
        );
        assert!(
            ask(Some("0.4.0"), "0.1.0")
                .unwrap_err()
                .contains("not the newest")
        );
        assert!(ask(None, "0.3.0").unwrap_err().contains("already"));
        assert!(ask(None, "0.4.0").is_err());
        assert!(
            decide(&list, None, v("0.1.0"), "riscv64")
                .unwrap_err()
                .contains("no download")
        );
    }

    #[test]
    fn reads_the_version_line() {
        assert_eq!(
            parse_version_line("metrial 1.2.3 (commit abc, built 2026-12-26)\n"),
            Some(Version(1, 2, 3))
        );
        assert_eq!(
            parse_version_line("metrial 1.2.3-dev"),
            Some(Version(1, 2, 3))
        );
        assert_eq!(parse_version_line("nginx 1.2.3"), None);
    }

    #[test]
    fn the_unit_runs_the_installed_binary_with_the_root_environment() {
        let args = unit_args(Version(0, 2, 0), |name| {
            (name == URL_OVERRIDE).then(|| "http://127.0.0.1:9/r.json".to_string())
        });
        assert!(args.contains(&"--property=EnvironmentFile=-/etc/metrial/metrial.env".into()));
        assert!(args.contains(&format!(
            "--setenv={URL_OVERRIDE}=http://127.0.0.1:9/r.json"
        )));
        assert!(!args.iter().any(|a| a.contains(KEY_OVERRIDE)));
        assert_eq!(
            args[args.len() - 4..],
            ["--", INSTALLED_BINARY, APPLY_COMMAND, "0.2.0"]
        );
    }
}
