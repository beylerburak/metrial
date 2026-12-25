//! `metrial doctor` checks of the privilege separation (system mode): the panel process is not
//! root and has no capabilities, the helper answers as root, and the socket is private to root
//! and the panel's group.

use std::{
    os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
};

use super::{Host, account, server::DEFAULT_SOCKET};
use crate::hosting::doctor::Check;

/// The service user of the web process.
pub const PANEL_USER: &str = "metrial";

/// The helper socket: `METRIAL_HELPER_SOCKET` (set in the panel's unit) or the default.
pub fn socket_path() -> PathBuf {
    std::env::var_os("METRIAL_HELPER_SOCKET")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_SOCKET))
}

pub fn checks() -> Vec<Check> {
    let socket = socket_path();
    vec![panel_process(), helper(&socket), socket_modes(&socket)]
}

/// Uid, gid and capability fields of `/proc/<pid>/status`.
#[derive(Debug, Default, PartialEq, Eq)]
struct Status {
    uids: Vec<u32>,
    cap_eff: u64,
    cap_prm: u64,
    cap_amb: u64,
}

fn parse_status(text: &str) -> Status {
    let mut s = Status::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let hex = || u64::from_str_radix(value.trim(), 16).unwrap_or(u64::MAX);
        match key {
            "Uid" => {
                s.uids = value
                    .split_whitespace()
                    .filter_map(|v| v.parse().ok())
                    .collect()
            }
            "CapEff" => s.cap_eff = hex(),
            "CapPrm" => s.cap_prm = hex(),
            "CapAmb" => s.cap_amb = hex(),
            _ => {}
        }
    }
    s
}

