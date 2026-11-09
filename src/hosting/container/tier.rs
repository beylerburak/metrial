//! Container capability tiers (docs/container-tiers.md). Every container of a subscription runs
//! with rootless Podman as the subscription user; a tier says how much of that user's own power
//! a container may use:
//!
//! - `standard`: Podman's defaults (the distribution's seccomp profile, masked `/proc` paths), the
//!   capability allowlist [`STANDARD_CAPS`], no devices, no ulimits.
//! - `extended` (allowed per plan, so customers can have it): still rootless, still the user's
//!   namespace. Adds the devices `/dev/net/tun` and `/dev/fuse` ([`EXTENDED_DEVICES`]), the
//!   capabilities [`EXTENDED_CAPS`], ulimits within the plan, unmasked `/proc` and `/sys`
//!   (`systempaths=unconfined`) and metrial's own seccomp profile ([`render_seccomp`]) that allows
//!   what nested sandboxes need (user namespaces, mounts in them, `pivot_root`, keyrings). Never
//!   `unconfined`. Everything here is bounded by what the Linux user could already do in a shell
//!   (`unshare -Urn`, open `/dev/net/tun` and `/dev/fuse`, which are `0666`): a capability in the
//!   container's user namespace only reaches objects that namespace owns.
//! - `trusted` (platform-owned subscriptions only, set by an admin, and only on servers that opted
//!   in with `METRIAL_CONTAINERS_TRUSTED=1`): any capability, any host device, `privileged`,
//!   seccomp/AppArmor `unconfined`, ulimits without a ceiling and, per stack, rootful Podman.
//!
//! The tier a container needs is computed from what it asks for ([`Security::required`]); the
//! subscription's tier is the ceiling. The helper re-checks every value against the tier the
//! wire claims, and refuses `trusted` unless the server opted in.

use std::{fmt, io, path::PathBuf};

use serde::{Deserialize, Serialize};

use super::{ContainerConfig, safe_abs};
use crate::hosting::{systemd::write_file, validate::invalid};

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    #[default]
    Standard,
    Extended,
    Trusted,
}

impl Tier {
    pub fn as_str(self) -> &'static str {
        match self {
            Tier::Standard => "standard",
            Tier::Extended => "extended",
            Tier::Trusted => "trusted",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "standard" => Some(Tier::Standard),
            "extended" => Some(Tier::Extended),
            "trusted" => Some(Tier::Trusted),
            _ => None,
        }
    }
}

impl fmt::Display for Tier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// `METRIAL_CONTAINERS_TRUSTED=1` in the helper's environment: the server allows `trusted`
/// containers at all. Without it the helper refuses them whatever the panel says, so an admin
/// setting alone (or a compromised web process) cannot get root through a container.
pub fn trusted_enabled() -> bool {
    std::env::var("METRIAL_CONTAINERS_TRUSTED").is_ok_and(|v| v == "1")
}

/// Capabilities every tier may add. Rootless: they act in the container's user namespace only
/// (its files, the pod's own network namespace).
pub const STANDARD_CAPS: [&str; 14] = [
    "AUDIT_WRITE",
    "CHOWN",
    "DAC_OVERRIDE",
    "FOWNER",
    "FSETID",
    "KILL",
    "MKNOD",
    "NET_ADMIN",
    "NET_BIND_SERVICE",
    "NET_RAW",
    "SETFCAP",
    "SETGID",
    "SETPCAP",
    "SETUID",
];

