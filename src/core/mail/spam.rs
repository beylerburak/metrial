//! Spam filtering: the server's settings (admin), each domain's and mailbox's own settings and
//! sender lists, rspamd's status and the counters. Every write re-renders the mail state (rspamd's
//! policy and the mailboxes' Sieve rules) inside its transaction. See `docs/mail.md#spam-filtering`.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;

use super::{apply, lock_mail, lock_target};
use crate::core::{Actor, Core, CoreError, CoreResult, access, actions::Entry, blocking, some};
use crate::hosting::mail::spam::{
    self as host, Effective, MAX_LIST, SpamAction, SpamDefaults, SpamOverride, SpamStatus, Window,
};

/// The server's settings with rspamd's status and the counters of all domains.
#[derive(Debug, Serialize)]
pub struct SpamServer {
    pub settings: SpamDefaults,
    pub updated_at: DateTime<Utc>,
    pub status: SpamStatus,
}

/// A change of the server's settings; fields left out stay.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServerChanges {
    pub enabled: Option<bool>,
    pub action: Option<SpamAction>,
    pub junk_score: Option<f64>,
    pub reject: Option<bool>,
    pub reject_score: Option<f64>,
    pub greylist: Option<bool>,
}

/// A change of a domain's or mailbox's own settings. Left out: stays; `null`: inherit again;
/// `allow`/`deny` replace the list.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpamChanges {
    #[serde(default, deserialize_with = "some")]
    pub enabled: Option<Option<bool>>,
    #[serde(default, deserialize_with = "some")]
    pub action: Option<Option<SpamAction>>,
    #[serde(default, deserialize_with = "some")]
    pub junk_score: Option<Option<f64>>,
    #[serde(default, deserialize_with = "some")]
    pub reject: Option<Option<bool>>,
    #[serde(default, deserialize_with = "some")]
    pub reject_score: Option<Option<f64>>,
    pub allow: Option<Vec<String>>,
    pub deny: Option<Vec<String>>,
}

impl SpamChanges {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
}

/// A domain's spam settings: its own, what applies, and its counters.
#[derive(Debug, Serialize)]
pub struct DomainSpam {
    pub domain_id: i64,
    pub subscription_id: i64,
    pub domain: String,
    #[serde(rename = "override")]
    pub own: SpamOverride,
    pub effective: Effective,
    /// Last 24 hours / 7 days of mail to the domain (`null` without rspamd).
    pub day: Option<host::Counts>,
    pub week: Option<host::Counts>,
}

#[derive(Debug, Serialize)]
pub struct MailboxSpam {
    pub mailbox_id: i64,
    pub domain_id: i64,
    pub address: String,
    #[serde(rename = "override")]
    pub own: SpamOverride,
    pub effective: Effective,
}

/// The spam part of a subscription's Mail tab.
#[derive(Debug, Serialize)]
pub struct SubscriptionSpam {
    pub subscription_id: i64,
    /// rspamd runs on this server (`METRIAL_SPAM=1`).
    pub installed: bool,
    pub server: SpamDefaults,
    pub domains: Vec<DomainSpam>,
    pub mailboxes: Vec<MailboxSpam>,
}

#[derive(sqlx::FromRow)]
struct DefaultsRow {
    enabled: bool,
    action: String,
    junk_score: f64,
    reject: bool,
    reject_score: f64,
    greylist: bool,
    updated_at: DateTime<Utc>,
}

impl DefaultsRow {
    fn defaults(&self) -> SpamDefaults {
        SpamDefaults {
            enabled: self.enabled,
            action: SpamAction::parse(&self.action).unwrap_or_default(),
            junk_score: self.junk_score,
            reject: self.reject,
            reject_score: self.reject_score,
            greylist: self.greylist,
        }
    }
}

