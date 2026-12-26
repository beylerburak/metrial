//! Area `stacks`: compose stacks (rootless Podman pods as the subscription user, see
//! `hosting::compose`). Like container sites, a stack carries the subscription's main domain and
//! user, never a home: the helper derives the home, checks the site pair and every path of the
//! stack with the guard (relative to the home, no symlink escape). Units are rendered here.

use std::{io, os::fd::OwnedFd};

use serde::{Deserialize, Serialize};

use super::{Ctx, Done, Request, no_fds, units::home_of};
use crate::{
    hosting::{
        compose::{
            StackWire,
            units::{self, Images, InstallReport, Run, Stack, StackStatus},
            valid_service_name,
        },
        container::ContainerConfig,
        guard,
    },
    privsep::{Fault, Host, account},
};

const MAX_LOG_LINES: usize = 1000;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Req {
    /// Writes the units; `images` builds/pulls, `run` starts or restarts.
    Install {
        stack: StackWire,
        images: Images,
        run: Run,
    },
    /// Whether an installed rootful stack's units predate the staging of home paths.
    Unstaged {
        id: i64,
    },
    /// Rewrites such units; starts, stops and enables nothing.
    Harden {
        stack: StackWire,
    },
    /// Starts (and enables) or stops (and disables) the pod and the given services.
    Running {
        id: i64,
        services: Vec<String>,
        on: bool,
    },
    Status {
        id: i64,
        services: Vec<String>,
    },
    /// One service's journal, or the whole stack's.
    Logs {
        id: i64,
        service: Option<String>,
        lines: usize,
    },
    /// Stops and removes every unit of the stack (its folders stay in the home).
    Remove {
        id: i64,
    },
}

fn id_ok(id: i64) -> Result<(), Fault> {
    if id > 0 {
        Ok(())
    } else {
        Err(Fault::refused("stack id", &id.to_string()))
    }
}

fn services_ok(services: &[String]) -> Result<(), Fault> {
    if services.len() > crate::hosting::compose::MAX_SERVICES {
        return Err(Fault::refused("services", "too many"));
    }
    match services.iter().find(|s| !valid_service_name(s)) {
        Some(s) => Err(Fault::refused("service", s)),
        None => Ok(()),
    }
}

pub fn handle(ctx: &Ctx, req: Req, fds: Vec<OwnedFd>) -> Result<Done, Fault> {
    no_fds(&fds)?;
    let sd = &ctx.systemd;
    match req {
        Req::Install { stack, images, run } => {
            super::containers::trusted_gate(stack.tier)?;
            stack
                .validate()
                .map_err(|e| Fault::refused("stack", &e.to_string()))?;
            if !account::customer_name(&stack.user) {
                return Err(Fault::refused("user", &stack.user));
            }
            let home = home_of(ctx, &stack.main, &stack.user)?;
            for (what, p) in units::paths(&stack) {
                guard::no_escape(&home, p).map_err(|e| Fault::refused(what, &e.to_string()))?;
            }
            let st = Stack { wire: &stack, home };
            let cfg = ContainerConfig::from_env();
            let report: InstallReport =
                units::install(&cfg, sd, ctx.hosting.system, &st, images, run)?;
            Done::value(&report)
        }
        Req::Unstaged { id } => {
            id_ok(id)?;
            Done::value(&units::unstaged(sd, id)?)
        }
        Req::Harden { stack } => {
            super::containers::trusted_gate(stack.tier)?;
            stack
                .validate()
                .map_err(|e| Fault::refused("stack", &e.to_string()))?;
            if !account::customer_name(&stack.user) {
                return Err(Fault::refused("user", &stack.user));
            }
            // No path check here: a planted link must not keep the old units in place.
            let home = home_of(ctx, &stack.main, &stack.user)?;
            let st = Stack { wire: &stack, home };
            let cfg = ContainerConfig::from_env();
            units::harden(&cfg, sd, ctx.hosting.system, &st)?;
            Done::unit()
        }
        Req::Running { id, services, on } => {
            id_ok(id)?;
            services_ok(&services)?;
            units::set_running(sd, id, &services, on)?;
            Done::unit()
        }
        Req::Status { id, services } => {
            id_ok(id)?;
            services_ok(&services)?;
            Done::value(&units::status(sd, id, &services)?)
        }
        Req::Logs { id, service, lines } => {
            id_ok(id)?;
            if let Some(s) = &service {
                services_ok(std::slice::from_ref(s))?;
            }
            if !(1..=MAX_LOG_LINES).contains(&lines) {
                return Err(Fault::refused("line count", &lines.to_string()));
            }
            Done::value(&units::logs(sd, id, service.as_deref(), lines)?)
        }
        Req::Remove { id } => {
            id_ok(id)?;
            units::remove(sd, id)?;
            Done::unit()
        }
    }
}