/// Capabilities `extended` adds. Each is checked by the kernel against the user namespace that
/// owns the object (`ns_capable`), so in a rootless container it never reaches the host:
/// - `SYS_ADMIN`: mounts of filesystems that allow user-namespace mounts (tmpfs, proc, overlay,
///   FUSE), `sethostname` in the container's UTS namespace, `setns` into its own namespaces. The
///   host-wide `SYS_ADMIN` operations (swap, quotas, most device ioctls) check the initial
///   namespace and fail. Equivalent to what `unshare -Urm` gives the user in a shell.
/// - `SYS_PTRACE`: trace processes of the same container (debuggers, crash reporters); other
///   user namespaces and the host's processes stay out of reach.
/// - `SYS_CHROOT`: `chroot` inside the container (older sandboxes); Podman grants it by default,
///   listed so it can come back after `cap_drop: [ALL]`.
///
/// Left out on purpose: `SYS_MODULE`, `SYS_RAWIO`, `SYS_TIME`, `SYS_BOOT`, `SYSLOG`, `MAC_*`,
/// `BPF`, `PERFMON`, `DAC_READ_SEARCH` (host-wide or a known escape surface such as
/// `open_by_handle_at`), and `IPC_LOCK`, `SYS_NICE`, `SYS_RESOURCE` (checked against the initial
/// namespace, so they would only look granted).
pub const EXTENDED_CAPS: [&str; 3] = ["SYS_ADMIN", "SYS_CHROOT", "SYS_PTRACE"];

/// Devices `extended` may pass in. Both are `0666` on the host: any user may open them. A TUN
/// interface is created in the pod's network namespace (which the user namespace owns), a FUSE
/// mount in the container's mount namespace.
pub const EXTENDED_DEVICES: [&str; 2] = ["/dev/net/tun", "/dev/fuse"];

/// ulimits a container may set (`--ulimit`), with their absolute ceiling in `extended`.
pub const ULIMITS: [(&str, i64); 5] = [
    ("nofile", 65_536),
    ("nproc", 65_536),
    ("core", 1 << 30),
    ("memlock", 1 << 30),
    ("stack", 1 << 30),
];
/// Absolute ceiling of any ulimit in `trusted` (`-1` = unlimited is allowed there too).
const TRUSTED_ULIMIT_MAX: i64 = 1 << 40;

/// The tier a capability needs; `None` when it is not a capability name.
pub fn cap_tier(cap: &str) -> Option<Tier> {
    let c = cap.strip_prefix("CAP_").unwrap_or(cap);
    if STANDARD_CAPS.contains(&c) {
        Some(Tier::Standard)
    } else if EXTENDED_CAPS.contains(&c) {
        Some(Tier::Extended)
    } else if c == "ALL"
        || (!c.is_empty() && c.len() <= 32 && c.chars().all(|x| x.is_ascii_uppercase() || x == '_'))
    {
        Some(Tier::Trusted)
    } else {
        None
    }
}

/// A host device passed into a container.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Device {
    pub host: String,
    pub container: String,
    /// A non-empty subset of `rwm`.
    pub perms: String,
}

fn device_path_ok(p: &str) -> bool {
    p.len() <= 128
        && p.starts_with("/dev/")
        && !p.contains("//")
        && p.split('/').all(|x| x != ".." && x != ".")
        && p[5..]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c))
        && !p.ends_with('/')
}

impl Device {
    /// `HOST[:CONTAINER[:PERMS]]` as in Compose `devices` and `podman --device`.
    pub fn parse(raw: &str) -> Result<Self, String> {
        let parts: Vec<&str> = raw.trim().split(':').collect();
        let (host, container, perms) = match parts.as_slice() {
            [h] => (*h, *h, "rwm"),
            [h, c] if !c.starts_with('/') => (*h, *h, *c),
            [h, c] => (*h, *c, "rwm"),
            [h, c, p] => (*h, *c, *p),
            _ => return Err(format!("device {raw} is not HOST[:CONTAINER[:PERMS]]")),
        };
        let d = Device {
            host: host.into(),
            container: container.into(),
            perms: perms.into(),
        };
        d.validate()
            .map_err(|_| format!("device {raw} is not a /dev path"))?;
        Ok(d)
    }

    pub fn validate(&self) -> io::Result<()> {
        let perms_ok = !self.perms.is_empty()
            && self.perms.len() <= 3
            && self.perms.chars().all(|c| "rwm".contains(c));
        if !device_path_ok(&self.host) || !device_path_ok(&self.container) || !perms_ok {
            return Err(invalid("device", &self.host));
        }
        Ok(())
    }

