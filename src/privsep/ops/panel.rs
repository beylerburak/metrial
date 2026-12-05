//! Area `panel`: the panel's own host name and certificate (`hosting::panel`). The request names
//! only the host (validated: a fully qualified name), whether to get a certificate and the ACME
//! contact; the paths, the port and the locations come from the helper's own configuration and
//! the state file, and the helper renders the server blocks itself.
//!
//! The database UI host (phpMyAdmin and pgweb apart from the panel's origin) is handled the same
//! way: its certificate is ordered while port 80 answers for the new name, and a failure puts
//! the previous vhost and state back.
//!
//! Changing the host is all or nothing: while the certificate is ordered the new name is served
//! next to the old one on port 80 (HTTP-01), and when the order, `nginx -t` or the reload fails
//! the previous vhost and state are put back.

use std::os::fd::OwnedFd;

use serde::{Deserialize, Serialize};

use super::{Ctx, Done, block_on, no_fds};
use crate::hosting::{
    panel::{self, DbUiHost, PanelCert, PanelHost, PanelPaths, PanelTls},
    tls::{self, IssueRequest, needs_renewal},
};
use crate::privsep::{Fault, Host, Kind};

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Req {
    /// The applied host, aliases and certificate facts.
    State,
    /// Serve the panel on `host`; with `tls`, order a certificate for it first (HTTP-01).
    SetHost {
        host: String,
        tls: bool,
        contact: Option<String>,
    },
    /// Serve phpMyAdmin and pgweb on `host` (with `tls`, order a certificate for it first), or
    /// back on the panel's own origin with `host` unset.
    SetDbUiHost {
        host: Option<String>,
        tls: bool,
        contact: Option<String>,
    },
    /// Renews the stored certificates when they are due (or always with `force`).
    Renew {
        contact: Option<String>,
        force: bool,
    },
    /// fd in: the write end for a tar stream of the configuration folder and the certificate
    /// store (the panel's disaster-recovery snapshot). The paths are the helper's own.
    ExportState,
    /// Creates (or takes over, when empty) an admin backup destination folder for the web
    /// process; the path is validated again (`valid_local_path`: below /srv, /mnt, ...).
    BackupFolder { path: String },
}

/// The panel's vhost as applied on the server.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PanelState {
    /// The state file exists: the vhost is rendered by `hosting::panel`.
    pub managed: bool,
    pub host: Option<String>,
    pub aliases: Vec<String>,
    /// `none`, `certbot` or `store`.
    pub tls: String,
    pub certificate: Option<PanelCert>,
    /// The host phpMyAdmin and pgweb are served on (unset: the panel's own origin).
    #[serde(default)]
    pub db_ui_host: Option<String>,
    /// `none`, `certbot` or `store`.
    #[serde(default = "no_tls")]
    pub db_ui_tls: String,
    #[serde(default)]
    pub db_ui_certificate: Option<PanelCert>,
}

fn no_tls() -> String {
    "none".into()
}

