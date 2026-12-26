//! The `container` runtime: rootless Podman as the subscription user, as systemd units in the
//! user's slice. Three units per site and user:
//!
//! - `metrial-podman-<user>.service` (one per user, oneshot + `RemainAfterExit`): starts the
//!   user's Podman pause process, which holds the rootless user namespace, and owns the runtime
//!   folder `/run/metrial-containers/<user>`. Without it the namespace would live in whichever
//!   unit ran Podman first and die with it, and every later Podman call of that user would fail.
//! - `metrial-build-<domain>.service` (oneshot): builds the site's image from a Dockerfile
//!   (`podman build`, build args from the site's environment) or pulls the image reference. It
//!   runs while the old container still serves, so a deploy only costs the restart.
//! - `metrial-app-<domain>.service` (same name as a node app, so status, start/stop and journal
//!   reads are shared): `podman run --rm` in the foreground with `--cgroups=disabled`, so the
//!   container's processes stay in this unit's cgroup: the slice limits and the optional
//!   per-site `MemoryMax` apply, `systemctl show` reports its memory, `Restart=on-failure`
//!   restarts it and the attached output goes to the unit's journal (`--log-driver=none`: no
//!   second copy in the storage; not `passthrough`, which hands the container the journal socket
//!   as stdout/stderr, so images that log to `/dev/stderr` such as nginx fail to open it).
//!
//! Storage (images, layers, containers) lives outside the home in
//! `<METRIAL_CONTAINERS_DIR>/<user>/storage`, so backups of the home stay small; volumes are
//! folders under the home, so backups include them. Root inside the container is the
//! subscription user outside (rootless user namespace); other container uids map to the
//! user's subordinate id block (`subid`). Never rootful, never a Docker socket.

pub mod image;
pub mod network;
mod subid;
pub mod tier;

use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::{Component, Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::{
    exec,
    runtime::{self, AppSpec, env_file_name, unit_name, valid_workdir},
    systemd::{Limits, SystemdConfig, exec_quote, slice_name, write_file},
    validate::{invalid, valid_domain, valid_sys_user},
};

/// Runtime folders live under `/run/<RUN_BASE>/<user>` (systemd `RuntimeDirectory=`).
pub(crate) const RUN_BASE: &str = "metrial-containers";
const MAX_VOLUMES: usize = 20;
/// Lines of the build journal returned when a build fails.
const BUILD_TAIL: usize = 40;
/// Environment names a site cannot set: Podman would read them itself.
const RESERVED_PREFIXES: [&str; 7] = [
    "CONTAINERS_",
    "CONTAINER_",
    "PODMAN_",
    "BUILDAH_",
    "XDG_",
    "DBUS_",
    "STORAGE_",
];
const RESERVED_NAMES: [&str; 4] = ["PATH", "TMPDIR", "REGISTRY_AUTH_FILE", "NOTIFY_SOCKET"];
/// Container paths a volume may not cover.
pub(crate) const RESERVED_TARGETS: [&str; 4] = ["/proc", "/sys", "/dev", "/run/secrets"];

/// Server-side settings (the helper's environment).
#[derive(Clone, Debug)]
pub struct ContainerConfig {
    /// `METRIAL_CONTAINERS=1`: Podman is installed (`install.sh --containers`).
    pub enabled: bool,
    /// `METRIAL_CONTAINERS_DIR`: per-user storage (`/var/lib/metrial/containers`).
    pub storage_dir: PathBuf,
    /// `METRIAL_PODMAN`: the Podman binary.
    pub podman: String,
    /// The rootless network backend (`METRIAL_CONTAINER_NETWORK`, see [`network`]).
    pub network: network::Backend,
    /// Podman's `build` takes no backend names (see [`network::old_podman`]).
    pub old_podman: bool,
    /// systemd applies its seccomp options without `NoNewPrivileges` (see
    /// [`seccomp_without_nnp`]).
    pub unit_seccomp: bool,
}

/// First systemd (of those the installer supports) whose seccomp options do not imply
/// `NoNewPrivileges` for a unit with `User=`: Ubuntu 24.04. Debian 12 has 252, where they do.
const SECCOMP_WITHOUT_NNP: u32 = 255;

/// Whether this systemd (`systemctl --version`) can filter system calls of a unit that needs the
/// setuid `newuidmap`. Without systemd (dev mode) the units are only rendered: yes.
fn seccomp_without_nnp(version: &str) -> bool {
    version
        .strip_prefix("systemd ")
        .and_then(|v| v.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|v| v.parse::<u32>().ok())
        .is_none_or(|v| v >= SECCOMP_WITHOUT_NNP)
}

fn unit_seccomp() -> bool {
    static CELL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CELL.get_or_init(|| {
        std::process::Command::new("systemctl")
            .arg("--version")
            .output()
            .map_or(true, |o| {
                seccomp_without_nnp(&String::from_utf8_lossy(&o.stdout))
            })
    })
}

impl ContainerConfig {
    pub fn from_env() -> Self {
        let var = |key: &str, default: &str| std::env::var(key).unwrap_or_else(|_| default.into());
        let system = std::env::var("METRIAL_SYSTEM").is_ok_and(|v| v == "1");
        let storage_dir = PathBuf::from(var(
            "METRIAL_CONTAINERS_DIR",
            if system {
                "/var/lib/metrial/containers"
            } else {
                "var/containers"
            },
        ));
        let podman = var("METRIAL_PODMAN", "/usr/bin/podman");
        Self {
            enabled: std::env::var("METRIAL_CONTAINERS").is_ok_and(|v| v == "1"),
            // Units name it, so it must be absolute (the dev default is relative).
            storage_dir: std::path::absolute(&storage_dir).unwrap_or(storage_dir),
            network: network::from_env(&podman).backend,
            old_podman: network::old_podman(&podman),
            podman,
            unit_seccomp: unit_seccomp(),
        }
    }

    /// ` --network ...` of a rootless `podman build`.
    pub(crate) fn build_network_flag(&self) -> String {
        if self.old_podman {
            " --network private".into()
        } else {
            self.network.flag()
        }
    }

    pub(crate) fn user_dir(&self, user: &str) -> PathBuf {
        self.storage_dir.join(user)
    }
}

/// Where the image comes from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Source {
    /// `podman build -f <home>/<context>/<dockerfile> <home>/<context>`. The context is any
    /// folder of the home; the caller decides it (by default the site's document root, where
    /// per-site git deploy puts the live release).
    Build {
        context: PathBuf,
        dockerfile: PathBuf,
    },
    /// A registry image (normalized by [`image::normalize`]).
    Image { reference: String },
}

