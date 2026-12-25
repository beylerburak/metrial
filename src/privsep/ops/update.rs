//! Area `update`: installing a released version of the panel. The request holds a version number
//! and nothing else: the address of the release list, the keys that sign it, the download and its
//! checksum are the helper's own (`core::updates`), it only installs the newest release and only
//! a newer one, and the work runs in a transient unit that survives the restart of the helper.

use std::os::fd::OwnedFd;

use serde::{Deserialize, Serialize};

use super::{Ctx, Done, block_on, no_fds};
use crate::core::updates::{
    apply::{self, StartError},
    manifest::Version,
    state::{self, Run},
};
use crate::privsep::{Fault, Host, Kind};

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Req {
    /// The last run; one whose process is gone becomes failed.
    State,
    Install {
        version: String,
    },
}

/// Only on a server, as root: there is nothing to install in development.
fn server(ctx: &Ctx) -> Result<(), Fault> {
    // SAFETY: geteuid has no arguments and just reads the process identity.
    if !ctx.hosting.system || unsafe { libc::geteuid() } != 0 {
        return Err(Fault::new(
            Kind::Invalid,
            "updates are installed on a server only",
        ));
    }
    Ok(())
}

pub fn handle(ctx: &Ctx, req: Req, fds: Vec<OwnedFd>) -> Result<Done, Fault> {
    no_fds(&fds)?;
    match req {
        Req::State => {
            server(ctx)?;
            let dir = state::dir();
            let gid = state::panel_gid();
            state::ensure_dir(&dir, gid)?;
            Done::value(&state::settle(&dir, gid)?)
        }
        Req::Install { version } => {
            let version: Version = version
                .parse()
                .map_err(|()| Fault::refused("version", &version))?;
            server(ctx)?;
            let run = block_on(apply::start(version)).map_err(|e| match e {
                StartError::Busy => Fault::new(Kind::AlreadyExists, "an update is already running"),
                StartError::Refused(message) => Fault::new(Kind::Invalid, message),
                StartError::Failed(message) => Fault::new(Kind::Other, message),
            })?;
            Done::value(&run)
        }
    }
}

impl Host {
    pub fn update_state(&self) -> Result<Option<Run>, Fault> {
        self.call(super::Request::Update(Req::State))
    }

    pub fn update_install(&self, version: &str) -> Result<Run, Fault> {
        self.call(super::Request::Update(Req::Install {
            version: version.to_string(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::privsep::ops::{Request, dispatch};

    fn call(json: serde_json::Value) -> Result<(), Fault> {
        let request: Request =
            serde_json::from_value(json).map_err(|e| Fault::new(Kind::Refused, e.to_string()))?;
        dispatch(&Ctx::from_env(), request, Vec::new()).map(|_| ())
    }

    #[test]
    fn takes_a_stable_version_and_nothing_else() {
        for version in [
            "",
            "latest",
            "1.2.3-rc.1",
            "v1.2.3",
            "1.2.3; reboot",
            "../1.2.3",
        ] {
            let err =
                call(serde_json::json!({"update": {"install": {"version": version}}})).unwrap_err();
            assert_eq!(err.kind, Kind::Refused, "{version}");
        }
        for extra in ["url", "sha256", "key", "path", "force"] {
            let mut request = serde_json::json!({"update": {"install": {"version": "9.9.9"}}});
            request["update"]["install"][extra] = serde_json::json!("x");
            assert_eq!(call(request).unwrap_err().kind, Kind::Refused, "{extra}");
        }
    }
}
