//! MCP tools for email hosting (`mail_*`, `mailbox_*`, `mail_alias_*`).

use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Key, Kind, Tool, boolean, confirm, integer, key, out, parse, string, sub};
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    domains::webmail_cert,
    mail::{
        self, AutoReplyInput, ForwardInput, MailboxChanges, NewAlias, NewMailbox, RemoveMailDomain,
        RemoveMailbox, SetPassword,
    },
    some,
};

fn domain() -> Value {
    key("Domain id or name (the main domain, an additional domain or a subdomain).")
}

fn address() -> Value {
    key("Mailbox id or address, e.g. info@example.com.")
}

fn alias() -> Value {
    key("Alias id or address, e.g. sales@example.com.")
}

fn addresses(description: &str) -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "description": description })
}

pub fn all() -> Vec<Tool> {
    use Kind::*;
    vec![
        Tool::new("mail_list", Read, "List mailboxes (address, quota, bytes used, auto-reply), of all subscriptions or one.")
            .optional("subscription", super::subscription()),
        Tool::new("mail_show", Read, "The mail of a subscription: its domains with mail status, client settings (IMAP/POP3/SMTP host and ports), webmail address, mailboxes, aliases and plan limits.")
            .param("subscription", super::subscription()),
        Tool::new("mail_enable", Write, "Switch mail on for a domain (creates its DKIM key the first time). Then publish the DNS records from mail_dns.")
            .param("domain", domain()),
        Tool::new("mail_disable", Write, "Stop accepting mail for a domain; mailboxes, aliases and stored mail stay.")
            .param("domain", domain()),
        Tool::new("mail_remove", Destructive, "Remove mail from a domain: deletes every mailbox with its stored mail, every alias and the DKIM key.")
            .param("domain", domain()),
        Tool::new("mail_catch_all", Write, "Set where mail for unknown addresses of a domain goes; an empty list rejects it.")
            .param("domain", domain())
            .param("targets", addresses("Target addresses (empty = no catch-all).")),
        Tool::new("mail_dkim", Write, "Create a new DKIM key for a domain under a new selector; publish the new DKIM record afterwards.")
            .param("domain", domain()),
        Tool::new("mail_dns", Read, "DNS records a mail domain needs (MX, SPF, DKIM, DMARC, mail host, webmail host, client SRV hints) with a live lookup of each: status, what was found and a `detail` reason (e.g. which MX points elsewhere).")
            .param("domain", domain()),
        Tool::new("mail_server", Read, "The server's own mail: the mail host name, where mail for root/postmaster/abuse/... of it goes (setting mail_admin_email, else the first admin), and its SPF and DKIM records with a live lookup (PHP mail() of sites without mail here leaves as <user>@<host name>, signed with the host key)."),
        Tool::new("mail_webmail", Read, "Roundcube webmail on this server: enabled, installed, running, version, and how many mail domains have webmail.<domain>."),
        Tool::new("mail_webmail_cert", Read, "Which certificate serves webmail.<domain>: the domain's, one of its own (issuer, expiry) or none (plain HTTP), and the last error.")
            .param("domain", domain()),
        Tool::new("mail_webmail_cert_issue", Write, "Order the certificate of webmail.<domain> now (Let's Encrypt for that name alone: DNS-01 with the domain's DNS provider, else HTTP-01 after a reachability probe). Nothing is ordered when the domain's certificate covers the name; renewal is automatic.")
            .param("domain", domain()),
        Tool::new("mailbox_show", Read, "Show one mailbox.")
            .param("mailbox", address()),
        Tool::new("mailbox_webmail", Write, "A single-use link (valid 60 seconds) that opens Roundcube webmail already logged in as this mailbox, without its password. Give it to the person who will open it; it works once.")
            .param("mailbox", address()),
        Tool::new("mailbox_create", Write, "Create a mailbox within the plan's mailbox limit. Quotas are not summed: 0 = unlimited within the subscription's disk (shared pool). Without a password one is generated and returned once.")
            .param("address", string("New address, e.g. info@example.com (a-z, 0-9, dot, - and _ before the @)."))
            .optional("password", string("8-128 characters; omit to generate one."))
            .optional("quota_mb", integer("Quota in MB (default 1024, at most the plan's disk; 0 = unlimited: no own limit, shares the subscription's disk)."))
            .optional("client_layout", string("Admins: metrial (default) or plesk (folders under INBOX., Spam, Plesk POP3 ids: what clients moved from Plesk know).")),
        Tool::new("mailbox_password", Write, "Set a mailbox password; without one a new password is generated and returned once.")
            .param("mailbox", address())
            .optional("password", string("8-128 characters; omit to generate one.")),
        Tool::new("mailbox_update", Write, "Change a mailbox's quota, auto-reply (sent at most once a day per sender) and/or forwarding (copies of incoming mail to other addresses, local or external). Only given fields change.")
            .param("mailbox", address())
            .optional("quota_mb", integer("Quota in MB, at most the plan's disk; 0 = unlimited within the subscription's disk."))
            .optional("autoreply_enabled", boolean("Send the auto-reply."))
            .optional("autoreply_subject", string("Subject of the auto-reply (one line)."))
            .optional("autoreply_body", string("Text of the auto-reply."))
            .optional("autoreply_until", json!({ "type": ["string", "null"], "format": "date", "description": "Last day the auto-reply is sent (YYYY-MM-DD); null = no end." }))
            .optional("forward_to", addresses("Forward a copy of every incoming message to these addresses (local or external); replaces the list, [] turns forwarding off."))
            .optional("forward_keep_copy", boolean("Also keep a copy in the mailbox (default true). false needs forward addresses: the mailbox then no longer receives the mail itself, so its auto-reply and filters do not run."))
            .optional("client_layout", string("Admins: metrial or plesk (folders under INBOX., Spam, Plesk POP3 ids). Changing it on a mailbox in use looks like moved folders to its clients.")),
        Tool::new("mailbox_remove", Destructive, "Delete a mailbox and all mail stored in it.")
            .param("mailbox", address()),
        Tool::new("mail_alias_create", Write, "Create an alias (forwarder) that delivers to one or more addresses, local or external.")
            .param("address", string("Alias address, e.g. sales@example.com."))
            .param("targets", addresses("Target addresses.")),
        Tool::new("mail_alias_update", Write, "Replace the targets of an alias.")
            .param("alias", alias())
            .param("targets", addresses("Target addresses.")),
        Tool::new("mail_alias_remove", Destructive, "Delete an alias (mail to it is rejected afterwards unless a catch-all takes it).")
            .param("alias", alias()),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListArgs {
    subscription: Option<Key>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArgs {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SubOnly {
    subscription: Key,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DomainArgs {
    domain: Key,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CatchAllArgs {
    domain: Key,
    targets: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MailboxArgs {
    mailbox: Key,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateArgs {
    address: String,
    password: Option<String>,
    quota_mb: Option<i32>,
    client_layout: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PasswordArgs {
    mailbox: Key,
    password: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateArgs {
    mailbox: Key,
    quota_mb: Option<i32>,
    autoreply_enabled: Option<bool>,
    autoreply_subject: Option<String>,
    autoreply_body: Option<String>,
    #[serde(default, deserialize_with = "some")]
    autoreply_until: Option<Option<NaiveDate>>,
    forward_to: Option<Vec<String>>,
    forward_keep_copy: Option<bool>,
    client_layout: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AliasCreateArgs {
    address: String,
    targets: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AliasArgs {
    alias: Key,
    #[serde(default)]
    targets: Vec<String>,
    #[serde(default)]
    confirm: bool,
}

async fn domain_id(core: &Core, k: &Key) -> CoreResult<i64> {
    mail::resolve_domain(core, &k.text()).await
}

async fn split(core: &Core, address: &str) -> CoreResult<(i64, String)> {
    let (local, domain) = address
        .trim()
        .rsplit_once('@')
        .ok_or_else(|| CoreError::invalid("invalid email address"))?;
    Ok((mail::resolve_domain(core, domain).await?, local.to_string()))
}

pub async fn dispatch(core: &Core, actor: &Actor, name: &str, args: Value) -> CoreResult<Value> {
    match name {
        "mail_list" => {
            let a: ListArgs = parse(args)?;
            let id = match a.subscription {
                Some(k) => Some(sub(core, &k).await?),
                None => None,
            };
            out(crate::core::scoped::mailboxes(core, actor, id).await?)
        }
        "mail_show" => {
            let a: SubOnly = parse(args)?;
            out(mail::overview(core, sub(core, &a.subscription).await?).await?)
        }
        "mail_webmail" => {
            let _: NoArgs = parse(args)?;
            out(mail::webmail_status(core).await?)
        }
        "mail_server" => {
            let _: NoArgs = parse(args)?;
            out(mail::system::server_mail(core).await?)
        }
        "mail_webmail_cert" | "mail_webmail_cert_issue" => {
            let a: DomainArgs = parse(args)?;
            let id = domain_id(core, &a.domain).await?;
            if name == "mail_webmail_cert" {
                out(webmail_cert::show(core, actor, id).await?)
            } else {
                out(webmail_cert::issue(core, actor, id).await?)
            }
        }
        "mail_enable" | "mail_disable" | "mail_dkim" | "mail_dns" => {
            let a: DomainArgs = parse(args)?;
            let id = domain_id(core, &a.domain).await?;
            match name {
                "mail_enable" => out(mail::enable(core, actor, id).await?),
                "mail_disable" => out(mail::disable(core, actor, id).await?),
                "mail_dkim" => out(mail::rotate_dkim(core, actor, id).await?),
                _ => out(mail::check_dns(core, id).await?),
            }
        }
        "mail_remove" => {
            let a: DomainArgs = parse(args)?;
            confirm(a.confirm, name)?;
            let domain_id = domain_id(core, &a.domain).await?;
            let confirm = mail::get_domain(core, domain_id).await?.name;
            out(mail::remove_domain(core, actor, RemoveMailDomain { domain_id, confirm }).await?)
        }
        "mail_catch_all" => {
            let a: CatchAllArgs = parse(args)?;
            let id = domain_id(core, &a.domain).await?;
            out(mail::set_catch_all(core, actor, id, a.targets).await?)
        }
        "mailbox_show" => {
            let a: MailboxArgs = parse(args)?;
            let id = mail::resolve_mailbox(core, &a.mailbox.text()).await?;
            out(mail::get_mailbox(core, id).await?)
        }
        "mailbox_webmail" => {
            let a: MailboxArgs = parse(args)?;
            let id = mail::resolve_mailbox(core, &a.mailbox.text()).await?;
            out(mail::webmail_sso::open(core, actor, id, None).await?)
        }
        "mailbox_create" => {
            let a: CreateArgs = parse(args)?;
            let (domain_id, local_part) = split(core, &a.address).await?;
            let input = NewMailbox {
                domain_id,
                local_part,
                password: a.password,
                quota_mb: a.quota_mb,
                client_layout: a.client_layout,
            };
            out(mail::create_mailbox(core, actor, input).await?)
        }
        "mailbox_password" => {
            let a: PasswordArgs = parse(args)?;
            let id = mail::resolve_mailbox(core, &a.mailbox.text()).await?;
            let input = SetPassword {
                id,
                password: a.password,
            };
            out(mail::set_password(core, actor, input).await?)
        }
        "mailbox_update" => {
            let a: UpdateArgs = parse(args)?;
            let id = mail::resolve_mailbox(core, &a.mailbox.text()).await?;
            let autoreply = AutoReplyInput {
                enabled: a.autoreply_enabled,
                subject: a.autoreply_subject,
                body: a.autoreply_body,
                until: a.autoreply_until,
            };
            let forward = ForwardInput {
                to: a.forward_to,
                keep_copy: a.forward_keep_copy,
            };
            let changes = MailboxChanges {
                id,
                quota_mb: a.quota_mb,
                autoreply: (autoreply != AutoReplyInput::default()).then_some(autoreply),
                forward: (forward != ForwardInput::default()).then_some(forward),
                client_layout: a.client_layout,
            };
            out(mail::update_mailbox(core, actor, changes).await?)
        }
        "mailbox_remove" => {
            let a: MailboxArgs = parse(args)?;
            confirm(a.confirm, name)?;
            let id = mail::resolve_mailbox(core, &a.mailbox.text()).await?;
            let confirm = mail::get_mailbox(core, id).await?.address;
            out(mail::remove_mailbox(core, actor, RemoveMailbox { id, confirm }).await?)
        }
        "mail_alias_create" => {
            let a: AliasCreateArgs = parse(args)?;
            let (domain_id, local_part) = split(core, &a.address).await?;
            let input = NewAlias {
                domain_id,
                local_part,
                targets: a.targets,
            };
            out(mail::create_alias(core, actor, input).await?)
        }
        "mail_alias_update" => {
            let a: AliasArgs = parse(args)?;
            let id = mail::resolve_alias(core, &a.alias.text()).await?;
            out(mail::update_alias(core, actor, id, a.targets).await?)
        }
        "mail_alias_remove" => {
            let a: AliasArgs = parse(args)?;
            confirm(a.confirm, name)?;
            let id = mail::resolve_alias(core, &a.alias.text()).await?;
            out(mail::remove_alias(core, actor, id).await?)
        }
        _ => Err(CoreError::Internal(format!(
            "tool {name} is listed but not handled"
        ))),
    }
    .map(|v| if v.is_null() { json!({}) } else { v })
}
