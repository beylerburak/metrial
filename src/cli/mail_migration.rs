//! `metrial mail-host ...`, `metrial mail-source ...` and `metrial mail-remote ...`: moving mail
//! from another server domain by domain (admin). Passwords and private keys are read from
//! stdin or files, never from the command line.

use std::io::Read;

use super::args::Args;
use super::output::{Table, fields, opt, opt_time};
use super::parse::confirmed;
use super::run::show;
use crate::core::{
    Actor, Core, CoreError, CoreResult, dns_providers, import,
    mail::{
        self as core_mail, MailRelay, MailRelayChanges, NewMailRelay,
        migration::{
            self as mig, MailHostAlias, MailSource, MailSourceChanges, NewMailHost, NewMailSource,
            NewRemoteDomain, Preflight, RelayImport, RemoteDomain, RemoteDomainChanges,
            UploadCertificate,
        },
    },
};

#[derive(Debug, PartialEq, Default)]
pub struct RelayArgs {
    host: Option<String>,
    port: Option<u16>,
    tls: Option<String>,
    user: Option<String>,
    password_stdin: bool,
    recipients: Option<Vec<String>>,
    senders: Option<Vec<String>>,
    default: Option<bool>,
    rename: Option<String>,
}

fn list_arg(a: &mut Args, name: &str) -> Result<Option<Vec<String>>, String> {
    Ok(a.value(name)?.map(|v| {
        v.split([',', ' '])
            .map(str::trim)
            .filter(|d| !d.is_empty())
            .map(String::from)
            .collect()
    }))
}

fn relay_args(a: &mut Args) -> Result<RelayArgs, String> {
    Ok(RelayArgs {
        host: a.value("host")?,
        port: a.number("port")?,
        tls: a.value("tls")?,
        user: a.value("user")?,
        password_stdin: a.switch("password-stdin")?,
        recipients: list_arg(a, "recipients")?,
        senders: list_arg(a, "senders")?,
        default: yes_no(a, "default")?,
        rename: a.value("name")?,
    })
}

#[derive(Debug, PartialEq, Default)]
pub struct SourceArgs {
    host: Option<String>,
    imap_port: Option<u16>,
    imap_tls: Option<String>,
    pop3_port: Option<u16>,
    pop3_tls: Option<String>,
    smtp_port: Option<u16>,
    relay_port: Option<u16>,
    relay_tls: Option<String>,
    relay_user: Option<String>,
    relay_password_stdin: bool,
    verify_cert: Option<bool>,
    sync: Option<String>,
    master_user: Option<String>,
    master_password_stdin: bool,
    import_source: Option<String>,
    staging_dir: Option<String>,
    rename: Option<String>,
}

#[derive(Debug, PartialEq)]
pub enum MailMigOp {
    HostList,
    HostAdd(String),
    HostRemove(String),
    HostIssue(String, Option<String>),
    HostUpload {
        name: String,
        key_file: String,
        cert_file: String,
    },
    HostImport(String, String),
    SourceList,
    SourceAdd(String, SourceArgs),
    SourceUpdate(String, SourceArgs),
    SourceRemove(String),
    SourceTest(String),
    RemoteList(Option<String>),
    RemoteShow(String),
    RemoteAdd(String, String),
    RemoteUpdate(String, String),
    RemoteRemove(String),
    Cutover(String),
    Rollback(String),
    Preflight(String),
    RelayList,
    RelayShow(String),
    RelayAdd(String, RelayArgs),
    RelayUpdate(String, RelayArgs),
    RelayRemove(String),
    RelayImport(String),
}

fn yes_no(a: &mut Args, name: &str) -> Result<Option<bool>, String> {
    a.value(name)?
        .map(|v| match v.as_str() {
            "on" | "yes" => Ok(true),
            "off" | "no" => Ok(false),
            _ => Err(format!("--{name} must be on or off")),
        })
        .transpose()
}

fn source_args(a: &mut Args) -> Result<SourceArgs, String> {
    Ok(SourceArgs {
        host: a.value("host")?,
        imap_port: a.number("imap-port")?,
        imap_tls: a.value("imap-tls")?,
        pop3_port: a.number("pop3-port")?,
        pop3_tls: a.value("pop3-tls")?,
        smtp_port: a.number("smtp-port")?,
        relay_port: a.number("relay-port")?,
        relay_tls: a.value("relay-tls")?,
        relay_user: a.value("relay-user")?,
        relay_password_stdin: a.switch("relay-password-stdin")?,
        verify_cert: yes_no(a, "verify-cert")?,
        sync: a.value("sync")?,
        master_user: a.value("master-user")?,
        master_password_stdin: a.switch("master-password-stdin")?,
        import_source: a.value("import-source")?,
        staging_dir: a.value("staging-dir")?,
        rename: a.value("name")?,
    })
}

