//! The firewall's state folder and its effects on nft. Only the root helper runs this (the
//! folder is root-only); the rollback and boot entry points in `firewall.rs` share the same
//! files and lock. Every function takes the folder, so tests use a temporary one.

use super::{Firewall, Pending, atomic, check_ban, invalid, lock, nft};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::Path,
    process::{Command, Stdio},
};

/// Seconds a change waits for its confirmation before the independent rollback undoes it.
pub const CONFIRM_SECONDS: i64 = 60;

/// A change waiting for its confirmation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Waiting {
    pub generation: String,
    pub deadline: i64,
}

/// What `firewall_show` needs from the state folder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct State {
    /// The policy in force, when one was ever applied (else the panel's stored one counts).
    pub policy: Option<Firewall>,
    pub pending: Option<Waiting>,
    /// Generation of the last change the watchdog rolled back; the panel records it once.
    pub receipt: Option<String>,
    /// Rules are in the kernel (server) or were rendered (development).
    pub loaded: bool,
}

pub fn state(dir: &Path, system: bool) -> io::Result<State> {
    let receipt = match fs::read(dir.join("rollback.json")) {
        Ok(data) => {
            let v: serde_json::Value = serde_json::from_slice(&data).map_err(io::Error::other)?;
            v["generation"].as_str().map(str::to_owned)
        }
        Err(_) => None,
    };
    let policy: Option<Firewall> = match fs::read(dir.join("active-policy.json")) {
        Ok(v) => Some(serde_json::from_slice(&v).map_err(io::Error::other)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let _lock = lock(dir)?;
    let pending = match fs::read(dir.join("pending.json")) {
        Ok(v) => Some(serde_json::from_slice::<Pending>(&v).map_err(io::Error::other)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let loaded = if system {
        Command::new("nft")
            .args(["list", "chain", "inet", "metrial", "input"])
            .output()
            .is_ok_and(|o| {
                o.status.success() && String::from_utf8_lossy(&o.stdout).contains("drop")
            })
    } else {
        dir.join("active.nft").exists()
    };
    Ok(State {
        policy,
        pending: pending.map(|p| Waiting {
            generation: p.generation,
            deadline: p.deadline,
        }),
        receipt,
        loaded,
    })
}

/// Starts the independent rollback of `generation` in 60 s, from this very executable: a
/// systemd timer on a server (it survives this process), a detached child in development.
pub fn arm_rollback(system: bool, generation: &str) -> io::Result<()> {
    if system {
        let status = Command::new("systemd-run")
            .args([
                "--quiet",
                &format!("--unit=metrial-firewall-{generation}"),
                &format!("--on-active={CONFIRM_SECONDS}s"),
                "--timer-property=AccuracySec=1s",
            ])
            .arg(std::env::current_exe()?)
            .args(["__firewall-rollback-now", "system", generation])
            .status()?;
        if !status.success() {
            return Err(io::Error::other("cannot arm independent rollback timer"));
        }
        return Ok(());
    }
    let mut child = Command::new(std::env::current_exe()?)
        .args(["__firewall-rollback", "dev", generation])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// What an applied change is waiting for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Applied {
    pub generation: String,
    pub deadline: i64,
}

/// Replaces the panel's table with the rendering of `policy`: snapshot, pending record, rollback
/// timer (`arm`), then nft, all under the state lock. The script is rendered here from the
/// validated policy; nothing else reaches nft.
pub fn apply(
    dir: &Path,
    system: bool,
    policy: &Firewall,
    arm: impl FnOnce(&str) -> io::Result<()>,
) -> io::Result<Applied> {
    let script = policy.render()?;
    let _guard = lock(dir)?;
    if dir.join("pending.json").exists() {
        return Err(io::Error::other(
            "confirm or wait for the pending firewall change",
        ));
    }
    let previous = if system {
        let out = Command::new("nft")
            .args(["list", "table", "inet", "metrial"])
            .output()?;
        if out.status.success() {
            format!(
                "add table inet metrial\ndelete table inet metrial\n{}",
                String::from_utf8_lossy(&out.stdout)
            )
        } else {
            // Refuse ambiguous failures (e.g. no privileges), distinguish absent table via list tables.
            let tables = Command::new("nft").args(["list", "tables"]).output()?;
            if !tables.status.success() {
                return Err(io::Error::other("cannot snapshot nftables"));
            }
            "add table inet metrial\ndelete table inet metrial\n".into()
        }
    } else {
        fs::read_to_string(dir.join("active.nft"))
            .unwrap_or_else(|_| "add table inet metrial\ndelete table inet metrial\n".into())
    };
    let generation = format!(
        "{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
    );
    let deadline = chrono::Utc::now().timestamp() + CONFIRM_SECONDS;
    let pending = Pending {
        generation: generation.clone(),
        deadline,
        previous,
        previous_policy: match fs::read(dir.join("active-policy.json")) {
            Ok(v) => serde_json::from_slice(&v).map_err(io::Error::other)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Firewall::default(),
            Err(e) => return Err(e),
        },
    };
    atomic(
        dir,
        "pending.json",
        &serde_json::to_string(&pending).map_err(io::Error::other)?,
    )?;
    // The watchdog is armed before the rules change.
    if let Err(e) = arm(&generation) {
        fs::remove_file(dir.join("pending.json"))?;
        return Err(e);
    }
    if system && let Err(e) = nft(&script) {
        fs::remove_file(dir.join("pending.json"))?;
        return Err(e);
    }
    atomic(
        dir,
        "active-policy.json",
        &serde_json::to_string(policy).map_err(io::Error::other)?,
    )?;
    atomic(dir, "active.nft", &script)?;
    Ok(Applied {
        generation,
        deadline,
    })
}

/// Generations are `<pid>-<nanoseconds>`: digits and a dash.
pub fn valid_generation(generation: &str) -> bool {
    !generation.is_empty()
        && generation.len() <= 64
        && generation.bytes().all(|b| b.is_ascii_digit() || b == b'-')
}

/// Keeps the applied policy: removes the pending record. `NotFound` when nothing is pending,
/// `InvalidInput` when the generation is not the pending one or its time is up.
pub fn confirm(dir: &Path, generation: &str) -> io::Result<()> {
    let _guard = lock(dir)?;
    let data = fs::read(dir.join("pending.json"))
        .map_err(|_| io::Error::new(io::ErrorKind::NotFound, "no pending firewall change"))?;
    let pending: Pending = serde_json::from_slice(&data).map_err(io::Error::other)?;
    if pending.generation != generation || pending.deadline <= chrono::Utc::now().timestamp() {
        return Err(invalid("firewall confirmation expired or mismatched"));
    }
    fs::remove_file(dir.join("pending.json"))
}

/// Makes sure the kernel has the panel's table with the ban sets, for a server that never applied
/// a firewall policy (brute-force protection is on by default, so bans must work out of the box).
/// It is the *disabled* default policy: loopback accepted first, banned addresses dropped, the
/// chain's policy `accept`, so nothing else is restricted. A table that exists (a real policy, or
/// this one from before) is left alone, so a live policy is never replaced; the first policy
/// applied later takes it over, bans included. Called with the state lock held.
fn ensure_table(system: bool) -> io::Result<()> {
    if !system {
        return Ok(());
    }
    let exists = Command::new("nft")
        .args(["list", "table", "inet", "metrial"])
        .output()?
        .status
        .success();
    if exists {
        return Ok(());
    }
    nft(&Firewall::default().render()?)
}

/// Bans `ip` for `seconds`. Without an applied policy only the ban table is loaded.
pub fn ban(dir: &Path, system: bool, ip: &str, seconds: u32) -> io::Result<()> {
    let script = super::ban_script(ip, seconds, false)?;
    let _guard = lock(dir)?;
    ensure_table(system)?;
    if system {
        nft(&script)?;
    }
    atomic(dir, "last-ban.nft", &script)
}

pub fn unban(dir: &Path, system: bool, ip: &str) -> io::Result<()> {
    let script = super::ban_script(ip, 1, true)?;
    let _guard = lock(dir)?;
    ensure_table(system)?;
    if system {
        nft(&script)?;
    }
    atomic(dir, "last-ban.nft", &script)
}

/// Puts running bans back into the kernel sets (they are empty after a reboot). The table comes
/// back with the last confirmed policy (`metrial-firewall.service`); without one only the ban
/// table is loaded.
pub fn restore_bans(dir: &Path, system: bool, bans: &[(String, u32)]) -> io::Result<()> {
    let mut script = String::new();
    for (ip, seconds) in bans {
        script.push_str(&super::ban_script(ip, *seconds, false)?);
    }
    if bans.is_empty() {
        return Ok(());
    }
    let _guard = lock(dir)?;
    ensure_table(system)?;
    if system {
        nft(&script)?;
    }
    Ok(())
}

/// Validates one ban entry the way [`ban`] does, without effects.
pub fn valid_ban(ip: &str, seconds: u32) -> io::Result<()> {
    check_ban(ip, seconds).map(|_| ())
}

/// The system user Roundcube's PHP-FPM pool runs as (`scripts/webmail-setup.sh`).
pub const WEBMAIL_USER: &str = "metrial-webmail";

/// The numeric id of a system user, from `/etc/passwd`.
pub fn system_uid(name: &str) -> Option<u32> {
    fs::read_to_string("/etc/passwd")
        .ok()?
        .lines()
        .filter_map(|l| {
            let mut f = l.split(':');
            (f.next()? == name).then(|| f.nth(1)?.parse().ok())?
        })
        .next()
}

/// The fixed `journalctl` arguments of an authentication-failure source: `auth` (the ssh, dovecot
/// and postfix units) or `roundcube` (its own syslog identifier, written by the webmail pool's
/// user only: any local process, a customer's PHP included, can write that identifier).
/// `None`: nothing to follow (yet), e.g. webmail is not installed. `Err`: not a source.
pub fn follow_args(
    source: &str,
    webmail_uid: impl FnOnce() -> Option<u32>,
) -> io::Result<Option<Vec<String>>> {
    Ok(match source {
        "auth" => Some(
            [
                "--unit=sshd.service",
                "--unit=ssh.service",
                "--unit=dovecot.service",
                "--unit=postfix.service",
                "--unit=postfix@-.service",
            ]
            .map(String::from)
            .to_vec(),
        ),
        "roundcube" => webmail_uid().map(|uid| {
            vec![
                "SYSLOG_IDENTIFIER=roundcube".to_string(),
                format!("_UID={uid}"),
            ]
        }),
        _ => return Err(invalid("unknown log source")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hosting::security::Rule;
    use std::cell::Cell;

    fn policy() -> Firewall {
        Firewall {
            enabled: true,
            panel_port: 8443,
            panel_allowlist: vec!["127.0.0.0/8".into()],
            rules: vec![Rule {
                port: 9000,
                protocol: "tcp".into(),
                cidr: "0.0.0.0/0".into(),
                action: "allow".into(),
            }],
            ..Default::default()
        }
    }

    #[test]
    fn an_empty_state_folder_has_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("security");
        let s = state(&dir, false).unwrap();
        assert_eq!(
            s,
            State {
                policy: None,
                pending: None,
                receipt: None,
                loaded: false
            }
        );
        assert!(dir.join("lock").exists());
    }

    #[test]
    fn apply_confirm_and_state() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let armed = Cell::new(String::new());
        let applied = apply(dir, false, &policy(), |g| {
            armed.set(g.to_string());
            Ok(())
        })
        .unwrap();
        assert_eq!(armed.take(), applied.generation);
        assert!(applied.deadline > chrono::Utc::now().timestamp());
        let s = state(dir, false).unwrap();
        assert!(s.loaded);
        assert_eq!(s.policy, Some(policy()));
        assert_eq!(
            s.pending,
            Some(Waiting {
                generation: applied.generation.clone(),
                deadline: applied.deadline
            })
        );
        assert_eq!(
            fs::read_to_string(dir.join("active.nft")).unwrap(),
            policy().render().unwrap()
        );
        // Another change has to wait for this one.
        assert!(apply(dir, false, &policy(), |_| Ok(())).is_err());
        // Wrong generation, then the right one.
        let wrong = confirm(dir, "1-2").unwrap_err();
        assert_eq!(wrong.kind(), io::ErrorKind::InvalidInput);
        confirm(dir, &applied.generation).unwrap();
        assert!(state(dir, false).unwrap().pending.is_none());
        assert_eq!(
            confirm(dir, &applied.generation).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
    }

    #[test]
    fn a_rollback_timer_that_cannot_be_armed_leaves_nothing_pending() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let err = apply(dir, false, &policy(), |_| Err(io::Error::other("no timer"))).unwrap_err();
        assert_eq!(err.to_string(), "no timer");
        assert!(!dir.join("pending.json").exists());
        assert!(!dir.join("active.nft").exists());
    }

    #[test]
    fn expired_changes_cannot_be_confirmed_and_receipts_are_reported() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let pending = Pending {
            generation: "7-8".into(),
            deadline: chrono::Utc::now().timestamp() - 1,
            previous: String::new(),
            previous_policy: Firewall::default(),
        };
        atomic(
            dir,
            "pending.json",
            &serde_json::to_string(&pending).unwrap(),
        )
        .unwrap();
        assert_eq!(
            confirm(dir, "7-8").unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        atomic(dir, "rollback.json", r#"{"generation":"7-8"}"#).unwrap();
        assert_eq!(state(dir, false).unwrap().receipt.as_deref(), Some("7-8"));
        atomic(dir, "rollback.json", "{broken").unwrap();
        assert!(state(dir, false).is_err());
    }

    #[test]
    fn bans_work_without_an_applied_firewall() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        // Brute-force protection is on by default: no policy applied yet must not refuse a ban.
        ban(dir, false, "192.0.2.1", 60).unwrap();
        restore_bans(dir, false, &[("192.0.2.1".into(), 60)]).unwrap();
        assert!(
            !dir.join("active.nft").exists(),
            "a ban never writes a policy"
        );
        apply(dir, false, &policy(), |_| Ok(())).unwrap();
        ban(dir, false, "192.0.2.1", 60).unwrap();
        let last = fs::read_to_string(dir.join("last-ban.nft")).unwrap();
        assert!(last.contains("192.0.2.1 timeout 60s"));
        unban(dir, false, "2001:db8::1").unwrap();
        assert!(
            fs::read_to_string(dir.join("last-ban.nft"))
                .unwrap()
                .contains("banned6")
        );
        assert!(ban(dir, false, "192.0.2.1; flush ruleset", 60).is_err());
        assert!(ban(dir, false, "192.0.2.1", 0).is_err());
        assert!(restore_bans(dir, false, &[("x".into(), 60)]).is_err());
    }

    #[test]
    fn sources_have_fixed_arguments() {
        let auth = follow_args("auth", || None).unwrap().unwrap();
        assert!(auth.iter().all(|a| a.starts_with("--unit=")));
        assert_eq!(auth.len(), 5);
        assert_eq!(
            follow_args("roundcube", || Some(33)).unwrap().unwrap(),
            ["SYSLOG_IDENTIFIER=roundcube", "_UID=33"]
        );
        assert_eq!(follow_args("roundcube", || None).unwrap(), None);
        for bad in ["all", "", "auth\n", "--unit=x"] {
            assert!(follow_args(bad, || Some(1)).is_err(), "{bad}");
        }
    }

    #[test]
    fn looks_up_system_users() {
        assert_eq!(system_uid("root"), Some(0));
        assert_eq!(system_uid("no-such-user-metrial"), None);
    }

    #[test]
    fn generations_are_digits_and_dashes() {
        assert!(valid_generation("123-456789"));
        for bad in ["", "a", "1;2", "1 2", "1\n", &"1".repeat(65), "../1"] {
            assert!(!valid_generation(bad), "{bad}");
        }
    }
}