/// A folder of the home mounted into the container.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Volume {
    /// `[a-z0-9][a-z0-9_-]{0,31}`, unique per site.
    pub name: String,
    /// Relative to the home (not the home itself).
    pub path: PathBuf,
    /// Absolute path inside the container.
    pub target: String,
}

#[derive(Clone)]
pub struct ContainerSpec {
    pub domain: String,
    pub user: String,
    pub home: PathBuf,
    /// Host port from the app pool (127.0.0.1 only).
    pub port: u16,
    /// Port the container listens on (`$PORT` inside).
    pub container_port: u16,
    pub source: Source,
    /// Values are secrets (root-only environment file, never argv or the unit).
    pub env: BTreeMap<String, String>,
    pub volumes: Vec<Volume>,
    /// Per-site limits (`MemoryMax`) on top of the slice.
    pub limits: Limits,
    /// Capabilities added on top of Podman's defaults (checked against `tier`).
    pub cap_add: Vec<String>,
    /// Devices, seccomp, unmasked paths (checked against `tier`).
    pub security: tier::Security,
    /// The subscription's container tier (the ceiling for `cap_add` and `security`).
    pub tier: tier::Tier,
    /// Memory cap and low priority of the build unit (the site's build memory).
    pub build_limits: Option<crate::hosting::git::BuildLimits>,
}

impl std::fmt::Debug for ContainerSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContainerSpec")
            .field("domain", &self.domain)
            .field("user", &self.user)
            .field("port", &self.port)
            .field("source", &self.source)
            .field("env_keys", &self.env.keys().collect::<Vec<_>>())
            .field("tier", &self.tier)
            .finish_non_exhaustive()
    }
}

pub fn holder_unit(user: &str) -> String {
    format!("metrial-podman-{user}.service")
}

pub fn build_unit(domain: &str) -> String {
    format!("metrial-build-{domain}.service")
}

fn container_name(domain: &str) -> String {
    format!("metrial-{domain}")
}

/// Tag of a built image (in the user's own storage).
fn built_image(domain: &str) -> String {
    format!("localhost/metrial-{domain}:latest")
}

/// `base` joined with a validated relative path, without `.` components.
pub(crate) fn under(base: &Path, rel: &Path) -> PathBuf {
    let mut out = base.to_path_buf();
    out.extend(
        rel.components()
            .filter(|c| matches!(c, Component::Normal(_))),
    );
    out
}