pub fn parse(noun: &str, verb: &str, a: &mut Args) -> Option<Result<MailMigOp, String>> {
    if !matches!(
        noun,
        "mail-host" | "mail-source" | "mail-remote" | "mail-relay"
    ) {
        return None;
    }
    Some((|| {
        Ok(match (noun, verb) {
            ("mail-host", "list") => MailMigOp::HostList,
            ("mail-host", "add") => MailMigOp::HostAdd(a.required("name")?),
            ("mail-host", "remove") => {
                let n = a.required("name")?;
                confirmed(a, "mail-host remove")?;
                MailMigOp::HostRemove(n)
            }
            ("mail-host", "issue") => {
                MailMigOp::HostIssue(a.required("name")?, a.value("provider")?)
            }
            ("mail-host", "upload") => MailMigOp::HostUpload {
                name: a.required("name")?,
                key_file: a.required_value("key")?,
                cert_file: a.required_value("cert")?,
            },
            ("mail-host", "import") => {
                MailMigOp::HostImport(a.required("name")?, a.required_value("source")?)
            }
            ("mail-source", "list") => MailMigOp::SourceList,
            ("mail-source", "add") => {
                let name = a.required("name")?;
                let args = source_args(a)?;
                if args.host.is_none() {
                    return Err("mail-source add needs --host".into());
                }
                MailMigOp::SourceAdd(name, args)
            }
            ("mail-source", "update") => {
                MailMigOp::SourceUpdate(a.required("source")?, source_args(a)?)
            }
            ("mail-source", "remove") => {
                let n = a.required("source")?;
                confirmed(a, "mail-source remove")?;
                MailMigOp::SourceRemove(n)
            }
            ("mail-source", "test") => MailMigOp::SourceTest(a.required("source")?),
            ("mail-remote", "list") => MailMigOp::RemoteList(a.value("source")?),
            ("mail-remote", "show") => MailMigOp::RemoteShow(a.required("domain")?),
            ("mail-remote", "add") => {
                MailMigOp::RemoteAdd(a.required("domain")?, a.required_value("source")?)
            }
            ("mail-remote", "update") => {
                MailMigOp::RemoteUpdate(a.required("domain")?, a.required_value("source")?)
            }
            ("mail-remote", "remove") => {
                let d = a.required("domain")?;
                confirmed(a, "mail-remote remove")?;
                MailMigOp::RemoteRemove(d)
            }
            ("mail-remote", "cutover") => MailMigOp::Cutover(a.required("domain")?),
            ("mail-remote", "preflight") => MailMigOp::Preflight(a.required("domain")?),
            ("mail-relay", "list") => MailMigOp::RelayList,
            ("mail-relay", "show") => MailMigOp::RelayShow(a.required("relay")?),
            ("mail-relay", "add") => {
                let name = a.required("name")?;
                let args = relay_args(a)?;
                if args.host.is_none() {
                    return Err("mail-relay add needs --host".into());
                }
                MailMigOp::RelayAdd(name, args)
            }
            ("mail-relay", "update") => {
                MailMigOp::RelayUpdate(a.required("relay")?, relay_args(a)?)
            }
            ("mail-relay", "remove") => {
                let r = a.required("relay")?;
                confirmed(a, "mail-relay remove")?;
                MailMigOp::RelayRemove(r)
            }
            ("mail-relay", "import") => MailMigOp::RelayImport(a.required_value("source")?),
            ("mail-remote", "rollback") => {
                let d = a.required("domain")?;
                confirmed(a, "mail-remote rollback")?;
                MailMigOp::Rollback(d)
            }
            (noun, other) => return Err(format!("unknown command '{noun} {other}'")),
        })
    })())
}

fn stdin_line(what: &str) -> CoreResult<String> {
    let mut s = String::new();
    std::io::stdin()
        .read_to_string(&mut s)
        .map_err(|e| CoreError::Internal(e.to_string()))?;
    let line = s.lines().next().unwrap_or_default().trim_end_matches('\r');
    if line.is_empty() {
        return Err(CoreError::invalid(format!("{what}: nothing on stdin")));
    }
    Ok(line.to_string())
}

