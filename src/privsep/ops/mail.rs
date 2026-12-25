//! Area `mail`: the Postfix/Dovecot/OpenDKIM files and the maildirs. The helper renders every
//! file from the typed mail state with its own `MailConfig` (the renderer re-validates names,
//! targets, password hashes and sieve text), so a request never carries a path or a config line.
//! Certificates for the mail daemons are copied from the TLS store: a request names the source
//! files, and each must be exactly `<tls_dir>/<domain>/<generation>/{privkey,fullchain}.pem`.
//!
//! Sending mail, DNS checks and the webmail status stay in the panel process.

use std::{
    io,
    os::fd::{BorrowedFd, OwnedFd},
    path::{Component, Path},
};

use serde::{Deserialize, Serialize};

use super::{Ctx, Done, no_fds, tls::valid_generation, want_fds};
use crate::hosting::files::{ImportReport, Limits};
use crate::hosting::{
    HostingConfig,
    mail::{self, DkimKey, MailState, TlsSource, validate},
    valid_domain,
};
use crate::privsep::{Fault, Host, account::check_domain};

/// Most mailboxes asked about in one `usage` request.
pub const MAX_USAGE_ITEMS: usize = 10_000;
/// Most certificate sources of one `apply` (the host name and `mail.<domain>` per domain).
pub const MAX_TLS_SOURCES: usize = 10_001;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Req {
    /// Renders and installs every mail file for `state` and reloads the daemons that changed.
    Apply {
        state: MailState,
        tls: Vec<TlsSource>,
    },
    DkimGenerate {
        domain: String,
        selector: String,
    },
    DkimRemove {
        domain: String,
        selector: String,
    },
    RemoveMailbox {
        domain: String,
        local: String,
    },
    RemoveDomain {
        domain: String,
    },
    /// Bytes in use per `(domain, local part)`, in the order asked.
    Usage {
        items: Vec<(String, String)>,
    },
    /// fd in: the read end of a tar stream whose entries are relative to the mailbox's Maildir.
    ImportMaildir {
        domain: String,
        local_part: String,
    },
    /// fd in: the write end for a tar stream of the mailbox's Maildir (backups), read as `vmail`.
    ExportMaildir {
        domain: String,
        local_part: String,
    },
    /// The server's own mail name: Postfix `myhostname`, `/etc/mailname`, the self-signed fallback.
    SetHostname {
        name: String,
    },
    /// Final copy of one mailbox from an old server over IMAP (`doveadm backup -R`).
    SyncImap {
        address: String,
        source: mail::ImapSync,
        layout: mail::Layout,
    },
    /// Cutover from a staged tree: `rsync --delete` of one domain from the old server.
    StagingSync {
        domain: String,
        staging_dir: String,
        remote_dir: String,
        ssh: mail::staged::SshTarget,
    },
    /// Cutover from a staged tree: one mailbox's staged Maildir into the (emptied) mailbox.
    ImportStaged {
        domain: String,
        local_part: String,
        staging_dir: String,
    },
    /// What a copy would change (folder numbers on both sides), read-only.
    SyncStatus {
        address: String,
        source: mail::ImapSync,
        layout: mail::Layout,
    },
    /// rspamd's status and the spam counters for these domains (all when empty).
    SpamStatus {
        domains: Vec<String>,
    },
}

fn check_local(local: &str) -> Result<(), Fault> {
    if validate::valid_local_part(local) {
        Ok(())
    } else {
        Err(Fault::refused("mailbox", local))
    }
}

fn check_selector(selector: &str) -> Result<(), Fault> {
    if validate::valid_selector(selector) {
        Ok(())
    } else {
        Err(Fault::refused("DKIM selector", selector))
    }
}

/// `<root>/<domain>/<generation>/<file>` with every part checked; the domain and generation.
fn store_parts<'a>(root: &Path, path: &'a Path, file: &str) -> Option<(&'a str, &'a str)> {
    let rel = path.strip_prefix(root).ok()?;
    let mut parts = rel.components();
    let (Some(Component::Normal(d)), Some(Component::Normal(g)), Some(Component::Normal(f)), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return None;
    };
    let (d, g) = (d.to_str()?, g.to_str()?);
    (valid_domain(d) && valid_generation(g) && f == file).then_some((d, g))
}

/// certbot's files for the panel host (`install.sh --letsencrypt`):
/// `/etc/letsencrypt/live/<name>/{privkey,fullchain}.pem` of one name, resolving (they are
/// symlinks) into `/etc/letsencrypt/archive/<name>/`.
fn certbot_source(s: &TlsSource) -> bool {
    certbot_parts(Path::new(CERTBOT_LIVE), &s.key, &s.fullchain).is_some_and(|name| {
        [&s.key, &s.fullchain]
            .iter()
            .all(|p| match std::fs::canonicalize(p) {
                Ok(real) => real.starts_with(Path::new(CERTBOT_ARCHIVE).join(&name)),
                Err(_) => true,
            })
    })
}

const CERTBOT_LIVE: &str = "/etc/letsencrypt/live";
const CERTBOT_ARCHIVE: &str = "/etc/letsencrypt/archive";