async fn defaults_row(conn: &mut PgConnection) -> CoreResult<DefaultsRow> {
    Ok(sqlx::query_as::<_, DefaultsRow>(
        "SELECT enabled, action, junk_score, reject, reject_score, greylist, updated_at
         FROM mail_spam_settings WHERE id",
    )
    .fetch_optional(conn)
    .await?
    .unwrap_or(DefaultsRow {
        enabled: true,
        action: "junk".into(),
        junk_score: 6.0,
        reject: true,
        reject_score: 15.0,
        greylist: true,
        updated_at: DateTime::<Utc>::UNIX_EPOCH,
    }))
}

/// The server's settings as stored.
pub(super) async fn load_defaults(conn: &mut PgConnection) -> CoreResult<SpamDefaults> {
    Ok(defaults_row(conn).await?.defaults())
}

#[derive(sqlx::FromRow)]
struct PolicyRow {
    domain_id: Option<i64>,
    mailbox_id: Option<i64>,
    enabled: Option<bool>,
    action: Option<String>,
    junk_score: Option<f64>,
    reject: Option<bool>,
    reject_score: Option<f64>,
    allow: Vec<String>,
    deny: Vec<String>,
}

impl PolicyRow {
    fn into_override(self) -> SpamOverride {
        SpamOverride {
            enabled: self.enabled,
            action: self.action.as_deref().and_then(SpamAction::parse),
            junk_score: self.junk_score,
            reject: self.reject,
            reject_score: self.reject_score,
            allow: self.allow,
            deny: self.deny,
        }
    }
}

/// Every override: by domain id and by mailbox id.
pub(super) async fn load_overrides(
    conn: &mut PgConnection,
) -> CoreResult<(HashMap<i64, SpamOverride>, HashMap<i64, SpamOverride>)> {
    let rows = sqlx::query_as::<_, PolicyRow>(
        "SELECT domain_id, mailbox_id, enabled, action, junk_score, reject, reject_score, allow, deny
         FROM mail_spam_policies",
    )
    .fetch_all(conn)
    .await?;
    let (mut domains, mut mailboxes) = (HashMap::new(), HashMap::new());
    for r in rows {
        match (r.domain_id, r.mailbox_id) {
            (Some(d), _) => {
                domains.insert(d, r.into_override());
            }
            (None, Some(m)) => {
                mailboxes.insert(m, r.into_override());
            }
            _ => {}
        }
    }
    Ok((domains, mailboxes))
}

fn score(what: &str, s: f64) -> CoreResult<f64> {
    if host::valid_score(s) {
        Ok((s * 100.0).round() / 100.0)
    } else {
        Err(CoreError::invalid(format!(
            "the {what} must be between {} and {}",
            host::MIN_SCORE,
            host::MAX_SCORE
        )))
    }
}

/// Normalised, checked, deduplicated sender list.
pub fn sender_list(raw: &[String]) -> CoreResult<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for e in raw.iter().flat_map(|e| e.split([',', ' ', '\n', ';'])) {
        if e.trim().is_empty() {
            continue;
        }
        let Some(n) = host::normalize_entry(e) else {
            return Err(CoreError::invalid(format!(
                "not a sender address or domain: {}",
                e.trim()
            )));
        };
        if !out.contains(&n) {
            out.push(n);
        }
    }
    if out.len() > MAX_LIST {
        return Err(CoreError::invalid(format!(
            "at most {MAX_LIST} senders per list"
        )));
    }
    Ok(out)
}

/// `own` with `ch` applied; checked.
fn merge(own: SpamOverride, ch: SpamChanges) -> CoreResult<SpamOverride> {
    let opt_score =
        |what: &str, v: Option<Option<f64>>, old: Option<f64>| -> CoreResult<Option<f64>> {
            match v {
                None => Ok(old),
                Some(None) => Ok(None),
                Some(Some(s)) => score(what, s).map(Some),
            }
        };
    Ok(SpamOverride {
        enabled: ch.enabled.unwrap_or(own.enabled),
        action: ch.action.unwrap_or(own.action),
        junk_score: opt_score("junk score", ch.junk_score, own.junk_score)?,
        reject: ch.reject.unwrap_or(own.reject),
        reject_score: opt_score("reject score", ch.reject_score, own.reject_score)?,
        allow: match ch.allow {
            Some(l) => sender_list(&l)?,
            None => own.allow,
        },
        deny: match ch.deny {
            Some(l) => sender_list(&l)?,
            None => own.deny,
        },
    })
}