fn panel_process() -> Check {
    let id = "privsep.panel";
    let pid = Command::new("systemctl")
        .args(["show", "metrial.service", "-p", "MainPID", "--value"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(0);
    if pid == 0 {
        return Check::warn(
            id,
            "metrial.service is not running",
            "systemctl start metrial",
        )
        .key("privsep.panel.not_running");
    }
    let Ok(text) = std::fs::read_to_string(format!("/proc/{pid}/status")) else {
        return Check::warn(
            id,
            format!("cannot read the status of the panel process {pid}"),
            "run metrial doctor as root",
        )
        .key("privsep.panel.unreadable")
        .param("pid", pid);
    };
    let s = parse_status(&text);
    if s.uids.is_empty() || s.uids.contains(&0) {
        return Check::fail(
            id,
            format!("the panel process {pid} runs as root (uids {:?})", s.uids),
            "run the installer again: metrial.service must run as User=metrial",
        )
        .key("privsep.panel.root")
        .param("pid", pid)
        .param("uids", format!("{:?}", s.uids));
    }
    if s.cap_eff != 0 || s.cap_prm != 0 || s.cap_amb != 0 {
        return Check::fail(
            id,
            format!(
                "the panel process {pid} has capabilities (CapEff {:x}, CapPrm {:x}, CapAmb {:x})",
                s.cap_eff, s.cap_prm, s.cap_amb
            ),
            "run the installer again: metrial.service must have an empty CapabilityBoundingSet",
        )
        .key("privsep.panel.capabilities")
        .param("pid", pid)
        .param("cap_eff", format!("{:x}", s.cap_eff))
        .param("cap_prm", format!("{:x}", s.cap_prm))
        .param("cap_amb", format!("{:x}", s.cap_amb));
    }
    let name = account::lookup(PANEL_USER)
        .ok()
        .flatten()
        .filter(|a| Some(&a.uid) == s.uids.first())
        .map(|a| a.name)
        .unwrap_or_else(|| format!("uid {}", s.uids[0]));
    Check::pass(
        id,
        format!("panel process {pid} runs as {name} without capabilities"),
    )
    .key("privsep.panel.ok")
    .param("pid", pid)
    .param("name", name)
}

fn helper(socket: &Path) -> Check {
    let id = "privsep.helper";
    let host = Host::Helper(Arc::new(socket.to_path_buf()));
    match host.ping() {
        Ok(p) if p.uid == 0 => Check::pass(
            id,
            format!("helper answers on {} (pid {})", socket.display(), p.pid),
        )
        .key("privsep.helper.ok")
        .param("socket", socket.display())
        .param("pid", p.pid),
        Ok(p) => Check::fail(
            id,
            format!("the helper runs as uid {}, not root", p.uid),
            "metrial-helper.service must run as root",
        )
        .key("privsep.helper.not_root")
        .param("uid", p.uid),
        Err(e) => Check::fail(
            id,
            e.message.clone(),
            "systemctl status metrial-helper; run the installer again if the unit is missing",
        )
        .key("privsep.helper.unreachable")
        .param("error", e.message),
    }
}

fn socket_modes(socket: &Path) -> Check {
    let id = "privsep.socket";
    let hint = "the helper sets them on start: systemctl restart metrial-helper";
    let Some(gid) = account::lookup(PANEL_USER).ok().flatten().map(|a| a.gid) else {
        return Check::fail(
            id,
            format!("there is no {PANEL_USER} user"),
            "run the installer again",
        )
        .key("privsep.socket.no_user")
        .param("user", PANEL_USER);
    };
    let dir = socket.parent().unwrap_or(Path::new("/"));
    let (Ok(sm), Ok(dm)) = (std::fs::metadata(socket), std::fs::metadata(dir)) else {
        return Check::fail(id, format!("{} is missing", socket.display()), hint)
            .key("privsep.socket.missing")
            .param("path", socket.display());
    };
    let problems = mode_problems(
        sm.file_type().is_socket(),
        (sm.permissions().mode() & 0o7777, sm.uid(), sm.gid()),
        (dm.permissions().mode() & 0o7777, dm.uid(), dm.gid()),
        gid,
    );
    if problems.is_empty() {
        Check::pass(
            id,
            format!(
                "{} is 0660 root:{PANEL_USER}, its folder 0750",
                socket.display()
            ),
        )
        .key("privsep.socket.ok")
        .param("path", socket.display())
        .param("user", PANEL_USER)
    } else {
        Check::fail(id, problems.join("; "), hint)
            .key("privsep.socket.modes")
            .param("problems", problems.join("; "))
    }
}

fn mode_problems(
    is_socket: bool,
    socket: (u32, u32, u32),
    dir: (u32, u32, u32),
    gid: u32,
) -> Vec<String> {
    let mut out = Vec::new();
    if !is_socket {
        out.push("not a socket".into());
    }
    if socket != (0o660, 0, gid) {
        out.push(format!(
            "socket is {:o} uid {} gid {} (want 660 root:{PANEL_USER})",
            socket.0, socket.1, socket.2
        ));
    }
    if dir != (0o750, 0, gid) {
        out.push(format!(
            "folder is {:o} uid {} gid {} (want 750 root:{PANEL_USER})",
            dir.0, dir.1, dir.2
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_fields() {
        let s = parse_status(
            "Name:\tmetrial\nUid:\t998\t998\t998\t998\nGid:\t998\t998\t998\t998\n\
             CapInh:\t0000000000000000\nCapPrm:\t0000000000000000\n\
             CapEff:\t0000000000000000\nCapBnd:\t0000000000000000\nCapAmb:\t0000000000000000\n",
        );
        assert_eq!(s.uids, vec![998; 4]);
        assert_eq!((s.cap_eff, s.cap_prm, s.cap_amb), (0, 0, 0));
        let root = parse_status("Uid:\t0\t0\t0\t0\nCapEff:\t000001ffffffffff\n");
        assert!(root.uids.contains(&0));
        assert_ne!(root.cap_eff, 0);
        // A missing or garbled capability line never reads as "no capabilities".
        assert_eq!(parse_status("CapEff:\tzz\n").cap_eff, u64::MAX);
    }

    #[test]
    fn socket_modes_must_be_exact() {
        assert!(mode_problems(true, (0o660, 0, 5), (0o750, 0, 5), 5).is_empty());
        assert_eq!(
            mode_problems(true, (0o666, 0, 5), (0o750, 0, 5), 5).len(),
            1
        );
        assert_eq!(
            mode_problems(true, (0o660, 0, 5), (0o755, 0, 5), 5).len(),
            1
        );
        assert_eq!(
            mode_problems(false, (0o660, 1000, 5), (0o750, 0, 6), 5).len(),
            3
        );
    }
}
