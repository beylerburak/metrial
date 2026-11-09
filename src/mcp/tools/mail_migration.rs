//! MCP tools for moving mail from another server (admin): `mail_host_*`, `mail_source_*`,
//! `mail_remote_*`. Passwords (relay login, sync master user) and private keys are not taken
//! here: set them on the shell (`metrial mail-source update --master-password-stdin`,
//! `metrial mail-host upload`) or in the UI.

use serde::Deserialize;
use serde_json::{Value, json};

use super::{Key, Kind, NoArgs, Tool, boolean, confirm, integer, key, out, parse, string};
use crate::core::{
    Actor, Core, CoreError, CoreResult, dns_providers, import,
    mail::{
        self as core_mail, MailRelayChanges, NewMailRelay,
        migration::{
            self as mig, MailSourceChanges, NewMailHost, NewMailSource, NewRemoteDomain,
            RemoteDomainChanges,
        },
    },
};

fn relay() -> Value {
    key("Mail relay id or name.")
}

fn relay_options(t: Tool) -> Tool {
    t.optional("port", integer("Port (default 587)."))
        .optional("tls", string("encrypt (STARTTLS required, default), tls (TLS from the first byte, 465), may or none. A login is only sent with encrypt or tls."))
        .optional("username", string("SASL login name (its password is set on the shell: metrial mail-relay update <relay> --password-stdin, or in the UI). Empty removes the login."))
        .optional("recipient_domains", json!({ "type": "array", "items": { "type": "string" }, "description": "Mail TO these domains leaves through the relay (replaces the list), e.g. hotmail.com, outlook.com." }))
        .optional("sender_domains", json!({ "type": "array", "items": { "type": "string" }, "description": "Mail FROM these domains leaves through the relay (replaces the list)." }))
        .optional("is_default", boolean("Everything else leaves through this relay (like Postfix relayhost)."))
}

fn host() -> Value {
    key("Mail host alias id or name, e.g. mail.example.net.")
}

fn source() -> Value {
    key("Mail source id or name.")
}

fn remote() -> Value {
    key("Remote mail domain id or name.")
}

fn source_options(t: Tool) -> Tool {
    t.optional("imap_port", integer("IMAP port on the source (default 993)."))
        .optional("imap_tls", string("tls, starttls or none (default tls)."))
        .optional("pop3_port", integer("POP3 port (default 995)."))
        .optional("pop3_tls", string("tls, starttls or none (default tls)."))
        .optional("smtp_port", integer("Where inbound mail for its domains is relayed (default 25)."))
        .optional("relay_port", integer("Where its users' submissions leave (default 25: this server must be a trusted network there)."))
        .optional("relay_tls", string("encrypt, may or none (default may)."))
        .optional("verify_cert", boolean("Check the source's certificate (its name must match host). Default off."))
        .optional("sync_method", string("imap (doveadm with a master user, set on the shell), import (the Plesk importer's maildir copy; needs import_source) or staged (from a pre-copied tree in staging_dir, brought up to date with rsync over import_source while the domain's mail is held)."))
        .optional("staging_dir", string("staged: the folder below /var/lib/metrial/mail-staging holding <domain>/<user>/Maildir."))
        .optional("master_user", string("Master user for the IMAP copy (its password is set on the shell or in the UI)."))
        .optional("import_source", key("Import source id or name (SSH to the old server); 0 detaches."))
}

