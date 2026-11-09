//! Before a domain's cutover: what its users use on the old server, what is ready here, which
//! relay rules and DNS records still need work and what a copy would change (a dry run; nothing
//! is written anywhere). `metrial mail-remote preflight <domain>`, MCP `mail_remote_preflight`,
//! `GET /api/mail/remote-domains/{id}/preflight`. See `docs/mail.md` › Pre-flight.
//!
//! Also the import of the old server's relay rules (`metrial mail-relay import`).

use serde::Serialize;

use super::plesk::{self, FoundRelay, ProtocolCount};
use super::{domains, sources};
use crate::core::{
    Actor, Core, CoreResult, access,
    actions::Entry,
    blocking,
    mail::{
        self as core_mail, MailRelay, MailRelayChanges, NewMailRelay, check_dns,
        resolver::{self, Answer},
    },
};
use crate::hosting::mail::{FolderStatus, ImapSync, Layout, remote::Tls};

/// Days of the old server's mail log the protocol summary covers.
pub const LOG_DAYS: u32 = 14;

#[derive(Debug, Serialize)]
pub struct MailboxCounts {
    /// Mailboxes of the hosted domain here (the copy's targets).
    pub here: i64,
    /// Of those, in Plesk's client layout (`INBOX.` folders, Plesk POP3 ids).
    pub plesk_layout: i64,
    /// Of those, with CRAM-MD5/DIGEST-MD5 hashes (password set since they are kept).
    pub legacy_ready: i64,
    /// On the source (`null` without an import source to read it).
    pub source: Option<u64>,
    pub source_bytes: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct SourceRelayRule {
    /// `recipient` or `default`.
    pub kind: &'static str,
    pub domain: String,
    /// `host:port` on the source.
    pub relay: String,
    pub has_login: bool,
    /// A relay here covers it (same next hop, same rule).
    pub covered: bool,
}

#[derive(Debug, Serialize)]
pub struct DnsChange {
    /// `MX`, `TXT`, `A`, ...
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    /// What the name has now.
    pub current: Vec<String>,
    /// What it should have (empty: keep the current value).
    pub wanted: String,
    /// `ok` (nothing to do), `change`, `add` or `keep` (an old record that must stay).
    pub action: &'static str,
    pub note: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MailboxDiff {
    pub address: String,
    pub layout: String,
    pub ok: bool,
    pub error: Option<String>,
    pub folders: Vec<FolderStatus>,
    /// Messages on the source not here yet (by folder counts).
    pub to_copy: u64,
    /// Folders whose UIDVALIDITY differs here: the copy makes them the source's (clients keep
    /// their cache only when it ends up the source's).
    pub uidvalidity_changes: u64,
}

#[derive(Debug, Serialize)]
pub struct Preflight {
    pub domain: String,
    pub source: String,
    pub state: String,
    /// `imap` or `import`.
    pub sync_method: String,
    pub mailboxes: MailboxCounts,
    /// The source's last [`LOG_DAYS`] days of logins for this domain (`null` without an import
    /// source).
    pub protocols: Option<Vec<ProtocolCount>>,
    pub legacy_auth_offered: bool,
    pub relays_here: Vec<MailRelay>,
    pub source_relays: Vec<SourceRelayRule>,
    pub dns: Vec<DnsChange>,
    /// Per mailbox (method `imap` with a master user): the dry run of the copy.
    pub sync: Vec<MailboxDiff>,
    pub warnings: Vec<String>,
}

/// What [`import_relays`] did.
#[derive(Debug, Serialize)]
pub struct RelayImport {
    pub created: Vec<MailRelay>,
    pub updated: Vec<MailRelay>,
    /// Rules on the source that were left out, and why.
    pub skipped: Vec<String>,
}

async fn source_relays(
    core: &Core,
    import_source: i64,
) -> CoreResult<(Vec<FoundRelay>, Vec<String>)> {
    let creds = crate::core::import::credentials(core, import_source).await?;
    let session = creds.session()?;
    let out = session
        .run("LC_ALL=C bash -s", plesk::relay_script())
        .await?;
    Ok(plesk::parse_relays(&out))
}

fn relay_name(r: &FoundRelay) -> String {
    format!("{}:{}", r.host, r.port)
}

/// Takes over the old server's outbound relays: one relay per next hop with its recipient
/// domains, `relayhost` as the default and the SASL login (the password goes from the source's
/// file into the encrypted column; it is never shown or logged). A relay of the same next hop
/// gets the source's domains added.
pub async fn import_relays(
    core: &Core,
    actor: &Actor,
    import_source: i64,
) -> CoreResult<RelayImport> {
    access::require_admin(actor)?;
    let mut log = Entry::new("mail_relay.import");
    log.set_target("import_source", import_source);
    let result = async {
        let (found, mut skipped) = source_relays(core, import_source).await?;
        let existing = core_mail::list_relays(core).await?;
        let (mut created, mut updated) = (Vec::new(), Vec::new());
        for r in found {
            let same = existing
                .iter()
                .find(|e| e.host == r.host && u16::try_from(e.port).ok() == Some(r.port));
            let outcome = match same {
                Some(e) => {
                    let mut domains = e.recipient_domains.clone();
                    domains.extend(r.recipients.iter().cloned());
                    let changes = MailRelayChanges {
                        recipient_domains: Some(domains),
                        is_default: (r.default && !e.is_default).then_some(true),
                        username: (e.username.is_empty() && r.login.is_some())
                            .then(|| r.login.as_ref().map(|l| l.0.clone()))
                            .flatten(),
                        password: (!e.has_password)
                            .then(|| r.login.as_ref().map(|l| l.1.clone()))
                            .flatten(),
                        tls: (e.username.is_empty() && r.login.is_some())
                            .then(|| r.tls.as_str().to_string()),
                        ..Default::default()
                    };
                    core_mail::update_relay(core, actor, e.id, changes)
                        .await
                        .map(|m| updated.push(m))
                }
                None => {
                    let input = NewMailRelay {
                        name: relay_name(&r),
                        host: r.host.clone(),
                        port: Some(r.port),
                        tls: Some(r.tls.as_str().to_string()),
                        username: r.login.as_ref().map(|l| l.0.clone()),
                        password: r.login.as_ref().map(|l| l.1.clone()),
                        recipient_domains: r.recipients.clone(),
                        sender_domains: vec![],
                        is_default: r.default,
                    };
                    core_mail::create_relay(core, actor, input)
                        .await
                        .map(|m| created.push(m))
                }
            };
            if let Err(e) = outcome {
                skipped.push(format!("{}: {e}", relay_name(&r)));
            }
        }
        log.detail("created", created.len());
        log.detail("updated", updated.len());
        log.detail("skipped", skipped.len());
        Ok(RelayImport {
            created,
            updated,
            skipped,
        })
    }
    .await;
    log.finish(core, actor, result).await
}

fn spf_of(txt: &[String]) -> Option<&String> {
    txt.iter()
        .find(|t| t.trim_start().to_lowercase().starts_with("v=spf1"))
}

/// The SPF this server wants, plus the `include:` mechanisms of the current record (a relay such
/// as Brevo sends as the domain too) and the relays' includes this server knows of.
fn wanted_spf(ours: &str, current: Option<&String>, relay_includes: &[&str]) -> String {
    let mut includes: Vec<String> = current
        .map(|c| {
            c.split_whitespace()
                .filter(|m| m.to_lowercase().starts_with("include:"))
                .map(|m| m.to_lowercase())
                .collect()
        })
        .unwrap_or_default();
    for i in relay_includes {
        let i = format!("include:{i}");
        if !includes.contains(&i) {
            includes.push(i);
        }
    }
    let mut words: Vec<String> = ours.split_whitespace().map(String::from).collect();
    let all = words.pop().unwrap_or_else(|| "~all".into());
    for i in includes {
        if !words.contains(&i) {
            words.push(i);
        }
    }
    words.push(all);
    words.join(" ")
}

/// SPF includes of relay providers this server knows by host.
fn relay_spf_include(host: &str) -> Option<&'static str> {
    if host.ends_with("brevo.com") || host.ends_with("sendinblue.com") {
        Some("spf.brevo.com")
    } else if host.ends_with("sendgrid.net") {
        Some("sendgrid.net")
    } else if host.ends_with("mailgun.org") {
        Some("mailgun.org")
    } else if host.ends_with("amazonaws.com") {
        Some("amazonses.com")
    } else {
        None
    }
}

async fn txt(name: &str) -> Vec<String> {
    resolver::query(name, resolver::Kind::Txt)
        .await
        .map(|a| {
            a.into_iter()
                .filter_map(|x| match x {
                    Answer::Txt(t) => Some(t),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The pre-flight report of one remote domain (read-only everywhere).
pub async fn preflight(core: &Core, actor: &Actor, id: i64) -> CoreResult<Preflight> {
    access::require_admin(actor)?;
    let r = domains::get_remote(core, id).await?;
    let (s, master_password) = sources::sync_login(core, r.source_id).await?;
    let mut warnings = Vec::new();
    let legacy_auth_offered = crate::core::settings::stored_value(core, "mail_legacy_auth")
        .await
        .as_deref()
        == Some("on");

    // Mailboxes here.
    let here: Vec<(String, String, bool)> = match r.domain_id {
        Some(d) => {
            sqlx::query_as(
                "SELECT local_part, client_layout, legacy_hashes <> '' FROM mailboxes
                 WHERE domain_id = $1 ORDER BY local_part",
            )
            .bind(d)
            .fetch_all(&core.db)
            .await?
        }
        None => vec![],
    };
    if r.domain_id.is_none() {
        warnings.push(format!(
            "{} is not hosted here yet: run the Plesk import (it creates the mailboxes with their passwords)",
            r.name
        ));
    } else if !r.mail_enabled {
        warnings.push("mail is not switched on for the hosted domain".into());
    }

    // The old server over SSH: log summary, sizes, DKIM selectors, relay rules.
    let (mut usage, mut found_relays) = (None, Vec::new());
    match s.import_source_id {
        Some(src) => {
            let creds = crate::core::import::credentials(core, src).await?;
            let session = creds.session()?;
            match session
                .run("LC_ALL=C bash -s", &plesk::usage_script(&r.name, LOG_DAYS))
                .await
            {
                Ok(out) => usage = Some(plesk::parse_usage(&out)),
                Err(e) => warnings.push(format!("reading the source's mail log failed: {e}")),
            }
            match source_relays(core, src).await {
                Ok((found, _)) => found_relays = found,
                Err(e) => warnings.push(format!("reading the source's relay rules failed: {e}")),
            }
        }
        None => warnings.push(format!(
            "mail source {} has no import source (SSH): protocol usage, sizes, DKIM selectors and relay rules of the old server are not read",
            s.name
        )),
    }

    let mailboxes = MailboxCounts {
        here: here.len() as i64,
        plesk_layout: here.iter().filter(|m| m.1 == "plesk").count() as i64,
        legacy_ready: here.iter().filter(|m| m.2).count() as i64,
        source: usage.as_ref().map(|u| u.mailboxes),
        source_bytes: usage.as_ref().map(|u| u.bytes),
    };
    if let Some(n) = mailboxes.source
        && n > here.len() as u64
    {
        warnings.push(format!(
            "{n} mailboxes on the source, {} here: import the missing ones before the cutover",
            here.len()
        ));
    }
    if let Some(u) = &usage {
        let legacy: u64 = u
            .protocols
            .iter()
            .filter(|p| {
                p.origin == "client" && ["CRAM-MD5", "DIGEST-MD5"].contains(&p.method.as_str())
            })
            .map(|p| p.users)
            .sum();
        if legacy > 0 {
            if !legacy_auth_offered {
                warnings.push(format!(
                    "{legacy} user(s) log in with CRAM-MD5/DIGEST-MD5: switch on mail_legacy_auth (metrial settings set mail_legacy_auth on) or their clients fail"
                ));
            }
            if mailboxes.legacy_ready < mailboxes.here {
                warnings.push(format!(
                    "{} mailbox(es) have no CRAM-MD5/DIGEST-MD5 hashes yet: run the Plesk import again (it sets the passwords)",
                    mailboxes.here - mailboxes.legacy_ready
                ));
            }
            warnings.push("while the domain is remote (proxied), CRAM-MD5/DIGEST-MD5 logins cannot be passed through: move the mail host name's DNS and cut over together".into());
        }
        let plain: u64 = u
            .protocols
            .iter()
            .filter(|p| p.transport == "plaintext" && p.origin == "client")
            .map(|p| p.logins)
            .sum();
        if plain > 0 {
            warnings.push(format!(
                "{plain} IMAP/POP3 login(s) without TLS on the source: this server refuses plaintext logins without TLS"
            ));
        }
        if u.mailboxes > 0 && mailboxes.plesk_layout < mailboxes.here {
            warnings.push(format!(
                "{} mailbox(es) here are not in Plesk's client layout: their clients would see the folders moved (metrial mailbox update <address> --layout plesk)",
                mailboxes.here - mailboxes.plesk_layout
            ));
        }
    }

    // Relay rules.
    let relays_here = core_mail::list_relays(core).await?;
    let mut source_relays = Vec::new();
    for f in &found_relays {
        let hop = relay_name(f);
        let covered_by = |domain: Option<&str>| {
            relays_here.iter().any(|h| {
                h.host == f.host
                    && u16::try_from(h.port).ok() == Some(f.port)
                    && match domain {
                        Some(d) => h.recipient_domains.iter().any(|x| x == d),
                        None => h.is_default,
                    }
            })
        };
        for d in &f.recipients {
            source_relays.push(SourceRelayRule {
                kind: "recipient",
                domain: d.clone(),
                relay: hop.clone(),
                has_login: f.login.is_some(),
                covered: covered_by(Some(d)),
            });
        }
        if f.default {
            source_relays.push(SourceRelayRule {
                kind: "default",
                domain: String::new(),
                relay: hop.clone(),
                has_login: f.login.is_some(),
                covered: covered_by(None),
            });
        }
    }
    let missing = source_relays.iter().filter(|x| !x.covered).count();
    if missing > 0 {
        warnings.push(format!(
            "{missing} relay rule(s) of the source are not here: metrial mail-relay import --source <import source>"
        ));
    }

    // DNS: the records this server wants, with SPF keeping the current includes and the relays'.
    let mut dns = Vec::new();
    if let (Some(domain_id), true) = (r.domain_id, r.mail_enabled) {
        let check = check_dns(core, domain_id).await?;
        let current_spf = txt(&r.name).await;
        let includes: Vec<&str> = relays_here
            .iter()
            .filter_map(|x| relay_spf_include(&x.host))
            .collect();
        for rec in check.records.iter().filter(|c| !c.record.optional) {
            let (wanted, current) = if rec.record.purpose == "spf" {
                (
                    wanted_spf(&rec.record.value, spf_of(&current_spf), &includes),
                    current_spf.clone(),
                )
            } else {
                (rec.record.value.clone(), rec.found.clone())
            };
            let same = current.iter().any(|c| squash(c) == squash(&wanted));
            dns.push(DnsChange {
                kind: rec.record.kind.to_string(),
                name: rec.record.name.clone(),
                action: if same {
                    "ok"
                } else if current.is_empty() {
                    "add"
                } else {
                    "change"
                },
                current,
                wanted,
                note: match rec.record.purpose {
                    "mx" => {
                        Some("point MX here at the cutover (clients keep their host name)".into())
                    }
                    "spf" => {
                        Some("keeps the current includes (relays send as the domain too)".into())
                    }
                    "dkim" => Some("this server's selector; publish before the cutover".into()),
                    _ => None,
                },
            });
        }
        let selectors = usage
            .as_ref()
            .map(|u| u.dkim_selectors.clone())
            .unwrap_or_else(|| vec!["default".into()]);
        for sel in selectors {
            let name = format!("{sel}._domainkey.{}", r.name);
            let current = txt(&name).await;
            if current.is_empty() || dns.iter().any(|d| d.name == name) {
                continue;
            }
            dns.push(DnsChange {
                kind: "TXT".into(),
                name,
                current,
                wanted: String::new(),
                action: "keep",
                note: Some("the old server's DKIM key: keep it published until mail it signed has been delivered (and for a rollback)".into()),
            });
        }
    } else {
        warnings.push("DNS records are listed once the hosted domain has mail switched on".into());
    }

    // Dry run of the copy (IMAP method with a master user).
    let mut sync = Vec::new();
    if s.sync_method == "imap" && !s.master_user.is_empty() && !master_password.is_empty() {
        let source = ImapSync {
            host: s.host.clone(),
            port: u16::try_from(s.imap_port).unwrap_or(993),
            tls: Tls::parse(&s.imap_tls).unwrap_or(Tls::Tls),
            verify_cert: s.verify_cert,
            master_user: Some(s.master_user.clone()),
            password: master_password,
        };
        for (local, layout, _) in &here {
            let address = format!("{local}@{}", r.name);
            let layout_v = Layout::parse(layout).unwrap_or_default();
            let (host, a, src) = (core.host(), address.clone(), source.clone());
            let result = blocking("reading the mailbox status failed", move || {
                host.mail_sync_status(&a, &src, layout_v)
            })
            .await;
            sync.push(match result {
                Ok(folders) => diff(address, layout.clone(), folders),
                Err(e) => MailboxDiff {
                    address,
                    layout: layout.clone(),
                    ok: false,
                    error: Some(e.to_string()),
                    folders: vec![],
                    to_copy: 0,
                    uidvalidity_changes: 0,
                },
            });
        }
    } else if s.sync_method == "imap" {
        warnings.push("the source has no master user: the copy (and its dry run) needs one".into());
    }

    Ok(Preflight {
        domain: r.name,
        source: r.source,
        state: r.state,
        sync_method: s.sync_method,
        mailboxes,
        protocols: usage.map(|u| u.protocols),
        legacy_auth_offered,
        relays_here,
        source_relays,
        dns,
        sync,
        warnings,
    })
}

fn squash(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && *c != '"')
        .collect::<String>()
        .to_lowercase()
}

fn diff(address: String, layout: String, folders: Vec<FolderStatus>) -> MailboxDiff {
    let mut to_copy = 0;
    let mut uidvalidity_changes = 0;
    for f in &folders {
        if let Some(src) = &f.source {
            let here = f.here.as_ref().map(|h| h.messages).unwrap_or(0);
            to_copy += src.messages.saturating_sub(here);
            if let Some(h) = &f.here
                && h.uidvalidity != src.uidvalidity
            {
                uidvalidity_changes += 1;
            }
        }
    }
    MailboxDiff {
        address,
        layout,
        ok: true,
        error: None,
        folders,
        to_copy,
        uidvalidity_changes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hosting::mail::sync::FolderNumbers;

    #[test]
    fn spf_keeps_includes() {
        let ours = "v=spf1 mx ip4:203.0.113.5 ~all";
        assert_eq!(
            wanted_spf(
                ours,
                Some(&"v=spf1 a mx ip4:198.51.100.7 include:spf.brevo.com -all".to_string()),
                &[]
            ),
            "v=spf1 mx ip4:203.0.113.5 include:spf.brevo.com ~all"
        );
        assert_eq!(
            wanted_spf(ours, None, &["spf.brevo.com"]),
            "v=spf1 mx ip4:203.0.113.5 include:spf.brevo.com ~all"
        );
        assert_eq!(
            relay_spf_include("smtp-relay.brevo.com"),
            Some("spf.brevo.com")
        );
        assert_eq!(relay_spf_include("mail.other.test"), None);
    }

    #[test]
    fn dry_run_counts() {
        let n = |messages, uidvalidity| FolderNumbers {
            messages,
            uidvalidity,
            uidnext: messages + 1,
        };
        let d = diff(
            "a@x.test".into(),
            "plesk".into(),
            vec![
                FolderStatus {
                    name: "INBOX".into(),
                    source: Some(n(5, 7)),
                    here: Some(n(3, 7)),
                },
                FolderStatus {
                    name: "INBOX.Sent".into(),
                    source: Some(n(2, 9)),
                    here: Some(n(0, 1)),
                },
                FolderStatus {
                    name: "INBOX.Junk".into(),
                    source: None,
                    here: Some(n(0, 3)),
                },
            ],
        );
        assert_eq!((d.to_copy, d.uidvalidity_changes), (4, 1));
    }
}