fn log_changes(log: &mut Entry, ch: &SpamChanges) {
    if let Some(v) = ch.enabled {
        log.detail("enabled", v);
    }
    if let Some(v) = ch.action {
        log.detail("action", v);
    }
    if let Some(v) = ch.junk_score {
        log.detail("junk_score", v);
    }
    if let Some(v) = ch.reject {
        log.detail("reject", v);
    }
    if let Some(v) = ch.reject_score {
        log.detail("reject_score", v);
    }
    if let Some(v) = &ch.allow {
        log.detail("allow", v.len());
    }
    if let Some(v) = &ch.deny {
        log.detail("deny", v.len());
    }
}

/// rspamd's status and counters (for `domains`; all when empty), from the helper.
async fn status(core: &Core, domains: Vec<String>) -> CoreResult<SpamStatus> {
    let priv_host = core.host();
    blocking("reading the spam filter status failed", move || {
        priv_host.mail_spam_status(&domains)
    })
    .await
}

// --- Server ---

pub async fn server(core: &Core) -> CoreResult<SpamServer> {
    let mut conn = core.db.acquire().await?;
    let row = defaults_row(&mut conn).await?;
    drop(conn);
    Ok(SpamServer {
        settings: row.defaults(),
        updated_at: row.updated_at,
        status: status(core, Vec::new()).await?,
    })
}

/// Changes the server's settings (admin).
pub async fn set_server(core: &Core, actor: &Actor, ch: ServerChanges) -> CoreResult<SpamServer> {
    access::require_admin(actor)?;
    let mut log = Entry::new("mail_spam.server");
    log.label("server");
    for (k, v) in [
        ("enabled", ch.enabled),
        ("reject", ch.reject),
        ("greylist", ch.greylist),
    ] {
        if let Some(v) = v {
            log.detail(k, v);
        }
    }
    if let Some(a) = ch.action {
        log.detail("action", a);
    }
    for (k, v) in [
        ("junk_score", ch.junk_score),
        ("reject_score", ch.reject_score),
    ] {
        if let Some(v) = v {
            log.detail(k, v);
        }
    }
    let result = async {
        if ch == ServerChanges::default() {
            return Err(CoreError::invalid("nothing to change"));
        }
        let mut tx = core.db.begin().await?;
        lock_mail(&mut tx).await?;
        let old = load_defaults(&mut tx).await?;
        let new = SpamDefaults {
            enabled: ch.enabled.unwrap_or(old.enabled),
            action: ch.action.unwrap_or(old.action),
            junk_score: score("junk score", ch.junk_score.unwrap_or(old.junk_score))?,
            reject: ch.reject.unwrap_or(old.reject),
            reject_score: score("reject score", ch.reject_score.unwrap_or(old.reject_score))?,
            greylist: ch.greylist.unwrap_or(old.greylist),
        };
        if new.greylist && !old.greylist && core.mail.spam && core.mail.enabled {
            let s = status(core, Vec::new()).await?;
            if !s.redis {
                return Err(CoreError::invalid(
                    "greylisting needs rspamd's Redis: run the installer again with --mail",
                ));
            }
        }
        sqlx::query(
            "UPDATE mail_spam_settings SET enabled = $1, action = $2, junk_score = $3, reject = $4,
                    reject_score = $5, greylist = $6, updated_at = now() WHERE id",
        )
        .bind(new.enabled)
        .bind(new.action.as_str())
        .bind(new.junk_score)
        .bind(new.reject)
        .bind(new.reject_score)
        .bind(new.greylist)
        .execute(&mut *tx)
        .await?;
        apply(core, &mut tx).await?;
        tx.commit().await?;
        Ok(())
    }
    .await;
    log.finish(core, actor, result).await?;
    server(core).await
}

