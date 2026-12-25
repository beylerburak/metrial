//! Settings of the `container` runtime (`site_containers`): where the image comes from, the
//! container port, volumes and the per-site memory limit. The environment, the host port and
//! the desired state are shared with node apps (`site_runtimes`). Server effects go through
//! `core.host().container_*` (helper area `containers`).

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgConnection;

use super::{Settings, blocking, host};
use crate::core::{Core, CoreError, CoreResult, slice::Owner};
use crate::hosting::container::{
    self as ct, ContainerConfig, InstallReport, Source, Volume, image,
    tier::{self, Device, Seccomp, Security, Tier, cap_tier},
    valid_target, valid_volume_name,
};
use crate::privsep::ops::containers::ContainerWire;

/// Empty context: the site's document root, where per-site git deploy puts the live release
/// (and files uploaded over SFTP otherwise).
pub const DEFAULT_CONTEXT: &str = "";
pub const DEFAULT_DOCKERFILE: &str = "Dockerfile";
pub const DEFAULT_PORT: i32 = 3000;

/// Podman is installed on this server (`METRIAL_CONTAINERS=1`).
pub fn available() -> bool {
    ContainerConfig::from_env().enabled
}

/// Stored (or default) container settings of a domain.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ContainerSettings {
    /// `build` (Dockerfile from the site's files) or `image` (registry).
    pub source: String,
    /// Normalized registry reference (source `image`), else empty.
    pub image: String,
    /// Build context relative to the subscription home; empty = the site's document root (the
    /// live release of its git deploy).
    pub context: String,
    /// Relative to the context.
    pub dockerfile: String,
    /// The port the app listens on inside the container (`$PORT`).
    pub container_port: i32,
    pub volumes: Vec<Volume>,
    /// Per-site memory limit in MiB on top of the subscription's limits.
    pub memory_mb: Option<i32>,
    /// Capabilities added on top of Podman's defaults (`NET_ADMIN`, `SYS_ADMIN`, ...).
    pub cap_add: Vec<String>,
    /// Host devices (`/dev/net/tun`, `/dev/fuse`; `HOST[:CONTAINER[:PERMS]]`).
    pub devices: Vec<String>,
    /// `/proc` and `/sys` unmasked (nested Podman, sandboxes that mount a fresh `/proc`).
    pub unmask: bool,
    /// The container tier these settings need (the subscription's tier must allow it).
    pub tier: Tier,
}

impl ContainerSettings {
    /// What the container may use beyond Podman's defaults. Mounting inside the container
    /// (`SYS_ADMIN`, FUSE) or unmasked paths get metrial's seccomp profile, so nested sandboxes
    /// work whatever the distribution's default profile allows.
    pub fn security(&self) -> Security {
        let devices: Vec<Device> = self
            .devices
            .iter()
            .filter_map(|d| Device::parse(d).ok())
            .collect();
        let nested = self.unmask
            || self.cap_add.iter().any(|c| c == "SYS_ADMIN")
            || devices.iter().any(|d| d.host == "/dev/fuse");
        Security {
            devices,
            seccomp: if nested {
                Seccomp::Extended
            } else {
                Seccomp::Default
            },
            unmask: self.unmask,
            ..Security::default()
        }
    }

    fn with_tier(mut self) -> Self {
        self.tier = self.security().required(&self.cap_add);
        self
    }
}

impl Default for ContainerSettings {
    fn default() -> Self {
        Self {
            source: "build".into(),
            image: String::new(),
            context: DEFAULT_CONTEXT.into(),
            dockerfile: DEFAULT_DOCKERFILE.into(),
            container_port: DEFAULT_PORT,
            volumes: Vec::new(),
            memory_mb: None,
            cap_add: Vec::new(),
            devices: Vec::new(),
            unmask: false,
            tier: Tier::Standard,
        }
    }
}

/// A volume in a change; `path` defaults to `volumes/<name>`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VolumeInput {
    pub name: String,
    #[serde(default)]
    pub path: Option<String>,
    pub target: String,
}

