//! Area `containers`: the `container` runtime (rootless Podman as the subscription user, see
//! `hosting::container`). Like app services, a spec carries the subscription's main domain and
//! user, never a home: the helper derives the home itself and checks the site pair; volume
//! folders are relative to that home and may not pass through a symlink. Podman only ever runs
//! as the customer, inside units the helper renders.

use std::{collections::BTreeMap, fmt, io, os::fd::OwnedFd, path::PathBuf};

use serde::{Deserialize, Serialize};

use super::{Ctx, Done, Request, no_fds, units::home_of};
use crate::{
    hosting::{
        container::{
            self, ContainerConfig, ContainerSpec, InstallReport, Source, Volume,
            tier::{self, Security, Tier},
        },
        guard,
        systemd::Limits,
        valid_domain,
    },
    privsep::{Fault, Host, account},
};

const MAX_LOG_LINES: usize = 1000;

/// A container site as the web process describes it.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContainerWire {
    /// The subscription's main domain (its site folder).
    pub main: String,
    /// The domain the container serves (names the units).
    pub domain: String,
    pub user: String,
    pub port: u16,
    pub container_port: u16,
    pub source: Source,
    /// Values are secrets: never logged (see the `Debug` impl).
    pub env: BTreeMap<String, String>,
    pub volumes: Vec<Volume>,
    pub memory_mb: Option<u64>,
    #[serde(default)]
    pub cap_add: Vec<String>,
    #[serde(default)]
    pub security: Security,
    /// The subscription's container tier (the ceiling the helper checks against).
    #[serde(default)]
    pub tier: Tier,
    /// Memory cap of the image build (MiB); `None`: the build unit is uncapped.
    #[serde(default)]
    pub build_memory_mb: Option<u32>,
}

