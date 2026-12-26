//! Compose stacks: a supported subset of the Compose file format, run with rootless Podman as the
//! subscription user, on top of the `container` runtime's machinery (holder unit, per-user
//! storage, slice, subordinate ids).
//!
//! A stack is one Podman **pod** plus one systemd unit per service:
//!
//! - `metrial-stack-<id>.service` (oneshot, stays active): creates and starts the pod. The pod's
//!   infra process and its network helper (pasta) live in this unit's cgroup, so stopping one
//!   service never takes the network of the others down. The pod is the stack's private network:
//!   services share one network namespace and reach each other by service name (and aliases),
//!   which the pod's `/etc/hosts` maps to `127.0.0.1`. Routes publish `127.0.0.1:<pool port>` to a
//!   container port for nginx.
//! - `metrial-stack-<id>.<service>.service`: `podman run --pod ... --cgroups=disabled` in the
//!   foreground (as the `container` runtime does), `BindsTo` the pod unit, ordered after its
//!   `depends_on` services; `condition: service_healthy` waits for the dependency's healthcheck
//!   (`podman healthcheck run`) before starting.
//! - `metrial-stackbuild-<id>.service` / `metrial-stackpull-<id>.service` (oneshot): build the
//!   services' images and pull missing ones / pull every image again.
//!
//! [`parse`] translates a compose file into a [`StackWire`]; [`units`] renders and drives the
//! units. Paths in a wire are relative to the subscription home; the helper re-checks them with
//! the path guard.

pub mod interp;
pub mod parse;
pub mod stage;
pub mod units;

#[cfg(test)]
mod tests;

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt, io,
    net::IpAddr,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::{
    container::{
        self, image,
        tier::{self, Security, Tier},
        valid_relative, valid_target,
    },
    systemd::Limits,
    validate::{invalid, valid_domain, valid_sys_user},
};

pub const MAX_SERVICES: usize = 30;
const MAX_MOUNTS: usize = 40;
const MAX_PUBLISH: usize = 20;
const MAX_ENV_VARS: usize = 200;
const MAX_ENV_BYTES: usize = 128 * 1024;
const MAX_ARGS: usize = 200;
const MAX_ARG_LEN: usize = 8192;

/// A stack as the web process describes it to the helper.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StackWire {
    pub id: i64,
    /// `[a-z0-9][a-z0-9-]{0,31}`, unique per subscription.
    pub name: String,
    /// The subscription's main domain (its site folder = the home).
    pub main: String,
    pub user: String,
    /// In start order (dependencies first).
    pub services: Vec<Service>,
    /// Folders (relative to the home) created before the start: the named volumes.
    pub folders: Vec<PathBuf>,
    /// `127.0.0.1:<host_port>` -> container port, for nginx routes.
    pub publish: Vec<Publish>,
    /// `/etc/hosts` entries of the pod: service names and aliases (`127.0.0.1`), `extra_hosts`.
    pub hosts: Vec<HostEntry>,
    /// The tier the stack needs (the highest of its services); at most the subscription's.
    #[serde(default)]
    pub tier: Tier,
    /// `trusted` only (`x-metrial: {rootful: true}`): rootful Podman, units run as root.
    #[serde(default)]
    pub rootful: bool,
}