/// A relative path of plain `[A-Za-z0-9._-]` components (no `..`, not empty).
pub(crate) fn valid_relative(p: &Path) -> bool {
    valid_workdir(p)
        && p.components().any(|c| matches!(c, Component::Normal(_)))
        && p.to_string_lossy().len() <= 255
}

pub fn valid_volume_name(n: &str) -> bool {
    let mut chars = n.chars();
    n.len() <= 32
        && chars
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

/// Absolute container path of `[A-Za-z0-9/._-]`, no `..`, not `/` or a reserved tree.
pub fn valid_target(t: &str) -> bool {
    let p = Path::new(t);
    t.len() <= 255
        && t.starts_with('/')
        && t != "/"
        && !t.contains("//")
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c))
        && p.components()
            .all(|c| matches!(c, Component::RootDir | Component::Normal(_)))
        && !RESERVED_TARGETS
            .iter()
            .any(|r| t == *r || t.starts_with(&format!("{r}/")))
}

pub fn valid_env_name(k: &str) -> bool {
    !RESERVED_NAMES.contains(&k) && !RESERVED_PREFIXES.iter().any(|p| k.starts_with(p))
}

/// Absolute path made of `[A-Za-z0-9/._-]` without `..` (safe in a unit file unquoted).
pub(crate) fn safe_abs(p: &Path) -> io::Result<String> {
    let s = p.to_string_lossy().into_owned();
    if !p.is_absolute()
        || s.chars()
            .any(|c| !(c.is_ascii_alphanumeric() || "/._-".contains(c)))
        || s.split('/').any(|x| x == "..")
    {
        return Err(invalid("path", &s));
    }
    Ok(s)
}

impl ContainerSpec {
    /// The env-file view of the spec (shared format and rules with node apps).
    fn as_app(&self) -> AppSpec {
        AppSpec {
            domain: self.domain.clone(),
            process: None,
            user: self.user.clone(),
            home: self.home.clone(),
            workdir: ".".into(),
            command: "podman".into(),
            env: self.env.clone(),
            port: Some(self.port),
            limits: self.limits.clone(),
        }
    }

    pub fn validate(&self) -> io::Result<()> {
        if !valid_domain(&self.domain) {
            return Err(invalid("domain", &self.domain));
        }
        if !valid_sys_user(&self.user) {
            return Err(invalid("user", &self.user));
        }
        safe_abs(&self.home)?;
        // Environment names, sizes, port and limits: the node rules.
        runtime::render_env(&self.as_app())?;
        if let Some(k) = self.env.keys().find(|k| !valid_env_name(k)) {
            return Err(invalid("environment variable name", k));
        }
        if self.container_port == 0 {
            return Err(invalid("container port", "0"));
        }
        match &self.source {
            Source::Build {
                context,
                dockerfile,
            } => {
                if !valid_workdir(context) || context.to_string_lossy().len() > 255 {
                    return Err(invalid("build context", &context.to_string_lossy()));
                }
                if !valid_relative(dockerfile) {
                    return Err(invalid("Dockerfile path", &dockerfile.to_string_lossy()));
                }
            }
            Source::Image { reference } => {
                if image::normalize(reference)? != *reference {
                    return Err(invalid("image", "not normalized"));
                }
            }
        }
        if self.volumes.len() > MAX_VOLUMES {
            return Err(invalid("volumes", "too many"));
        }
        if self.cap_add.len() > 32 {
            return Err(invalid("cap_add", "too many"));
        }
        // Site containers are always rootless.
        self.security.validate(self.tier, &self.cap_add, false)?;
        let (mut names, mut targets) = (BTreeSet::new(), BTreeSet::new());
        for v in &self.volumes {
            if !valid_volume_name(&v.name) || !names.insert(v.name.as_str()) {
                return Err(invalid("volume name", &v.name));
            }
            if !valid_relative(&v.path) {
                return Err(invalid("volume folder", &v.path.to_string_lossy()));
            }
            if !valid_target(&v.target) || !targets.insert(v.target.as_str()) {
                return Err(invalid("volume target", &v.target));
            }
        }
        Ok(())
    }

    fn image(&self) -> String {
        match &self.source {
            Source::Build { .. } => built_image(&self.domain),
            Source::Image { reference } => reference.clone(),
        }
    }
}

/// `podman` and the global flags that pin the user's storage and runtime folder (the user's own
/// `containers.conf` cannot move them) and keep Podman away from systemd and D-Bus.
pub(crate) fn podman(cfg: &ContainerConfig, user: &str) -> io::Result<String> {
    let bin = safe_abs(Path::new(&cfg.podman))?;
    let dir = safe_abs(&cfg.user_dir(user))?;
    Ok(format!(
        "{bin} --root {dir}/storage --runroot /run/{RUN_BASE}/{user} --cgroup-manager=cgroupfs --events-backend=file"
    ))
}