/// Fields left out stay as they are.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContainerChange {
    pub source: Option<String>,
    pub image: Option<String>,
    pub context: Option<String>,
    pub dockerfile: Option<String>,
    pub container_port: Option<i32>,
    /// Replaces all volumes.
    pub volumes: Option<Vec<VolumeInput>>,
    /// `null` clears the limit.
    #[serde(default, deserialize_with = "crate::core::some")]
    pub memory_mb: Option<Option<i32>>,
    /// Replaces all added capabilities.
    #[serde(default)]
    pub cap_add: Option<Vec<String>>,
    /// Replaces all devices.
    #[serde(default)]
    pub devices: Option<Vec<String>>,
    #[serde(default)]
    pub unmask: Option<bool>,
}

#[derive(sqlx::FromRow)]
struct Row {
    domain_id: i64,
    source: String,
    image: String,
    context: String,
    dockerfile: String,
    container_port: i32,
    volumes: Value,
    memory_mb: Option<i32>,
    cap_add: Value,
    devices: Value,
    unmask: bool,
}

impl From<Row> for ContainerSettings {
    fn from(r: Row) -> Self {
        Self {
            source: r.source,
            image: r.image,
            context: r.context,
            dockerfile: r.dockerfile,
            container_port: r.container_port,
            volumes: serde_json::from_value(r.volumes).unwrap_or_default(),
            memory_mb: r.memory_mb,
            cap_add: serde_json::from_value(r.cap_add).unwrap_or_default(),
            devices: serde_json::from_value(r.devices).unwrap_or_default(),
            unmask: r.unmask,
            tier: Tier::Standard,
        }
        .with_tier()
    }
}

macro_rules! select {
    () => {
        "SELECT domain_id, source, image, context, dockerfile, container_port, volumes, memory_mb,
                cap_add, devices, unmask
         FROM site_containers"
    };
}

pub(super) async fn load(
    conn: &mut PgConnection,
    domain_id: i64,
) -> CoreResult<Option<ContainerSettings>> {
    Ok(
        sqlx::query_as::<_, Row>(concat!(select!(), " WHERE domain_id = $1"))
            .bind(domain_id)
            .fetch_optional(conn)
            .await?
            .map(Into::into),
    )
}

pub(super) async fn load_many(
    conn: &mut PgConnection,
    ids: &[i64],
) -> CoreResult<HashMap<i64, ContainerSettings>> {
    Ok(
        sqlx::query_as::<_, Row>(concat!(select!(), " WHERE domain_id = ANY($1)"))
            .bind(ids)
            .fetch_all(conn)
            .await?
            .into_iter()
            .map(|r| (r.domain_id, r.into()))
            .collect(),
    )
}

pub(super) async fn save(
    conn: &mut PgConnection,
    domain_id: i64,
    s: &ContainerSettings,
) -> CoreResult<()> {
    let volumes =
        serde_json::to_value(&s.volumes).map_err(|e| CoreError::Internal(e.to_string()))?;
    sqlx::query(
        "INSERT INTO site_containers (domain_id, source, image, context, dockerfile,
                                      container_port, volumes, memory_mb, cap_add, devices, unmask)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
         ON CONFLICT (domain_id) DO UPDATE SET
             source = EXCLUDED.source, image = EXCLUDED.image, context = EXCLUDED.context,
             dockerfile = EXCLUDED.dockerfile, container_port = EXCLUDED.container_port,
             volumes = EXCLUDED.volumes, memory_mb = EXCLUDED.memory_mb,
             cap_add = EXCLUDED.cap_add, devices = EXCLUDED.devices, unmask = EXCLUDED.unmask,
             updated_at = now()",
    )
    .bind(domain_id)
    .bind(&s.source)
    .bind(&s.image)
    .bind(&s.context)
    .bind(&s.dockerfile)
    .bind(s.container_port)
    .bind(volumes)
    .bind(s.memory_mb)
    .bind(serde_json::json!(s.cap_add))
    .bind(serde_json::json!(s.devices))
    .bind(s.unmask)
    .execute(conn)
    .await?;
    Ok(())
}