/// The name both files are under in `live` (`<live>/<name>/privkey.pem` and `fullchain.pem`).
fn certbot_parts(live: &Path, key: &Path, chain: &Path) -> Option<String> {
    let one = |path: &Path, file: &str| -> Option<String> {
        let rel = path.strip_prefix(live).ok()?;
        let mut parts = rel.components();
        let (Some(Component::Normal(d)), Some(Component::Normal(f)), None) =
            (parts.next(), parts.next(), parts.next())
        else {
            return None;
        };
        let d = d.to_str()?;
        (valid_domain(d) && f == file).then(|| d.to_string())
    };
    let name = one(key, "privkey.pem")?;
    (one(chain, "fullchain.pem")? == name).then_some(name)
}

/// One certificate source: a valid host name and the key and chain of one stored generation.
/// An existing file must also resolve (symlinks included) to exactly that place in the store.
fn check_source(cfg: &HostingConfig, s: &TlsSource) -> Result<(), Fault> {
    if !valid_domain(&s.name) {
        return Err(Fault::refused("mail host", &s.name));
    }
    let canonical_root = std::fs::canonicalize(&cfg.tls_dir).ok();
    let mut roots: Vec<&Path> = vec![&cfg.tls_dir];
    roots.extend(canonical_root.as_deref());
    let place = |path: &Path, file: &str| -> Option<(String, String)> {
        roots.iter().find_map(|root| {
            let (d, g) = store_parts(root, path, file)?;
            Some((d.to_string(), g.to_string()))
        })
    };
    let bad = |path: &Path| Fault::refused("TLS source", &path.display().to_string());
    if certbot_source(s) {
        return Ok(());
    }
    let (Some(key), Some(chain)) = (
        place(&s.key, "privkey.pem"),
        place(&s.fullchain, "fullchain.pem"),
    ) else {
        return Err(bad(&s.key));
    };
    if key != chain {
        return Err(bad(&s.fullchain));
    }
    if let Some(root) = &canonical_root {
        for (given, file) in [(&s.key, "privkey.pem"), (&s.fullchain, "fullchain.pem")] {
            // Missing files are skipped by the engine; present ones must not leave the store
            // (a symlink in the generation or in the path resolves elsewhere).
            if let Ok(real) = std::fs::canonicalize(given)
                && real != root.join(&key.0).join(&key.1).join(file)
            {
                return Err(bad(given));
            }
        }
    }
    Ok(())
}