// --- Domains and mailboxes ---

/// Whose override a row is.
#[derive(Clone, Copy)]
enum Scope {
    Domain,
    Mailbox,
}

async fn own_of(conn: &mut PgConnection, scope: Scope, id: i64) -> CoreResult<SpamOverride> {
    let sql = match scope {
        Scope::Domain => {
            "SELECT domain_id, mailbox_id, enabled, action, junk_score, reject, reject_score, allow,
                    deny FROM mail_spam_policies WHERE domain_id = $1"
        }
        Scope::Mailbox => {
            "SELECT domain_id, mailbox_id, enabled, action, junk_score, reject, reject_score, allow,
                    deny FROM mail_spam_policies WHERE mailbox_id = $1"
        }
    };
    Ok(sqlx::query_as::<_, PolicyRow>(sql)
        .bind(id)
        .fetch_optional(conn)
        .await?
        .map(PolicyRow::into_override)
        .unwrap_or_default())
}

/// Stores `o` for the domain or mailbox; an empty one is removed (everything inherited).
async fn store(conn: &mut PgConnection, scope: Scope, id: i64, o: &SpamOverride) -> CoreResult<()> {
    let (delete, insert) = match scope {
        Scope::Domain => (
            "DELETE FROM mail_spam_policies WHERE domain_id = $1",
            "INSERT INTO mail_spam_policies (domain_id, enabled, action, junk_score, reject,
                                             reject_score, allow, deny)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        ),
        Scope::Mailbox => (
            "DELETE FROM mail_spam_policies WHERE mailbox_id = $1",
            "INSERT INTO mail_spam_policies (mailbox_id, enabled, action, junk_score, reject,
                                             reject_score, allow, deny)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        ),
    };
    sqlx::query(delete).bind(id).execute(&mut *conn).await?;
    if o.is_empty() {
        return Ok(());
    }
    sqlx::query(insert)
        .bind(id)
        .bind(o.enabled)
        .bind(o.action.map(SpamAction::as_str))
        .bind(o.junk_score)
        .bind(o.reject)
        .bind(o.reject_score)
        .bind(&o.allow)
        .bind(&o.deny)
        .execute(conn)
        .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct DomainRef {
    domain_id: i64,
    subscription_id: i64,
    name: String,
}

async fn domain_ref(conn: &mut PgConnection, domain_id: i64) -> CoreResult<DomainRef> {
    sqlx::query_as::<_, DomainRef>(
        "SELECT d.id AS domain_id, d.subscription_id, d.name FROM mail_domains md
         JOIN domains d ON d.id = md.domain_id WHERE md.domain_id = $1",
    )
    .bind(domain_id)
    .fetch_optional(conn)
    .await?
    .ok_or_else(|| CoreError::conflict("mail is not enabled for this domain"))
}

/// A domain's spam settings with its counters.
pub async fn domain(core: &Core, domain_id: i64) -> CoreResult<DomainSpam> {
    let mut conn = core.db.acquire().await?;
    let d = domain_ref(&mut conn, domain_id).await?;
    let server = load_defaults(&mut conn).await?;
    let own = own_of(&mut conn, Scope::Domain, domain_id).await?;
    drop(conn);
    let (day, week) = if core.mail.spam {
        let s = status(core, vec![d.name.clone()]).await?;
        (
            Some(s.day.domains.get(&d.name).cloned().unwrap_or_default()),
            Some(s.week.domains.get(&d.name).cloned().unwrap_or_default()),
        )
    } else {
        (None, None)
    };
    Ok(DomainSpam {
        effective: host::effective(&server, Some(&own), None),
        domain_id: d.domain_id,
        subscription_id: d.subscription_id,
        domain: d.name,
        own,
        day,
        week,
    })
}