fn read_file(path: &str) -> CoreResult<String> {
    std::fs::read_to_string(path).map_err(|e| CoreError::invalid(format!("{path}: {e}")))
}

fn hosts_table(list: &[MailHostAlias]) -> String {
    let mut t = Table::new(&["ID", "NAME", "CERTIFICATE", "ISSUER", "EXPIRES", "ERROR"]);
    for h in list {
        t.row(vec![
            h.id.to_string(),
            h.name.clone(),
            h.cert_source.clone().unwrap_or_else(|| "-".into()),
            opt(&h.issuer),
            opt_time(&h.expires_at),
            opt(&h.last_error),
        ]);
    }
    t.render()
}

fn sources_table(list: &[MailSource]) -> String {
    let mut t = Table::new(&[
        "ID", "NAME", "HOST", "IMAP", "POP3", "SMTP", "RELAY", "SYNC", "DOMAINS",
    ]);
    for s in list {
        t.row(vec![
            s.id.to_string(),
            s.name.clone(),
            s.host.clone(),
            format!("{} {}", s.imap_port, s.imap_tls),
            format!("{} {}", s.pop3_port, s.pop3_tls),
            s.smtp_port.to_string(),
            format!(
                "{} {}{}",
                s.relay_port,
                s.relay_tls,
                if s.relay_user.is_empty() {
                    ""
                } else {
                    " +login"
                }
            ),
            s.sync_method.clone(),
            s.domains.to_string(),
        ]);
    }
    t.render()
}

fn remote_table(list: &[RemoteDomain]) -> String {
    let mut t = Table::new(&[
        "ID",
        "DOMAIN",
        "SOURCE",
        "STATE",
        "MAILBOXES",
        "LAST SYNC",
        "ERROR",
    ]);
    for r in list {
        t.row(vec![
            r.id.to_string(),
            r.name.clone(),
            r.source.clone(),
            match &r.progress {
                Some(p) => format!("{} ({p})", r.state),
                None => r.state.clone(),
            },
            r.mailboxes.to_string(),
            opt_time(&r.last_sync_at),
            opt(&r.last_sync_error),
        ]);
    }
    t.render()
}

fn remote_fields(r: &RemoteDomain) -> String {
    let mut out = fields(&[
        ("domain", r.name.clone()),
        ("source", r.source.clone()),
        ("state", r.state.clone()),
        ("progress", opt(&r.progress)),
        ("mailboxes here", r.mailboxes.to_string()),
        ("last sync", opt_time(&r.last_sync_at)),
        ("last error", opt(&r.last_sync_error)),
        ("cutover", opt_time(&r.cutover_at)),
    ]);
    if let Some(records) = &r.dns {
        out.push_str("\nDNS records to publish:\n");
        let mut t = Table::new(&["TYPE", "NAME", "VALUE"]);
        for rec in records.iter().filter(|r| !r.optional) {
            t.row(vec![rec.kind.into(), rec.name.clone(), rec.value.clone()]);
        }
        out.push_str(&t.render());
    }
    out
}

fn relays_table(list: &[MailRelay]) -> String {
    let mut t = Table::new(&["ID", "NAME", "NEXT HOP", "TLS", "LOGIN", "RULES"]);
    for r in list {
        t.row(vec![
            r.id.to_string(),
            r.name.clone(),
            format!("{}:{}", r.host, r.port),
            r.tls.clone(),
            if r.username.is_empty() {
                "-".into()
            } else {
                r.username.clone()
            },
            rules_text(r),
        ]);
    }
    t.render()
}

fn rules_text(r: &MailRelay) -> String {
    let mut parts = Vec::new();
    if !r.recipient_domains.is_empty() {
        parts.push(format!("to {}", r.recipient_domains.join(",")));
    }
    if !r.sender_domains.is_empty() {
        parts.push(format!("from {}", r.sender_domains.join(",")));
    }
    if r.is_default {
        parts.push("default".into());
    }
    if parts.is_empty() {
        "-".into()
    } else {
        parts.join("; ")
    }
}