/// A relative path under the home; `allow_home` accepts `.` (the home itself).
fn relative(raw: &str, what: &str, allow_home: bool) -> CoreResult<String> {
    let p = raw.trim().trim_matches('/');
    let p = if p.is_empty() { "." } else { p };
    let plain = host::valid_workdir(std::path::Path::new(p))
        && p.len() <= 255
        && (allow_home || p.split('/').any(|c| !c.is_empty() && c != "."));
    if !plain {
        return Err(CoreError::invalid(format!(
            "{what} must be a relative path of letters, digits, '.', '_' and '-'"
        )));
    }
    Ok(p.to_string())
}

fn volumes(given: Vec<VolumeInput>) -> CoreResult<Vec<Volume>> {
    if given.len() > 20 {
        return Err(CoreError::invalid("at most 20 volumes"));
    }
    let (mut names, mut targets) = (HashSet::new(), HashSet::new());
    given
        .into_iter()
        .map(|v| {
            let name = v.name.trim().to_lowercase();
            if !valid_volume_name(&name) {
                return Err(CoreError::invalid(format!(
                    "volume name {name:?}: lowercase letters, digits, '_' and '-' (max 32)"
                )));
            }
            if !names.insert(name.clone()) {
                return Err(CoreError::invalid(format!("volume {name} is given twice")));
            }
            let path = match v.path.as_deref().map(str::trim) {
                Some(p) if !p.is_empty() => relative(p, "volume folder", false)?,
                _ => format!("volumes/{name}"),
            };
            let target = v.target.trim().trim_end_matches('/').to_string();
            if !valid_target(&target) {
                return Err(CoreError::invalid(format!(
                    "volume {name}: the container path must be absolute (not /, /proc, /sys or /dev)"
                )));
            }
            if !targets.insert(target.clone()) {
                return Err(CoreError::invalid(format!("container path {target} is mounted twice")));
            }
            Ok(Volume {
                name,
                path: path.into(),
                target,
            })
        })
        .collect()
}

/// The new settings from the current ones and a change (no DB).
pub(super) fn apply(
    current: &ContainerSettings,
    ch: ContainerChange,
) -> CoreResult<ContainerSettings> {
    let source = ch
        .source
        .map(|s| s.trim().to_lowercase())
        .unwrap_or_else(|| current.source.clone());
    if source != "build" && source != "image" {
        return Err(CoreError::invalid(
            "container source must be build or image",
        ));
    }
    let image = match ch.image {
        Some(i) if i.trim().is_empty() => String::new(),
        Some(i) => image::normalize(&i).map_err(|_| {
            CoreError::invalid(
                "image must be a registry reference like nginx:1.27, ghcr.io/owner/app:1.0 or name@sha256:...",
            )
        })?,
        None => current.image.clone(),
    };
    if source == "image" && image.is_empty() {
        return Err(CoreError::invalid(
            "an image reference is needed for source image",
        ));
    }
    let context = match ch.context {
        Some(c) if c.trim().is_empty() => DEFAULT_CONTEXT.to_string(),
        Some(c) => relative(&c, "build context", true)?,
        None => current.context.clone(),
    };
    let dockerfile = match ch.dockerfile {
        Some(d) if d.trim().is_empty() => DEFAULT_DOCKERFILE.to_string(),
        Some(d) => relative(&d, "Dockerfile path", false)?,
        None => current.dockerfile.clone(),
    };
    let container_port = ch.container_port.unwrap_or(current.container_port);
    if !(1..=65535).contains(&container_port) {
        return Err(CoreError::invalid("container port must be 1-65535"));
    }
    let memory_mb = ch.memory_mb.unwrap_or(current.memory_mb);
    if memory_mb.is_some_and(|m| !(16..=1_048_576).contains(&m)) {
        return Err(CoreError::invalid("memory limit must be 16-1048576 MiB"));
    }
    Ok(ContainerSettings {
        source,
        image,
        context,
        dockerfile,
        container_port,
        volumes: match ch.volumes {
            Some(v) => volumes(v)?,
            None => current.volumes.clone(),
        },
        memory_mb,
        cap_add: match ch.cap_add {
            Some(c) => caps(c)?,
            None => current.cap_add.clone(),
        },
        devices: match ch.devices {
            Some(d) => devices(d)?,
            None => current.devices.clone(),
        },
        unmask: ch.unmask.unwrap_or(current.unmask),
        tier: Tier::Standard,
    }
    .with_tier())
}