/// Rootful storage of a `trusted` stack (`x-metrial: {rootful: true}`): root-owned, outside the
/// user's own storage folder (which the user controls).
pub(crate) fn rootful_dir(cfg: &ContainerConfig, user: &str) -> PathBuf {
    cfg.storage_dir.join("rootful").join(user)
}

/// `podman` for a rootful stack: its own storage and runtime folder per subscription.
pub(crate) fn podman_rootful(cfg: &ContainerConfig, user: &str) -> io::Result<String> {
    let bin = safe_abs(Path::new(&cfg.podman))?;
    let dir = safe_abs(&rootful_dir(cfg, user))?;
    Ok(format!(
        "{bin} --root {dir}/storage --runroot /run/{RUN_BASE}/rootful-{user} --cgroup-manager=cgroupfs --events-backend=file"
    ))
}

/// [Service] lines of a rootful unit: root in the subscription's slice, no sandbox (rootful
/// Podman manages networks, mounts and storage of its own). `trusted` only. `dir` is its
/// root-only storage folder: never the customer's home, whose `.config/containers` root's
/// Podman would obey. No `PrivateTmp=` either: it gives the unit a mount namespace of its own,
/// and the home paths `__stack-mounts` pins before the start (compose/stage.rs) would then never
/// reach Podman (systemd 257 runs even `ExecStartPre=+` inside it).
pub(crate) fn service_base_rootful(user: &str, dir: &Path) -> io::Result<String> {
    Ok(format!(
        "Slice={slice}
Environment=HOME={dir}
",
        slice = slice_name(user),
        dir = safe_abs(dir)?,
    ))
}

/// The rootful storage folder (`0700 root`).
pub(crate) fn prepare_rootful(cfg: &ContainerConfig, user: &str, system: bool) -> io::Result<()> {
    let dir = rootful_dir(cfg, user);
    if !system {
        return std::fs::create_dir_all(&dir);
    }
    for d in [cfg.storage_dir.join("rootful"), dir] {
        let d = safe_abs(&d)?;
        exec::run(
            "install",
            &["-d", "-m", "0700", "-o", "root", "-g", "root", &d],
        )?;
    }
    Ok(())
}

/// Shared [Service] lines: identity, slice, runtime folder, sandbox. No `NoNewPrivileges`
/// (rootless Podman needs the setuid `newuidmap`), no `PrivateDevices` (`/dev/net/tun` for
/// pasta), no `ProtectKernelTunables`/`ProtectControlGroups` (a container mounts its own
/// `/proc` and `/sys`, which the kernel refuses when they are partly covered) and no
/// `RestrictSUIDSGID` (image layers carry setuid files). The container itself runs in the
/// user's namespace, so it holds no more than the user does.
///
/// `ProtectKernelModules`, `LockPersonality` and `RestrictAddressFamilies` install seccomp filters.
/// On Debian 12 (systemd 252) that implies `NoNewPrivileges` for a unit with `User=` and
/// `newuidmap` fails, so there only the parts that work without a filter are set.
pub(crate) fn service_base(cfg: &ContainerConfig, user: &str, home: &Path) -> io::Result<String> {
    let home = safe_abs(home)?;
    let dir = safe_abs(&cfg.user_dir(user))?;
    let kernel = if cfg.unit_seccomp {
        "ProtectKernelModules=yes\n\
LockPersonality=yes\n\
RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6 AF_NETLINK\n"
    } else {
        "CapabilityBoundingSet=~CAP_SYS_MODULE\n\
InaccessiblePaths=-/usr/lib/modules\n"
    };
    Ok(format!(
        "User={user}\n\
Group={user}\n\
Slice={slice}\n\
Environment=XDG_RUNTIME_DIR=/run/{RUN_BASE}/{user} HOME={home}\n\
ProtectSystem=strict\n\
ReadWritePaths={home} {dir} /run/{RUN_BASE}/{user}\n\
BindPaths={home}\n\
PrivateTmp=yes\n\
ProtectHome=tmpfs\n\
{kernel}",
        slice = slice_name(user),
    ))
}

pub(crate) const HEADER: &str = "# Managed by metrial. Manual changes are overwritten.\n";