impl Host {
    pub fn stack_install(
        &self,
        stack: StackWire,
        images: Images,
        run: Run,
    ) -> io::Result<InstallReport> {
        self.call(Request::Stacks(Req::Install { stack, images, run }))
            .map_err(io::Error::from)
    }

    pub fn stack_unstaged(&self, id: i64) -> io::Result<bool> {
        self.call(Request::Stacks(Req::Unstaged { id }))
            .map_err(io::Error::from)
    }

    pub fn stack_harden(&self, stack: StackWire) -> io::Result<()> {
        self.run(Request::Stacks(Req::Harden { stack }))
    }

    pub fn stack_running(&self, id: i64, services: Vec<String>, on: bool) -> io::Result<()> {
        self.run(Request::Stacks(Req::Running { id, services, on }))
    }

    pub fn stack_status(&self, id: i64, services: Vec<String>) -> io::Result<StackStatus> {
        self.call(Request::Stacks(Req::Status { id, services }))
            .map_err(io::Error::from)
    }

    pub fn stack_logs(
        &self,
        id: i64,
        service: Option<String>,
        lines: usize,
    ) -> io::Result<Vec<String>> {
        self.call(Request::Stacks(Req::Logs { id, service, lines }))
            .map_err(io::Error::from)
    }

    pub fn stack_remove(&self, id: i64) -> io::Result<()> {
        self.run(Request::Stacks(Req::Remove { id }))
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, path::PathBuf};