impl fmt::Debug for StackWire {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StackWire")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("user", &self.user)
            .field(
                "services",
                &self.services.iter().map(|s| &s.name).collect::<Vec<_>>(),
            )
            .field("publish", &self.publish)
            .field("tier", &self.tier)
            .field("rootful", &self.rootful)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Publish {
    pub host_port: u16,
    pub container_port: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostEntry {
    pub name: String,
    pub ip: String,
}

/// Where a service's image comes from.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ImageRef {
    /// A registry image (normalized).
    Pull { reference: String },
    /// `podman build`: context and Dockerfile relative to the home, build args (secret values).
    Build {
        context: PathBuf,
        dockerfile: PathBuf,
        args: BTreeMap<String, String>,
        target: Option<String>,
    },
    /// The image another service of the stack builds (same `image:` name).
    Local { service: String },
}

impl fmt::Debug for ImageRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pull { reference } => write!(f, "Pull({reference})"),
            Self::Build {
                context,
                dockerfile,
                args,
                ..
            } => write!(
                f,
                "Build({}, {}, args {:?})",
                context.display(),
                dockerfile.display(),
                args.keys().collect::<Vec<_>>()
            ),
            Self::Local { service } => write!(f, "Local({service})"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mount {
    /// Relative to the home.
    pub source: PathBuf,
    /// Absolute path in the container.
    pub target: String,
    pub read_only: bool,
    /// A named volume (a folder of the stack): when its folder is empty, the image's content and
    /// ownership at `target` are copied in first, as Compose does.
    #[serde(default)]
    pub named: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum HealthTest {
    /// `["CMD", ...]`: run directly.
    Exec(Vec<String>),
    /// `CMD-SHELL` or a string: run with `/bin/sh -c`.
    Shell(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Health {
    pub test: HealthTest,
    pub interval_secs: u32,
    pub timeout_secs: u32,
    pub retries: u32,
    pub start_period_secs: u32,
}

impl Health {
    /// How long a dependent waits for this service to become healthy.
    pub fn wait_secs(&self) -> u32 {
        self.start_period_secs + self.interval_secs.saturating_mul(self.retries + 1) + 120
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dependency {
    pub service: String,
    /// `condition: service_healthy`.
    pub healthy: bool,
}

/// A service's `restart:` policy. The first three variants keep their old wire names (`no`,
/// `always`, `on_failure`); the others are newer, so old wires still deserialize.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Restart {
    /// `restart: "no"`: stays down after a crash or an OOM kill.
    No,
    /// `restart: always`.
    Always,
    /// `restart: on-failure`.
    OnFailure,
    /// `restart: unless-stopped`: the same unit as `always` (a `stack down` stops the unit and
    /// systemd does not restart a unit that was stopped), kept apart for display.
    UnlessStopped,
    /// `restart: on-failure:N`: at most N starts per [`Restart::INTERVAL_SECS`].
    OnFailureMax(u32),
    /// No `restart:` key: restarts on failure (what Compose users expect from a long-running
    /// service that gets OOM-killed), so a crash never leaves a service dead for hours.
    Unset,
}

impl Restart {
    /// `RestartSec=`.
    pub const DELAY_SECS: u32 = 5;
    /// `StartLimitIntervalSec=`: a crash loop is stopped after `BURST` starts in this window
    /// (5 s delay and 10 starts: a service that dies at once gives up after about a minute and
    /// shows `failed`), while a one-off kill, minutes or hours apart, always restarts.
    pub const INTERVAL_SECS: u32 = 300;
    /// Default `StartLimitBurst=`.
    pub const BURST: u32 = 10;

    /// The systemd `Restart=` value.
    pub fn systemd(self) -> &'static str {
        match self {
            Self::No => "no",
            Self::Always | Self::UnlessStopped => "always",
            Self::OnFailure | Self::OnFailureMax(_) | Self::Unset => "on-failure",
        }
    }

    /// `StartLimitBurst=`.
    pub fn burst(self) -> u32 {
        match self {
            Self::OnFailureMax(n) => n.max(1),
            _ => Self::BURST,
        }
    }

    /// The compose spelling, for views.
    pub fn label(self) -> String {
        match self {
            Self::No => "no".into(),
            Self::Always => "always".into(),
            Self::UnlessStopped => "unless-stopped".into(),
            Self::OnFailure | Self::Unset => "on-failure".into(),
            Self::OnFailureMax(n) => format!("on-failure:{n}"),
        }
    }

    /// No `restart:` key in the compose file.
    pub fn is_default(self) -> bool {
        self == Self::Unset
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Service {
    /// `[a-z0-9][a-z0-9_-]{0,31}`.
    pub name: String,
    pub image: ImageRef,
    pub entrypoint: Option<Vec<String>>,
    pub command: Option<Vec<String>>,
    /// Values may be secrets: root-only environment file, never argv or a unit.
    pub env: BTreeMap<String, String>,
    /// `env_file`s relative to the home, read by Podman as the user.
    pub env_files: Vec<PathBuf>,
    pub mounts: Vec<Mount>,
    pub tmpfs: Vec<String>,
    pub depends_on: Vec<Dependency>,
    pub health: Option<Health>,
    pub restart: Restart,
    pub user: Option<String>,
    pub working_dir: Option<String>,
    pub hostname: Option<String>,
    pub cap_add: Vec<String>,
    pub cap_drop: Vec<String>,
    pub init: bool,
    pub read_only: bool,
    pub no_new_privileges: bool,
    pub stop_signal: Option<String>,
    pub stop_grace_secs: Option<u32>,
    /// `MemoryMax`/`CPUQuota`/`TasksMax` of the service's unit (inside the subscription slice).
    pub limits: Limits,
    /// Devices, seccomp, unmasked paths, ulimits (checked against the stack's tier).
    #[serde(default)]
    pub security: Security,
}

impl fmt::Debug for Service {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Service")
            .field("name", &self.name)
            .field("image", &self.image)
            .field("env_keys", &self.env.keys().collect::<Vec<_>>())
            .field("mounts", &self.mounts)
            .field("depends_on", &self.depends_on)
            .finish_non_exhaustive()
    }
}

// --- names ------------------------------------------------------------------------------------

pub fn valid_stack_name(n: &str) -> bool {
    let mut chars = n.chars();
    n.len() <= 32
        && chars
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

pub fn valid_service_name(n: &str) -> bool {
    container::valid_volume_name(n)
}

/// A host name label list (`db`, `nook-api`, `api.internal`).
pub fn valid_hostname(n: &str) -> bool {
    n.len() <= 253
        && !n.is_empty()
        && n.split('.').all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        })
}

/// `name`, `uid`, `name:group`, `uid:gid`.
pub fn valid_user_spec(u: &str) -> bool {
    u.len() <= 64
        && u.split(':').count() <= 2
        && u.split(':').all(|p| {
            !p.is_empty()
                && !p.starts_with('-')
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
        })
}

pub fn valid_signal(s: &str) -> bool {
    s.len() <= 16
        && (s.chars().all(|c| c.is_ascii_digit())
            || (s.starts_with("SIG")
                && s[3..]
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '+')))
}

/// `NAME` (letters, digits, `_`; not starting with a digit).
pub fn valid_env_key(k: &str) -> bool {
    let mut chars = k.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && k.len() <= 128
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Environment names a service cannot set: the unit's environment carries them to Podman.
pub fn reserved_env(k: &str) -> bool {
    !container::valid_env_name(k) || k == "HOME"
}

/// Units and containers of a stack.
pub fn pod_unit(id: i64) -> String {
    format!("metrial-stack-{id}.service")
}

pub fn service_unit(id: i64, service: &str) -> String {
    format!("metrial-stack-{id}.{service}.service")
}

pub fn build_unit(id: i64) -> String {
    format!("metrial-stackbuild-{id}.service")
}

pub fn pull_unit(id: i64) -> String {
    format!("metrial-stackpull-{id}.service")
}

pub fn pod_name(id: i64) -> String {
    format!("metrial-stack-{id}")
}

pub fn container_name(id: i64, service: &str) -> String {
    format!("s{id}-{service}")
}

/// The tag of an image a service builds (in the user's own storage).
pub fn built_image(id: i64, service: &str) -> String {
    format!("localhost/metrial-s{id}-{service}:latest")
}

/// Where a stack keeps its files under the home: `stacks/<name>` (named volumes in
/// `stacks/<name>/volumes/<volume>`, the project folder of a pasted compose file).
pub fn stack_dir(name: &str) -> PathBuf {
    Path::new("stacks").join(name)
}

// --- validation -------------------------------------------------------------------------------

fn bad(what: &str, value: &str) -> io::Error {
    invalid(what, value)
}

fn rel_ok(p: &Path) -> bool {
    valid_relative(p)
}

fn arg_ok(a: &str) -> bool {
    a.len() <= MAX_ARG_LEN && !a.contains('\0')
}

impl Service {
    /// The lowest tier this service needs.
    pub fn tier(&self) -> Tier {
        self.security.required(&self.cap_add)
    }

    fn validate(
        &self,
        before: &BTreeSet<&str>,
        health: &BTreeMap<&str, bool>,
        builders: &BTreeSet<&str>,
        stack_tier: Tier,
        rootful: bool,
    ) -> io::Result<()> {
        let n = &self.name;
        if !valid_service_name(n) {
            return Err(bad("service name", n));
        }
        match &self.image {
            ImageRef::Pull { reference } => {
                if image::normalize(reference)? != *reference {
                    return Err(bad("image", "not normalized"));
                }
            }
            ImageRef::Build {
                context,
                dockerfile,
                args,
                target,
            } => {
                if !rel_ok(context) {
                    return Err(bad("build context", &context.to_string_lossy()));
                }
                if !rel_ok(dockerfile) {
                    return Err(bad("Dockerfile", &dockerfile.to_string_lossy()));
                }
                if args.len() > MAX_ENV_VARS
                    || args.iter().any(|(k, v)| {
                        !valid_env_key(k) || reserved_env(k) || !arg_ok(v) || v.contains('\n')
                    })
                {
                    return Err(bad("build args of", n));
                }
                if target.as_deref().is_some_and(|t| !valid_hostname(t)) {
                    return Err(bad("build target of", n));
                }
            }
            ImageRef::Local { service } => {
                if !builders.contains(service.as_str()) || service == n {
                    return Err(bad("image of", n));
                }
            }
        }
        for list in [&self.entrypoint, &self.command].into_iter().flatten() {
            if list.len() > MAX_ARGS || !list.iter().all(|a| arg_ok(a)) {
                return Err(bad("command of", n));
            }
        }
        if self.env.len() > MAX_ENV_VARS {
            return Err(bad("environment of", n));
        }
        let mut bytes = 0;
        for (k, v) in &self.env {
            if !valid_env_key(k) || reserved_env(k) || v.contains('\0') {
                return Err(bad("environment variable name", k));
            }
            bytes += k.len() + v.len();
        }
        if bytes > MAX_ENV_BYTES {
            return Err(bad("environment of", n));
        }
        if self.env_files.len() > 10 || !self.env_files.iter().all(|p| rel_ok(p)) {
            return Err(bad("env_file of", n));
        }
        if self.mounts.len() > MAX_MOUNTS || self.tmpfs.len() > 10 {
            return Err(bad("volumes of", n));
        }
        let mut targets = BTreeSet::new();
        for m in &self.mounts {
            if !rel_ok(&m.source) {
                return Err(bad("volume source", &m.source.to_string_lossy()));
            }
            if !valid_target(&m.target) || !targets.insert(m.target.as_str()) {
                return Err(bad("volume target", &m.target));
            }
        }
        for t in &self.tmpfs {
            if !valid_target(t) || !targets.insert(t.as_str()) {
                return Err(bad("tmpfs target", t));
            }
        }
        for d in &self.depends_on {
            if !before.contains(d.service.as_str()) {
                return Err(bad("depends_on of", n));
            }
            if d.healthy && health.get(d.service.as_str()) != Some(&true) {
                return Err(bad("depends_on (no healthcheck) of", n));
            }
        }
        if let Some(h) = &self.health {
            let ok = match &h.test {
                HealthTest::Exec(a) => {
                    !a.is_empty() && a.len() <= MAX_ARGS && a.iter().all(|x| arg_ok(x))
                }
                HealthTest::Shell(s) => !s.trim().is_empty() && arg_ok(s),
            };
            if !ok
                || !(1..=3600).contains(&h.interval_secs)
                || !(1..=3600).contains(&h.timeout_secs)
                || !(1..=1000).contains(&h.retries)
                || h.start_period_secs > 86_400
            {
                return Err(bad("healthcheck of", n));
            }
        }
        if self.user.as_deref().is_some_and(|u| !valid_user_spec(u)) {
            return Err(bad("user of", n));
        }
        if self
            .working_dir
            .as_deref()
            .is_some_and(|w| !valid_target(w))
        {
            return Err(bad("working_dir of", n));
        }
        if self.hostname.as_deref().is_some_and(|h| !valid_hostname(h)) {
            return Err(bad("hostname of", n));
        }
        if self.cap_add.len() > 40 {
            return Err(bad("cap_add of", n));
        }
        self.security.validate(stack_tier, &self.cap_add, rootful)?;
        if let Some(c) = self.cap_drop.iter().find(|c| {
            c.as_str() != "ALL" && !c.chars().all(|x| x.is_ascii_uppercase() || x == '_')
                || c.is_empty()
                || c.len() > 32
        }) {
            return Err(bad("cap_drop", c));
        }
        if self
            .stop_signal
            .as_deref()
            .is_some_and(|s| !valid_signal(s))
        {
            return Err(bad("stop_signal of", n));
        }
        if self.stop_grace_secs.is_some_and(|s| s > 3600) {
            return Err(bad("stop_grace_period of", n));
        }
        self.limits.validate()
    }
}

impl StackWire {
    /// Every rule that needs no account or home (the helper re-checks the paths with the guard).
    pub fn validate(&self) -> io::Result<()> {
        if self.id <= 0 {
            return Err(bad("stack id", &self.id.to_string()));
        }
        if !valid_stack_name(&self.name) {
            return Err(bad("stack name", &self.name));
        }
        if !valid_domain(&self.main) {
            return Err(bad("domain", &self.main));
        }
        if !valid_sys_user(&self.user) {
            return Err(bad("user", &self.user));
        }
        if self.services.is_empty() || self.services.len() > MAX_SERVICES {
            return Err(bad("services", "1 to 30 services"));
        }
        let health: BTreeMap<&str, bool> = self
            .services
            .iter()
            .map(|s| (s.name.as_str(), s.health.is_some()))
            .collect();
        let builders: BTreeSet<&str> = self
            .services
            .iter()
            .filter(|s| matches!(s.image, ImageRef::Build { .. }))
            .map(|s| s.name.as_str())
            .collect();
        if self.rootful && self.tier != Tier::Trusted {
            return Err(bad("rootful", "needs the trusted tier"));
        }
        let mut before = BTreeSet::new();
        for s in &self.services {
            if before.contains(s.name.as_str()) {
                return Err(bad("service name (twice)", &s.name));
            }
            s.validate(&before, &health, &builders, self.tier, self.rootful)?;
            before.insert(s.name.as_str());
        }
        if self.folders.len() > MAX_MOUNTS || !self.folders.iter().all(|f| rel_ok(f)) {
            return Err(bad("volume folders", ""));
        }
        if self.publish.len() > MAX_PUBLISH {
            return Err(bad("routes", "too many"));
        }
        let mut ports = BTreeSet::new();
        for p in &self.publish {
            if p.host_port < 1024 || p.container_port == 0 || !ports.insert(p.host_port) {
                return Err(bad("route port", &p.host_port.to_string()));
            }
        }
        if self.hosts.len() > 100 {
            return Err(bad("hosts", "too many"));
        }
        for h in &self.hosts {
            if !valid_hostname(&h.name) || h.ip.parse::<IpAddr>().is_err() {
                return Err(bad("host entry", &h.name));
            }
        }
        Ok(())
    }

    pub fn service(&self, name: &str) -> Option<&Service> {
        self.services.iter().find(|s| s.name == name)
    }

    /// The tier the services need (rootful needs `trusted`).
    pub fn required_tier(&self) -> Tier {
        let t = self
            .services
            .iter()
            .map(Service::tier)
            .max()
            .unwrap_or_default();
        if self.rootful { Tier::Trusted } else { t }
    }

    /// Some service runs with metrial's seccomp profile.
    pub fn uses_extended_seccomp(&self) -> bool {
        self.services
            .iter()
            .any(|s| s.security.seccomp == tier::Seccomp::Extended)
    }
}