pub fn handle(ctx: &Ctx, req: Req, fds: Vec<OwnedFd>) -> Result<Done, Fault> {
    if let Req::ImportMaildir { domain, local_part } = req {
        let mut fds = want_fds(fds, 1)?;
        check_domain(&domain)?;
        check_local(&local_part)?;
        let input = std::io::BufReader::with_capacity(
            256 * 1024,
            std::fs::File::from(fds.pop().expect("one descriptor")),
        );
        let limits = Limits {
            archive_bytes: 1 << 40,
            entries: 5_000_000,
            ..Limits::default()
        };
        let report = mail::import_maildir(&ctx.mail, &domain, &local_part, input, limits)
            .map_err(super::files::fault)?;
        return Done::value(&report);
    }
    if let Req::ExportMaildir { domain, local_part } = req {
        let mut fds = want_fds(fds, 1)?;
        check_domain(&domain)?;
        check_local(&local_part)?;
        let mut out = std::io::BufWriter::with_capacity(
            256 * 1024,
            std::fs::File::from(fds.pop().expect("one descriptor")),
        );
        mail::export_maildir(&ctx.mail, &domain, &local_part, &mut out)
            .map_err(super::files::fault)?;
        std::io::Write::flush(&mut out).map_err(|e| super::files::fault(e.into()))?;
        return Done::unit();
    }
    no_fds(&fds)?;
    match req {
        Req::Apply { state, tls } => {
            if tls.len() > MAX_TLS_SOURCES {
                return Err(Fault::refused("TLS sources", &tls.len().to_string()));
            }
            for s in &tls {
                check_source(&ctx.hosting, s)?;
            }
            // Names, targets, hashes and sieve text are validated while rendering.
            mail::apply(&ctx.mail, &state, &tls)?;
            Done::unit()
        }
        Req::DkimGenerate { domain, selector } => {
            check_domain(&domain)?;
            check_selector(&selector)?;
            Done::value(&mail::generate_key(&ctx.mail, &domain, &selector)?)
        }
        Req::DkimRemove { domain, selector } => {
            check_domain(&domain)?;
            check_selector(&selector)?;
            mail::remove_key(&ctx.mail, &domain, &selector)?;
            Done::unit()
        }
        Req::RemoveMailbox { domain, local } => {
            check_domain(&domain)?;
            check_local(&local)?;
            mail::remove_mailbox_data(&ctx.mail, &domain, &local)?;
            Done::unit()
        }
        Req::RemoveDomain { domain } => {
            check_domain(&domain)?;
            mail::remove_domain_data(&ctx.mail, &domain)?;
            Done::unit()
        }
        Req::ImportMaildir { .. } | Req::ExportMaildir { .. } => unreachable!("handled above"),
        Req::SetHostname { name } => {
            check_domain(&name)?;
            mail::set_hostname(&ctx.mail, &name)?;
            Done::unit()
        }
        Req::SyncImap {
            address,
            source,
            layout,
        } => {
            let Some((local, domain)) = validate::split_address(&address) else {
                return Err(Fault::refused("address", &address));
            };
            check_domain(&domain)?;
            check_local(&local)?;
            if source.check().is_err() {
                return Err(Fault::refused("sync source", &source.host));
            }
            mail::sync_imap(&ctx.mail, &address, &source, layout)?;
            Done::unit()
        }
        Req::StagingSync {
            domain,
            staging_dir,
            remote_dir,
            ssh,
        } => {
            check_domain(&domain)?;
            if !mail::staged::valid_staging_dir(&staging_dir) {
                return Err(Fault::refused("staging folder", &staging_dir));
            }
            if ssh.check().is_err() {
                return Err(Fault::refused("SSH target", &ssh.host));
            }
            mail::staged::rsync_domain(&ctx.mail, &domain, &staging_dir, &remote_dir, &ssh)?;
            Done::unit()
        }
        Req::ImportStaged {
            domain,
            local_part,
            staging_dir,
        } => {
            check_domain(&domain)?;
            check_local(&local_part)?;
            if !mail::staged::valid_staging_dir(&staging_dir) {
                return Err(Fault::refused("staging folder", &staging_dir));
            }
            let limits = Limits {
                archive_bytes: 1 << 40,
                entries: 5_000_000,
                ..Limits::default()
            };
            let report =
                mail::staged::import_staged(&ctx.mail, &domain, &local_part, &staging_dir, limits)
                    .map_err(super::files::fault)?;
            Done::value(&report)
        }
        Req::SyncStatus {
            address,
            source,
            layout,
        } => {
            let Some((local, domain)) = validate::split_address(&address) else {
                return Err(Fault::refused("address", &address));
            };
            check_domain(&domain)?;
            check_local(&local)?;
            if source.check().is_err() {
                return Err(Fault::refused("sync source", &source.host));
            }
            Done::value(&mail::sync_status(&ctx.mail, &address, &source, layout)?)
        }
        Req::SpamStatus { domains } => {
            if domains.len() > MAX_USAGE_ITEMS {
                return Err(Fault::refused("domains", &domains.len().to_string()));
            }
            for d in &domains {
                check_domain(d)?;
            }
            Done::value(&mail::spam::status(
                ctx.mail.spam && ctx.mail.enabled,
                &domains,
            ))
        }
        Req::Usage { items } => {
            if items.len() > MAX_USAGE_ITEMS {
                return Err(Fault::refused("usage items", &items.len().to_string()));
            }
            for (domain, local) in &items {
                check_domain(domain)?;
                check_local(local)?;
            }
            let used: Vec<Option<u64>> = items
                .iter()
                .map(|(d, l)| mail::usage(&ctx.mail, d, l))
                .collect();
            Done::value(&used)
        }
    }
}

impl Host {
    /// Writes a tar stream of one mailbox's Maildir into `tar` (read as `vmail`).
    pub fn mail_export_maildir(
        &self,
        domain: &str,
        local_part: &str,
        tar: BorrowedFd<'_>,
    ) -> Result<(), Fault> {
        self.call_with::<()>(
            super::Request::Mail(Req::ExportMaildir {
                domain: domain.to_string(),
                local_part: local_part.to_string(),
            }),
            &[tar],
        )
        .map(|_| ())
    }

    /// Imports a tar stream (entries relative to the Maildir) into one mailbox as `vmail`.
    pub fn mail_import_maildir(
        &self,
        domain: &str,
        local_part: &str,
        tar: BorrowedFd<'_>,
    ) -> Result<ImportReport, Fault> {
        self.call_with::<ImportReport>(
            super::Request::Mail(Req::ImportMaildir {
                domain: domain.to_string(),
                local_part: local_part.to_string(),
            }),
            &[tar],
        )
        .map(|a| a.value)
    }

    /// Installs the mail files for `state`; `tls` are the certificates of the mail host names.
    pub fn mail_apply(&self, state: &MailState, tls: &[TlsSource]) -> io::Result<()> {
        self.run(super::Request::Mail(Req::Apply {
            state: state.clone(),
            tls: tls.to_vec(),
        }))
    }

    pub fn mail_dkim_generate(&self, domain: &str, selector: &str) -> io::Result<DkimKey> {
        self.call(super::Request::Mail(Req::DkimGenerate {
            domain: domain.to_string(),
            selector: selector.to_string(),
        }))
        .map_err(io::Error::from)
    }

    pub fn mail_dkim_remove(&self, domain: &str, selector: &str) -> io::Result<()> {
        self.run(super::Request::Mail(Req::DkimRemove {
            domain: domain.to_string(),
            selector: selector.to_string(),
        }))
    }

    pub fn mail_remove_mailbox(&self, domain: &str, local: &str) -> io::Result<()> {
        self.run(super::Request::Mail(Req::RemoveMailbox {
            domain: domain.to_string(),
            local: local.to_string(),
        }))
    }