/// Capability names, upper case without `CAP_`, each once.
fn caps(given: Vec<String>) -> CoreResult<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for c in given {
        let c = c.trim().to_ascii_uppercase();
        let c = c.strip_prefix("CAP_").unwrap_or(&c).to_string();
        if c.is_empty() {
            continue;
        }
        if cap_tier(&c).is_none() {
            return Err(CoreError::invalid(format!("{c} is not a capability")));
        }
        if !out.contains(&c) {
            out.push(c);
        }
    }
    if out.len() > 32 {
        return Err(CoreError::invalid("at most 32 capabilities"));
    }
    Ok(out)
}

/// Devices in `HOST:CONTAINER:PERMS` form, each once.
fn devices(given: Vec<String>) -> CoreResult<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for d in given {
        if d.trim().is_empty() {
            continue;
        }
        let d = Device::parse(&d).map_err(CoreError::invalid)?;
        let s = format!("{}:{}:{}", d.host, d.container, d.perms);
        if !out.contains(&s) {
            out.push(s);
        }
    }
    if out.len() > 16 {
        return Err(CoreError::invalid("at most 16 devices"));
    }
    Ok(out)
}

/// Refuses settings above the subscription's tier, naming what needs more.
pub(crate) fn check_tier(owner: &Owner, c: &ContainerSettings) -> CoreResult<()> {
    let ceiling = owner.tier();
    if c.tier <= ceiling {
        if c.tier == Tier::Trusted && !tier::trusted_enabled() {
            return Err(CoreError::conflict(TRUSTED_OFF));
        }
        return Ok(());
    }
    let mut what: Vec<String> = c
        .cap_add
        .iter()
        .filter(|x| cap_tier(x).is_some_and(|t| t > ceiling))
        .cloned()
        .collect();
    what.extend(
        c.devices
            .iter()
            .filter(|d| Device::parse(d).is_ok_and(|d| d.tier() > ceiling))
            .cloned(),
    );
    if c.unmask && ceiling < Tier::Extended {
        what.push("unmask".into());
    }
    Err(CoreError::invalid(format!(
        "{} needs the {} container tier (this subscription: {ceiling})",
        what.join(", "),
        c.tier
    )))
}

pub(crate) const TRUSTED_OFF: &str = "trusted containers are not enabled on this server: run the installer again with --trusted-containers (it sets METRIAL_CONTAINERS_TRUSTED=1)";

/// The helper's description of a container site. Invalid values answer `Invalid`.
/// `docroot` (relative to the home) is the build context when the settings leave it empty.
pub(super) fn spec(
    owner: &Owner,
    domain: &str,
    docroot: &str,
    s: &Settings,
    c: &ContainerSettings,
) -> CoreResult<ContainerWire> {
    let port = s.port.and_then(|p| u16::try_from(p).ok()).ok_or_else(|| {
        CoreError::Internal(format!("{domain}: container runtime without a port"))
    })?;
    let source = if c.source == "image" {
        Source::Image {
            reference: c.image.clone(),
        }
    } else {
        let context = if c.context.is_empty() {
            docroot
        } else {
            &c.context
        };
        Source::Build {
            context: context.into(),
            dockerfile: c.dockerfile.clone().into(),
        }
    };
    let own = s.env_map();
    if let Some(k) = own.keys().find(|k| !ct::valid_env_name(k)) {
        return Err(CoreError::invalid(format!(
            "variable {k} is reserved for the container runtime"
        )));
    }
    // The subscription's shared variables (minus names the runtime sets itself), then the
    // site's own: the same name in both, the site's wins.
    let mut env: BTreeMap<String, String> =
        crate::core::git::merge_app_env(&owner.shared_env, BTreeMap::new());
    env.retain(|k, _| ct::valid_env_name(k));
    env.extend(own);
    let wire = ContainerWire {
        main: owner.domain.clone(),
        domain: domain.to_string(),
        user: owner.sys_user.clone(),
        port,
        container_port: u16::try_from(c.container_port)
            .map_err(|_| CoreError::invalid("container port must be 1-65535"))?,
        source,
        env,
        volumes: c.volumes.clone(),
        memory_mb: c.memory_mb.map(|m| m as u64),
        cap_add: c.cap_add.clone(),
        security: c.security(),
        // What the settings need (at most the subscription's tier, checked below).
        tier: c.tier,
        // Set by `install` when it builds.
        build_memory_mb: None,
    };
    check_tier(owner, c)?;
    wire.validate()
        .map_err(|e| CoreError::invalid(e.to_string()))?;
    Ok(wire)
}