    use super::*;
    use crate::hosting::container::tier::{Device, Seccomp, Security, Tier};
    use crate::{
        hosting::{
            HostingConfig,
            compose::{HostEntry, ImageRef, Mount, Publish, Restart, Service},
            systemd::{Limits, SystemdConfig},
        },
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

    fn service(name: &str) -> Service {
        Service {
            name: name.into(),
            image: ImageRef::Pull {
                reference: "docker.io/library/busybox:1.36".into(),
            },
            entrypoint: None,
            command: Some(vec!["httpd".into(), "-f".into()]),
            env: BTreeMap::from([("A".into(), "1".into())]),
            env_files: Vec::new(),
            mounts: vec![Mount {
                source: "stacks/s/volumes/data".into(),
                target: "/data".into(),
                read_only: false,
                named: true,
            }],
            tmpfs: Vec::new(),
            depends_on: Vec::new(),
            health: None,
            restart: Restart::Always,
            user: None,
            working_dir: None,
            hostname: None,
            cap_add: Vec::new(),
            cap_drop: Vec::new(),
            init: false,
            read_only: false,
            no_new_privileges: false,
            stop_signal: None,
            stop_grace_secs: None,
            limits: Limits::default(),
            security: Default::default(),
        }
    }

    fn wire() -> StackWire {
        StackWire {
            id: 7,
            name: "s".into(),
            main: "a.test".into(),
            user: "m5".into(),
            services: vec![service("web")],
            folders: vec![PathBuf::from("stacks/s/volumes/data")],
            publish: vec![Publish {
                host_port: 20100,
                container_port: 80,
            }],
            hosts: vec![HostEntry {
                name: "web".into(),
                ip: "127.0.0.1".into(),
            }],
            tier: Tier::Standard,
            rootful: false,
        }
    }

    fn refused(c: &Ctx, req: Req) {
        let e = dispatch(c, Request::Stacks(req), Vec::new())
            .err()
            .expect("must be refused");
        assert!(
            matches!(e.kind, Kind::Refused | Kind::Invalid),
            "unexpected {e:?}"
        );
    }

    #[test]
    fn install_refuses_bad_stacks() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        std::os::unix::fs::symlink("/etc", dir.path().join("vhosts/a.test/etc")).unwrap();
        type Mutate = Box<dyn Fn(&mut StackWire)>;
        let bad: Vec<Mutate> = vec![
            Box::new(|s| s.main = "a.test;id".into()),
            Box::new(|s| s.user = "root".into()),
            Box::new(|s| s.name = "A B".into()),
            Box::new(|s| s.id = 0),
            Box::new(|s| s.publish[0].host_port = 80),
            Box::new(|s| s.services[0].name = "web\nUser=root".into()),
            Box::new(|s| s.services[0].mounts[0].source = "../../etc".into()),
            Box::new(|s| s.services[0].mounts[0].source = "etc".into()),
            Box::new(|s| s.services[0].mounts[0].source = "etc/sub".into()),
            Box::new(|s| s.services[0].mounts[0].target = "/proc".into()),
            Box::new(|s| s.folders = vec!["etc".into()]),
            Box::new(|s| s.services[0].cap_add = vec!["SYS_ADMIN".into()]),
            // Tiers: the wire's tier must cover every service; trusted needs the server opt-in.
            Box::new(|s| {
                s.services[0].security.devices = vec![Device::parse("/dev/net/tun").unwrap()]
            }),
            Box::new(|s| {
                s.tier = Tier::Extended;
                s.services[0].security.seccomp = Seccomp::Unconfined;
            }),
            Box::new(|s| {
                s.tier = Tier::Extended;
                s.services[0].cap_add = vec!["SYS_MODULE".into()];
            }),
            Box::new(|s| {
                s.tier = Tier::Extended;
                s.services[0].security.devices = vec![Device::parse("/dev/sda").unwrap()];
            }),
            Box::new(|s| {
                s.tier = Tier::Extended;
                s.rootful = true;
            }),
            Box::new(|s| {
                s.tier = Tier::Trusted;
                s.services[0].security.privileged = true;
            }),
            Box::new(|s| {
                s.tier = Tier::Trusted;
                s.rootful = true;
            }),
            Box::new(|s| {
                s.services[0]
                    .env
                    .insert("CONTAINERS_CONF".into(), "/x".into());
            }),
            Box::new(|s| {
                s.services[0].env.insert("HOME".into(), "/x".into());
            }),
            Box::new(|s| s.services[0].user = Some("root --privileged".into())),
            Box::new(|s| {
                s.services[0].image = ImageRef::Pull {
                    reference: "docker://evil".into(),
                }
            }),
            Box::new(|s| {
                s.services[0].image = ImageRef::Build {
                    context: "etc".into(),
                    dockerfile: "etc/Dockerfile".into(),
                    args: BTreeMap::new(),
                    target: None,
                }
            }),
            Box::new(|s| s.services[0].env_files = vec!["etc/passwd".into()]),
            Box::new(|s| {
                s.hosts.push(HostEntry {
                    name: "x".into(),
                    ip: "not-an-ip".into(),
                })
            }),
        ];
        for f in bad {
            let mut s = wire();
            f(&mut s);
            refused(
                &c,
                Req::Install {
                    stack: s,
                    images: Images::Build,
                    run: Run::Restart,
                },
            );
        }
        assert!(!dir.path().join("units").exists());
        assert!(wire().validate().is_ok());
        let mut ext = wire();
        ext.tier = Tier::Extended;
        ext.services[0].security = Security {
            devices: vec![Device::parse("/dev/net/tun").unwrap()],
            seccomp: Seccomp::Extended,
            unmask: true,
            ..Security::default()
        };
        ext.services[0].cap_add = vec!["NET_ADMIN".into(), "SYS_ADMIN".into()];
        assert!(ext.validate().is_ok());
    }

    #[test]
    fn other_requests_refuse_bad_input() {
        let dir = tempfile::tempdir().unwrap();
        let c = ctx(dir.path());
        refused(&c, Req::Remove { id: -1 });
        refused(&c, Req::Unstaged { id: 0 });
        let mut bad = wire();
        bad.user = "root".into();
        refused(&c, Req::Harden { stack: bad });
        refused(
            &c,
            Req::Running {
                id: 1,
                services: vec!["web;id".into()],
                on: true,
            },
        );
        refused(
            &c,
            Req::Status {
                id: 1,
                services: vec!["../x".into()],
            },
        );
        for lines in [0, 1001] {
            refused(
                &c,
                Req::Logs {
                    id: 1,
                    service: None,
                    lines,
                },
            );
        }
        refused(
            &c,
            Req::Logs {
                id: 1,
                service: Some("a b".into()),
                lines: 10,
            },
        );
    }
}