    /// rspamd's status and the counters of `domains` (all when empty).
    pub fn mail_spam_status(&self, domains: &[String]) -> io::Result<mail::spam::SpamStatus> {
        self.call(super::Request::Mail(Req::SpamStatus {
            domains: domains.to_vec(),
        }))
        .map_err(io::Error::from)
    }

    pub fn mail_remove_domain(&self, domain: &str) -> io::Result<()> {
        self.run(super::Request::Mail(Req::RemoveDomain {
            domain: domain.to_string(),
        }))
    }

    /// Copies one mailbox from an old server (may take long: a whole mailbox).
    pub fn mail_sync_imap(
        &self,
        address: &str,
        source: &mail::ImapSync,
        layout: mail::Layout,
    ) -> io::Result<()> {
        self.run(super::Request::Mail(Req::SyncImap {
            address: address.to_string(),
            source: source.clone(),
            layout,
        }))
    }

    /// Brings a domain's staged tree up to date from the old server (rsync over SSH).
    pub fn mail_staging_sync(
        &self,
        domain: &str,
        staging_dir: &str,
        remote_dir: &str,
        ssh: &mail::staged::SshTarget,
    ) -> io::Result<()> {
        self.run(super::Request::Mail(Req::StagingSync {
            domain: domain.to_string(),
            staging_dir: staging_dir.to_string(),
            remote_dir: remote_dir.to_string(),
            ssh: ssh.clone(),
        }))
    }

    /// Copies one mailbox from the staged tree into the mail store.
    pub fn mail_import_staged(
        &self,
        domain: &str,
        local: &str,
        staging_dir: &str,
    ) -> io::Result<()> {
        self.call::<serde_json::Value>(super::Request::Mail(Req::ImportStaged {
            domain: domain.to_string(),
            local_part: local.to_string(),
            staging_dir: staging_dir.to_string(),
        }))
        .map(|_| ())
        .map_err(io::Error::from)
    }

    /// Folder numbers of one mailbox on the source and here (the dry run of a copy).
    pub fn mail_sync_status(
        &self,
        address: &str,
        source: &mail::ImapSync,
        layout: mail::Layout,
    ) -> io::Result<Vec<mail::FolderStatus>> {
        self.call(super::Request::Mail(Req::SyncStatus {
            address: address.to_string(),
            source: source.clone(),
            layout,
        }))
        .map_err(io::Error::from)
    }

    pub fn mail_set_hostname(&self, name: &str) -> io::Result<()> {
        self.run(super::Request::Mail(Req::SetHostname {
            name: name.to_string(),
        }))
    }

    /// Bytes in use per `(domain, local part)`; `None` for a mailbox that never got mail.
    pub fn mail_usage(&self, items: &[(String, String)]) -> io::Result<Vec<Option<u64>>> {
        self.call(super::Request::Mail(Req::Usage {
            items: items.to_vec(),
        }))
        .map_err(io::Error::from)
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, sync::Arc};

    use super::super::{Request, dispatch};
    use super::*;
    use crate::hosting::{
        mail::{AliasState, AutoReply, Dkim, DomainState, MailConfig, MailboxState},
        systemd::SystemdConfig,
    };
    use crate::privsep::Kind;

    const HASH: &str = "{ARGON2ID}$argon2id$v=19$x";

    #[test]
    fn certbot_paths_are_one_name_in_live() {
        let live = Path::new("/etc/letsencrypt/live");
        let p = |s: &str| std::path::PathBuf::from(s);
        assert_eq!(
            certbot_parts(
                live,
                &p("/etc/letsencrypt/live/panel.a.test/privkey.pem"),
                &p("/etc/letsencrypt/live/panel.a.test/fullchain.pem")
            ),
            Some("panel.a.test".into())
        );
        for (k, c) in [
            (
                "/etc/letsencrypt/live/a.test/privkey.pem",
                "/etc/letsencrypt/live/b.test/fullchain.pem",
            ),
            (
                "/etc/letsencrypt/live/../x/privkey.pem",
                "/etc/letsencrypt/live/../x/fullchain.pem",
            ),
            (
                "/etc/letsencrypt/live/a.test/x/privkey.pem",
                "/etc/letsencrypt/live/a.test/fullchain.pem",
            ),
            ("/etc/shadow", "/etc/letsencrypt/live/a.test/fullchain.pem"),
            (
                "/etc/letsencrypt/live/a.test/fullchain.pem",
                "/etc/letsencrypt/live/a.test/fullchain.pem",
            ),
        ] {
            assert_eq!(certbot_parts(live, &p(k), &p(c)), None, "{k}");
        }
    }

    #[test]
    fn sync_imap_is_checked() {
        let ctx = Ctx::from_env();
        let source = mail::ImapSync {
            host: "192.0.2.1".into(),
            port: 993,
            tls: mail::remote::Tls::Tls,
            verify_cert: false,
            master_user: Some("migrate".into()),
            password: "x".into(),
        };
        for (address, source) in [
            ("../x@a.test", source.clone()),
            ("a@b@a.test", source.clone()),
            (
                "info@a.test",
                mail::ImapSync {
                    host: "x;reboot".into(),
                    ..source.clone()
                },
            ),
            (
                "info@a.test",
                mail::ImapSync {
                    password: "a\nb".into(),
                    ..source.clone()
                },
            ),
            (
                "info@a.test",
                mail::ImapSync {
                    master_user: Some("a b".into()),
                    ..source.clone()
                },
            ),
        ] {
            let err = dispatch(
                &ctx,
                Request::Mail(Req::SyncImap {
                    address: address.into(),
                    source,
                    layout: mail::Layout::Plesk,
                }),
                vec![],
            )
            .err()
            .unwrap();
            assert_eq!(err.kind, Kind::Refused, "{address}");
        }
    }

