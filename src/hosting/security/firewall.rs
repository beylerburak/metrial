use super::{cidr, invalid};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub port: u16,
    pub protocol: String,
    pub cidr: String,
    pub action: String,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Firewall {
    pub enabled: bool,
    pub mail: bool,
    pub panel_port: u16,
    pub panel_allowlist: Vec<String>,
    pub rules: Vec<Rule>,
}
impl Default for Firewall {
    fn default() -> Self {
        Self {
            enabled: false,
            mail: true,
            panel_port: crate::bind::from_env().map(|a| a.port()).unwrap_or(8443),
            panel_allowlist: vec![],
            rules: vec![],
        }
    }
}
/// Ports no policy may deny: SSH, and the panel behind nginx.
const ALWAYS_OPEN: [(&str, u16); 4] = [("tcp", 22), ("tcp", 80), ("tcp", 443), ("udp", 443)];

impl Firewall {
    pub fn validate(&self) -> io::Result<()> {
        if self.panel_port == 0
            || [22, 25, 80, 110, 143, 443, 465, 587, 993, 995, 4190].contains(&self.panel_port)
        {
            return Err(invalid(
                "panel port must be distinct from public service ports",
            ));
        }
        if self.panel_allowlist.len() > 256 || self.rules.len() > 256 {
            return Err(invalid("too many firewall rules"));
        }
        if self.enabled && self.panel_allowlist.is_empty() {
            return Err(invalid("panel IP allowlist required"));
        }
        for v in &self.panel_allowlist {
            cidr(v)?;
        }
        for r in &self.rules {
            cidr(&r.cidr)?;
            if r.port == 0
                || r.port == self.panel_port
                || !["tcp", "udp"].contains(&r.protocol.as_str())
                || !["allow", "deny"].contains(&r.action.as_str())
            {
                return Err(invalid("invalid firewall rule or reserved panel port"));
            }
            // SSH and the panel (through nginx on 80/443) can never be locked out by a policy.
            if r.action == "deny" && ALWAYS_OPEN.contains(&(r.protocol.as_str(), r.port)) {
                return Err(invalid(
                    "22/tcp, 80/tcp and 443/tcp+udp always stay open (SSH and the panel)",
                ));
            }
        }
        Ok(())
    }
    /// Complete replacement of our own table only. `add table` is idempotent in nft.
    pub fn render(&self) -> io::Result<String> {
        self.validate()?;
        let mut out = String::from(
            "add table inet metrial\nadd set inet metrial banned4 { type ipv4_addr; flags timeout; size 65536; }\nadd set inet metrial banned6 { type ipv6_addr; flags timeout; size 65536; }\nadd chain inet metrial input { type filter hook input priority -10; policy accept; }\nflush chain inet metrial input\nadd rule inet metrial input iifname lo accept\nadd rule inet metrial input ip saddr @banned4 drop\nadd rule inet metrial input ip6 saddr @banned6 drop\n",
        );
        if !self.enabled {
            return Ok(out);
        }
        // Ban checks precede established connections; panel restriction precedes public ports.
        out.push_str("add rule inet metrial input ct state established,related accept\nadd rule inet metrial input ct state invalid drop\nadd rule inet metrial input meta l4proto { icmp, ipv6-icmp } accept\n");
        for net in &self.panel_allowlist {
            out.push_str(&format!(
                "add rule inet metrial input {} saddr {net} tcp dport {} accept\n",
                family(net)?,
                self.panel_port
            ));
        }
        out.push_str(&format!(
            "add rule inet metrial input tcp dport {} drop\n",
            self.panel_port
        ));
        // Before any custom rule, so no rule can close SSH or the panel's nginx.
        out.push_str(
            "add rule inet metrial input tcp dport { 22, 80, 443 } accept\nadd rule inet metrial input udp dport 443 accept\n",
        );
        for action in ["deny", "allow"] {
            for r in self.rules.iter().filter(|r| r.action == action) {
                out.push_str(&format!(
                    "add rule inet metrial input {} saddr {} {} dport {} {}\n",
                    family(&r.cidr)?,
                    r.cidr,
                    r.protocol,
                    r.port,
                    if action == "deny" { "drop" } else { "accept" }
                ));
            }
        }
        if self.mail {
            out.push_str(
                "add rule inet metrial input tcp dport { 25, 110, 143, 465, 587, 993, 995, 4190 } accept\n",
            );
        }
        out.push_str("add rule inet metrial input drop\n");
        Ok(out)
    }
}
fn family(net: &str) -> io::Result<&'static str> {
    Ok(if cidr(net)?.0.is_ipv4() { "ip" } else { "ip6" })
}
pub fn security_dir(system: bool) -> PathBuf {
    if system {
        "/var/lib/metrial/security".into()
    } else {
        "var/security".into()
    }
}
pub fn nft(script: &str) -> io::Result<()> {
    let mut child = Command::new("nft")
        .args(["-f", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or_else(|| invalid("nft stdin"))?
        .write_all(script.as_bytes())?;
    let result = child.wait_with_output()?;
    if result.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(
            String::from_utf8_lossy(&result.stderr).to_string(),
        ))
    }
}
/// File lock also serializes short-lived CLI processes and the independent rollback worker.
pub fn lock(dir: &Path) -> io::Result<fs::File> {
    use std::os::{fd::AsRawFd, unix::fs::DirBuilderExt};
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true).mode(0o700).create(dir)?;
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join("lock"))?;
    // SAFETY: fd belongs to `file` and remains alive until the returned guard is dropped.
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(file)
}
pub fn atomic(dir: &Path, name: &str, data: &str) -> io::Result<()> {
    let tmp = dir.join(format!("{name}.tmp"));
    fs::write(&tmp, data)?;
    fs::rename(tmp, dir.join(name))
}
#[derive(Serialize, Deserialize)]
pub struct Pending {
    pub generation: String,
    pub deadline: i64,
    pub previous: String,
    pub previous_policy: Firewall,
}
pub fn rollback(system: bool, generation: &str) -> io::Result<()> {
    let dir = security_dir(system);
    rollback_in(&dir, system, generation)
}
fn rollback_in(dir: &Path, system: bool, generation: &str) -> io::Result<()> {
    let _guard = lock(dir)?;
    let pending = match fs::read(dir.join("pending.json")) {
        Ok(v) => serde_json::from_slice::<Pending>(&v).map_err(io::Error::other)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if pending.generation != generation {
        return Ok(());
    }
    if chrono::Utc::now().timestamp() < pending.deadline {
        return Err(invalid("rollback not due"));
    }
    if system {
        nft(&pending.previous)?;
    }
    atomic(dir, "active.nft", &pending.previous)?;
    atomic(
        dir,
        "active-policy.json",
        &serde_json::to_string(&pending.previous_policy).map_err(io::Error::other)?,
    )?;
    atomic(
        dir,
        "rollback.json",
        &serde_json::to_string(&serde_json::json!({"generation":pending.generation}))
            .map_err(io::Error::other)?,
    )?;
    fs::remove_file(dir.join("pending.json"))
}
/// What [`restore`] did.
#[derive(Debug, PartialEq)]
pub enum Restored {
    /// No firewall was ever applied: nothing to bring back.
    Nothing,
    /// The last confirmed policy is loaded again. `dropped_pending`: a change that was still
    /// waiting for its confirmation when the machine went down was discarded.
    Policy {
        enabled: bool,
        dropped_pending: bool,
    },
}

/// Loads the last *confirmed* policy into the kernel (boot: nftables rules do not survive a
/// restart and `nftables.service` is off on Debian/Ubuntu). A change still pending at that
/// point was never confirmed and its rollback timer died with the old boot, so the policy
/// before it wins, exactly as if the 60 s had run out. Database-free, like the watchdog.
pub fn restore(system: bool) -> io::Result<Restored> {
    restore_in(&security_dir(system), system)
}
fn restore_in(dir: &Path, system: bool) -> io::Result<Restored> {
    if !dir.is_dir() {
        return Ok(Restored::Nothing);
    }
    let _guard = lock(dir)?;
    let pending = match fs::read(dir.join("pending.json")) {
        Ok(v) => Some(serde_json::from_slice::<Pending>(&v).map_err(io::Error::other)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let policy: Firewall = match &pending {
        Some(p) => p.previous_policy.clone(),
        None => match fs::read(dir.join("active-policy.json")) {
            Ok(v) => serde_json::from_slice(&v).map_err(io::Error::other)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Restored::Nothing),
            Err(e) => return Err(e),
        },
    };
    let script = policy.render()?;
    if system {
        nft(&script)?;
    }
    atomic(dir, "active.nft", &script)?;
    atomic(
        dir,
        "active-policy.json",
        &serde_json::to_string(&policy).map_err(io::Error::other)?,
    )?;
    if let Some(p) = &pending {
        atomic(
            dir,
            "rollback.json",
            &serde_json::to_string(&serde_json::json!({"generation":p.generation}))
                .map_err(io::Error::other)?,
        )?;
        fs::remove_file(dir.join("pending.json"))?;
    }
    Ok(Restored::Policy {
        enabled: policy.enabled,
        dropped_pending: pending.is_some(),
    })
}
/// The address and duration of a ban, or why they are not acceptable.
pub fn check_ban(ip: &str, seconds: u32) -> io::Result<std::net::IpAddr> {
    let address: std::net::IpAddr = ip.parse().map_err(|_| invalid("invalid ban IP"))?;
    if !(1..=604800).contains(&seconds) {
        return Err(invalid("ban duration must be 1..604800 seconds"));
    }
    Ok(address)
}
pub fn ban_script(ip: &str, seconds: u32, remove: bool) -> io::Result<String> {
    let address = check_ban(ip, seconds)?;
    let set = if address.is_ipv4() {
        "banned4"
    } else {
        "banned6"
    };
    Ok(if remove {
        format!(
            "add element inet metrial {set} {{ {address} timeout 1s }}\ndelete element inet metrial {set} {{ {address} }}\n"
        )
    } else {
        format!(
            "add element inet metrial {set} {{ {address} timeout {seconds}s }}\ndelete element inet metrial {set} {{ {address} }}\nadd element inet metrial {set} {{ {address} timeout {seconds}s }}\n"
        )
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_owned_table_and_safe_ports() {
        let f = Firewall {
            enabled: true,
            panel_port: 8443,
            panel_allowlist: vec!["192.0.2.0/24".into(), "::1".into()],
            ..Default::default()
        };
        let s = f.render().unwrap();
        assert!(!s.contains("flush ruleset"));
        assert!(s.contains("flush chain inet metrial input"));
        assert!(!s.contains("flush table"));
        assert!(s.contains("ip6 saddr ::1 tcp dport 8443 accept"));
        assert!(s.find("banned4 drop").unwrap() < s.find("established").unwrap());
        assert!(s.ends_with("input drop\n"));
    }
    #[test]
    fn ssh_and_the_panel_can_never_be_denied() {
        let rule = |port, protocol: &str, action: &str| Rule {
            port,
            protocol: protocol.into(),
            cidr: "0.0.0.0/0".into(),
            action: action.into(),
        };
        let with = |r| Firewall {
            enabled: true,
            panel_port: 8443,
            panel_allowlist: vec!["127.0.0.1".into()],
            rules: vec![r],
            ..Default::default()
        };
        for (port, proto) in [(22, "tcp"), (80, "tcp"), (443, "tcp"), (443, "udp")] {
            assert!(
                with(rule(port, proto, "deny")).validate().is_err(),
                "{port}/{proto}"
            );
            assert!(with(rule(port, proto, "allow")).validate().is_ok());
        }
        assert!(with(rule(25, "tcp", "deny")).validate().is_ok());
        // The always-open accepts come before every custom deny.
        let s = with(rule(8080, "tcp", "deny")).render().unwrap();
        assert!(
            s.find("dport { 22, 80, 443 } accept").unwrap() < s.find("dport 8080 drop").unwrap()
        );
    }
    #[test]
    fn rollback_generation_deadline_and_metadata() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let mut pending = Pending {
            generation: "new".into(),
            deadline: chrono::Utc::now().timestamp() + 60,
            previous: "old nft".into(),
            previous_policy: Firewall::default(),
        };
        atomic(
            dir,
            "pending.json",
            &serde_json::to_string(&pending).unwrap(),
        )
        .unwrap();
        rollback_in(dir, false, "old").unwrap();
        assert!(dir.join("pending.json").exists());
        assert!(rollback_in(dir, false, "new").is_err());
        pending.deadline = 0;
        atomic(
            dir,
            "pending.json",
            &serde_json::to_string(&pending).unwrap(),
        )
        .unwrap();
        rollback_in(dir, false, "new").unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("active.nft")).unwrap(),
            "old nft"
        );
        assert!(!dir.join("pending.json").exists());
        assert!(dir.join("rollback.json").exists());
        rollback_in(dir, false, "new").unwrap();
    }
    fn policy(port: u16) -> Firewall {
        Firewall {
            enabled: true,
            panel_port: 8443,
            panel_allowlist: vec!["127.0.0.0/8".into()],
            rules: vec![Rule {
                port,
                protocol: "tcp".into(),
                cidr: "0.0.0.0/0".into(),
                action: "allow".into(),
            }],
            ..Default::default()
        }
    }
    fn write_policy(dir: &Path, p: &Firewall) {
        atomic(
            dir,
            "active-policy.json",
            &serde_json::to_string(p).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn restore_without_a_firewall_does_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(
            restore_in(&tmp.path().join("missing"), false).unwrap(),
            Restored::Nothing
        );
        assert_eq!(restore_in(tmp.path(), false).unwrap(), Restored::Nothing);
        assert!(!tmp.path().join("active.nft").exists());
    }

    #[test]
    fn restore_brings_back_the_confirmed_policy() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        write_policy(dir, &policy(9000));
        assert_eq!(
            restore_in(dir, false).unwrap(),
            Restored::Policy {
                enabled: true,
                dropped_pending: false
            }
        );
        let rules = fs::read_to_string(dir.join("active.nft")).unwrap();
        assert_eq!(rules, policy(9000).render().unwrap());
        assert!(rules.contains("tcp dport 9000 accept"));
        assert!(rules.ends_with("input drop\n"));
        assert!(!dir.join("rollback.json").exists());
    }

    #[test]
    fn restore_drops_an_unconfirmed_change() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        // 9000 was confirmed; 9443 was applied and never confirmed before the reboot.
        write_policy(dir, &policy(9443));
        let pending = Pending {
            generation: "g1".into(),
            deadline: chrono::Utc::now().timestamp() + 60,
            previous: "old nft".into(),
            previous_policy: policy(9000),
        };
        atomic(
            dir,
            "pending.json",
            &serde_json::to_string(&pending).unwrap(),
        )
        .unwrap();
        assert_eq!(
            restore_in(dir, false).unwrap(),
            Restored::Policy {
                enabled: true,
                dropped_pending: true
            }
        );
        let rules = fs::read_to_string(dir.join("active.nft")).unwrap();
        assert!(rules.contains("9000") && !rules.contains("9443"));
        let active: Firewall =
            serde_json::from_slice(&fs::read(dir.join("active-policy.json")).unwrap()).unwrap();
        assert_eq!(active, policy(9000));
        assert!(!dir.join("pending.json").exists());
        let receipt = fs::read_to_string(dir.join("rollback.json")).unwrap();
        assert!(receipt.contains("g1"));
        // A second run is a plain restore of the same policy.
        assert_eq!(
            restore_in(dir, false).unwrap(),
            Restored::Policy {
                enabled: true,
                dropped_pending: false
            }
        );
    }

    #[test]
    fn restore_after_a_never_confirmed_first_policy_is_disabled() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        write_policy(dir, &policy(9443));
        let pending = Pending {
            generation: "g0".into(),
            deadline: 0,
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
            restore_in(dir, false).unwrap(),
            Restored::Policy {
                enabled: false,
                dropped_pending: true
            }
        );
        let rules = fs::read_to_string(dir.join("active.nft")).unwrap();
        assert!(!rules.ends_with("input drop\n"));
        assert!(rules.contains("policy accept"));
    }

    #[test]
    fn restore_refuses_a_broken_policy_file() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("active-policy.json"), "{not json").unwrap();
        assert!(restore_in(tmp.path(), false).is_err());
    }

    #[test]
    fn validates_rules() {
        let mut f = Firewall {
            panel_port: 8443,
            enabled: true,
            ..Default::default()
        };
        assert!(f.validate().is_err());
        f.panel_allowlist.push("::1".into());
        assert!(f.validate().is_ok());
        for (port, proto, net, action) in [
            (0, "tcp", "::1", "allow"),
            (8443, "tcp", "::1", "allow"),
            (80, "sctp", "::1", "allow"),
            (80, "tcp", "all", "allow"),
            (80, "tcp", "::1", "accept"),
        ] {
            f.rules = vec![Rule {
                port,
                protocol: proto.into(),
                cidr: net.into(),
                action: action.into(),
            }];
            assert!(f.validate().is_err());
        }
    }
    #[test]
    fn ban_validation() {
        assert!(ban_script("::1", 60, false).unwrap().contains("banned6"));
        assert!(ban_script("1.2.3.4;", 60, false).is_err());
        assert!(ban_script("1.2.3.4", 0, false).is_err());
    }
}