fn relay_fields(r: &MailRelay) -> String {
    fields(&[
        ("id", r.id.to_string()),
        ("name", r.name.clone()),
        ("next hop", format!("{}:{}", r.host, r.port)),
        ("tls", r.tls.clone()),
        (
            "login",
            if r.username.is_empty() {
                "-".into()
            } else {
                format!(
                    "{} (password {})",
                    r.username,
                    if r.has_password { "set" } else { "missing" }
                )
            },
        ),
        ("recipient domains", r.recipient_domains.join(", ")),
        ("sender domains", r.sender_domains.join(", ")),
        ("default", if r.is_default { "yes" } else { "no" }.into()),
    ])
}

fn import_text(r: &RelayImport) -> String {
    let mut out = String::new();
    for x in &r.created {
        out += &format!("created {} ({})\n", x.name, rules_text(x));
    }
    for x in &r.updated {
        out += &format!("updated {} ({})\n", x.name, rules_text(x));
    }
    for s in &r.skipped {
        out += &format!("skipped {s}\n");
    }
    if out.is_empty() {
        out = "the source has no relay rules\n".into();
    }
    out
}

fn mb(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0)
}

fn preflight_text(p: &Preflight) -> String {
    let m = &p.mailboxes;
    let mut out = fields(&[
        ("domain", p.domain.clone()),
        ("source", format!("{} ({})", p.source, p.sync_method)),
        ("state", p.state.clone()),
        (
            "mailboxes",
            format!(
                "{} here ({} Plesk layout, {} with legacy hashes); source: {}",
                m.here,
                m.plesk_layout,
                m.legacy_ready,
                match (m.source, m.source_bytes) {
                    (Some(n), Some(b)) => format!("{n}, {}", mb(b)),
                    _ => "unknown".into(),
                }
            ),
        ),
        (
            "CRAM-MD5/DIGEST-MD5",
            if p.legacy_auth_offered {
                "offered"
            } else {
                "not offered"
            }
            .into(),
        ),
    ]);
    if let Some(list) = &p.protocols {
        out += &format!("\nLogins on the source (last {} days):\n", mig::LOG_DAYS);
        let mut t = Table::new(&[
            "PROTOCOL",
            "METHOD",
            "TRANSPORT",
            "ORIGIN",
            "LOGINS",
            "USERS",
        ]);
        for c in list {
            t.row(vec![
                c.protocol.clone(),
                c.method.clone(),
                c.transport.clone(),
                c.origin.clone(),
                c.logins.to_string(),
                c.users.to_string(),
            ]);
        }
        out += &t.render();
    }
    if !p.source_relays.is_empty() {
        out += "\nRelay rules on the source:\n";
        let mut t = Table::new(&["KIND", "DOMAIN", "RELAY", "LOGIN", "HERE"]);
        for r in &p.source_relays {
            t.row(vec![
                r.kind.into(),
                if r.domain.is_empty() {
                    "*".into()
                } else {
                    r.domain.clone()
                },
                r.relay.clone(),
                if r.has_login { "yes" } else { "no" }.into(),
                if r.covered { "yes" } else { "MISSING" }.into(),
            ]);
        }
        out += &t.render();
    }
    if !p.dns.is_empty() {
        out += "\nDNS:\n";
        let mut t = Table::new(&["ACTION", "TYPE", "NAME", "WANTED", "CURRENT"]);
        for d in &p.dns {
            t.row(vec![
                d.action.into(),
                d.kind.clone(),
                d.name.clone(),
                if d.wanted.is_empty() {
                    "(keep)".into()
                } else {
                    d.wanted.clone()
                },
                d.current.join(" | "),
            ]);
        }
        out += &t.render();
    }
    if !p.sync.is_empty() {
        out += "\nDry run of the copy:\n";
        let mut t = Table::new(&[
            "MAILBOX",
            "LAYOUT",
            "FOLDERS",
            "TO COPY",
            "UIDVALIDITY CHANGES",
            "ERROR",
        ]);
        for s in &p.sync {
            t.row(vec![
                s.address.clone(),
                s.layout.clone(),
                s.folders.len().to_string(),
                s.to_copy.to_string(),
                s.uidvalidity_changes.to_string(),
                opt(&s.error),
            ]);
        }
        out += &t.render();
    }
    if !p.warnings.is_empty() {
        out += "\nWarnings:\n";
        for w in &p.warnings {
            out += &format!("- {w}\n");
        }
    }
    out
}