    #[test]
    fn set_hostname_is_checked() {
        let ctx = Ctx::from_env();
        let err = dispatch(
            &ctx,
            Request::Mail(Req::SetHostname {
                name: "x;reboot".into(),
            }),
            vec![],
        )
        .err()
        .unwrap();
        assert_eq!(err.kind, Kind::Refused);
    }
    const GEN: &str = "0123456789abcdef0123456789abcdef";

    fn ctx(dir: &Path) -> Ctx {
        Ctx {
            hosting: HostingConfig {
                tls_dir: dir.join("tls"),
                ..HostingConfig::dev()
            },
            systemd: SystemdConfig::dev(),
            mail: MailConfig {
                dir: dir.join("etc"),
                vmail_root: dir.join("vmail"),
                enabled: false,
                hostname: "host.test".into(),
                ..MailConfig::dev()
            },
        }
    }

    fn run(ctx: &Ctx, req: Req) -> Result<Done, Fault> {
        dispatch(ctx, Request::Mail(req), vec![])
    }

    fn state(mutate: impl FnOnce(&mut DomainState)) -> MailState {
        let mut d = DomainState {
            name: "a.test".into(),
            enabled: true,
            active: true,
            spam: None,
            catch_all: vec![],
            dkim: Some(Dkim {
                selector: "m1".into(),
            }),
            mailboxes: vec![MailboxState {
                local: "info".into(),
                password_hash: HASH.into(),
                spam: None,
                quota_mb: 10,
                autoreply: None,
                forward_to: vec![],
                forward_keep_copy: true,
                layout: Default::default(),
                legacy_hashes: None,
            }],
            aliases: vec![AliasState {
                local: "sales".into(),
                targets: vec!["info@a.test".into()],
            }],
        };
        mutate(&mut d);
        MailState {
            domains: vec![d],
            ..Default::default()
        }
    }

    fn refused(r: Result<Done, Fault>, what: &str) {
        match r {
            Err(f) => assert!(
                matches!(f.kind, Kind::Refused | Kind::Invalid),
                "{what}: {f:?}"
            ),
            Ok(_) => panic!("{what}: was accepted"),
        }
    }

    /// Writes a key and chain into the store the way the engine lays them out.
    fn stored(
        ctx: &Ctx,
        domain: &str,
        generation: &str,
    ) -> (std::path::PathBuf, std::path::PathBuf) {
        let dir = ctx.hosting.tls_dir.join(domain).join(generation);
        fs::create_dir_all(&dir).unwrap();
        let (key, chain) = (dir.join("privkey.pem"), dir.join("fullchain.pem"));
        fs::write(&key, "KEY").unwrap();
        fs::write(&chain, "CHAIN").unwrap();
        (key, chain)
    }