    /// `extended` for the allowlisted devices at their own path, `trusted` otherwise.
    pub fn tier(&self) -> Tier {
        if EXTENDED_DEVICES.contains(&self.host.as_str()) && self.host == self.container {
            Tier::Extended
        } else {
            Tier::Trusted
        }
    }

    fn flag(&self) -> String {
        format!("{}:{}:{}", self.host, self.container, self.perms)
    }
}

/// Which seccomp profile a container runs with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Seccomp {
    /// Podman's default (the distribution's `containers-common` profile).
    #[default]
    Default,
    /// metrial's profile ([`render_seccomp`]): nested sandboxes allowed.
    Extended,
    /// No filter (`trusted` only).
    Unconfined,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ulimit {
    /// One of [`ULIMITS`].
    pub name: String,
    /// `-1` = unlimited (`trusted` only).
    pub soft: i64,
    pub hard: i64,
}

impl Ulimit {
    /// Ceiling of this ulimit in `extended`, tightened by the plan (`nproc` by its task limit,
    /// `memlock` by its memory limit).
    pub fn extended_max(name: &str, tasks_max: Option<u32>, memory_mb: Option<u64>) -> Option<i64> {
        let base = ULIMITS.iter().find(|(n, _)| *n == name)?.1;
        Some(match name {
            "nproc" => tasks_max.map_or(base, |t| base.min(i64::from(t))),
            "memlock" => memory_mb.map_or(base, |m| base.min((m as i64).saturating_mul(1 << 20))),
            _ => base,
        })
    }

    /// The systemd `Limit*=` directive that lets rootless Podman set the hard limit.
    fn directive(&self) -> &'static str {
        match self.name.as_str() {
            "nofile" => "LimitNOFILE",
            "nproc" => "LimitNPROC",
            "core" => "LimitCORE",
            "memlock" => "LimitMEMLOCK",
            _ => "LimitSTACK",
        }
    }
}

/// What a container may use beyond Podman's defaults. Capabilities live with the container's
/// other settings (`cap_add`); they are checked here too ([`Security::validate`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Security {
    #[serde(default)]
    pub devices: Vec<Device>,
    #[serde(default)]
    pub seccomp: Seccomp,
    /// Unmasked `/proc` and `/sys` (`systempaths=unconfined`, Podman `unmask=ALL`).
    #[serde(default)]
    pub unmask: bool,
    /// `label=disable` (SELinux hosts).
    #[serde(default)]
    pub label_disable: bool,
    /// `trusted` only: `--privileged`.
    #[serde(default)]
    pub privileged: bool,
    /// `trusted` + rootful only: `unconfined` or a loaded AppArmor profile name.
    #[serde(default)]
    pub apparmor: Option<String>,
    #[serde(default)]
    pub ulimits: Vec<Ulimit>,
}

const MAX_DEVICES: usize = 16;

fn apparmor_ok(p: &str) -> bool {
    !p.is_empty()
        && p.len() <= 64
        && p.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
        && !p.starts_with('-')
}

impl Security {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The lowest tier that allows these settings and capabilities.
    pub fn required(&self, cap_add: &[String]) -> Tier {
        let mut t = Tier::Standard;
        for c in cap_add {
            t = t.max(cap_tier(c).unwrap_or(Tier::Trusted));
        }
        for d in &self.devices {
            t = t.max(d.tier());
        }
        if self.seccomp == Seccomp::Extended || self.unmask || self.label_disable {
            t = t.max(Tier::Extended);
        }
        for u in &self.ulimits {
            let max = Ulimit::extended_max(&u.name, None, None).unwrap_or(0);
            t = t.max(if u.soft < 0 || u.hard < 0 || u.hard > max {
                Tier::Trusted
            } else {
                Tier::Extended
            });
        }
        if self.privileged || self.seccomp == Seccomp::Unconfined || self.apparmor.is_some() {
            t = Tier::Trusted;
        }
        t
    }