impl fmt::Debug for ContainerWire {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ContainerWire")
            .field("main", &self.main)
            .field("domain", &self.domain)
            .field("user", &self.user)
            .field("port", &self.port)
            .field("source", &self.source)
            .field("volumes", &self.volumes)
            .field("tier", &self.tier)
            .field("env_keys", &self.env.keys().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

impl ContainerWire {
    fn to_spec(&self, home: PathBuf) -> ContainerSpec {
        ContainerSpec {
            domain: self.domain.clone(),
            user: self.user.clone(),
            home,
            port: self.port,
            container_port: self.container_port,
            source: self.source.clone(),
            env: self.env.clone(),
            volumes: self.volumes.clone(),
            limits: Limits {
                memory_mb: self.memory_mb,
                ..Limits::default()
            },
            cap_add: self.cap_add.clone(),
            security: self.security.clone(),
            tier: self.tier,
            build_limits: self
                .build_memory_mb
                .map(|memory_mb| crate::hosting::git::BuildLimits { memory_mb }),
        }
    }

    /// Early validation for the web process: the helper's rules without an account or home.
    pub fn validate(&self) -> io::Result<()> {
        if !valid_domain(&self.main) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid main domain",
            ));
        }
        let spec = self.to_spec(PathBuf::from("/srv/validate"));
        spec.validate()?;
        spec.limits.validate()
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Req {
    /// Writes the units; `build` builds/pulls the image, `start` (re)starts the container.
    Install {
        spec: Box<ContainerWire>,
        build: bool,
        start: bool,
    },
    /// Build and app journal of a domain.
    Logs {
        user: String,
        domain: String,
        lines: usize,
    },
    /// Stops the user's Podman, removes its unit and image storage (subscription removal).
    Purge { user: String },
}

/// `trusted` needs the server's own opt-in (`METRIAL_CONTAINERS_TRUSTED=1` in the helper's
/// environment): the panel's word alone never gets a container more than the user has.
pub(crate) fn trusted_gate(t: Tier) -> Result<(), Fault> {
    if t == Tier::Trusted && !tier::trusted_enabled() {
        return Err(Fault::refused(
            "container tier",
            "trusted containers are not enabled on this server (METRIAL_CONTAINERS_TRUSTED=1)",
        ));
    }
    Ok(())
}

pub fn handle(ctx: &Ctx, req: Req, fds: Vec<OwnedFd>) -> Result<Done, Fault> {
    no_fds(&fds)?;
    let cfg = ContainerConfig::from_env();
    let sd = &ctx.systemd;
    match req {
        Req::Install { spec, build, start } => {
            trusted_gate(spec.tier)?;
            let home = home_of(ctx, &spec.main, &spec.user)?;
            let spec = spec.to_spec(home);
            spec.validate()
                .map_err(|e| Fault::refused("container", &e.to_string()))?;
            spec.limits
                .validate()
                .map_err(|e| Fault::refused("limits", &e.to_string()))?;
            if let Some(l) = &spec.build_limits {
                l.validate()
                    .map_err(|e| Fault::refused("build limits", &e.to_string()))?;
            }
            for v in &spec.volumes {
                guard::no_escape(&spec.home, &v.path)
                    .map_err(|e| Fault::refused("volume folder", &e.to_string()))?;
            }
            if let Source::Build { context, .. } = &spec.source {
                guard::no_escape(&spec.home, context)
                    .map_err(|e| Fault::refused("build context", &e.to_string()))?;
            }
            let report = container::install(&cfg, sd, ctx.hosting.system, &spec, build, start)?;
            Done::value(&report)
        }
        Req::Logs {
            user,
            domain,
            lines,
        } => {
            if !valid_domain(&domain) {
                return Err(Fault::refused("domain", &domain));
            }
            super::units::owner_ok(ctx, &user)?;
            if !(1..=MAX_LOG_LINES).contains(&lines) {
                return Err(Fault::refused("line count", &lines.to_string()));
            }
            Done::value(&container::logs(sd, &domain, &user, lines)?)
        }
        Req::Purge { user } => {
            if !account::customer_name(&user) {
                return Err(Fault::refused("user", &user));
            }
            if ctx.hosting.system && account::lookup(&user).map_err(Fault::from)?.is_some() {
                account::customer(&ctx.hosting, &user)?;
            }
            container::purge(&cfg, sd, &user)?;
            Done::unit()
        }
    }
}

impl Host {
    pub fn container_install(
        &self,
        spec: ContainerWire,
        build: bool,
        start: bool,
    ) -> io::Result<InstallReport> {
        self.call(Request::Containers(Req::Install {
            spec: Box::new(spec),
            build,
            start,
        }))
        .map_err(io::Error::from)
    }

    pub fn container_logs(
        &self,
        user: &str,
        domain: &str,
        lines: usize,
    ) -> io::Result<Vec<String>> {
        self.call(Request::Containers(Req::Logs {
            user: user.into(),
            domain: domain.into(),
            lines,
        }))
        .map_err(io::Error::from)
    }

