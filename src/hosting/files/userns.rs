//! Backups of a container subscription read the home inside the user's own user namespace
//! (`podman unshare` in a transient unit). Container volumes hold files of the image's users, which are the
//! subscription's subordinate uids: the subscription user cannot read them, but inside its
//! namespace (where the user is root over its own uid range) it can. The walker is the same
//! capability-confined code ([`Files::backup_to`]), re-executed as `metrial __backup-home`;
//! it never runs as host root and holds nothing the user's own `podman unshare` would not.
use super::{Files, FilesError, Limits, Result, SiteSpec, Skipped, guard, identity, path};
use crate::hosting::{
    HostingConfig,
    container::{self, ContainerConfig, RUN_BASE},
};
use std::{
    io::{Read, Write},
    os::fd::OwnedFd,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// The internal subcommand (dispatched in `main` before dotenv or the database).
pub const SUBCOMMAND: &str = "__backup-home";

/// The walker's last line on stderr when it succeeded (stdout is the tar): the paths it could
/// not read and left out, as JSON ([`Skipped`]).
const SKIPPED_PREFIX: &str = "metrial-skipped: ";

fn skipped_line(skipped: &Skipped) -> String {
    format!(
        "{SKIPPED_PREFIX}{}",
        serde_json::to_string(skipped).unwrap_or_default()
    )
}

/// The report line of the walker's stderr, if it sent one.
fn parse_skipped(stderr: &str) -> Option<Skipped> {
    stderr
        .lines()
        .rev()
        .find_map(|l| l.strip_prefix(SKIPPED_PREFIX))
        .and_then(|json| serde_json::from_str(json).ok())
}

/// The user's rootless Podman, when the subscription runs containers: its storage and the
/// holder's runtime folder both exist.
fn podman_of(cfg: &ContainerConfig, user: &str) -> Option<Vec<String>> {
    if !cfg.enabled {
        return None;
    }
    let run = PathBuf::from(format!("/run/{RUN_BASE}/{user}"));
    if !cfg.user_dir(user).join("storage").is_dir() || !run.is_dir() {
        return None;
    }
    let cmd = container::podman(cfg, user).ok()?;
    Some(cmd.split_whitespace().map(str::to_string).collect())
}

/// Writes the home's backup tar to `out` from inside the user's namespace and returns the
/// paths it left out as unreadable. `Ok(None)`: the subscription has no rootless Podman (or
/// this is not a system install); the caller backs up in-process as the user, where nothing of
/// the image's users can exist.
pub fn backup_to_fd(
    hosting: &HostingConfig,
    site: &SiteSpec,
    out: &OwnedFd,
    excludes: &[String],
) -> Result<Option<Skipped>> {
    if !hosting.system {
        return Ok(None);
    }
    let Some(podman) = podman_of(&ContainerConfig::from_env(), &site.sys_user) else {
        return Ok(None);
    };
    site.validate()?;
    for e in excludes {
        path(e, false)?;
    }
    let home = guard::site_dir(&hosting.vhosts_root, &site.domain)?
        .ok_or_else(|| FilesError::InvalidPath("subscription home missing".into()))?;
    identity::resolve(&site.sys_user)?;
    let cc = ContainerConfig::from_env();
    let exe = std::env::current_exe()?;
    // A transient unit, not a child: the helper itself runs with NoNewPrivileges and
    // RestrictNamespaces, which forbid the setuid newuidmap and the namespace. The unit gets
    // the sandbox of the user's container units (identity, slice, read-only system).
    let base = container::service_base(&cc, &site.sys_user, &home)?;
    let unit = format!(
        "metrial-backup-{}-{}.service",
        site.sys_user,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    let mut cmd = Command::new("systemd-run");
    cmd.arg(format!("--unit={unit}"))
        .arg(format!("--description=metrial backup of {}", site.domain))
        .args(["--pipe", "--wait", "--quiet", "--collect"]);
    for line in base.lines().filter(|l| !l.trim().is_empty()) {
        cmd.arg("-p").arg(line);
    }
    for p in ["Nice=19", "IOSchedulingClass=idle", "NoNewPrivileges=no"] {
        cmd.arg("-p").arg(p);
    }
    let mut child = cmd
        .arg("--")
        .args(&podman)
        .arg("unshare")
        .arg(&exe)
        .arg(SUBCOMMAND)
        .arg(&home)
        .arg("--")
        .args(excludes)
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::from(out.try_clone()?))
        .stderr(Stdio::piped())
        .spawn()?;
    let mut err = Vec::new();
    if let Some(mut s) = child.stderr.take() {
        // Bounded: the walker writes one line (the error, or the skipped paths); Podman a few.
        let _ = s.by_ref().take(64 * 1024).read_to_end(&mut err);
        let _ = std::io::copy(&mut s, &mut std::io::sink());
    }
    let status = child.wait()?;
    let text = String::from_utf8_lossy(&err);
    if status.success() {
        return Ok(Some(parse_skipped(&text).unwrap_or_default()));
    }
    let last = text
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("");
    Err(FilesError::Io(format!(
        "reading the home in the user namespace failed ({status}): {}",
        last.chars().take(500).collect::<String>()
    )))
}

/// `metrial __backup-home <home> -- [excludes...]`: the backup tar on stdout. Runs as the
/// namespace's root (the subscription user); no credential switch, no database.
pub fn main(args: &[String]) -> i32 {
    let (home, excludes) = match args {
        [home, sep, rest @ ..] if sep == "--" => (Path::new(home), rest),
        _ => {
            eprintln!("usage: metrial {SUBCOMMAND} <home> -- [excludes...]");
            return 2;
        }
    };
    if !home.is_absolute() {
        eprintln!("home must be absolute");
        return 2;
    }
    let result = (|| -> Result<Skipped> {
        use std::os::fd::AsFd;
        let files = Files::at_dir(home.to_path_buf(), None, Limits::default())?;
        let stdout = std::fs::File::from(std::io::stdout().as_fd().try_clone_to_owned()?);
        let mut out = std::io::BufWriter::with_capacity(256 * 1024, stdout);
        let skipped = files.backup_to(&mut out, excludes)?;
        out.flush()?;
        Ok(skipped)
    })();
    match result {
        Ok(skipped) => {
            eprintln!("{}", skipped_line(&skipped));
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walker_refuses_bad_arguments() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(main(&s(&["relative", "--"])), 2);
        assert_eq!(main(&s(&["/tmp"])), 2);
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().to_str().unwrap();
        assert_eq!(main(&s(&[home, "--", "../x"])), 1);
    }

    #[test]
    fn non_system_installs_back_up_in_process() {
        let mut cfg = HostingConfig::from_env();
        cfg.system = false;
        let site = SiteSpec {
            domain: "a.test".into(),
            sys_user: "m1".into(),
            php_version: None,
        };
        let (r, _w) = crate::core::files::pipe::pipe().unwrap();
        assert!(backup_to_fd(&cfg, &site, &r, &[]).unwrap().is_none());
    }

    #[test]
    fn skipped_report_travels_on_stderr() {
        let mut skipped = Skipped::default();
        skipped.add(Path::new("stacks/app/volumes/db\nweird"));
        skipped.add(Path::new("x"));
        let line = skipped_line(&skipped);
        assert!(!line.contains('\n'));
        // Podman's own noise around the line does not matter; the report is found.
        let stderr = format!("warning: something\n{line}\n");
        assert_eq!(parse_skipped(&stderr), Some(skipped));
        assert_eq!(parse_skipped("nothing here\n"), None);
        assert_eq!(parse_skipped("metrial-skipped: not json\n"), None);
        let empty = Skipped::default();
        assert_eq!(parse_skipped(&skipped_line(&empty)), Some(empty));
    }
}