    /// Every rule that needs no account: shapes, and that nothing exceeds `tier`. `rootful`
    /// containers may name an AppArmor profile.
    pub fn validate(&self, tier: Tier, cap_add: &[String], rootful: bool) -> io::Result<()> {
        if self.devices.len() > MAX_DEVICES {
            return Err(invalid("devices", "too many"));
        }
        for d in &self.devices {
            d.validate()?;
        }
        for c in cap_add {
            if cap_tier(c).is_none() || c.starts_with("CAP_") {
                return Err(invalid("cap_add", c));
            }
        }
        let mut names = std::collections::BTreeSet::new();
        for u in &self.ulimits {
            if !ULIMITS.iter().any(|(n, _)| *n == u.name) || !names.insert(u.name.as_str()) {
                return Err(invalid("ulimit", &u.name));
            }
            let ok = |v: i64| v == -1 || (0..=TRUSTED_ULIMIT_MAX).contains(&v);
            if !ok(u.soft) || !ok(u.hard) || (u.hard != -1 && (u.soft == -1 || u.soft > u.hard)) {
                return Err(invalid("ulimit", &u.name));
            }
        }
        if let Some(p) = &self.apparmor
            && (!apparmor_ok(p) || !rootful)
        {
            return Err(invalid("apparmor profile", p));
        }
        let need = self.required(cap_add);
        if need > tier {
            return Err(invalid(
                "container settings",
                &format!("they need the {need} tier (allowed: {tier})"),
            ));
        }
        Ok(())
    }

    /// Podman flags (before the image). `seccomp` is the path of metrial's profile.
    pub fn flags(&self, seccomp: &str) -> String {
        let mut out = String::new();
        for d in &self.devices {
            out.push_str(&format!(" --device {}", d.flag()));
        }
        match self.seccomp {
            Seccomp::Default => {}
            Seccomp::Extended => out.push_str(&format!(" --security-opt seccomp={seccomp}")),
            Seccomp::Unconfined => out.push_str(" --security-opt seccomp=unconfined"),
        }
        if let Some(p) = &self.apparmor {
            out.push_str(&format!(" --security-opt apparmor={p}"));
        }
        if self.unmask {
            out.push_str(" --security-opt unmask=ALL");
        }
        if self.label_disable {
            out.push_str(" --security-opt label=disable");
        }
        if self.privileged {
            out.push_str(" --privileged");
        }
        for u in &self.ulimits {
            out.push_str(&format!(" --ulimit {}={}:{}", u.name, u.soft, u.hard));
        }
        out
    }

    /// `Limit*=` lines for the unit, so rootless Podman can raise the limits to the hard value.
    pub fn unit_limits(&self) -> String {
        let mut out = String::new();
        for u in &self.ulimits {
            let v = if u.hard < 0 {
                "infinity".to_string()
            } else {
                u.hard.to_string()
            };
            out.push_str(&format!("{}={v}\n", u.directive()));
        }
        out
    }
}

// --- seccomp ----------------------------------------------------------------------------------

/// Podman's default profile (containers-common 0.62, Apache-2.0), the base of metrial's profile.
const SECCOMP_BASE: &str = include_str!("seccomp-base.json");

/// What nested sandboxes (bubblewrap, nested Podman, Chrome's sandbox) need, allowed without
/// capability conditions: new namespaces (`clone`/`clone3`/`unshare` with namespace flags,
/// `setns`), mounts inside them (`mount`, `umount2`, `pivot_root`, the new mount API) and session
/// keyrings (`keyctl`, `add_key`, `request_key`: systemd, Podman and Kerberos inside the
/// sandbox). The kernel still checks every call against the namespace that owns the object.
pub const NESTED_SYSCALLS: [&str; 18] = [
    "clone",
    "clone3",
    "unshare",
    "setns",
    "mount",
    "umount",
    "umount2",
    "pivot_root",
    "fsopen",
    "fsconfig",
    "fsmount",
    "fspick",
    "move_mount",
    "open_tree",
    "mount_setattr",
    "keyctl",
    "add_key",
    "request_key",
];