pub fn render_holder(cfg: &ContainerConfig, user: &str, home: &Path) -> io::Result<String> {
    if !valid_sys_user(user) {
        return Err(invalid("user", user));
    }
    let base = service_base(cfg, user, home)?.replace(&format!(" /run/{RUN_BASE}/{user}\n"), "\n");
    Ok(format!(
        "{HEADER}[Unit]\n\
Description=metrial rootless Podman of {user}\n\
\n\
[Service]\n\
Type=oneshot\n\
RemainAfterExit=yes\n\
{base}\
WorkingDirectory={dir}\n\
RuntimeDirectory={RUN_BASE}/{user}\n\
RuntimeDirectoryMode=0700\n\
ExecStart={podman} ps --quiet\n",
        dir = safe_abs(&cfg.user_dir(user))?,
        podman = podman(cfg, user)?,
    ))
}

pub fn render_build(
    cfg: &ContainerConfig,
    sd: &SystemdConfig,
    spec: &ContainerSpec,
) -> io::Result<String> {
    spec.validate()?;
    let p = podman(cfg, &spec.user)?;
    let run = match &spec.source {
        Source::Build {
            context,
            dockerfile,
        } => {
            let ctx = under(&spec.home, context);
            let mut cmd = format!(
                "{p} build --pull=missing --force-rm{} --tag {} --file {}",
                cfg.build_network_flag(),
                built_image(&spec.domain),
                exec_quote(&under(&ctx, dockerfile).to_string_lossy()),
            );
            for k in spec.env.keys() {
                cmd.push_str(&format!(" --build-arg {k}"));
            }
            cmd.push(' ');
            cmd.push_str(&exec_quote(&ctx.to_string_lossy()));
            cmd
        }
        Source::Image { reference } => format!("{p} pull {reference}"),
    };
    Ok(format!(
        "{HEADER}[Unit]\n\
Description=metrial container build {domain} ({user})\n\
BindsTo={holder}\n\
After={holder} network-online.target\n\
Wants=network-online.target\n\
\n\
[Service]\n\
Type=oneshot\n\
{base}\
WorkingDirectory={home}\n\
EnvironmentFile={env}\n\
ExecStart={run}\n\
ExecStartPost=-{p} image prune --force\n\
TimeoutStartSec=30min\n\
{limits}",
        limits = spec
            .build_limits
            .as_ref()
            .map(crate::hosting::git::unit::directives)
            .unwrap_or_default(),
        domain = spec.domain,
        user = spec.user,
        holder = holder_unit(&spec.user),
        base = service_base(cfg, &spec.user, &spec.home)?,
        home = safe_abs(&spec.home)?,
        env = env_path(sd, &spec.domain)?,
    ))
}

pub fn render_app(
    cfg: &ContainerConfig,
    sd: &SystemdConfig,
    spec: &ContainerSpec,
) -> io::Result<String> {
    spec.validate()?;
    let p = podman(cfg, &spec.user)?;
    let name = container_name(&spec.domain);
    let pull = match spec.source {
        Source::Build { .. } => "never",
        Source::Image { .. } => "missing",
    };
    let mut run = format!(
        "{p} run --rm --replace --name {name} --cgroups=disabled --log-driver=none --pull={pull}{net} --publish 127.0.0.1:{}:{} --env PORT={}",
        spec.port,
        spec.container_port,
        spec.container_port,
        net = cfg.network.flag(),
    );
    for k in spec.env.keys() {
        run.push_str(&format!(" --env {k}"));
    }
    for c in &spec.cap_add {
        run.push_str(&format!(" --cap-add {c}"));
    }
    run.push_str(&spec.security.flags(&tier::seccomp_arg(cfg)?));
    let mut mkdir = String::new();
    for v in &spec.volumes {
        let src = under(&spec.home, &v.path);
        let src = src.to_string_lossy();
        run.push_str(&format!(
            " --volume {}",
            exec_quote(&format!("{src}:{}", v.target))
        ));
        mkdir.push(' ');
        mkdir.push_str(&exec_quote(&src));
    }
    run.push(' ');
    run.push_str(&spec.image());
    let pre = if mkdir.is_empty() {
        String::new()
    } else {
        format!("ExecStartPre=/bin/mkdir -p{mkdir}\n")
    };
    Ok(format!(
        "{HEADER}[Unit]\n\
Description=metrial container app {domain} ({user})\n\
BindsTo={holder}\n\
After={holder} network-online.target\n\
Wants=network-online.target\n\
StartLimitIntervalSec=60\n\
StartLimitBurst=10\n\
\n\
[Service]\n\
Type=simple\n\
{base}\
WorkingDirectory={home}\n\
EnvironmentFile={env}\n\
{pre}\
ExecStart={run}\n\
ExecStopPost=-{p} rm --force --ignore {name}\n\
Restart=on-failure\n\
RestartSec=2s\n\
TimeoutStartSec=10min\n\
TimeoutStopSec=20s\n\
KillMode=mixed\n\
{limits}{ulimits}\n\
[Install]\n\
WantedBy=multi-user.target\n",
        domain = spec.domain,
        user = spec.user,
        holder = holder_unit(&spec.user),
        base = service_base(cfg, &spec.user, &spec.home)?,
        home = safe_abs(&spec.home)?,
        env = env_path(sd, &spec.domain)?,
        limits = spec.limits.directives(),
        ulimits = spec.security.unit_limits(),
    ))
}

