//! Area `cloudflare`: the server-wide nginx real-IP file (`conf.d/metrial-realip.conf`).
//!
//! The panel sends the ranges as a list; the helper re-validates them with the same rules as a
//! fetched list ([`Ranges::validate`]: public, canonical, not too broad) and renders the file
//! itself, so the panel cannot make nginx believe `CF-Connecting-IP` from a local or private
//! peer. Test-only extra ranges come from the helper's own environment, never the request.

use std::os::fd::OwnedFd;

use serde::{Deserialize, Serialize};

use super::{Ctx, Done, Request, no_fds};
use crate::{
    hosting::cloudflare::{self, Ranges},
    privsep::{Fault, Host},
};

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Req {
    /// Writes the file for `ranges` (`None`: removes it), tests and reloads nginx.
    Apply { ranges: Option<Ranges> },
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Applied {
    /// The file changed (and nginx was reloaded when the helper reloads nginx).
    pub changed: bool,
    pub path: String,
}

pub fn handle(ctx: &Ctx, req: Req, fds: Vec<OwnedFd>) -> Result<Done, Fault> {
    no_fds(&fds)?;
    match req {
        Req::Apply { ranges } => {
            if let Some(r) = &ranges {
                r.validate()
                    .map_err(|e| Fault::refused("Cloudflare ranges", &e))?;
            }
            let path = cloudflare::config_path(&ctx.hosting);
            let conf = ranges
                .as_ref()
                .map(|r| cloudflare::render(r, &cloudflare::test_ranges()));
            let changed = cloudflare::apply(&path, conf.as_deref(), ctx.hosting.reload_nginx)?;
            Done::value(&Applied {
                changed,
                path: path.display().to_string(),
            })
        }
    }
}

impl Host {
    pub fn cloudflare_apply(&self, ranges: Option<&Ranges>) -> Result<Applied, Fault> {
        self.call(Request::Cloudflare(Req::Apply {
            ranges: ranges.cloned(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::super::dispatch;
    use super::*;
    use crate::hosting::{HostingConfig, mail::MailConfig, systemd::SystemdConfig};
    use crate::privsep::Kind;

    fn ctx(dir: &std::path::Path) -> Ctx {
        Ctx {
            hosting: HostingConfig {
                nginx_sites: dir.join("nginx/sites"),
                ..HostingConfig::dev()
            },
            systemd: SystemdConfig::dev(),
            mail: MailConfig::dev(),
        }
    }

    #[test]
    fn writes_and_removes_the_file() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ctx(tmp.path());
        let path = tmp.path().join("nginx/conf.d/metrial-realip.conf");
        let apply = |ranges: Option<Ranges>| {
            dispatch(&ctx, Request::Cloudflare(Req::Apply { ranges }), vec![])
                .map(|d| serde_json::from_value::<Applied>(d.value).unwrap())
        };
        assert!(apply(Some(Ranges::shipped())).unwrap().changed);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("real_ip_header CF-Connecting-IP;"));
        assert!(!apply(Some(Ranges::shipped())).unwrap().changed);
        assert!(apply(None).unwrap().changed);
        assert!(!path.exists());
    }

    #[test]
    fn local_private_and_broad_ranges_are_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ctx(tmp.path());
        for (v4, v6) in [
            ("127.0.0.0/8", "2400:cb00::/32"),
            ("10.0.0.0/8", "2400:cb00::/32"),
            ("0.0.0.0/0", "2400:cb00::/32"),
            ("173.245.48.0/20", "::1/128"),
            ("173.245.48.0/20;", "2400:cb00::/32"),
        ] {
            let ranges = Ranges {
                v4: vec![v4.into()],
                v6: vec![v6.into()],
            };
            let r = dispatch(
                &ctx,
                Request::Cloudflare(Req::Apply {
                    ranges: Some(ranges),
                }),
                vec![],
            );
            assert_eq!(r.err().map(|f| f.kind), Some(Kind::Refused), "{v4} {v6}");
        }
        assert!(!tmp.path().join("nginx/conf.d").exists());
    }

    #[test]
    fn unknown_fields_do_not_deserialize() {
        let bad = r#"{"apply":{"ranges":null,"path":"/etc/passwd"}}"#;
        assert!(serde_json::from_str::<Req>(bad).is_err());
    }
}