/// Always denied, whatever the base says.
pub const DENIED_SYSCALLS: [&str; 9] = [
    "kexec_load",
    "kexec_file_load",
    "init_module",
    "finit_module",
    "delete_module",
    "open_by_handle_at",
    "reboot",
    "swapon",
    "swapoff",
];

/// metrial's `extended` seccomp profile: the base with [`NESTED_SYSCALLS`] allowed for everyone
/// (removed from every rule that would deny them) and [`DENIED_SYSCALLS`] removed from every
/// allow rule and denied up front.
pub fn render_seccomp() -> io::Result<String> {
    use serde_json::{Value, json};
    let mut p: Value = serde_json::from_str(SECCOMP_BASE).map_err(io::Error::other)?;
    let rules = p
        .get_mut("syscalls")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| io::Error::other("seccomp base without syscalls"))?;
    for r in rules.iter_mut() {
        let allow = r.get("action").and_then(Value::as_str) == Some("SCMP_ACT_ALLOW");
        let conditional = r
            .get("args")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty())
            || r.get("includes")
                .and_then(Value::as_object)
                .is_some_and(|o| !o.is_empty());
        if let Some(names) = r.get_mut("names").and_then(Value::as_array_mut) {
            names.retain(|n| {
                let n = n.as_str().unwrap_or_default();
                if DENIED_SYSCALLS.contains(&n) {
                    return !allow;
                }
                // Denials (and conditional allows) of nested syscalls go; the rule below allows
                // them for everyone.
                !(NESTED_SYSCALLS.contains(&n) && (!allow || conditional))
            });
        }
    }
    rules.retain(|r| {
        r.get("names")
            .and_then(Value::as_array)
            .is_some_and(|n| !n.is_empty())
    });
    rules.insert(
        0,
        json!({"names": DENIED_SYSCALLS, "action": "SCMP_ACT_ERRNO", "args": [], "errnoRet": 1,
               "comment": "metrial: never allowed"}),
    );
    rules.push(
        json!({"names": NESTED_SYSCALLS, "action": "SCMP_ACT_ALLOW", "args": [],
                      "comment": "metrial extended: nested sandboxes"}),
    );
    let mut out = serde_json::to_string_pretty(&p).map_err(io::Error::other)?;
    out.push('\n');
    Ok(out)
}

/// Where the profile lives: next to the per-user storage (root-owned, world-readable).
pub fn seccomp_path(cfg: &ContainerConfig) -> PathBuf {
    cfg.storage_dir.join("seccomp-extended.json")
}

/// The profile's path as it appears in units (validated characters).
pub fn seccomp_arg(cfg: &ContainerConfig) -> io::Result<String> {
    safe_abs(&seccomp_path(cfg))
}