    pub fn container_purge(&self, user: &str) -> io::Result<()> {
        self.run(Request::Containers(Req::Purge { user: user.into() }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        hosting::{HostingConfig, systemd::SystemdConfig},
        privsep::{Kind, ops::dispatch},
    };

    fn ctx(dir: &std::path::Path) -> Ctx {
        std::fs::create_dir_all(dir.join("vhosts/a.test/httpdocs")).unwrap();
        Ctx {
            hosting: HostingConfig {
                vhosts_root: dir.join("vhosts"),
                system: false,
                ..HostingConfig::dev()
            },
            systemd: SystemdConfig {
                unit_dir: dir.join("units"),
                env_dir: dir.join("env"),
                enabled: false,
                ..SystemdConfig::dev()
            },
            mail: crate::hosting::mail::MailConfig::from_env(),
        }
    }

    fn wire() -> ContainerWire {
        ContainerWire {
            main: "a.test".into(),
            domain: "app.a.test".into(),
            user: "m5".into(),
            port: 20123,
            container_port: 3000,
            source: Source::Build {
                context: "repo".into(),
                dockerfile: "Dockerfile".into(),
            },
            env: BTreeMap::from([("A".into(), "1".into())]),
            volumes: vec![Volume {
                name: "data".into(),
                path: "volumes/data".into(),
                target: "/data".into(),
            }],
            memory_mb: Some(256),
            cap_add: Vec::new(),
            security: Security::default(),
            tier: Tier::Standard,
            build_memory_mb: Some(1024),
        }
    }

    fn refused(c: &Ctx, req: Req) {
        let e = dispatch(c, Request::Containers(req), Vec::new())
            .err()
            .expect("must be refused");
        assert!(
            matches!(e.kind, Kind::Refused | Kind::Invalid),
            "unexpected {e:?}"
        );
    }

    #[test]
    fn install_refuses_bad_specs() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        std::os::unix::fs::symlink("/etc", dir.path().join("vhosts/a.test/etc")).unwrap();
        type Mutate = Box<dyn Fn(&mut ContainerWire)>;
        let bad: Vec<Mutate> = vec![
            Box::new(|s| s.main = "a.test;id".into()),
            Box::new(|s| s.domain = "a.test\nUser=root".into()),
            Box::new(|s| s.user = "root".into()),
            Box::new(|s| s.port = 80),
            Box::new(|s| s.memory_mb = Some(1)),
            Box::new(|s| {
                s.env.insert("CONTAINERS_CONF".into(), "/tmp/x".into());
            }),
            Box::new(|s| {
                s.source = Source::Image {
                    reference: "docker://evil".into(),
                }
            }),
            Box::new(|s| {
                s.source = Source::Build {
                    context: "../..".into(),
                    dockerfile: "Dockerfile".into(),
                }
            }),
            Box::new(|s| {
                s.source = Source::Build {
                    context: "etc".into(),
                    dockerfile: "Dockerfile".into(),
                }
            }),
            Box::new(|s| s.volumes[0].path = "etc".into()),
            Box::new(|s| s.volumes[0].path = "etc/sub".into()),
            Box::new(|s| s.volumes[0].target = "/proc".into()),
            // Tiers: settings above the claimed tier, trusted without the server opt-in.
            Box::new(|s| s.cap_add = vec!["SYS_ADMIN".into()]),
            Box::new(|s| {
                s.security.devices = vec![tier::Device::parse("/dev/fuse").unwrap()];
            }),
            Box::new(|s| {
                s.tier = Tier::Extended;
                s.security.devices = vec![tier::Device::parse("/dev/kvm").unwrap()];
            }),
            Box::new(|s| {
                s.tier = Tier::Extended;
                s.security.privileged = true;
            }),
            Box::new(|s| {
                s.tier = Tier::Trusted;
                s.cap_add = vec!["SYS_MODULE".into()];
            }),
        ];
        for f in bad {
            let mut s = wire();
            f(&mut s);
            refused(
                &c,
                Req::Install {
                    spec: Box::new(s),
                    build: true,
                    start: true,
                },
            );
        }
        assert!(!dir.path().join("units").exists());
        let mut s = wire();
        s.port = 80;
        assert!(s.validate().is_err());
        assert!(wire().validate().is_ok());
    }

    #[test]
    fn logs_and_purge_refuse_bad_input() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        for d in ["a.test;id", "", "a b"] {
            refused(
                &c,
                Req::Logs {
                    user: "m5".into(),
                    domain: d.into(),
                    lines: 10,
                },
            );
        }
        for lines in [0, 1001] {
            refused(
                &c,
                Req::Logs {
                    user: "m5".into(),
                    domain: "a.test".into(),
                    lines,
                },
            );
        }
        for user in ["root", "www-data", "m1;id", "../m1"] {
            refused(
                &c,
                Req::Logs {
                    user: user.into(),
                    domain: "a.test".into(),
                    lines: 10,
                },
            );
        }
        for u in ["root", "metrial", "m5;id", "", "../m5"] {
            refused(&c, Req::Purge { user: u.into() });
        }
    }
}