fn relay_input(a: RelayArgs) -> CoreResult<MailRelayChanges> {
    Ok(MailRelayChanges {
        name: a.rename,
        host: a.host,
        port: a.port,
        tls: a.tls,
        username: a.user,
        password: a
            .password_stdin
            .then(|| stdin_line("relay password"))
            .transpose()?,
        recipient_domains: a.recipients,
        sender_domains: a.senders,
        is_default: a.default,
    })
}

async fn source_input(core: &Core, a: SourceArgs) -> CoreResult<MailSourceChanges> {
    let import_source = match a.import_source.as_deref() {
        None => None,
        Some("none") => Some(0),
        Some(key) => Some(import::find_source(core, Some(key)).await?.id),
    };
    Ok(MailSourceChanges {
        name: a.rename,
        host: a.host,
        imap_port: a.imap_port,
        imap_tls: a.imap_tls,
        pop3_port: a.pop3_port,
        pop3_tls: a.pop3_tls,
        smtp_port: a.smtp_port,
        relay_port: a.relay_port,
        relay_tls: a.relay_tls,
        relay_user: a.relay_user,
        relay_password: a
            .relay_password_stdin
            .then(|| stdin_line("relay password"))
            .transpose()?,
        verify_cert: a.verify_cert,
        sync_method: a.sync,
        master_user: a.master_user,
        master_password: a
            .master_password_stdin
            .then(|| stdin_line("master password"))
            .transpose()?,
        import_source,
        staging_dir: a.staging_dir,
    })
}

async fn remote_id(core: &Core, key: &str) -> CoreResult<i64> {
    mig::find_remote(core, key).await
}