/// Writes the profile (`0644`) when it changed.
pub fn ensure_seccomp(cfg: &ContainerConfig) -> io::Result<()> {
    write_file(&seccomp_path(cfg), &render_seccomp()?, 0o644).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn unconditional(p: &Value, action: &str) -> Vec<String> {
        p["syscalls"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["action"] == action)
            .filter(|r| r["args"].as_array().is_none_or(|a| a.is_empty()))
            .filter(|r| r["includes"].as_object().is_none_or(|o| o.is_empty()))
            .filter(|r| r["excludes"].as_object().is_none_or(|o| o.is_empty()))
            .flat_map(|r| r["names"].as_array().unwrap().iter())
            .map(|n| n.as_str().unwrap().to_string())
            .collect()
    }

    fn mentioned(p: &Value, action: &str) -> Vec<String> {
        p["syscalls"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["action"] == action)
            .flat_map(|r| r["names"].as_array().unwrap().iter())
            .map(|n| n.as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn seccomp_profile_allows_nested_sandboxes_and_denies_the_dangerous() {
        let text = render_seccomp().unwrap();
        let p: Value = serde_json::from_str(&text).unwrap();
        // Never unconfined: everything not listed is refused.
        assert_eq!(p["defaultAction"], "SCMP_ACT_ERRNO");
        assert!(!text.contains("unconfined"));
        let allowed = unconditional(&p, "SCMP_ACT_ALLOW");
        for s in NESTED_SYSCALLS {
            assert!(allowed.contains(&s.to_string()), "{s} not allowed");
        }
        // No rule (conditional or not) denies a nested syscall any more.
        let denied = mentioned(&p, "SCMP_ACT_ERRNO");
        for s in NESTED_SYSCALLS {
            assert!(
                !denied.contains(&s.to_string()),
                "{s} still denied somewhere"
            );
        }
        // The dangerous ones are never allowed, under any condition.
        let any_allow = mentioned(&p, "SCMP_ACT_ALLOW");
        for s in DENIED_SYSCALLS {
            assert!(!any_allow.contains(&s.to_string()), "{s} allowed");
            assert!(denied.contains(&s.to_string()), "{s} not denied");
        }
        // The base's ordinary syscalls survive.
        for s in ["read", "write", "openat", "execve", "mmap", "connect"] {
            assert!(allowed.contains(&s.to_string()), "{s} lost");
        }
        // Capability-gated rules of the base that are not nested stay gated (bpf, perf).
        assert!(!allowed.contains(&"bpf".to_string()));
        assert!(!allowed.contains(&"perf_event_open".to_string()));
        assert!(p["archMap"].as_array().is_some_and(|a| !a.is_empty()));
    }

    #[test]
    fn capability_tiers() {
        assert_eq!(cap_tier("NET_ADMIN"), Some(Tier::Standard));
        assert_eq!(cap_tier("SYS_ADMIN"), Some(Tier::Extended));
        assert_eq!(cap_tier("SYS_PTRACE"), Some(Tier::Extended));
        assert_eq!(cap_tier("SYS_MODULE"), Some(Tier::Trusted));
        assert_eq!(cap_tier("DAC_READ_SEARCH"), Some(Tier::Trusted));
        assert_eq!(cap_tier("ALL"), Some(Tier::Trusted));
        assert_eq!(cap_tier("sys_admin"), None);
        assert_eq!(cap_tier("NET_ADMIN --privileged"), None);
    }

    #[test]
    fn devices() {
        let tun = Device::parse("/dev/net/tun:/dev/net/tun").unwrap();
        assert_eq!(tun.tier(), Tier::Extended);
        assert_eq!(tun.perms, "rwm");
        assert_eq!(Device::parse("/dev/fuse").unwrap().tier(), Tier::Extended);
        assert_eq!(Device::parse("/dev/fuse:rw").unwrap().perms, "rw");
        // Another path inside the container, or another device: trusted.
        assert_eq!(
            Device::parse("/dev/fuse:/dev/f").unwrap().tier(),
            Tier::Trusted
        );
        assert_eq!(Device::parse("/dev/kvm").unwrap().tier(), Tier::Trusted);
        assert_eq!(Device::parse("/dev/sda").unwrap().tier(), Tier::Trusted);
        for bad in [
            "/etc/passwd",
            "/dev/../etc/shadow",
            "/dev/net/tun:/dev/x:rwx",
            "/dev/a b",
            "dev/fuse",
            "/dev/fuse:/dev/fuse:rw:x",
            "/dev/",
        ] {
            assert!(Device::parse(bad).is_err(), "{bad}");
        }
    }

    fn tun_ulimit(soft: i64, hard: i64) -> Security {
        Security {
            devices: vec![Device::parse("/dev/net/tun").unwrap()],
            ulimits: vec![Ulimit {
                name: "nofile".into(),
                soft,
                hard,
            }],
            ..Security::default()
        }
    }

    #[test]
    fn required_tier_and_validation() {
        assert_eq!(Security::default().required(&[]), Tier::Standard);
        assert_eq!(
            Security::default().required(&["NET_ADMIN".into()]),
            Tier::Standard
        );
        assert_eq!(
            Security::default().required(&["SYS_ADMIN".into()]),
            Tier::Extended
        );
        assert_eq!(tun_ulimit(4096, 4096).required(&[]), Tier::Extended);
        assert_eq!(tun_ulimit(4096, 1 << 20).required(&[]), Tier::Trusted);
        assert_eq!(tun_ulimit(-1, -1).required(&[]), Tier::Trusted);
        let s = Security {
            seccomp: Seccomp::Unconfined,
            ..Security::default()
        };
        assert_eq!(s.required(&[]), Tier::Trusted);
        let p = Security {
            privileged: true,
            ..Security::default()
        };
        assert_eq!(p.required(&[]), Tier::Trusted);

        assert!(
            tun_ulimit(4096, 4096)
                .validate(Tier::Extended, &[], false)
                .is_ok()
        );
        assert!(
            tun_ulimit(4096, 4096)
                .validate(Tier::Standard, &[], false)
                .is_err()
        );
        assert!(p.validate(Tier::Extended, &[], false).is_err());
        assert!(p.validate(Tier::Trusted, &[], false).is_ok());
        assert!(
            Security::default()
                .validate(Tier::Extended, &["SYS_MODULE".into()], false)
                .is_err()
        );
        assert!(
            Security::default()
                .validate(Tier::Trusted, &["CAP_SYS_MODULE".into()], false)
                .is_err()
        );
        // soft above hard, unknown names, twice the same name.
        assert!(
            tun_ulimit(5000, 4096)
                .validate(Tier::Trusted, &[], false)
                .is_err()
        );
        let mut twice = tun_ulimit(1, 2);
        twice.ulimits.push(twice.ulimits[0].clone());
        assert!(twice.validate(Tier::Trusted, &[], false).is_err());
        let mut unknown = tun_ulimit(1, 2);
        unknown.ulimits[0].name = "rtprio".into();
        assert!(unknown.validate(Tier::Trusted, &[], false).is_err());
        // AppArmor profiles only for rootful trusted containers.
        let aa = Security {
            apparmor: Some("demoapp-mcp-runner".into()),
            ..Security::default()
        };
        assert!(aa.validate(Tier::Trusted, &[], false).is_err());
        assert!(aa.validate(Tier::Trusted, &[], true).is_ok());
        let bad = Security {
            apparmor: Some("x\nUser=root".into()),
            ..Security::default()
        };
        assert!(bad.validate(Tier::Trusted, &[], true).is_err());
    }

    #[test]
    fn plan_bounds_ulimits() {
        assert_eq!(Ulimit::extended_max("nproc", Some(512), None), Some(512));
        assert_eq!(Ulimit::extended_max("nproc", None, None), Some(65_536));
        assert_eq!(
            Ulimit::extended_max("memlock", None, Some(64)),
            Some(64 << 20)
        );
        assert_eq!(
            Ulimit::extended_max("nofile", Some(1), Some(16)),
            Some(65_536)
        );
        assert_eq!(Ulimit::extended_max("rtprio", None, None), None);
    }

    #[test]
    fn flags_and_unit_limits() {
        let s = Security {
            devices: vec![Device::parse("/dev/net/tun").unwrap()],
            seccomp: Seccomp::Extended,
            unmask: true,
            ulimits: vec![Ulimit {
                name: "nofile".into(),
                soft: 4096,
                hard: 8192,
            }],
            ..Security::default()
        };
        let f = s.flags("/var/lib/metrial/containers/seccomp-extended.json");
        assert_eq!(
            f,
            " --device /dev/net/tun:/dev/net/tun:rwm --security-opt seccomp=/var/lib/metrial/containers/seccomp-extended.json --security-opt unmask=ALL --ulimit nofile=4096:8192"
        );
        assert_eq!(s.unit_limits(), "LimitNOFILE=8192\n");
        assert_eq!(Security::default().flags("/x"), "");
    }
}