fn env_path(sd: &SystemdConfig, domain: &str) -> io::Result<String> {
    let p = sd.env_dir.join(env_file_name(&runtime::main_id(domain)));
    let s = p.to_string_lossy().into_owned();
    if s.contains(char::is_whitespace) || s.contains('%') {
        return Err(invalid("environment file path", &s));
    }
    Ok(s)
}

/// What [`install`] did.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstallReport {
    /// Set when the build (or pull) failed: the last lines of its journal. The units are
    /// written; a running container keeps its old image.
    pub build_failed: Option<Vec<String>>,
    /// What the capped build unit used.
    #[serde(default)]
    pub build: Option<crate::hosting::git::BuildStats>,
}

/// The user's storage folder (0700, owned by the user) and subordinate id block.
pub(crate) fn prepare_user(cfg: &ContainerConfig, user: &str, system: bool) -> io::Result<()> {
    let dir = cfg.user_dir(user);
    if !system {
        return std::fs::create_dir_all(&dir);
    }
    safe_abs(&dir)?;
    subid::ensure(Path::new("/etc"), user)?;
    let base = cfg.storage_dir.to_string_lossy().into_owned();
    exec::run(
        "install",
        &["-d", "-m", "0711", "-o", "root", "-g", "root", &base],
    )?;
    let d = dir.to_string_lossy().into_owned();
    if std::fs::symlink_metadata(&dir).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(io::Error::other(format!("{d} is a symlink")));
    }
    exec::run("install", &["-d", "-m", "0700", "-o", user, "-g", user, &d])
}

/// Writes the user's holder unit, the site's environment file, build and app units, enables the
/// app for boot; with `build` builds (or pulls) the image, with `start` (re)starts the app.
/// A failed build is reported, not an error, and the app is then not restarted.
pub fn install(
    cfg: &ContainerConfig,
    sd: &SystemdConfig,
    system: bool,
    spec: &ContainerSpec,
    build: bool,
    start: bool,
) -> io::Result<InstallReport> {
    if !cfg.enabled {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "containers are not enabled on this server (run the installer again with --containers)",
        ));
    }
    spec.validate()?;
    let app = render_app(cfg, sd, spec)?;
    let builder = render_build(cfg, sd, spec)?;
    let holder = render_holder(cfg, &spec.user, &spec.home)?;
    let env = runtime::render_env(&spec.as_app())?;
    prepare_user(cfg, &spec.user, system)?;
    if spec.security.seccomp == tier::Seccomp::Extended {
        tier::ensure_seccomp(cfg)?;
    }
    if !sd.unit_path(&slice_name(&spec.user)).exists() {
        sd.ensure_slice(&spec.user, &Limits::default())?;
    }
    // A unit under the name an older version gave this site holds the port and keeps serving
    // until the new one can start: nothing replaces it while the image may still fail to build.
    let former = runtime::former_unit(sd, &spec.domain, None, &spec.user);
    write_file(
        &sd.env_dir
            .join(env_file_name(&runtime::main_id(&spec.domain))),
        &env,
        0o600,
    )?;
    sd.write_unit(&holder_unit(&spec.user), &holder)?;
    sd.write_unit(&build_unit(&spec.domain), &builder)?;
    let name = unit_name(&spec.domain);
    let write_app = || {
        sd.write_unit(&name, &app)?;
        sd.daemon_reload()?;
        sd.ctl(&["enable", &name])
    };
    match former {
        None => write_app()?,
        Some(_) => sd.daemon_reload()?,
    }
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let mut report = InstallReport::default();
    if build {
        let started = sd.ctl(&["start", &build_unit(&spec.domain)]);
        if let Some(limits) = spec.build_limits.as_ref().filter(|_| sd.enabled) {
            let (result, peak) =
                crate::hosting::git::unit::result_of(sd, &build_unit(&spec.domain));
            report.build = Some(crate::hosting::git::BuildStats {
                unit: build_unit(&spec.domain),
                peak_mb: peak.map_or(0, crate::hosting::git::unit::to_mb),
                cap_mb: limits.memory_mb,
                oom: result.as_deref() == Some("oom-kill"),
            });
        }
        if let Err(e) = started {
            let mut tail = build_tail(sd, &spec.domain, since).unwrap_or_default();
            if tail.is_empty() {
                tail.push(e.to_string());
            }
            if let Some(stats) = report.build.as_ref().filter(|s| s.oom) {
                tail.push(stats.oom_message());
            }
            let _ = sd.ctl(&["reset-failed", &build_unit(&spec.domain)]);
            report.build_failed = Some(tail);
            return Ok(report);
        }
    }
    match former {
        Some(old) => {
            write_app()?;
            runtime::replace_former(sd, &old, &runtime::main_id(&spec.domain), start)?;
        }
        None if start => sd.ctl(&["restart", &name])?,
        None => {}
    }
    Ok(report)
}

