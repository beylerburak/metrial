//! `metrial mail-spam ...`: spam filtering (server settings, per domain and per mailbox).

use super::args::Args;
use super::output::{Table, fields};
use super::run::show;
use crate::core::{
    Actor, Core, CoreResult,
    mail::{
        self,
        spam::{
            self, DomainSpam, MailboxSpam, ServerChanges, SpamChanges, SpamServer, SubscriptionSpam,
        },
    },
    subscriptions,
};
use crate::hosting::mail::spam::{Counts, Effective, SpamAction, SpamOverride};

#[derive(Debug, PartialEq)]
pub enum SpamOp {
    Show,
    Set(ServerChanges),
    List(String),
    Domain(String, SpamChanges),
    Mailbox(String, SpamChanges),
}

fn on_off(v: &str, name: &str) -> Result<bool, String> {
    match v {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(format!("--{name} must be on or off")),
    }
}

fn score(v: &str, name: &str) -> Result<f64, String> {
    v.parse::<f64>()
        .map_err(|_| format!("--{name} must be a number"))
}

fn action(v: &str) -> Result<SpamAction, String> {
    SpamAction::parse(v).ok_or_else(|| "--action must be header or junk".to_string())
}

/// `value`, `inherit` (null) or absent.
fn inherit<T>(
    a: &mut Args,
    name: &str,
    f: impl Fn(&str) -> Result<T, String>,
) -> Result<Option<Option<T>>, String> {
    a.value(name)?
        .map(|v| {
            if v == "inherit" {
                Ok(None)
            } else {
                f(&v).map(Some)
            }
        })
        .transpose()
}

fn list(a: &mut Args, name: &str) -> Result<Option<Vec<String>>, String> {
    Ok(a.value(name)?.map(|v| {
        if v == "none" {
            Vec::new()
        } else {
            v.split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        }
    }))
}

fn changes(a: &mut Args) -> Result<SpamChanges, String> {
    Ok(SpamChanges {
        enabled: inherit(a, "enabled", |v| on_off(v, "enabled"))?,
        action: inherit(a, "action", action)?,
        junk_score: inherit(a, "junk-score", |v| score(v, "junk-score"))?,
        reject: inherit(a, "reject", |v| on_off(v, "reject"))?,
        reject_score: inherit(a, "reject-score", |v| score(v, "reject-score"))?,
        allow: list(a, "allow")?,
        deny: list(a, "deny")?,
    })
}

pub fn parse(noun: &str, verb: &str, a: &mut Args) -> Option<Result<SpamOp, String>> {
    if noun != "mail-spam" {
        return None;
    }
    Some((|| {
        Ok(match verb {
            "show" => SpamOp::Show,
            "set" => {
                let ch = ServerChanges {
                    enabled: a
                        .value("enabled")?
                        .map(|v| on_off(&v, "enabled"))
                        .transpose()?,
                    action: a.value("action")?.map(|v| action(&v)).transpose()?,
                    junk_score: a
                        .value("junk-score")?
                        .map(|v| score(&v, "junk-score"))
                        .transpose()?,
                    reject: a
                        .value("reject")?
                        .map(|v| on_off(&v, "reject"))
                        .transpose()?,
                    reject_score: a
                        .value("reject-score")?
                        .map(|v| score(&v, "reject-score"))
                        .transpose()?,
                    greylist: a
                        .value("greylist")?
                        .map(|v| on_off(&v, "greylist"))
                        .transpose()?,
                };
                if ch == ServerChanges::default() {
                    return Err("nothing to change".into());
                }
                SpamOp::Set(ch)
            }
            "list" => SpamOp::List(a.required("subscription")?),
            "domain" => {
                let d = a.required("domain")?;
                SpamOp::Domain(d, changes(a)?)
            }
            "mailbox" => {
                let m = a.required("address")?;
                SpamOp::Mailbox(m, changes(a)?)
            }
            _ => return Err(format!("unknown command 'mail-spam {verb}'")),
        })
    })())
}

fn counts(c: &Counts) -> String {
    format!(
        "{} scanned, {} junked, {} rejected",
        c.scanned, c.junk, c.reject
    )
}

fn effective(e: &Effective) -> String {
    if !e.enabled {
        return "off".into();
    }
    let reject = e
        .reject_score
        .map(|s| format!("reject from {s}"))
        .unwrap_or_else(|| "never reject".into());
    let mut out = format!("{} from {}, {reject}", e.action.as_str(), e.junk_score);
    if !e.allow.is_empty() {
        out.push_str(&format!(", allow {}", e.allow.join(" ")));
    }
    if !e.deny.is_empty() {
        out.push_str(&format!(", deny {}", e.deny.join(" ")));
    }
    out
}

fn own(o: &SpamOverride) -> String {
    if o.is_empty() {
        return "inherited".into();
    }
    let mut parts = Vec::new();
    if let Some(v) = o.enabled {
        parts.push(format!("enabled={}", if v { "on" } else { "off" }));
    }
    if let Some(v) = o.action {
        parts.push(format!("action={}", v.as_str()));
    }
    if let Some(v) = o.junk_score {
        parts.push(format!("junk-score={v}"));
    }
    if let Some(v) = o.reject {
        parts.push(format!("reject={}", if v { "on" } else { "off" }));
    }
    if let Some(v) = o.reject_score {
        parts.push(format!("reject-score={v}"));
    }
    if !o.allow.is_empty() {
        parts.push(format!("allow={}", o.allow.join(",")));
    }
    if !o.deny.is_empty() {
        parts.push(format!("deny={}", o.deny.join(",")));
    }
    parts.join(" ")
}

