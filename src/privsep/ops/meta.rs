//! Helper housekeeping: liveness and identity, for `metrial doctor`.

use std::os::fd::OwnedFd;

use serde::{Deserialize, Serialize};

use super::{Ctx, Done, no_fds};
use crate::privsep::{Fault, Host};

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Req {
    /// Who answers: version, uid and pid of the process that runs the operations.
    Ping,
    /// The server's interface addresses (`getifaddrs` needs netlink, which the web process
    /// does not have).
    Addresses,
    TailscaleStatus,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pong {
    pub version: String,
    pub uid: u32,
    pub pid: u32,
}

pub fn handle(_ctx: &Ctx, req: Req, fds: Vec<OwnedFd>) -> Result<Done, Fault> {
    no_fds(&fds)?;
    match req {
        Req::Ping => Done::value(&Pong {
            version: env!("CARGO_PKG_VERSION").to_string(),
            uid: unsafe { libc::geteuid() },
            pid: std::process::id(),
        }),
        Req::TailscaleStatus => Done::value(&super::tailscale::read()),
        Req::Addresses => Done::value(&crate::hosting::net::interface_addresses()),
    }
}

impl Host {
    pub fn ping(&self) -> Result<Pong, Fault> {
        self.call(super::Request::Meta(Req::Ping))
    }

    pub fn tailscale_status(&self) -> Result<super::tailscale::Status, Fault> {
        self.call(super::Request::Meta(Req::TailscaleStatus))
    }

    pub fn addresses(&self) -> Result<Vec<crate::hosting::net::InterfaceAddress>, Fault> {
        self.call(super::Request::Meta(Req::Addresses))
    }
}