/// Removes the site's build unit (the app unit and environment file go with
/// [`runtime::remove`]). Missing pieces are fine.
pub fn remove_build(sd: &SystemdConfig, domain: &str) -> io::Result<()> {
    if !valid_domain(domain) {
        return Err(invalid("domain", domain));
    }
    let name = build_unit(domain);
    if sd.unit_path(&name).exists() {
        let _ = sd.ctl(&["stop", &name]);
        if sd.remove_unit(&name)? {
            sd.daemon_reload()?;
        }
        let _ = sd.ctl(&["reset-failed", &name]);
    }
    Ok(())
}

/// Stops the user's holder (and with it every container app of the user), removes its unit and
/// the user's image storage. For subscription removal; idempotent.
pub fn purge(cfg: &ContainerConfig, sd: &SystemdConfig, user: &str) -> io::Result<()> {
    if !valid_sys_user(user) {
        return Err(invalid("user", user));
    }
    let name = holder_unit(user);
    if sd.unit_path(&name).exists() {
        let _ = sd.ctl(&["stop", &name]);
        if sd.remove_unit(&name)? {
            sd.daemon_reload()?;
        }
        let _ = sd.ctl(&["reset-failed", &name]);
    }
    remove_exactly(
        &cfg.storage_dir.join("rootful"),
        &rootful_dir(cfg, user),
        user,
    )?;
    remove_exactly(&cfg.storage_dir, &cfg.user_dir(user), user)
}

/// Removes `dir`, which must be exactly `<base>/<user>` once resolved (a symlink is unlinked).
fn remove_exactly(base: &Path, dir: &Path, user: &str) -> io::Result<()> {
    match std::fs::symlink_metadata(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
        Ok(m) if m.file_type().is_symlink() => std::fs::remove_file(dir),
        Ok(_) => {
            // Exactly <base>/<user>, resolved: never wider.
            let root = std::fs::canonicalize(base)?;
            let real = std::fs::canonicalize(dir)?;
            if real.parent() != Some(root.as_path()) || real.file_name() != Some(user.as_ref()) {
                return Err(io::Error::other(format!(
                    "refusing to delete {}",
                    real.display()
                )));
            }
            std::fs::remove_dir_all(real)
        }
    }
}

/// The last `lines` of the build and app journals (one stream, oldest first). Empty in dev mode.
pub fn logs(sd: &SystemdConfig, domain: &str, user: &str, lines: usize) -> io::Result<Vec<String>> {
    if !valid_domain(domain) {
        return Err(invalid("domain", domain));
    }
    let n = lines.clamp(1, 1000).to_string();
    let app = runtime::live_unit(sd, domain, None, user)?;
    let build = build_unit(domain);
    let args = [
        "-u",
        &build,
        "-u",
        &app,
        "-n",
        &n,
        "--no-pager",
        "-o",
        "short-iso",
    ];
    let out = sd.journal_output(&args)?;
    Ok(out.map_or_else(Vec::new, |o| {
        o.lines()
            .filter(|l| !l.starts_with("-- "))
            .map(String::from)
            .collect()
    }))
}

/// The last lines of this build's journal (since `since`, unix seconds).
fn build_tail(sd: &SystemdConfig, domain: &str, since: u64) -> io::Result<Vec<String>> {
    let (unit, n, since) = (
        build_unit(domain),
        BUILD_TAIL.to_string(),
        format!("@{since}"),
    );
    let out = sd.journal_output(&[
        "-u",
        &unit,
        "--since",
        &since,
        "-n",
        &n,
        "--no-pager",
        "-o",
        "cat",
    ])?;
    Ok(out.map_or_else(Vec::new, |o| {
        o.lines()
            .filter(|l| !l.starts_with("-- "))
            .map(String::from)
            .collect()
    }))
}