impl PanelState {
    /// Nothing is applied (no state file, or the helper cannot be asked).
    pub fn unmanaged() -> Self {
        PanelState {
            managed: false,
            host: None,
            aliases: Vec::new(),
            tls: no_tls(),
            certificate: None,
            db_ui_host: None,
            db_ui_tls: no_tls(),
            db_ui_certificate: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Renewed {
    pub renewed: bool,
    pub state: PanelState,
}

fn fault(e: std::io::Error) -> Fault {
    let kind = if e.kind() == std::io::ErrorKind::InvalidInput {
        Kind::Invalid
    } else {
        Kind::Other
    };
    Fault::new(kind, e.to_string())
}

fn state_of(paths: &PanelPaths, p: Option<&PanelHost>) -> PanelState {
    match p {
        None => PanelState::unmanaged(),
        Some(p) => PanelState {
            managed: true,
            host: Some(p.host.clone()),
            aliases: p.aliases.clone(),
            tls: p.tls.kind().into(),
            certificate: panel::cert_info(paths, p),
            db_ui_host: p.db_ui.as_ref().map(|d| d.host.clone()),
            db_ui_tls: p.db_ui.as_ref().map_or(no_tls(), |d| d.tls.kind().into()),
            db_ui_certificate: panel::db_ui_cert_info(paths, p),
        },
    }
}

/// The current state, or a fresh one in development (no installer there).
fn current(ctx: &Ctx, paths: &PanelPaths) -> Result<PanelHost, Fault> {
    match panel::load(paths).map_err(fault)? {
        Some(p) => Ok(p),
        None if !ctx.hosting.system => Ok(PanelHost {
            host: "localhost".into(),
            aliases: Vec::new(),
            tls: PanelTls::None,
            http3: false,
            ipv6: false,
            port: panel::bind_port(),
            db_ui: None,
        }),
        None => Err(Fault::new(
            Kind::Invalid,
            "the panel's vhost is not managed yet: run install.sh once more (it writes /etc/metrial/panel-host.env)",
        )),
    }
}

/// Orders a certificate for `host` while `serving` (which names it on port 80) is live.
fn order(ctx: &Ctx, host: &str, contact: Option<&str>) -> Result<String, Fault> {
    let cfg = super::tls::config(ctx, contact)?;
    let request = IssueRequest {
        domain: host.to_string(),
        include_www: false,
        ca_root: ctx.hosting.acme_ca_root.clone(),
        wildcard: false,
        include_webmail: false,
        extra_hosts: Vec::new(),
    };
    let stored = block_on(tls::issue(&cfg, &request)).map_err(|e| {
        Fault::new(
            Kind::Invalid,
            format!("the certificate for {host} failed: {e}"),
        )
    })?;
    stored
        .fullchain
        .parent()
        .and_then(|d| d.file_name())
        .and_then(|g| g.to_str())
        .filter(|g| super::tls::valid_generation(g))
        .map(str::to_string)
        .ok_or_else(|| {
            Fault::new(
                Kind::Other,
                "the stored certificate has no generation folder",
            )
        })
}

/// Applies `next` after ordering its certificate when `tls`; puts `before` back on any failure.
fn switch(
    ctx: &Ctx,
    paths: &PanelPaths,
    before: &PanelHost,
    mut next: PanelHost,
    tls: bool,
    contact: Option<&str>,
) -> Result<PanelHost, Fault> {
    if tls {
        // Port 80 answers for the new name too while the CA validates it.
        let mut serving = before.clone();
        if serving.host != next.host && !serving.aliases.contains(&next.host) {
            serving.aliases.push(next.host.clone());
        }
        panel::apply(paths, &serving).map_err(fault)?;
        let generation = match order(ctx, &next.host, contact) {
            Ok(g) => g,
            Err(e) => {
                let _ = panel::apply(paths, before);
                return Err(Fault::new(
                    e.kind,
                    format!("{}; the panel stays on {}", e.message, before.host),
                ));
            }
        };
        next.tls = PanelTls::Store(generation.clone());
        if let Err(e) = panel::apply(paths, &next) {
            let _ = panel::apply(paths, before);
            return Err(Fault::new(
                Kind::Other,
                format!(
                    "nginx refused the new vhost ({e}); the panel stays on {}",
                    before.host
                ),
            ));
        }
        let _ = tls::retire(&ctx.hosting, &next.host, Some(&generation));
    } else if let Err(e) = panel::apply(paths, &next) {
        let _ = panel::apply(paths, before);
        return Err(fault(e));
    }
    Ok(next)
}

/// Applies `next` after ordering the certificate of its database UI host when `tls`; puts
/// `before` back on any failure. `next.db_ui` is set.
fn switch_db_ui(
    ctx: &Ctx,
    paths: &PanelPaths,
    before: &PanelHost,
    mut next: PanelHost,
    tls: bool,
    contact: Option<&str>,
) -> Result<PanelHost, Fault> {
    let host = next
        .db_ui
        .as_ref()
        .map(|d| d.host.clone())
        .ok_or_else(|| Fault::new(Kind::Other, "no database UI host to switch to"))?;
    let stays = format!("the database UI stays {}", {
        before
            .db_ui
            .as_ref()
            .map_or("on the panel's origin", |d| d.host.as_str())
    });
    if tls {
        // Port 80 answers for the new name while the CA validates it (an existing name keeps
        // its certificate and redirect: the challenge is served before the redirect).
        let mut serving = before.clone();
        if before.db_ui.as_ref().map(|d| d.host.as_str()) != Some(host.as_str()) {
            serving.db_ui = Some(DbUiHost {
                host: host.clone(),
                tls: PanelTls::None,
            });
        }
        panel::apply(paths, &serving).map_err(fault)?;
        let generation = match order(ctx, &host, contact) {
            Ok(g) => g,
            Err(e) => {
                let _ = panel::apply(paths, before);
                return Err(Fault::new(e.kind, format!("{}; {stays}", e.message)));
            }
        };
        if let Some(d) = next.db_ui.as_mut() {
            d.tls = PanelTls::Store(generation.clone());
        }
        if let Err(e) = panel::apply(paths, &next) {
            let _ = panel::apply(paths, before);
            return Err(Fault::new(
                Kind::Other,
                format!("nginx refused the new vhost ({e}); {stays}"),
            ));
        }
        let _ = tls::retire(&ctx.hosting, &host, Some(&generation));
    } else if let Err(e) = panel::apply(paths, &next) {
        let _ = panel::apply(paths, before);
        return Err(fault(e));
    }
    Ok(next)
}

/// Whether a stored certificate is due for renewal.
fn renewal_due(tls: &PanelTls, cert: Option<PanelCert>, force: bool) -> bool {
    match (tls, cert) {
        (PanelTls::Store(_), Some(c)) => {
            force
                || needs_renewal(
                    &tls::CertificateInfo {
                        domains: c.names,
                        expires_at: c.expires_at,
                        issuer: c.issuer,
                    },
                    chrono::Utc::now().timestamp(),
                )
        }
        (PanelTls::Store(_), None) => true,
        _ => false,
    }
}

pub fn handle(ctx: &Ctx, req: Req, fds: Vec<OwnedFd>) -> Result<Done, Fault> {
    if let Req::ExportState = req {
        let mut fds = super::want_fds(fds, 1)?;
        let out = std::io::BufWriter::with_capacity(
            256 * 1024,
            std::fs::File::from(fds.pop().expect("one descriptor")),
        );
        let config = crate::hosting::backup::panel_state::config_dir(ctx.hosting.system);
        let report =
            crate::hosting::backup::panel_state::export(&config, &ctx.hosting.tls_dir, out)
                .map_err(fault)?;
        return Done::value(&report);
    }
    no_fds(&fds)?;
    if let Req::BackupFolder { path } = req {
        let path = crate::core::backups::destinations::valid_local_path(&path)
            .map_err(|_| Fault::refused("backup folder", &path))?;
        crate::core::backups::store::prepare_local_folder(std::path::Path::new(&path))
            .map_err(fault)?;
        return Done::unit();
    }
    let paths = PanelPaths::for_config(&ctx.hosting);
    match req {
        Req::State => {
            let p = panel::load(&paths).map_err(fault)?;
            Done::value(&state_of(&paths, p.as_ref()))
        }
        Req::SetHost { host, tls, contact } => {
            if !panel::valid_panel_host(&host) {
                return Err(Fault::refused("panel host", &host));
            }
            let before = current(ctx, &paths)?;
            if before.db_ui.as_ref().is_some_and(|d| d.host == host) {
                return Err(Fault::new(
                    Kind::Invalid,
                    "that name serves phpMyAdmin and pgweb; unset the database UI host first or pick another name",
                ));
            }
            let next = PanelHost {
                aliases: before
                    .aliases
                    .iter()
                    .filter(|a| **a != host)
                    .cloned()
                    .collect(),
                tls: if tls || before.host != host {
                    PanelTls::None
                } else {
                    before.tls.clone()
                },
                host,
                ..before.clone()
            };
            let next = switch(ctx, &paths, &before, next, tls, contact.as_deref())?;
            Done::value(&state_of(&paths, Some(&next)))
        }
        Req::SetDbUiHost { host, tls, contact } => {
            let before = current(ctx, &paths)?;
            let Some(host) = host else {
                let next = PanelHost {
                    db_ui: None,
                    ..before.clone()
                };
                panel::apply(&paths, &next).map_err(|e| {
                    let _ = panel::apply(&paths, &before);
                    fault(e)
                })?;
                if let Some(old) = &before.db_ui {
                    let _ = tls::remove_domain(&ctx.hosting, &old.host);
                }
                return Done::value(&state_of(&paths, Some(&next)));
            };
            if !panel::valid_panel_host(&host) {
                return Err(Fault::refused("database UI host", &host));
            }
            if host == before.host || before.aliases.contains(&host) {
                return Err(Fault::new(
                    Kind::Invalid,
                    "the database UI host must be a name of its own, not the panel's host or an alias",
                ));
            }
            let kept = before
                .db_ui
                .as_ref()
                .filter(|d| d.host == host && !tls)
                .map(|d| d.tls.clone());
            let next = PanelHost {
                db_ui: Some(DbUiHost {
                    host,
                    tls: kept.unwrap_or(PanelTls::None),
                }),
                ..before.clone()
            };
            let next = switch_db_ui(ctx, &paths, &before, next, tls, contact.as_deref())?;
            if let Some(old) = &before.db_ui
                && next.db_ui.as_ref().map(|d| &d.host) != Some(&old.host)
            {
                let _ = tls::remove_domain(&ctx.hosting, &old.host);
            }
            Done::value(&state_of(&paths, Some(&next)))
        }
        Req::Renew { contact, force } => {
            let Some(before) = panel::load(&paths).map_err(fault)? else {
                return Done::value(&Renewed {
                    renewed: false,
                    state: state_of(&paths, None),
                });
            };
            let mut now = before.clone();
            let mut renewed = false;
            let mut failure = None;
            if renewal_due(&before.tls, panel::cert_info(&paths, &before), force) {
                match switch(
                    ctx,
                    &paths,
                    &before,
                    before.clone(),
                    true,
                    contact.as_deref(),
                ) {
                    Ok(next) => {
                        now = next;
                        renewed = true;
                    }
                    Err(e) => failure = Some(e),
                }
            }
            // Both certificates are tried; the first failure is reported after the second try.
            if let Some(d) = now.db_ui.clone()
                && renewal_due(&d.tls, panel::db_ui_cert_info(&paths, &now), force)
            {
                match switch_db_ui(ctx, &paths, &now, now.clone(), true, contact.as_deref()) {
                    Ok(next) => {
                        now = next;
                        renewed = true;
                    }
                    Err(e) => failure = failure.or(Some(e)),
                }
            }
            if let Some(e) = failure {
                return Err(e);
            }
            Done::value(&Renewed {
                renewed,
                state: state_of(&paths, Some(&now)),
            })
        }
        Req::ExportState | Req::BackupFolder { .. } => unreachable!("handled above"),
    }
}

impl Host {
    pub fn panel_state(&self) -> Result<PanelState, Fault> {
        self.call(super::Request::Panel(Req::State))
    }

    pub fn panel_set_host(
        &self,
        host: &str,
        tls: bool,
        contact: Option<&str>,
    ) -> Result<PanelState, Fault> {
        self.call(super::Request::Panel(Req::SetHost {
            host: host.to_string(),
            tls,
            contact: contact.map(str::to_string),
        }))
    }

    /// Serves phpMyAdmin and pgweb on `host` (apart from the panel's origin), or on the panel's
    /// own origin with `None`.
    pub fn panel_set_db_ui_host(
        &self,
        host: Option<&str>,
        tls: bool,
        contact: Option<&str>,
    ) -> Result<PanelState, Fault> {
        self.call(super::Request::Panel(Req::SetDbUiHost {
            host: host.map(str::to_string),
            tls,
            contact: contact.map(str::to_string),
        }))
    }

    /// Writes the panel's configuration folder and certificate store as a tar stream into `tar`.
    pub fn panel_export_state(
        &self,
        tar: std::os::fd::BorrowedFd<'_>,
    ) -> Result<crate::hosting::backup::panel_state::Exported, Fault> {
        self.call_with(super::Request::Panel(Req::ExportState), &[tar])
            .map(|a| a.value)
    }

    /// Makes an admin backup destination folder writable for the web process.
    pub fn backup_folder(&self, path: &str) -> Result<(), Fault> {
        self.call(super::Request::Panel(Req::BackupFolder {
            path: path.to_string(),
        }))
    }

    pub fn panel_renew(&self, contact: Option<&str>, force: bool) -> Result<Renewed, Fault> {
        self.call(super::Request::Panel(Req::Renew {
            contact: contact.map(str::to_string),
            force,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::privsep::ops::{Request, dispatch};

    #[test]
    fn refuses_bad_hosts_and_unknown_fields() {
        let ctx = Ctx::from_env();
        for bad in [
            "server1",
            "../etc",
            "a b.com",
            "x.com;rm",
            "localhost.localdomain",
            "10.0.0.1",
        ] {
            let req = Request::Panel(Req::SetHost {
                host: bad.into(),
                tls: false,
                contact: None,
            });
            let err = dispatch(&ctx, req, vec![]).err().expect(bad);
            assert_eq!(err.kind, Kind::Refused, "{bad}");
        }
        assert!(
            serde_json::from_str::<Request>(
                r#"{"panel":{"set_host":{"host":"a.com","tls":false,"contact":null,"path":"/etc"}}}"#
            )
            .is_err()
        );
    }

    #[test]
    fn export_state_takes_exactly_one_descriptor_and_no_paths() {
        let ctx = Ctx::from_env();
        let err = dispatch(&ctx, Request::Panel(Req::ExportState), vec![])
            .err()
            .expect("no descriptor");
        assert_eq!(err.kind, Kind::Refused);
        assert!(
            serde_json::from_str::<Request>(r#"{"panel":{"export_state":{"dir":"/root"}}}"#)
                .is_err()
        );
        assert!(serde_json::from_str::<Request>(r#"{"panel":"export_state"}"#).is_ok());
    }
}