    #[test]
    fn bad_state_is_refused_before_anything_is_written() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ctx(tmp.path());
        let cases: Vec<(&str, MailState)> = vec![
            ("domain", state(|d| d.name = "a.test;id".into())),
            ("domain ..", state(|d| d.name = "../etc".into())),
            ("local", state(|d| d.mailboxes[0].local = "../x".into())),
            (
                "hash newline",
                state(|d| d.mailboxes[0].password_hash = format!("{HASH}\nroot:x")),
            ),
            (
                "hash scheme",
                state(|d| d.mailboxes[0].password_hash = "plain".into()),
            ),
            (
                "selector",
                state(|d| {
                    d.dkim = Some(Dkim {
                        selector: "a/b".into(),
                    })
                }),
            ),
            ("alias local", state(|d| d.aliases[0].local = "a b".into())),
            (
                "alias target",
                state(|d| d.aliases[0].targets = vec!["x@y.test\nz".into()]),
            ),
            ("catch-all", state(|d| d.catch_all = vec!["no at".into()])),
            (
                "autoreply",
                state(|d| {
                    d.mailboxes[0].autoreply = Some(AutoReply {
                        subject: "hi\nBcc: x".into(),
                        body: "b".into(),
                        until: None,
                    })
                }),
            ),
        ];
        for (what, state) in cases {
            refused(run(&ctx, Req::Apply { state, tls: vec![] }), what);
        }
        assert!(!ctx.mail.dir.join("passwd").exists());
    }

    #[test]
    fn tls_sources_must_come_from_the_store() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ctx(tmp.path());
        let tls_dir = ctx.hosting.tls_dir.clone();
        let (key, chain) = stored(&ctx, "a.test", GEN);
        let (okey, ochain) = stored(&ctx, "b.test", "fedcba9876543210fedcba9876543210");
        let outside = tmp.path().join("secret.pem");
        fs::write(&outside, "S").unwrap();
        let link = tls_dir.join("a.test").join("1".repeat(32));
        fs::create_dir_all(&link).unwrap();
        std::os::unix::fs::symlink("/etc/shadow", link.join("privkey.pem")).unwrap();
        std::os::unix::fs::symlink(&outside, link.join("fullchain.pem")).unwrap();
        let src = |name: &str, key: &Path, fullchain: &Path| TlsSource {
            name: name.into(),
            key: key.into(),
            fullchain: fullchain.into(),
            default: false,
        };
        let bad: Vec<(&str, TlsSource)> = vec![
            (
                "shadow",
                src("mail.a.test", Path::new("/etc/shadow"), &chain),
            ),
            (
                "dotdot",
                src("mail.a.test", &tls_dir.join("../x/privkey.pem"), &chain),
            ),
            (
                "dotdot inside",
                src(
                    "mail.a.test",
                    &tls_dir.join(format!("a.test/{GEN}/../{GEN}/privkey.pem")),
                    &chain,
                ),
            ),
            ("other file", src("mail.a.test", &key, &key)),
            ("swapped", src("mail.a.test", &chain, &key)),
            ("mixed generations", src("mail.a.test", &key, &ochain)),
            ("mixed domains", src("mail.a.test", &okey, &chain)),
            ("name", src("mail.a.test;id", &key, &chain)),
            ("name slash", src("../x", &key, &chain)),
            (
                "symlinked generation",
                src(
                    "mail.a.test",
                    &link.join("privkey.pem"),
                    &link.join("fullchain.pem"),
                ),
            ),
        ];
        for (what, source) in bad {
            refused(
                run(
                    &ctx,
                    Req::Apply {
                        state: state(|_| {}),
                        tls: vec![source],
                    },
                ),
                what,
            );
        }
        assert!(!ctx.mail.dir.join("passwd").exists(), "nothing applied");
        // The honest request works and copies the certificate for the mail host.
        run(
            &ctx,
            Req::Apply {
                state: state(|_| {}),
                tls: vec![src("host.test", &key, &chain)],
            },
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(ctx.mail.tls_dir().join("default.crt")).unwrap(),
            "CHAIN"
        );
    }

    #[test]
    fn dkim_and_data_requests_refuse_bad_names() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ctx(tmp.path());
        let s = |v: &str| v.to_string();
        for domain in ["a.test;id", "../etc", "a.test/x", ""] {
            refused(
                run(
                    &ctx,
                    Req::DkimGenerate {
                        domain: s(domain),
                        selector: s("m1"),
                    },
                ),
                domain,
            );
            refused(
                run(
                    &ctx,
                    Req::DkimRemove {
                        domain: s(domain),
                        selector: s("m1"),
                    },
                ),
                domain,
            );
            refused(
                run(
                    &ctx,
                    Req::RemoveMailbox {
                        domain: s(domain),
                        local: s("info"),
                    },
                ),
                domain,
            );
            refused(run(&ctx, Req::RemoveDomain { domain: s(domain) }), domain);
        }
        for selector in ["a/b", "../x", "m.1", "", "-m", "M1"] {
            refused(
                run(
                    &ctx,
                    Req::DkimGenerate {
                        domain: s("a.test"),
                        selector: s(selector),
                    },
                ),
                selector,
            );
            refused(
                run(
                    &ctx,
                    Req::DkimRemove {
                        domain: s("a.test"),
                        selector: s(selector),
                    },
                ),
                selector,
            );
        }
        for local in ["../x", "..", "a/b", "", "A", ".x", "a\nb"] {
            refused(
                run(
                    &ctx,
                    Req::RemoveMailbox {
                        domain: s("a.test"),
                        local: s(local),
                    },
                ),
                local,
            );
        }
        // A bystander must survive all of that.
        let keep = ctx.mail.vmail_root.join("a.test/info/Maildir");
        fs::create_dir_all(&keep).unwrap();
        refused(
            run(
                &ctx,
                Req::RemoveMailbox {
                    domain: s("a.test"),
                    local: s("../a.test"),
                },
            ),
            "traversal",
        );
        assert!(keep.exists());
    }

    #[test]
    fn usage_is_validated_and_bounded() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ctx(tmp.path());
        let item = |d: &str, l: &str| (d.to_string(), l.to_string());
        refused(
            run(
                &ctx,
                Req::Usage {
                    items: vec![item("a.test", "ok"), item("a.test", "../x")],
                },
            ),
            "local",
        );
        refused(
            run(
                &ctx,
                Req::Usage {
                    items: vec![item("a.test;id", "ok")],
                },
            ),
            "domain",
        );
        refused(
            run(
                &ctx,
                Req::Usage {
                    items: vec![item("a.test", "info"); MAX_USAGE_ITEMS + 1],
                },
            ),
            "too many",
        );
        let ok = run(
            &ctx,
            Req::Usage {
                items: vec![item("a.test", "info"); MAX_USAGE_ITEMS],
            },
        )
        .unwrap();
        assert_eq!(ok.value.as_array().unwrap().len(), MAX_USAGE_ITEMS);
    }

    #[test]
    fn happy_path_in_dev() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ctx(tmp.path());
        let host = Host::Local(Arc::new(ctx.clone()));
        host.mail_apply(&state(|_| {}), &[]).unwrap();
        let passwd = fs::read_to_string(ctx.mail.dir.join("passwd")).unwrap();
        assert!(passwd.contains("info@a.test:"), "{passwd}");
        assert!(
            fs::read_to_string(ctx.mail.dir.join("dkim-keys"))
                .unwrap()
                .contains("m1._domainkey.a.test")
        );
        // Usage and removal of data.
        let maildir = ctx.mail.vmail_root.join("a.test/info/Maildir");
        fs::create_dir_all(&maildir).unwrap();
        fs::write(maildir.join("maildirsize"), "0S\n42 1\n").unwrap();
        let items = vec![
            ("a.test".to_string(), "info".to_string()),
            ("a.test".to_string(), "none".to_string()),
        ];
        assert_eq!(host.mail_usage(&items).unwrap(), [Some(42), None]);
        host.mail_remove_mailbox("a.test", "info").unwrap();
        host.mail_remove_mailbox("a.test", "info").unwrap();
        assert!(!ctx.mail.vmail_root.join("a.test/info").exists());
        // DKIM key: generated (needs openssl) and removed again.
        if std::process::Command::new("openssl")
            .arg("version")
            .output()
            .is_ok()
        {
            let key = host.mail_dkim_generate("a.test", "m2").unwrap();
            assert!(key.public.starts_with("MIIBIjAN"));
            let file = ctx.mail.key_dir().join("a.test.m2.private");
            assert!(file.exists());
            host.mail_dkim_remove("a.test", "m2").unwrap();
            assert!(!file.exists());
            host.mail_dkim_remove("a.test", "m2").unwrap();
        }
        fs::create_dir_all(ctx.mail.vmail_root.join("a.test/x")).unwrap();
        host.mail_remove_domain("a.test").unwrap();
        assert!(!ctx.mail.vmail_root.join("a.test").exists());
    }

    #[test]
    fn requests_round_trip_and_refuse_unknown_fields() {
        let req = Request::Mail(Req::Apply {
            state: state(|d| {
                d.mailboxes[0].autoreply = Some(AutoReply {
                    subject: "Away".into(),
                    body: "Back".into(),
                    until: chrono::NaiveDate::from_ymd_opt(2030, 1, 2),
                })
            }),
            tls: vec![TlsSource {
                name: "host.test".into(),
                key: "/k".into(),
                fullchain: "/c".into(),
                default: false,
            }],
        });
        let json = serde_json::to_string(&req).unwrap();
        assert_eq!(
            serde_json::to_string(&serde_json::from_str::<Request>(&json).unwrap()).unwrap(),
            json
        );
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        let with = |pointer: &str, key: &str| {
            let mut v = value.clone();
            v.pointer_mut(pointer)
                .unwrap()
                .as_object_mut()
                .unwrap()
                .insert(key.into(), "x".into());
            v.to_string()
        };
        for pointer in [
            "/mail/apply",
            "/mail/apply/state",
            "/mail/apply/state/domains/0",
            "/mail/apply/state/domains/0/dkim",
            "/mail/apply/state/domains/0/mailboxes/0",
            "/mail/apply/state/domains/0/mailboxes/0/autoreply",
            "/mail/apply/state/domains/0/aliases/0",
            "/mail/apply/tls/0",
        ] {
            assert!(
                serde_json::from_str::<Request>(&with(pointer, "path")).is_err(),
                "{pointer}"
            );
        }
        for bad in [
            r#"{"mail":{"remove_domain":{"domain":"a.test","dir":"/"}}}"#,
            r#"{"mail":{"usage":{"items":[["a.test","x","y"]]}}}"#,
            r#"{"mail":{"dkim_generate":{"domain":"a.test","selector":"m1","key_dir":"/"}}}"#,
            r#"{"mail":"apply"}"#,
        ] {
            assert!(serde_json::from_str::<Request>(bad).is_err(), "{bad}");
        }
    }

    fn tar_of(entries: &[(&str, tar::EntryType, &[u8])]) -> Vec<u8> {
        let mut b = tar::Builder::new(Vec::new());
        for (name, kind, data) in entries {
            let mut h = tar::Header::new_gnu();
            h.as_gnu_mut().unwrap().name[..name.len()].copy_from_slice(name.as_bytes());
            h.set_entry_type(*kind);
            h.set_mode(0o666);
            h.set_size(data.len() as u64);
            h.set_cksum();
            b.append(&h, *data).unwrap();
        }
        b.into_inner().unwrap()
    }

    fn fd_of(bytes: &[u8]) -> OwnedFd {
        let (r, w) = crate::core::files::pipe::pipe().unwrap();
        let bytes = bytes.to_vec();
        std::thread::spawn(move || {
            let _ = std::io::Write::write_all(&mut fs::File::from(w), &bytes);
        });
        r
    }

    fn import(ctx: &Ctx, domain: &str, local: &str, tar: &[u8]) -> Result<Done, Fault> {
        dispatch(
            ctx,
            Request::Mail(Req::ImportMaildir {
                domain: domain.into(),
                local_part: local.into(),
            }),
            vec![fd_of(tar)],
        )
    }

    #[test]
    fn maildir_export_streams_the_mailbox_and_refuses_bad_names() {
        use tar::EntryType as T;
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ctx(tmp.path());
        let tar = tar_of(&[
            ("cur/", T::Directory, b""),
            ("cur/1:2,S", T::Regular, b"Subject: one\n"),
        ]);
        import(&ctx, "a.test", "info", &tar).unwrap();
        let export = |d: &str, l: &str| {
            let (r, w) = crate::core::files::pipe::pipe().unwrap();
            let reader = std::thread::spawn(move || {
                let mut names = Vec::new();
                let mut a = tar::Archive::new(fs::File::from(r));
                for e in a.entries().unwrap() {
                    names.push(e.unwrap().path().unwrap().display().to_string());
                }
                names
            });
            let done = dispatch(
                &ctx,
                Request::Mail(Req::ExportMaildir {
                    domain: d.into(),
                    local_part: l.into(),
                }),
                vec![w],
            );
            (done, reader.join().unwrap())
        };
        let (done, names) = export("a.test", "info");
        assert!(done.is_ok());
        assert!(names.contains(&"cur/1:2,S".to_string()), "{names:?}");
        let (done, names) = export("a.test", "nobody");
        assert!(done.is_ok() && names.is_empty());
        for (d, l) in [("../a.test", "info"), ("a.test", "../x")] {
            let (done, _) = export(d, l);
            assert_eq!(done.err().unwrap().kind, Kind::Refused);
        }
    }

    #[test]
    fn maildir_import_keeps_mail_and_uids_but_not_dovecot_indexes() {
        use std::os::unix::fs::PermissionsExt;
        use tar::EntryType as T;
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ctx(tmp.path());
        let tar = tar_of(&[
            ("cur/", T::Directory, b""),
            ("cur/123:2,S", T::Regular, b"Subject: hi\n"),
            (".Sent/cur/9:2,S", T::Regular, b"sent"),
            ("dovecot-uidlist", T::Regular, b"3 V1 N2\n"),
            ("dovecot-uidvalidity", T::Regular, b"x"),
            ("dovecot.index.cache", T::Regular, b"x"),
            (".Sent/dovecot.index.log", T::Regular, b"x"),
            ("dovecot.list.index", T::Regular, b"x"),
            ("maildirsize", T::Regular, b"x"),
            ("subscriptions", T::Regular, b"Sent\n"),
            ("../escape", T::Regular, b"evil"),
            ("lnk", T::Symlink, b""),
        ]);
        let done = import(&ctx, "a.test", "info", &tar).unwrap_or_else(|e| panic!("{e}"));
        let r: ImportReport = serde_json::from_value(done.value).unwrap();
        assert_eq!((r.files, r.dirs), (5, 1), "{r:?}");
        assert_eq!(r.skipped_count, 6, "{r:?}");
        let md = tmp.path().join("vmail/a.test/info/Maildir");
        assert_eq!(fs::read(md.join("cur/123:2,S")).unwrap(), b"Subject: hi\n");
        assert!(md.join(".Sent/cur/9:2,S").exists());
        assert!(md.join("dovecot-uidlist").exists() && md.join("subscriptions").exists());
        assert!(md.join("dovecot-uidvalidity").exists());
        for gone in [
            "dovecot.index.cache",
            ".Sent/dovecot.index.log",
            "dovecot.list.index",
            "maildirsize",
            "lnk",
        ] {
            assert!(!md.join(gone).exists(), "{gone}");
        }
        assert!(!tmp.path().join("vmail/a.test/info/escape").exists());
        let mode = |p: &str| fs::metadata(md.join(p)).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode("cur/123:2,S"), 0o600);
        assert_eq!(mode("cur"), 0o700);
        assert_eq!(mode(".Sent"), 0o700);
        assert_eq!(
            fs::metadata(&md).unwrap().permissions().mode() & 0o777,
            0o700
        );
        // Second run overwrites.
        import(&ctx, "a.test", "info", &tar).unwrap();
    }

    #[test]
    fn maildir_import_refuses_bad_names_and_descriptors() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ctx(tmp.path());
        let tar = tar_of(&[]);
        for (d, l) in [
            ("../a.test", "info"),
            ("a.test;id", "info"),
            ("", "info"),
            ("a.test", "../x"),
            ("a.test", "a/b"),
            ("a.test", ""),
            ("a.test", ".."),
        ] {
            let e = import(&ctx, d, l, &tar)
                .err()
                .unwrap_or_else(|| panic!("{d} {l}"));
            assert_eq!(e.kind, Kind::Refused, "{d} {l}: {e}");
        }
        let req = |fds| {
            dispatch(
                &ctx,
                Request::Mail(Req::ImportMaildir {
                    domain: "a.test".into(),
                    local_part: "info".into(),
                }),
                fds,
            )
        };
        assert!(req(vec![]).is_err());
        assert!(req(vec![fd_of(&tar), fd_of(&tar)]).is_err());
        assert!(!tmp.path().join("vmail/a.test").exists());
        // Other mail requests still take no descriptor.
        assert!(
            dispatch(
                &ctx,
                Request::Mail(Req::RemoveDomain {
                    domain: "a.test".into()
                }),
                vec![fd_of(&tar)]
            )
            .is_err()
        );
    }
}