/// Doctor checks: only when containers are enabled.
pub fn doctor_checks(system: bool) -> Vec<super::doctor::Check> {
    use super::doctor::Check;
    let cfg = ContainerConfig::from_env();
    if !cfg.enabled {
        return vec![
            Check::pass(
                "containers",
                "container runtime off (run the installer again with --containers to enable it)",
            )
            .key("containers.off"),
        ];
    }
    let mut out = Vec::new();
    match std::process::Command::new(&cfg.podman)
        .arg("--version")
        .output()
    {
        Ok(o) if o.status.success() => {
            let version = String::from_utf8_lossy(&o.stdout).trim().to_string();
            out.push(
                Check::pass("containers.podman", version.clone())
                    .key("containers.podman.ok")
                    .param("version", version),
            )
        }
        _ => out.push(
            Check::fail(
                "containers.podman",
                format!("{} not found", cfg.podman),
                "install Podman: run the installer again with --containers",
            )
            .key("containers.podman.missing")
            .param("podman", &cfg.podman),
        ),
    }
    let have = |p: &str| {
        ["/usr/bin", "/usr/sbin", "/bin", "/sbin"]
            .iter()
            .any(|d| Path::new(d).join(p).exists())
    };
    let missing: Vec<&str> = ["newuidmap", "newgidmap"]
        .into_iter()
        .filter(|t| !have(t))
        .collect();
    if missing.is_empty() {
        out.push(
            Check::pass("containers.uidmap", "newuidmap and newgidmap found")
                .key("containers.uidmap.ok"),
        );
    } else {
        out.push(
            Check::fail(
                "containers.uidmap",
                format!("missing {}", missing.join(", ")),
                "apt install uidmap",
            )
            .key("containers.uidmap.missing")
            .param("tools", missing.join(", ")),
        );
    }
    let net = network::from_env(&cfg.podman);
    let msg = format!("{} ({})", net.backend.as_str(), net.reason);
    out.push(if net.doubtful {
        Check::warn(
            "containers.network",
            msg,
            "apt install slirp4netns, or set METRIAL_CONTAINER_NETWORK=auto|pasta|slirp4netns in /etc/metrial/metrial.env",
        )
        .key("containers.network.doubtful")
        .param("backend", net.backend.as_str())
        .param("reason", &net.reason)
    } else {
        Check::pass("containers.network", msg)
            .key("containers.network.ok")
            .param("backend", net.backend.as_str())
            .param("reason", &net.reason)
    });
    let userns = std::fs::read_to_string("/proc/sys/user/max_user_namespaces")
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok());
    match userns {
        Some(n) if n > 0 => out.push(
            Check::pass(
                "containers.userns",
                format!("user namespaces allowed ({n})"),
            )
            .key("containers.userns.ok")
            .param("count", n),
        ),
        _ => out.push(
            Check::fail(
                "containers.userns",
                "user namespaces are disabled",
                "sysctl user.max_user_namespaces=15000",
            )
            .key("containers.userns.disabled"),
        ),
    }
    // Ubuntu 24.04 confines unprivileged user namespaces with AppArmor unless a profile allows them.
    if std::fs::read_to_string("/proc/sys/kernel/apparmor_restrict_unprivileged_userns")
        .is_ok_and(|v| v.trim() == "1")
    {
        out.push(Check::warn(
            "containers.apparmor",
            "AppArmor restricts unprivileged user namespaces",
            "check that rootless Podman works (an AppArmor profile for podman, or sysctl kernel.apparmor_restrict_unprivileged_userns=0)",
        )
        .key("containers.apparmor.restricted"));
    }
    if system {
        match std::fs::metadata(&cfg.storage_dir) {
            Ok(m) if m.is_dir() => out.push(
                Check::pass("containers.storage", cfg.storage_dir.display().to_string())
                    .key("containers.storage.ok")
                    .param("path", cfg.storage_dir.display()),
            ),
            _ => out.push(
                Check::fail(
                    "containers.storage",
                    format!("{} is missing", cfg.storage_dir.display()),
                    "run the installer again with --containers",
                )
                .key("containers.storage.missing")
                .param("path", cfg.storage_dir.display()),
            ),
        }
    }
    out
}

#[cfg(test)]
mod tests;