pub fn all() -> Vec<Tool> {
    use Kind::*;
    vec![
        Tool::new("mail_host_list", Read, "Extra names the mail server answers with a valid certificate (SNI), e.g. the old server's mail host name clients keep using; with certificate source, issuer and expiry."),
        Tool::new("mail_host_add", Write, "Add a mail host alias (then give it a certificate with mail_host_issue or mail_host_import before its DNS moves here).")
            .param("name", string("Host name, e.g. mail.example.net.")),
        Tool::new("mail_host_issue", Write, "Issue the alias's certificate with Let's Encrypt DNS-01 through a DNS provider with an API (works before the name points here; renews automatically).")
            .param("host", host())
            .optional("provider", key("DNS provider id or name (default: the one used last).")),
        Tool::new("mail_host_import", Write, "Copy the certificate the old server holds for the alias (newest unexpired one covering it) over the import source's SSH connection.")
            .param("host", host())
            .param("source", key("Import source id or name.")),
        Tool::new("mail_host_remove", Destructive, "Remove a mail host alias and its certificate.")
            .param("host", host()),
        Tool::new("mail_source_list", Read, "Old mail servers: host, ports and TLS for IMAP/POP3 proxying, SMTP relay, the final-copy method and how many domains use each (passwords never shown)."),
        source_options(Tool::new("mail_source_create", Write, "Add an old mail server. Relay logins and the master password are set on the shell or in the UI.")
            .param("name", string("Unique name."))
            .param("host", string("IP address (or a host name that keeps pointing at the old server)."))),
        source_options(Tool::new("mail_source_update", Write, "Change an old mail server; proxying and relaying follow at once.")
            .param("source", source())
            .optional("name", string("New name."))
            .optional("host", string("New host."))),
        Tool::new("mail_source_test", Write, "Connect from this server to the source's IMAP, POP3, SMTP and relay ports and read the greetings.")
            .param("source", source()),
        Tool::new("mail_source_remove", Destructive, "Delete an old mail server (refused while domains use it).")
            .param("source", source()),
        Tool::new("mail_remote_list", Read, "Domains whose mail is (or was) on an old server, with state remote|syncing|final|local, progress and the last copy's result.")
            .optional("source", source()),
        Tool::new("mail_remote_show", Read, "One remote mail domain; once local, with the DNS records (MX, SPF, DKIM, DMARC) to publish.")
            .param("domain", remote()),
        Tool::new("mail_remote_add", Write, "Keep a domain's mail on an old server: IMAP/POP3 logins are proxied there, SMTP AUTH is checked there, inbound mail is relayed there and its users' mail leaves through it.")
            .param("domain", string("Domain, e.g. example.com."))
            .param("source", source()),
        Tool::new("mail_remote_update", Write, "Attach a remote domain to another source.")
            .param("domain", remote())
            .param("source", source()),
        Tool::new("mail_remote_cutover", Write, "Bring a remote domain's mail here: copies its mailboxes (the hosted domain must have mail and its mailboxes, e.g. from the Plesk import), holds its mail during the last copy, then serves it here. Runs in the background; follow with mail_remote_show.")
            .param("domain", remote()),
        Tool::new("mail_remote_rollback", Destructive, "Send a local domain back to its old server (mail delivered here since the cutover stays here).")
            .param("domain", remote()),
        Tool::new("mail_remote_preflight", Read, "Before a cutover: the old server's last 14 days of logins for the domain (protocol, mechanism, TLS; counts only), mailboxes here vs there (layout, CRAM-MD5/DIGEST-MD5 readiness, size), its relay rules vs the relays here, the DNS changes (MX, SPF keeping relay includes, DKIM selectors to keep) and a dry run of the copy (folders, messages to copy, UIDVALIDITY changes). Read-only.")
            .param("domain", remote()),
        Tool::new("mail_relay_list", Read, "Outbound relays (smarthosts): next hop, TLS, login name (never the password) and rules (recipient domains, sender domains, default)."),
        Tool::new("mail_relay_show", Read, "One outbound relay.")
            .param("relay", relay()),
        relay_options(Tool::new("mail_relay_create", Write, "Add an outbound relay: mail for its recipient domains, from its sender domains, or everything (default) leaves through it with a SASL login over TLS.")
            .param("name", string("Unique name."))
            .param("host", string("Relay host, e.g. smtp-relay.brevo.com."))),
        relay_options(Tool::new("mail_relay_update", Write, "Change an outbound relay; Postfix follows at once.")
            .param("relay", relay())
            .optional("name", string("New name."))
            .optional("host", string("New host."))),
        Tool::new("mail_relay_remove", Destructive, "Delete an outbound relay (its mail goes out directly again).")
            .param("relay", relay()),
        Tool::new("mail_relay_import", Write, "Take over the old server's outbound relay rules (Postfix transport_maps / relayhost and their SASL logins; the password is copied encrypted, never shown) over the import source's SSH connection.")
            .param("source", key("Import source id or name.")),
        Tool::new("mail_remote_remove", Destructive, "Forget a domain's old server: it is no longer proxied or relayed (served here if it is a mail domain here, else refused).")
            .param("domain", remote()),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HostArgs {
    host: Key,
    #[serde(default)]
    provider: Option<Key>,
    #[serde(default)]
    source: Option<Key>,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Name {
    name: String,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct SourceArgs {
    #[serde(default)]
    source: Option<Key>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    host: Option<String>,
    imap_port: Option<u16>,
    imap_tls: Option<String>,
    pop3_port: Option<u16>,
    pop3_tls: Option<String>,
    smtp_port: Option<u16>,
    relay_port: Option<u16>,
    relay_tls: Option<String>,
    verify_cert: Option<bool>,
    sync_method: Option<String>,
    master_user: Option<String>,
    import_source: Option<Key>,
    staging_dir: Option<String>,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoteArgs {
    domain: Key,
    #[serde(default)]
    source: Option<Key>,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RelayArgs {
    #[serde(default)]
    relay: Option<Key>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    host: Option<String>,
    port: Option<u16>,
    tls: Option<String>,
    username: Option<String>,
    recipient_domains: Option<Vec<String>>,
    sender_domains: Option<Vec<String>>,
    is_default: Option<bool>,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportArgs {
    source: Key,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListRemote {
    #[serde(default)]
    source: Option<Key>,
}

async fn import_source(core: &Core, key: Option<&Key>) -> CoreResult<Option<i64>> {
    Ok(match key {
        None => None,
        Some(Key::Id(0)) => Some(0),
        Some(k) => Some(import::find_source(core, Some(&k.text())).await?.id),
    })
}

async fn changes(core: &Core, a: SourceArgs) -> CoreResult<MailSourceChanges> {
    Ok(MailSourceChanges {
        import_source: import_source(core, a.import_source.as_ref()).await?,
        name: a.name,
        host: a.host,
        imap_port: a.imap_port,
        imap_tls: a.imap_tls,
        pop3_port: a.pop3_port,
        pop3_tls: a.pop3_tls,
        smtp_port: a.smtp_port,
        relay_port: a.relay_port,
        relay_tls: a.relay_tls,
        relay_user: None,
        relay_password: None,
        verify_cert: a.verify_cert,
        sync_method: a.sync_method,
        master_user: a.master_user,
        master_password: None,
        staging_dir: a.staging_dir,
    })
}

fn required<T>(v: Option<T>, what: &str) -> CoreResult<T> {
    v.ok_or_else(|| CoreError::invalid(format!("invalid arguments: missing field `{what}`")))
}

pub async fn dispatch(core: &Core, actor: &Actor, name: &str, args: Value) -> CoreResult<Value> {
    match name {
        "mail_host_list" => {
            parse::<NoArgs>(args)?;
            out(mig::list_hosts(core).await?)
        }
        "mail_host_add" => {
            let a: Name = parse(args)?;
            out(mig::create_host(core, actor, NewMailHost { name: a.name }).await?)
        }
        "mail_host_issue" | "mail_host_import" | "mail_host_remove" => {
            let a: HostArgs = parse(args)?;
            if name == "mail_host_remove" {
                confirm(a.confirm, name)?;
            }
            let id = mig::find_host(core, &a.host.text()).await?.id;
            match name {
                "mail_host_issue" => {
                    let provider = match &a.provider {
                        Some(p) => Some(dns_providers::find(core, &p.text()).await?.id),
                        None => None,
                    };
                    out(mig::issue_host_certificate(core, actor, id, provider).await?)
                }
                "mail_host_import" => {
                    let source = required(a.source.as_ref(), "source")?;
                    let source = import::find_source(core, Some(&source.text())).await?.id;
                    out(mig::import_host_certificate(core, actor, id, source).await?)
                }
                _ => out(mig::remove_host(core, actor, id).await?),
            }
        }
        "mail_relay_list" => {
            parse::<NoArgs>(args)?;
            out(core_mail::list_relays(core).await?)
        }
        "mail_relay_create" => {
            let a: RelayArgs = parse(args)?;
            out(core_mail::create_relay(
                core,
                actor,
                NewMailRelay {
                    name: required(a.name, "name")?,
                    host: required(a.host, "host")?,
                    port: a.port,
                    tls: a.tls,
                    username: a.username,
                    password: None,
                    recipient_domains: a.recipient_domains.unwrap_or_default(),
                    sender_domains: a.sender_domains.unwrap_or_default(),
                    is_default: a.is_default.unwrap_or(false),
                },
            )
            .await?)
        }
        "mail_relay_show" | "mail_relay_update" | "mail_relay_remove" => {
            let a: RelayArgs = parse(args)?;
            let key = required(a.relay.as_ref(), "relay")?.text();
            if name == "mail_relay_remove" {
                confirm(a.confirm, name)?;
            }
            let id = core_mail::find_relay(core, &key).await?.id;
            match name {
                "mail_relay_show" => out(core_mail::find_relay(core, &id.to_string()).await?),
                "mail_relay_update" => out(core_mail::update_relay(
                    core,
                    actor,
                    id,
                    MailRelayChanges {
                        name: a.name,
                        host: a.host,
                        port: a.port,
                        tls: a.tls,
                        username: a.username,
                        password: None,
                        recipient_domains: a.recipient_domains,
                        sender_domains: a.sender_domains,
                        is_default: a.is_default,
                    },
                )
                .await?),
                _ => out(core_mail::remove_relay(core, actor, id).await?),
            }
        }
        "mail_relay_import" => {
            let a: ImportArgs = parse(args)?;
            let source = import::find_source(core, Some(&a.source.text())).await?.id;
            out(mig::import_relays(core, actor, source).await?)
        }
        "mail_source_list" => {
            parse::<NoArgs>(args)?;
            out(mig::list_sources(core).await?)
        }
        "mail_source_create" => {
            let a: SourceArgs = parse(args)?;
            let source_name = required(a.name.clone(), "name")?;
            let host = required(a.host.clone(), "host")?;
            let c = changes(core, a).await?;
            out(mig::create_source(
                core,
                actor,
                NewMailSource {
                    name: source_name,
                    host,
                    imap_port: c.imap_port,
                    imap_tls: c.imap_tls,
                    pop3_port: c.pop3_port,
                    pop3_tls: c.pop3_tls,
                    smtp_port: c.smtp_port,
                    relay_port: c.relay_port,
                    relay_tls: c.relay_tls,
                    relay_user: None,
                    relay_password: None,
                    verify_cert: c.verify_cert,
                    sync_method: c.sync_method,
                    master_user: c.master_user,
                    master_password: None,
                    import_source: c.import_source.filter(|i| *i != 0),
                    staging_dir: c.staging_dir,
                },
            )
            .await?)
        }
        "mail_source_update" | "mail_source_test" | "mail_source_remove" => {
            let a: SourceArgs = parse(args)?;
            let key = required(a.source.as_ref(), "source")?.text();
            if name == "mail_source_remove" {
                confirm(a.confirm, name)?;
            }
            let id = mig::find_source(core, &key).await?.id;
            match name {
                "mail_source_update" => {
                    let c = changes(core, a).await?;
                    out(mig::update_source(core, actor, id, c).await?)
                }
                "mail_source_test" => out(mig::test_source(core, actor, id).await?),
                _ => out(mig::remove_source(core, actor, id).await?),
            }
        }
        "mail_remote_list" => {
            let a: ListRemote = parse(args)?;
            let source = match &a.source {
                Some(s) => Some(mig::find_source(core, &s.text()).await?.id),
                None => None,
            };
            out(mig::list_remote(core, source).await?)
        }
        "mail_remote_add" => {
            let a: RemoteArgs = parse(args)?;
            let source = required(a.source.as_ref(), "source")?;
            let source = mig::find_source(core, &source.text()).await?.id;
            out(mig::create_remote(
                core,
                actor,
                NewRemoteDomain {
                    name: a.domain.text(),
                    source,
                },
            )
            .await?)
        }
        "mail_remote_show"
        | "mail_remote_preflight"
        | "mail_remote_update"
        | "mail_remote_cutover"
        | "mail_remote_rollback"
        | "mail_remote_remove" => {
            let a: RemoteArgs = parse(args)?;
            if matches!(name, "mail_remote_rollback" | "mail_remote_remove") {
                confirm(a.confirm, name)?;
            }
            let id = mig::find_remote(core, &a.domain.text()).await?;
            match name {
                "mail_remote_show" => out(mig::get_remote(core, id).await?),
                "mail_remote_preflight" => out(mig::preflight(core, actor, id).await?),
                "mail_remote_update" => {
                    let source = required(a.source.as_ref(), "source")?;
                    let source = Some(mig::find_source(core, &source.text()).await?.id);
                    out(mig::update_remote(core, actor, id, RemoteDomainChanges { source }).await?)
                }
                "mail_remote_cutover" => out(mig::cutover(core, actor, id).await?),
                _ => {
                    let domain = mig::get_remote(core, id).await?.name;
                    if name == "mail_remote_rollback" {
                        out(mig::rollback(core, actor, id, &domain).await?)
                    } else {
                        out(mig::remove_remote(core, actor, id, &domain).await?)
                    }
                }
            }
        }
        _ => Err(CoreError::invalid("unknown mail migration tool")),
    }
}