/// Changes a domain's own settings.
pub async fn set_domain(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
    ch: SpamChanges,
) -> CoreResult<DomainSpam> {
    access::domain(core, actor, domain_id).await?;
    let mut log = Entry::new("mail_spam.domain");
    log.set_target("domain", domain_id);
    log_changes(&mut log, &ch);
    let result = async {
        if ch.is_empty() {
            return Err(CoreError::invalid("nothing to change"));
        }
        let mut tx = core.db.begin().await?;
        let t = lock_target(&mut tx, domain_id).await?;
        log.label(&t.name);
        log.set_subscription(t.subscription_id);
        t.require_mail()?;
        let own = merge(own_of(&mut tx, Scope::Domain, domain_id).await?, ch)?;
        store(&mut tx, Scope::Domain, domain_id, &own).await?;
        apply(core, &mut tx).await?;
        tx.commit().await?;
        Ok(())
    }
    .await;
    log.finish(core, actor, result).await?;
    domain(core, domain_id).await
}

/// A mailbox's spam settings.
pub async fn mailbox(core: &Core, mailbox_id: i64) -> CoreResult<MailboxSpam> {
    let mut conn = core.db.acquire().await?;
    let (domain_id, address): (i64, String) = sqlx::query_as(
        "SELECT m.domain_id, m.local_part || '@' || d.name FROM mailboxes m
         JOIN domains d ON d.id = m.domain_id WHERE m.id = $1",
    )
    .bind(mailbox_id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| CoreError::not_found("mailbox"))?;
    let server = load_defaults(&mut conn).await?;
    let dom = own_of(&mut conn, Scope::Domain, domain_id).await?;
    let own = own_of(&mut conn, Scope::Mailbox, mailbox_id).await?;
    Ok(MailboxSpam {
        effective: host::effective(&server, Some(&dom), Some(&own)),
        mailbox_id,
        domain_id,
        address,
        own,
    })
}

/// Changes a mailbox's own settings (also used by the Plesk import).
pub async fn set_mailbox(
    core: &Core,
    actor: &Actor,
    mailbox_id: i64,
    ch: SpamChanges,
) -> CoreResult<MailboxSpam> {
    access::mailbox(core, actor, mailbox_id).await?;
    let mut log = Entry::new("mail_spam.mailbox");
    log.set_target("mailbox", mailbox_id);
    log_changes(&mut log, &ch);
    let result = async {
        if ch.is_empty() {
            return Err(CoreError::invalid("nothing to change"));
        }
        let mut tx = core.db.begin().await?;
        let (domain_id, local): (i64, String) =
            sqlx::query_as("SELECT domain_id, local_part FROM mailboxes WHERE id = $1")
                .bind(mailbox_id)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| CoreError::not_found("mailbox"))?;
        let t = lock_target(&mut tx, domain_id).await?;
        log.label(format!("{local}@{}", t.name));
        log.set_subscription(t.subscription_id);
        let own = merge(own_of(&mut tx, Scope::Mailbox, mailbox_id).await?, ch)?;
        store(&mut tx, Scope::Mailbox, mailbox_id, &own).await?;
        apply(core, &mut tx).await?;
        tx.commit().await?;
        Ok(())
    }
    .await;
    log.finish(core, actor, result).await?;
    mailbox(core, mailbox_id).await
}