fn server_text(s: &SpamServer) -> String {
    let st = &s.status;
    let mut out = fields(&[
        (
            "filtering",
            if s.settings.enabled { "on" } else { "off" }.into(),
        ),
        ("action", s.settings.action.as_str().into()),
        ("junk score", s.settings.junk_score.to_string()),
        (
            "reject",
            if s.settings.reject {
                format!("from {}", s.settings.reject_score)
            } else {
                "never".into()
            },
        ),
        (
            "greylisting",
            if s.settings.greylist { "on" } else { "off" }.into(),
        ),
        (
            "rspamd",
            if !st.installed {
                "not installed".into()
            } else if st.running {
                format!("running {}", st.version.clone().unwrap_or_default())
            } else {
                format!("not answering {}", st.error.clone().unwrap_or_default())
            },
        ),
        (
            "learned",
            format!(
                "{} spam, {} ham",
                st.learned_spam.unwrap_or(0),
                st.learned_ham.unwrap_or(0)
            ),
        ),
        ("last 24 h", counts(&st.day.inbound)),
        ("last 7 days", counts(&st.week.inbound)),
        ("outgoing 24 h", counts(&st.day.outbound)),
    ]);
    if !st.redis {
        out.push_str("greylisting needs a local Redis (not found)\n");
    }
    out
}

fn domain_text(d: &DomainSpam) -> String {
    fields(&[
        ("domain", d.domain.clone()),
        ("own", own(&d.own)),
        ("effective", effective(&d.effective)),
        (
            "last 24 h",
            d.day.as_ref().map(counts).unwrap_or_else(|| "-".into()),
        ),
        (
            "last 7 days",
            d.week.as_ref().map(counts).unwrap_or_else(|| "-".into()),
        ),
    ])
}

fn mailbox_text(m: &MailboxSpam) -> String {
    fields(&[
        ("mailbox", m.address.clone()),
        ("own", own(&m.own)),
        ("effective", effective(&m.effective)),
    ])
}

fn list_text(s: &SubscriptionSpam) -> String {
    let mut t = Table::new(&["DOMAIN/MAILBOX", "OWN", "EFFECTIVE", "24 H"]);
    for d in &s.domains {
        t.row(vec![
            d.domain.clone(),
            own(&d.own),
            effective(&d.effective),
            d.day.as_ref().map(counts).unwrap_or_else(|| "-".into()),
        ]);
        for m in s.mailboxes.iter().filter(|m| m.domain_id == d.domain_id) {
            t.row(vec![
                format!("  {}", m.address),
                own(&m.own),
                effective(&m.effective),
                String::new(),
            ]);
        }
    }
    let mut out = t.render();
    if !s.installed {
        out.push_str("spam filtering is not installed on this server (run the installer again with --mail)\n");
    }
    out
}

pub async fn run(core: &Core, op: SpamOp, as_json: bool) -> CoreResult<()> {
    let actor = &Actor::Cli;
    match op {
        SpamOp::Show => show(as_json, &spam::server(core).await?, server_text),
        SpamOp::Set(ch) => show(
            as_json,
            &spam::set_server(core, actor, ch).await?,
            server_text,
        ),
        SpamOp::List(key) => {
            let id = subscriptions::resolve(core, &key).await?;
            show(as_json, &spam::subscription(core, id).await?, list_text);
        }
        SpamOp::Domain(key, ch) => {
            let id = mail::resolve_domain(core, &key).await?;
            let d = if ch.is_empty() {
                spam::domain(core, id).await?
            } else {
                spam::set_domain(core, actor, id, ch).await?
            };
            show(as_json, &d, domain_text);
        }
        SpamOp::Mailbox(key, ch) => {
            let id = mail::resolve_mailbox(core, &key).await?;
            let m = if ch.is_empty() {
                spam::mailbox(core, id).await?
            } else {
                spam::set_mailbox(core, actor, id, ch).await?
            };
            show(as_json, &m, mailbox_text);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(args: &[&str]) -> Result<SpamOp, String> {
        let raw: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let mut a = Args::parse(&raw[2..]).unwrap();
        parse(args[0], args[1], &mut a).unwrap()
    }

    #[test]
    fn parses() {
        assert_eq!(p(&["mail-spam", "show"]).unwrap(), SpamOp::Show);
        assert!(p(&["mail-spam", "set"]).is_err());
        assert_eq!(
            p(&["mail-spam", "set", "--reject", "off", "--junk-score", "5.5"]).unwrap(),
            SpamOp::Set(ServerChanges {
                reject: Some(false),
                junk_score: Some(5.5),
                ..Default::default()
            })
        );
        assert_eq!(
            p(&[
                "mail-spam",
                "domain",
                "a.test",
                "--action",
                "inherit",
                "--allow",
                "x.test,y@z.test",
                "--deny",
                "none"
            ])
            .unwrap(),
            SpamOp::Domain(
                "a.test".into(),
                SpamChanges {
                    action: Some(None),
                    allow: Some(vec!["x.test".into(), "y@z.test".into()]),
                    deny: Some(vec![]),
                    ..Default::default()
                }
            )
        );
        assert_eq!(
            p(&["mail-spam", "mailbox", "info@a.test"]).unwrap(),
            SpamOp::Mailbox("info@a.test".into(), SpamChanges::default())
        );
        assert!(p(&["mail-spam", "mailbox", "info@a.test", "--reject", "maybe"]).is_err());
        assert!(p(&["mail-spam", "nope"]).is_err());
        let mut a = Args::parse(&[]).unwrap();
        assert!(parse("mail", "show", &mut a).is_none());
    }
}
