//! Area `doctor`: the server checks that need root (`nginx -t`, the loaded nft table, root-only
//! folders), run by the helper for the panel's `doctor` (API, MCP). The CLI on the shell runs
//! them in-process as root.

use std::os::fd::OwnedFd;

use serde::{Deserialize, Serialize};

use super::{Ctx, Done, no_fds};
use crate::hosting::doctor::{self, Check};
use crate::privsep::{Fault, Host};

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Req {
    /// Every check of `hosting::doctor::checks` with the helper's configuration.
    Checks,
}

pub fn handle(ctx: &Ctx, req: Req, fds: Vec<OwnedFd>) -> Result<Done, Fault> {
    no_fds(&fds)?;
    match req {
        Req::Checks => {
            let mut checks = doctor::checks(&ctx.hosting);
            checks.extend(crate::hosting::mail::spam::doctor(
                ctx.mail.enabled,
                ctx.mail.spam,
            ));
            checks.extend(crate::hosting::mail::sender::doctor(
                ctx.mail.enabled,
                ctx.mail.spam,
            ));
            checks.extend(crate::hosting::mail::perms::doctor(&ctx.mail));
            checks.extend(crate::hosting::mail::tls_doctor(&ctx.mail));
            checks.extend(crate::hosting::webmail_units::doctor());
            Done::value(&checks)
        }
    }
}

impl Host {
    pub fn doctor_checks(&self) -> Result<Vec<Check>, Fault> {
        self.call(super::Request::Doctor(Req::Checks))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::privsep::ops::{Request, dispatch};

    fn ctx() -> Ctx {
        Ctx {
            hosting: crate::hosting::HostingConfig::dev(),
            systemd: crate::hosting::systemd::SystemdConfig::dev(),
            mail: crate::hosting::mail::MailConfig::from_env(),
        }
    }

    #[test]
    fn checks_round_trip_and_refuse_descriptors() {
        let host = Host::Local(std::sync::Arc::new(ctx()));
        let checks = host.doctor_checks().unwrap();
        assert!(checks.iter().any(|c| c.id == "system.mode"));
        let file = tempfile::tempfile().unwrap();
        assert!(dispatch(&ctx(), Request::Doctor(Req::Checks), vec![file.into()]).is_err());
        assert!(serde_json::from_str::<Request>(r#"{"doctor":{"checks":{}}}"#).is_err());
    }
}