/// The spam settings of a subscription's mail domains and mailboxes, with the domains' counters.
pub async fn subscription(core: &Core, subscription_id: i64) -> CoreResult<SubscriptionSpam> {
    let mut conn = core.db.acquire().await?;
    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM subscriptions WHERE id = $1)")
            .bind(subscription_id)
            .fetch_one(&mut *conn)
            .await?;
    if !exists {
        return Err(CoreError::not_found("subscription"));
    }
    let server = load_defaults(&mut conn).await?;
    let (dom_over, mb_over) = load_overrides(&mut conn).await?;
    let domains: Vec<(i64, String)> = sqlx::query_as(
        "SELECT d.id, d.name FROM mail_domains md JOIN domains d ON d.id = md.domain_id
         WHERE d.subscription_id = $1 ORDER BY d.kind <> 'main', d.name",
    )
    .bind(subscription_id)
    .fetch_all(&mut *conn)
    .await?;
    let mailboxes: Vec<(i64, i64, String)> = sqlx::query_as(
        "SELECT m.id, m.domain_id, m.local_part || '@' || d.name FROM mailboxes m
         JOIN domains d ON d.id = m.domain_id WHERE d.subscription_id = $1
         ORDER BY d.name, m.local_part",
    )
    .bind(subscription_id)
    .fetch_all(&mut *conn)
    .await?;
    drop(conn);
    let names: Vec<String> = domains.iter().map(|(_, n)| n.clone()).collect();
    let counters = if core.mail.spam && !names.is_empty() {
        Some(status(core, names).await?)
    } else {
        None
    };
    let empty = SpamOverride::default();
    Ok(SubscriptionSpam {
        subscription_id,
        installed: core.mail.spam,
        domains: domains
            .iter()
            .map(|(id, name)| {
                let own = dom_over.get(id).cloned().unwrap_or_default();
                let pick = |w: &Window| w.domains.get(name).cloned().unwrap_or_default();
                DomainSpam {
                    domain_id: *id,
                    subscription_id,
                    domain: name.clone(),
                    effective: host::effective(&server, Some(&own), None),
                    own,
                    day: counters.as_ref().map(|s| pick(&s.day)),
                    week: counters.as_ref().map(|s| pick(&s.week)),
                }
            })
            .collect(),
        mailboxes: mailboxes
            .into_iter()
            .map(|(id, domain_id, address)| {
                let own = mb_over.get(&id).cloned().unwrap_or_default();
                MailboxSpam {
                    effective: host::effective(
                        &server,
                        Some(dom_over.get(&domain_id).unwrap_or(&empty)),
                        Some(&own),
                    ),
                    mailbox_id: id,
                    domain_id,
                    address,
                    own,
                }
            })
            .collect(),
        server,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_merge_and_inherit_again() {
        let own = SpamOverride {
            junk_score: Some(7.0),
            allow: vec!["a.test".into()],
            ..Default::default()
        };
        let ch: SpamChanges =
            serde_json::from_str(r#"{"junk_score": null, "reject": false, "deny": ["*@Bad.test", "x@y.test, x@y.test"]}"#)
                .unwrap();
        let o = merge(own, ch).unwrap();
        assert_eq!(o.junk_score, None);
        assert_eq!(o.reject, Some(false));
        assert_eq!(o.allow, vec!["a.test".to_string()]);
        assert_eq!(o.deny, vec!["bad.test".to_string(), "x@y.test".to_string()]);
        let bad: SpamChanges = serde_json::from_str(r#"{"junk_score": 0}"#).unwrap();
        assert!(merge(SpamOverride::default(), bad).is_err());
        let bad: SpamChanges = serde_json::from_str(r#"{"allow": ["not an address"]}"#).unwrap();
        assert!(merge(SpamOverride::default(), bad).is_err());
        assert!(serde_json::from_str::<SpamChanges>(r#"{"what": 1}"#).is_err());
        assert!(SpamChanges::default().is_empty());
    }

    #[test]
    fn scores_are_bounded_and_rounded() {
        assert_eq!(score("x", 6.123).unwrap(), 6.12);
        assert!(score("x", 0.1).is_err());
        assert!(score("x", 1000.0).is_err());
        assert!(score("x", f64::INFINITY).is_err());
        assert_eq!(sender_list(&["a.test b.test".into()]).unwrap().len(), 2);
        assert!(sender_list(&vec!["a.test".to_string(); 1]).is_ok());
        let many: Vec<String> = (0..201).map(|i| format!("d{i}.test")).collect();
        assert!(sender_list(&many).is_err());
    }
}