pub async fn run(core: &Core, op: MailMigOp, as_json: bool) -> CoreResult<()> {
    let actor = &Actor::Cli;
    match op {
        MailMigOp::HostList => show(as_json, &mig::list_hosts(core).await?, |l| hosts_table(l)),
        MailMigOp::HostAdd(name) => {
            let h = mig::create_host(core, actor, NewMailHost { name }).await?;
            show(as_json, &h, |h| {
                format!("mail host added: {} ({})\n", h.name, h.id)
            });
        }
        MailMigOp::HostRemove(key) => {
            let id = mig::find_host(core, &key).await?.id;
            let h = mig::remove_host(core, actor, id).await?;
            show(as_json, &h, |h| format!("mail host removed: {}\n", h.name));
        }
        MailMigOp::HostIssue(key, provider) => {
            let id = mig::find_host(core, &key).await?.id;
            let provider = match provider {
                Some(p) => Some(dns_providers::find(core, &p).await?.id),
                None => None,
            };
            let h = mig::issue_host_certificate(core, actor, id, provider).await?;
            show(as_json, &h, |h| {
                format!("certificate issued for {} ({})\n", h.name, opt(&h.issuer))
            });
        }
        MailMigOp::HostUpload {
            name,
            key_file,
            cert_file,
        } => {
            let id = mig::find_host(core, &name).await?.id;
            let input = UploadCertificate {
                key_pem: read_file(&key_file)?,
                chain_pem: read_file(&cert_file)?,
            };
            let h = mig::upload_host_certificate(core, actor, id, input).await?;
            show(as_json, &h, |h| {
                format!("certificate installed for {}\n", h.name)
            });
        }
        MailMigOp::HostImport(name, source) => {
            let id = mig::find_host(core, &name).await?.id;
            let source = import::find_source(core, Some(&source)).await?.id;
            let h = mig::import_host_certificate(core, actor, id, source).await?;
            show(as_json, &h, |h| {
                format!("certificate copied for {} ({})\n", h.name, opt(&h.issuer))
            });
        }
        MailMigOp::SourceList => show(as_json, &mig::list_sources(core).await?, |l| {
            sources_table(l)
        }),
        MailMigOp::SourceAdd(name, a) => {
            let host = a.host.clone().unwrap_or_default();
            let c = source_input(core, a).await?;
            let input = NewMailSource {
                name,
                host,
                imap_port: c.imap_port,
                imap_tls: c.imap_tls,
                pop3_port: c.pop3_port,
                pop3_tls: c.pop3_tls,
                smtp_port: c.smtp_port,
                relay_port: c.relay_port,
                relay_tls: c.relay_tls,
                relay_user: c.relay_user,
                relay_password: c.relay_password,
                verify_cert: c.verify_cert,
                sync_method: c.sync_method,
                master_user: c.master_user,
                master_password: c.master_password,
                import_source: c.import_source.filter(|i| *i != 0),
                staging_dir: c.staging_dir,
            };
            let s = mig::create_source(core, actor, input).await?;
            show(as_json, &s, |s| {
                format!("mail source added: {} ({})\n", s.name, s.id)
            });
        }
        MailMigOp::SourceUpdate(key, a) => {
            let id = mig::find_source(core, &key).await?.id;
            let changes = source_input(core, a).await?;
            let s = mig::update_source(core, actor, id, changes).await?;
            show(as_json, &s, |s| {
                format!("mail source updated: {}\n", s.name)
            });
        }
        MailMigOp::SourceRemove(key) => {
            let id = mig::find_source(core, &key).await?.id;
            let s = mig::remove_source(core, actor, id).await?;
            show(as_json, &s, |s| {
                format!("mail source removed: {}\n", s.name)
            });
        }
        MailMigOp::SourceTest(key) => {
            let id = mig::find_source(core, &key).await?.id;
            let r = mig::test_source(core, actor, id).await?;
            show(as_json, &r, |r| {
                let mut t = Table::new(&["SERVICE", "PORT", "OK", "DETAIL"]);
                for c in &r.checks {
                    t.row(vec![
                        c.service.into(),
                        c.port.to_string(),
                        if c.ok { "yes" } else { "no" }.into(),
                        c.detail.clone(),
                    ]);
                }
                t.render()
            });
        }
        MailMigOp::RemoteList(source) => {
            let source = match source {
                Some(s) => Some(mig::find_source(core, &s).await?.id),
                None => None,
            };
            show(as_json, &mig::list_remote(core, source).await?, |l| {
                remote_table(l)
            })
        }
        MailMigOp::RemoteShow(key) => {
            let r = mig::get_remote(core, remote_id(core, &key).await?).await?;
            show(as_json, &r, remote_fields);
        }
        MailMigOp::RemoteAdd(name, source) => {
            let source = mig::find_source(core, &source).await?.id;
            let r = mig::create_remote(core, actor, NewRemoteDomain { name, source }).await?;
            show(as_json, &r, |r| {
                format!("{} is now served from {} (remote)\n", r.name, r.source)
            });
        }
        MailMigOp::RemoteUpdate(key, source) => {
            let id = remote_id(core, &key).await?;
            let source = Some(mig::find_source(core, &source).await?.id);
            let r = mig::update_remote(core, actor, id, RemoteDomainChanges { source }).await?;
            show(as_json, &r, |r| {
                format!("{}: source {}\n", r.name, r.source)
            });
        }
        MailMigOp::RemoteRemove(key) => {
            let id = remote_id(core, &key).await?;
            let name = mig::get_remote(core, id).await?.name;
            let r = mig::remove_remote(core, actor, id, &name).await?;
            show(as_json, &r, |r| {
                format!("{} has no source any more\n", r.name)
            });
        }
        MailMigOp::Cutover(key) => {
            let id = remote_id(core, &key).await?;
            let started = mig::cutover(core, actor, id).await?;
            if !as_json {
                println!(
                    "cutover of {} started: {}",
                    started.domain.name,
                    started.steps.join(" -> ")
                );
            }
            // The command waits for the copy (the process keeps its background work).
            core.wait_background().await;
            let r = mig::get_remote(core, id).await?;
            show(as_json, &r, remote_fields);
            if r.state != "local" {
                return Err(CoreError::invalid(format!(
                    "cutover of {} failed: {}",
                    r.name,
                    opt(&r.last_sync_error)
                )));
            }
        }
        MailMigOp::Preflight(key) => {
            let id = remote_id(core, &key).await?;
            let p = mig::preflight(core, actor, id).await?;
            show(as_json, &p, preflight_text);
        }
        MailMigOp::RelayList => show(as_json, &core_mail::list_relays(core).await?, |l| {
            relays_table(l)
        }),
        MailMigOp::RelayShow(key) => show(
            as_json,
            &core_mail::find_relay(core, &key).await?,
            relay_fields,
        ),
        MailMigOp::RelayAdd(name, a) => {
            let host = a.host.clone().unwrap_or_default();
            let c = relay_input(a)?;
            let input = NewMailRelay {
                name,
                host,
                port: c.port,
                tls: c.tls,
                username: c.username,
                password: c.password,
                recipient_domains: c.recipient_domains.unwrap_or_default(),
                sender_domains: c.sender_domains.unwrap_or_default(),
                is_default: c.is_default.unwrap_or(false),
            };
            let r = core_mail::create_relay(core, actor, input).await?;
            show(as_json, &r, relay_fields);
        }
        MailMigOp::RelayUpdate(key, a) => {
            let id = core_mail::find_relay(core, &key).await?.id;
            let r = core_mail::update_relay(core, actor, id, relay_input(a)?).await?;
            show(as_json, &r, relay_fields);
        }
        MailMigOp::RelayRemove(key) => {
            let id = core_mail::find_relay(core, &key).await?.id;
            let r = core_mail::remove_relay(core, actor, id).await?;
            show(as_json, &r, |r| format!("mail relay removed: {}\n", r.name));
        }
        MailMigOp::RelayImport(source) => {
            let source = import::find_source(core, Some(&source)).await?.id;
            let r = mig::import_relays(core, actor, source).await?;
            show(as_json, &r, import_text);
        }
        MailMigOp::Rollback(key) => {
            let id = remote_id(core, &key).await?;
            let name = mig::get_remote(core, id).await?.name;
            let r = mig::rollback(core, actor, id, &name).await?;
            show(as_json, &r, |r| {
                format!(
                    "{} is served from {} again; mail delivered here since the cutover stays here\n",
                    r.name, r.source
                )
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_line(line: &str) -> Option<Result<MailMigOp, String>> {
        let mut words = line.split_whitespace().map(String::from);
        let noun = words.next()?;
        let verb = words.next()?;
        let rest: Vec<String> = words.collect();
        let mut a = Args::parse(&rest).unwrap();
        parse(&noun, &verb, &mut a)
    }

    #[test]
    fn commands() {
        assert_eq!(parse_line("mail-host list"), Some(Ok(MailMigOp::HostList)));
        assert_eq!(
            parse_line("mail-host issue mail.old.test --provider cf"),
            Some(Ok(MailMigOp::HostIssue(
                "mail.old.test".into(),
                Some("cf".into())
            )))
        );
        assert!(matches!(
            parse_line("mail-host remove mail.old.test"),
            Some(Err(_))
        ));
        assert!(matches!(
            parse_line("mail-host upload mail.old.test --key k.pem --cert c.pem"),
            Some(Ok(MailMigOp::HostUpload { .. }))
        ));
        let parsed = parse_line(
            "mail-source add plesk --host 192.0.2.1 --imap-port 143 --imap-tls starttls --master-user migrate --master-password-stdin --verify-cert off",
        );
        let Some(Ok(MailMigOp::SourceAdd(name, a))) = parsed else {
            panic!("source add: {parsed:?}");
        };
        assert_eq!(name, "plesk");
        assert_eq!(a.imap_port, Some(143));
        assert_eq!(a.verify_cert, Some(false));
        assert!(a.master_password_stdin);
        assert!(matches!(parse_line("mail-source add plesk"), Some(Err(_))));
        assert_eq!(
            parse_line("mail-remote add old.test --source plesk"),
            Some(Ok(MailMigOp::RemoteAdd("old.test".into(), "plesk".into())))
        );
        assert!(matches!(
            parse_line("mail-remote rollback old.test"),
            Some(Err(_))
        ));
        assert_eq!(
            parse_line("mail-remote rollback old.test --yes"),
            Some(Ok(MailMigOp::Rollback("old.test".into())))
        );
        assert!(parse_line("mail list").is_none());
        let parsed = parse_line(
            "mail-relay add brevo --host smtp-relay.brevo.com --user u@x.test --password-stdin --recipients hotmail.com,outlook.com --default off",
        );
        let Some(Ok(MailMigOp::RelayAdd(name, a))) = parsed else {
            panic!("relay add: {parsed:?}");
        };
        assert_eq!(name, "brevo");
        assert_eq!(
            a.recipients,
            Some(vec!["hotmail.com".to_string(), "outlook.com".to_string()])
        );
        assert_eq!(a.default, Some(false));
        assert!(a.password_stdin);
        assert!(matches!(parse_line("mail-relay add brevo"), Some(Err(_))));
        assert!(matches!(
            parse_line("mail-relay remove brevo"),
            Some(Err(_))
        ));
        assert_eq!(
            parse_line("mail-relay import --source plesk"),
            Some(Ok(MailMigOp::RelayImport("plesk".into())))
        );
        assert_eq!(
            parse_line("mail-remote preflight old.test"),
            Some(Ok(MailMigOp::Preflight("old.test".into())))
        );
    }
}
