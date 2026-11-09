//! MCP tools for spam filtering (`mail_spam_*`, `mailbox_spam_*`).

use serde::Deserialize;
use serde_json::{Value, json};

use super::{Key, Kind, Tool, boolean, key, out, parse, sub};
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    mail::{
        self,
        spam::{self, ServerChanges, SpamChanges},
    },
};

fn number(description: &str) -> Value {
    json!({ "type": "number", "description": description })
}

fn nullable(kind: &str, description: &str) -> Value {
    json!({ "type": [kind, "null"], "description": description })
}

fn senders(description: &str) -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "description": description })
}

/// The override parameters shared by the domain and mailbox setters.
fn override_params(t: Tool) -> Tool {
    t.optional("enabled", nullable("boolean", "Filter spam (null = inherit)."))
        .optional("action", json!({ "type": ["string", "null"], "enum": ["header", "junk", null], "description": "Spam below the reject score: junk = mark and file into Junk, header = mark only (null = inherit)." }))
        .optional("junk_score", nullable("number", "Score from which mail is spam (0.5-999; null = inherit)."))
        .optional("reject", nullable("boolean", "Reject spam at SMTP from reject_score (null = inherit)."))
        .optional("reject_score", nullable("number", "Score from which spam is rejected (null = inherit)."))
        .optional("allow", senders("Senders never treated as spam: user@domain or domain (with subdomains). Replaces the list."))
        .optional("deny", senders("Senders always treated as spam. Replaces the list."))
}

pub fn all() -> Vec<Tool> {
    use Kind::*;
    vec![
        Tool::new("mail_spam_show", Read, "Spam filtering on this server: settings (thresholds, action, greylisting), rspamd status, Bayes learn counts and counters (scanned, junked, rejected) of the last 24 hours and 7 days."),
        Tool::new("mail_spam_set", Write, "Change the server's spam settings, the defaults of every domain and mailbox. Only given fields change.")
            .optional("enabled", boolean("Spam filtering on."))
            .optional("action", json!({ "type": "string", "enum": ["header", "junk"], "description": "Spam below the reject score: junk = file into Junk, header = mark only." }))
            .optional("junk_score", number("Score from which mail is spam (default 6)."))
            .optional("reject", boolean("Reject spam at SMTP from reject_score."))
            .optional("reject_score", number("Score from which spam is rejected (default 15)."))
            .optional("greylist", boolean("Greylisting (needs a local Redis).")),
        Tool::new("mail_spam_list", Read, "Spam settings of a subscription's mail domains and mailboxes (own and effective) with each domain's counters.")
            .param("subscription", super::subscription()),
        Tool::new("mail_spam_domain_show", Read, "A mail domain's spam settings (own and effective) and counters.")
            .param("domain", key("Domain id or name.")),
        override_params(
            Tool::new("mail_spam_domain_set", Write, "Change a mail domain's own spam settings (inherited by its mailboxes). Only given fields change; null inherits from the server again.")
                .param("domain", key("Domain id or name.")),
        ),
        Tool::new("mailbox_spam_show", Read, "A mailbox's spam settings (own and effective).")
            .param("mailbox", key("Mailbox id or address.")),
        override_params(
            Tool::new("mailbox_spam_set", Write, "Change a mailbox's own spam settings. Only given fields change; null inherits from the domain again.")
                .param("mailbox", key("Mailbox id or address.")),
        ),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArgs {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SubOnly {
    subscription: Key,
}

/// Splits the target key (`domain`/`mailbox`) from the change fields.
fn take(mut args: Value, field: &str) -> CoreResult<(Key, Value)> {
    let obj = args
        .as_object_mut()
        .ok_or_else(|| CoreError::invalid("invalid arguments: expected an object"))?;
    let k = obj
        .remove(field)
        .ok_or_else(|| CoreError::invalid(format!("invalid arguments: missing field `{field}`")))?;
    let k: Key = serde_json::from_value(k)
        .map_err(|e| CoreError::invalid(format!("invalid arguments: {e}")))?;
    Ok((k, args))
}

pub async fn dispatch(core: &Core, actor: &Actor, name: &str, args: Value) -> CoreResult<Value> {
    match name {
        "mail_spam_show" => {
            let _: NoArgs = parse(args)?;
            out(spam::server(core).await?)
        }
        "mail_spam_set" => {
            let ch: ServerChanges = parse(args)?;
            out(spam::set_server(core, actor, ch).await?)
        }
        "mail_spam_list" => {
            let a: SubOnly = parse(args)?;
            out(spam::subscription(core, sub(core, &a.subscription).await?).await?)
        }
        "mail_spam_domain_show" | "mail_spam_domain_set" => {
            let (k, rest) = take(args, "domain")?;
            let ch: SpamChanges = parse(rest)?;
            let id = mail::resolve_domain(core, &k.text()).await?;
            if name == "mail_spam_domain_show" {
                if !ch.is_empty() {
                    return Err(CoreError::invalid(
                        "mail_spam_domain_show takes only `domain`",
                    ));
                }
                out(spam::domain(core, id).await?)
            } else {
                out(spam::set_domain(core, actor, id, ch).await?)
            }
        }
        "mailbox_spam_show" | "mailbox_spam_set" => {
            let (k, rest) = take(args, "mailbox")?;
            let ch: SpamChanges = parse(rest)?;
            let id = mail::resolve_mailbox(core, &k.text()).await?;
            if name == "mailbox_spam_show" {
                if !ch.is_empty() {
                    return Err(CoreError::invalid("mailbox_spam_show takes only `mailbox`"));
                }
                out(spam::mailbox(core, id).await?)
            } else {
                out(spam::set_mailbox(core, actor, id, ch).await?)
            }
        }
        _ => Err(CoreError::Internal(format!(
            "tool {name} is listed but not handled"
        ))),
    }
}
