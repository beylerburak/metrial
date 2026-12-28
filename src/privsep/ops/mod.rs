//! The request surface of the helper: one variant per privileged hosting operation, grouped by
//! area (one file each). Every area module has
//!
//! - `Req`: its requests, with structured arguments (`#[serde(deny_unknown_fields)]`),
//! - `handle(ctx, req, fds) -> Result<Done, Fault>`: re-validates every argument at the
//!   boundary (`privsep::account`, `hosting::guard`, the hosting validators), then performs the
//!   effect with the helper's *own* configuration (`Ctx`, from its environment: paths are never
//!   taken from a request),
//! - typed client methods `impl Host { pub fn <area>_<op>(...) }` used by `core`.
//!
//! The same `handle` runs in-process for the root CLI and in development, so the boundary checks
//! are exercised everywhere. See `docs/privilege-separation.md`.

use std::{future::Future, os::fd::OwnedFd, sync::OnceLock};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Fault, session::Held};
use crate::hosting::{HostingConfig, mail::MailConfig, systemd::SystemdConfig};

pub mod access;
pub mod cloudflare;
pub mod containers;
pub mod database;
pub mod doctor;
pub mod files;
pub mod firewall;
pub mod git;
pub mod logs;
pub mod mail;
pub mod meta;
pub mod panel;
pub mod site;
pub mod stacks;
pub mod tailscale;
pub mod tls;
pub mod units;
pub mod update;

#[cfg(test)]
pub(crate) mod test_script;

/// Everything the helper needs to act: its own configuration, never the client's.
#[derive(Clone, Debug)]
pub struct Ctx {
    pub hosting: HostingConfig,
    pub systemd: SystemdConfig,
    pub mail: MailConfig,
}

impl Ctx {
    pub fn from_env() -> Self {
        Self {
            hosting: HostingConfig::from_env(),
            systemd: SystemdConfig::from_env(),
            mail: MailConfig::from_env(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Request {
    Meta(meta::Req),
    Site(site::Req),
    Tls(tls::Req),
    Mail(mail::Req),
    Files(files::Req),
    Git(git::Req),
    Units(units::Req),
    Access(access::Req),
    Logs(logs::Req),
    Firewall(firewall::Req),
    Database(database::Req),
    Doctor(doctor::Req),
    Containers(containers::Req),
    Panel(panel::Req),
    Cloudflare(cloudflare::Req),
    Stacks(stacks::Req),
    Update(update::Req),
}

impl Request {
    /// `<area>.<op>` for the helper's log; never the arguments (they may hold secrets).
    pub fn name(&self) -> String {
        let value = serde_json::to_value(self).unwrap_or(Value::Null);
        let mut parts = Vec::new();
        let mut cur = &value;
        for _ in 0..2 {
            match cur {
                Value::Object(map) if map.len() == 1 => {
                    let (k, v) = map.iter().next().expect("one entry");
                    parts.push(k.clone());
                    cur = v;
                }
                // Struct-shaped requests name their operation in `op` (files).
                Value::Object(map) if map.contains_key("op") => {
                    cur = &map["op"];
                    if let Value::Object(op) = cur
                        && let Some(k) = op.keys().next()
                    {
                        parts.push(k.clone());
                    } else if let Value::String(s) = cur {
                        parts.push(s.clone());
                    }
                    break;
                }
                Value::String(s) => {
                    parts.push(s.clone());
                    break;
                }
                _ => break,
            }
        }
        parts.join(".")
    }
}

/// What an operation produced: a JSON value, descriptors for the client, and optionally a
/// process the session keeps (see `privsep::session`).
pub struct Done {
    pub value: Value,
    pub fds: Vec<OwnedFd>,
    pub held: Option<Held>,
}

impl Done {
    pub fn value<T: Serialize>(v: &T) -> Result<Self, Fault> {
        Ok(Self {
            value: serde_json::to_value(v)
                .map_err(|e| Fault::new(super::Kind::Other, e.to_string()))?,
            fds: Vec::new(),
            held: None,
        })
    }

    pub fn unit() -> Result<Self, Fault> {
        Self::value(&())
    }

    pub fn with_fds(mut self, fds: Vec<OwnedFd>) -> Self {
        self.fds = fds;
        self
    }

    pub fn with_held(mut self, held: Held) -> Self {
        self.held = Some(held);
        self
    }
}

/// Runs one request. Descriptors the request did not expect are refused.
pub fn dispatch(ctx: &Ctx, req: Request, fds: Vec<OwnedFd>) -> Result<Done, Fault> {
    match req {
        Request::Meta(r) => meta::handle(ctx, r, fds),
        Request::Site(r) => site::handle(ctx, r, fds),
        Request::Tls(r) => tls::handle(ctx, r, fds),
        Request::Mail(r) => mail::handle(ctx, r, fds),
        Request::Files(r) => files::handle(ctx, r, fds),
        Request::Git(r) => git::handle(ctx, r, fds),
        Request::Units(r) => units::handle(ctx, r, fds),
        Request::Access(r) => access::handle(ctx, r, fds),
        Request::Logs(r) => logs::handle(ctx, r, fds),
        Request::Firewall(r) => firewall::handle(ctx, r, fds),
        Request::Database(r) => database::handle(ctx, r, fds),
        Request::Doctor(r) => doctor::handle(ctx, r, fds),
        Request::Containers(r) => containers::handle(ctx, r, fds),
        Request::Panel(r) => panel::handle(ctx, r, fds),
        Request::Cloudflare(r) => cloudflare::handle(ctx, r, fds),
        Request::Stacks(r) => stacks::handle(ctx, r, fds),
        Request::Update(r) => update::handle(ctx, r, fds),
    }
}

/// Refuses descriptors attached to a request that takes none.
pub fn no_fds(fds: &[OwnedFd]) -> Result<(), Fault> {
    if fds.is_empty() {
        Ok(())
    } else {
        Err(Fault::refused("file descriptors", &fds.len().to_string()))
    }
}

/// Exactly `n` descriptors.
pub fn want_fds(fds: Vec<OwnedFd>, n: usize) -> Result<Vec<OwnedFd>, Fault> {
    if fds.len() == n {
        Ok(fds)
    } else {
        Err(Fault::refused(
            "file descriptors",
            &format!("{} (expected {n})", fds.len()),
        ))
    }
}

/// Runs async hosting code (ACME, HTTP) from the synchronous helper side: on the caller's
/// runtime when there is one (in-process, from `spawn_blocking`), else on a small private one
/// (the helper's connection threads).
pub fn block_on<F: Future>(f: F) -> F::Output {
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        return handle.block_on(f);
    }
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("metrial-helper-rt")
            .enable_all()
            .build()
            .expect("helper runtime")
    })
    .block_on(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_names_never_include_arguments() {
        assert_eq!(Request::Meta(meta::Req::Ping).name(), "meta.ping");
    }

    #[test]
    fn unknown_requests_and_fields_are_rejected() {
        assert!(serde_json::from_str::<Request>(r#"{"meta":"nope"}"#).is_err());
        assert!(serde_json::from_str::<Request>(r#"{"shell":{"cmd":"id"}}"#).is_err());
        assert!(serde_json::from_str::<Request>(r#"{"meta":"ping"}"#).is_ok());
    }
}