/// Writes the units (slice first); `build` builds or pulls the image, `start` (re)starts it.
/// A failed build is a `Conflict` carrying the build log's tail.
pub(super) async fn install(
    core: &Core,
    owner: &Owner,
    wire: ContainerWire,
    build: bool,
    start: bool,
) -> CoreResult<()> {
    if !available() {
        return Err(CoreError::conflict(
            "containers are not enabled on this server (run the installer again with --containers)",
        ));
    }
    crate::core::slice::ensure(core, owner).await?;
    let mut wire = wire;
    // An image build waits for a slot in the server-wide build queue and runs capped.
    let mut permit = None;
    let mut domain_id = None;
    if build && matches!(wire.source, ct::Source::Build { .. }) {
        let id: i64 = sqlx::query_scalar("SELECT id FROM domains WHERE name = $1")
            .bind(&wire.domain)
            .fetch_one(&core.db)
            .await?;
        let b = crate::core::builds::show(core, id).await?;
        wire.build_memory_mb = Some(b.effective_mb);
        let job = crate::core::builds::JobSpec {
            kind: "container",
            subscription_id: owner.id,
            domain_id: id,
            deployment_id: None,
            group: None,
            cgroup: Some(crate::hosting::git::unit::unit_cgroup(
                &wire.user,
                &ct::build_unit(&wire.domain),
            )),
            cap_mb: b.effective_mb,
            expected_mb: b.expected_mb,
        };
        permit = Some(crate::core::builds::acquire(core, job).await?);
        domain_id = Some(id);
    }
    let hosting = core.host();
    let report: InstallReport = blocking("installing the container failed", move || {
        hosting.container_install(wire, build, start)
    })
    .await?;
    drop(permit);
    if let (Some(id), Some(stats)) = (domain_id, &report.build)
        && let Err(e) = crate::core::builds::record(core, id, None, None, stats).await
    {
        eprintln!("container build of domain {id}: cannot record build stats: {e}");
    }
    match report.build_failed {
        None => Ok(()),
        Some(tail) => Err(CoreError::conflict(format!(
            "the container image could not be built or pulled:\n{}",
            tail.join("\n")
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch() -> ContainerChange {
        ContainerChange::default()
    }

    #[test]
    fn applies_and_normalizes() {
        let s = apply(
            &ContainerSettings::default(),
            ContainerChange {
                source: Some(" Image ".into()),
                image: Some("nginx:alpine".into()),
                container_port: Some(80),
                volumes: Some(vec![
                    VolumeInput {
                        name: "Data".into(),
                        path: None,
                        target: "/data/".into(),
                    },
                    VolumeInput {
                        name: "up".into(),
                        path: Some("/httpdocs/uploads/".into()),
                        target: "/app/uploads".into(),
                    },
                ]),
                memory_mb: Some(Some(512)),
                ..ch()
            },
        )
        .unwrap();
        assert_eq!(s.source, "image");
        assert_eq!(s.image, "docker.io/library/nginx:alpine");
        assert_eq!(s.container_port, 80);
        assert_eq!(s.volumes[0].path, std::path::PathBuf::from("volumes/data"));
        assert_eq!(s.volumes[0].target, "/data");
        assert_eq!(
            s.volumes[1].path,
            std::path::PathBuf::from("httpdocs/uploads")
        );
        assert_eq!(s.memory_mb, Some(512));
        let cleared = apply(
            &s,
            ContainerChange {
                memory_mb: Some(None),
                context: Some("/".into()),
                dockerfile: Some(" ".into()),
                ..ch()
            },
        )
        .unwrap();
        assert_eq!(cleared.memory_mb, None);
        assert_eq!(cleared.context, ".");
        assert_eq!(cleared.dockerfile, "Dockerfile");
        assert_eq!(cleared.volumes.len(), 2, "kept");
    }

    #[test]
    fn empty_context_builds_the_docroot_with_shared_env() {
        use crate::hosting::domains::SiteOptions;
        let owner = Owner {
            id: 1,
            domain: "a.test".into(),
            sys_user: "m1".into(),
            status: "active".into(),
            cpu_percent: 0,
            memory_mb: 0,
            tasks_max: 0,
            shared_env: serde_json::json!([
                { "key": "API", "value": "shared", "secret": false },
                { "key": "MODE", "value": "shared", "secret": false },
                { "key": "PODMAN_X", "value": "dropped", "secret": false }
            ]),
            customer_id: None,
            container_tier: "standard".into(),
        };
        let s = Settings {
            runtime: "container".into(),
            command: String::new(),
            workdir: "httpdocs".into(),
            env: vec![super::super::EnvVar {
                key: "MODE".into(),
                value: Some("site".into()),
                secret: false,
            }],
            port: Some(3001),
            static_fallback: false,
            restart_on_deploy: true,
            running: true,
            memory_mb: None,
            options: SiteOptions::default(),
        };
        let reset = apply(
            &ContainerSettings {
                context: "app".into(),
                ..Default::default()
            },
            ContainerChange {
                context: Some(" ".into()),
                ..ch()
            },
        )
        .unwrap();
        assert_eq!(reset.context, "", "blank = the site's document root");
        let wire = spec(&owner, "shop.a.test", "shop.a.test", &s, &reset).unwrap();
        match &wire.source {
            Source::Build { context, .. } => assert_eq!(context.to_str(), Some("shop.a.test")),
            other => panic!("{other:?}"),
        }
        assert_eq!(wire.env.get("API").map(String::as_str), Some("shared"));
        assert_eq!(wire.env.get("MODE").map(String::as_str), Some("site"));
        assert!(!wire.env.contains_key("PODMAN_X"));
        let own = ContainerSettings {
            context: "app".into(),
            ..Default::default()
        };
        match spec(&owner, "shop.a.test", "shop.a.test", &s, &own)
            .unwrap()
            .source
        {
            Source::Build { context, .. } => assert_eq!(context.to_str(), Some("app")),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn rejects_bad_values() {
        let bad = |c: ContainerChange| assert!(apply(&ContainerSettings::default(), c).is_err());
        bad(ContainerChange {
            source: Some("docker".into()),
            ..ch()
        });
        bad(ContainerChange {
            source: Some("image".into()),
            ..ch()
        });
        for i in ["docker://x", "--privileged", "localhost/x", "a b"] {
            bad(ContainerChange {
                image: Some(i.into()),
                ..ch()
            });
        }
        for c in ["../x", "a b", "~"] {
            bad(ContainerChange {
                context: Some(c.into()),
                ..ch()
            });
        }
        bad(ContainerChange {
            dockerfile: Some("../Dockerfile".into()),
            ..ch()
        });
        for p in [0, 65536] {
            bad(ContainerChange {
                container_port: Some(p),
                ..ch()
            });
        }
        bad(ContainerChange {
            memory_mb: Some(Some(8)),
            ..ch()
        });
        let vol = |name: &str, path: Option<&str>, target: &str| VolumeInput {
            name: name.into(),
            path: path.map(Into::into),
            target: target.into(),
        };
        for v in [
            vec![vol("a b", None, "/d")],
            vec![vol("d", Some("."), "/d")],
            vec![vol("d", Some("../x"), "/d")],
            vec![vol("d", None, "d")],
            vec![vol("d", None, "/")],
            vec![vol("d", None, "/proc")],
            vec![vol("d", None, "/a"), vol("d", None, "/b")],
            vec![vol("d", None, "/a"), vol("e", None, "/a")],
        ] {
            bad(ContainerChange {
                volumes: Some(v),
                ..ch()
            });
        }
    }
}
