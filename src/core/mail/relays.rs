//! Outbound relays (smarthosts): what leaves through another SMTP server with a SASL login
//! (recipient domains, sending domains, or everything else). The login's password is stored
//! encrypted and never returned. See `docs/mail.md` › Outbound relays; rendering in
//! `hosting::mail::relay`.

use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;

use super::{apply, lock_mail};
use crate::core::{Actor, Core, CoreError, CoreResult, access, actions::Entry, as_id, crypto};
use crate::hosting::{
    mail::{
        relay::{RelayState, RelayTls, nexthop},
        remote::{RelayLogin, valid_host, valid_relay_password, valid_relay_user},
    },
    valid_domain,
};

/// Most domains in one rule list.
const MAX_DOMAINS: usize = 500;

#[derive(Debug, Clone, Serialize)]
pub struct MailRelay {
    pub id: i64,
    pub name: String,
    pub host: String,
    pub port: i32,
    /// `encrypt` (STARTTLS required), `tls` (465), `may` or `none`.
    pub tls: String,
    pub username: String,
    pub has_password: bool,
    /// Mail to these domains leaves through the relay.
    pub recipient_domains: Vec<String>,
    /// Mail from these domains leaves through the relay.
    pub sender_domains: Vec<String>,
    /// Everything else leaves through the relay.
    pub is_default: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// One rule as stored: `recipient`, `sender` or `default` (no domain).
#[derive(Debug, Clone, Serialize, PartialEq, Eq, sqlx::FromRow)]
pub struct RelayRule {
    pub kind: String,
    pub domain: String,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    name: String,
    host: String,
    port: i32,
    tls: String,
    username: String,
    has_password: bool,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

macro_rules! select {
    ($tail:literal) => {
        concat!(
            "SELECT id, name, host, port, tls, username, password <> '' AS has_password,
                    created_at, updated_at FROM mail_relays ",
            $tail
        )
    };
}

/// A new relay; unset values take the defaults (587, STARTTLS required, no rules).
#[derive(Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewMailRelay {
    pub name: String,
    pub host: String,
    pub port: Option<u16>,
    pub tls: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
    #[serde(default)]
    pub recipient_domains: Vec<String>,
    #[serde(default)]
    pub sender_domains: Vec<String>,
    #[serde(default)]
    pub is_default: bool,
}

/// Changes; `None` keeps a value. An empty `username` removes the login, an empty `password`
/// keeps the stored one. A domain list replaces the old one.
#[derive(Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MailRelayChanges {
    pub name: Option<String>,
    pub host: Option<String>,
    pub port: Option<u16>,
    pub tls: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
    pub recipient_domains: Option<Vec<String>>,
    pub sender_domains: Option<Vec<String>>,
    pub is_default: Option<bool>,
}

macro_rules! redacted_debug {
    ($t:ty) => {
        impl std::fmt::Debug for $t {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_struct(stringify!($t))
                    .field("name", &self.name)
                    .field("host", &self.host)
                    .finish_non_exhaustive()
            }
        }
    };
}
redacted_debug!(NewMailRelay);
redacted_debug!(MailRelayChanges);

async fn rules_of(conn: &mut PgConnection, id: i64) -> CoreResult<Vec<RelayRule>> {
    Ok(sqlx::query_as(
        "SELECT kind, domain FROM mail_relay_rules WHERE relay_id = $1 ORDER BY kind, domain",
    )
    .bind(id)
    .fetch_all(conn)
    .await?)
}

fn view(r: Row, rules: Vec<RelayRule>) -> MailRelay {
    let pick = |kind: &str| -> Vec<String> {
        rules
            .iter()
            .filter(|x| x.kind == kind)
            .map(|x| x.domain.clone())
            .collect()
    };
    MailRelay {
        recipient_domains: pick("recipient"),
        sender_domains: pick("sender"),
        is_default: rules.iter().any(|x| x.kind == "default"),
        id: r.id,
        name: r.name,
        host: r.host,
        port: r.port,
        tls: r.tls,
        username: r.username,
        has_password: r.has_password,
        created_at: r.created_at,
        updated_at: r.updated_at,
    }
}

pub async fn list_relays(core: &Core) -> CoreResult<Vec<MailRelay>> {
    let mut conn = core.db.acquire().await?;
    let rows: Vec<Row> = sqlx::query_as(select!("ORDER BY name"))
        .fetch_all(&mut *conn)
        .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let rules = rules_of(&mut conn, r.id).await?;
        out.push(view(r, rules));
    }
    Ok(out)
}

/// A relay by id or name.
pub async fn find_relay(core: &Core, key: &str) -> CoreResult<MailRelay> {
    let mut conn = core.db.acquire().await?;
    let row: Option<Row> = match as_id(key) {
        Some(id) => {
            sqlx::query_as(select!("WHERE id = $1"))
                .bind(id)
                .fetch_optional(&mut *conn)
                .await?
        }
        None => {
            sqlx::query_as(select!("WHERE name = $1"))
                .bind(key.trim())
                .fetch_optional(&mut *conn)
                .await?
        }
    };
    let row = row.ok_or_else(|| CoreError::not_found("mail relay"))?;
    let rules = rules_of(&mut conn, row.id).await?;
    Ok(view(row, rules))
}

/// Validated values of a relay.
struct Values {
    name: String,
    host: String,
    port: i32,
    tls: String,
    username: String,
    /// Encrypted (or empty).
    password: String,
    recipients: Vec<String>,
    senders: Vec<String>,
    default: bool,
}

fn valid_name(name: &str) -> CoreResult<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
        return Err(CoreError::invalid("invalid relay name"));
    }
    Ok(name.to_string())
}

fn tls(v: &str) -> CoreResult<String> {
    RelayTls::parse(v.trim())
        .map(|t| t.as_str().to_string())
        .ok_or_else(|| CoreError::invalid("tls: encrypt, tls, may or none"))
}

fn port(p: u16) -> CoreResult<i32> {
    if p == 0 {
        return Err(CoreError::invalid("port: invalid port"));
    }
    Ok(i32::from(p))
}

/// Lowercased, trimmed (a trailing dot dropped), sorted and without duplicates; each a valid name.
pub(crate) fn domains(field: &str, list: Vec<String>) -> CoreResult<Vec<String>> {
    let mut out = BTreeSet::new();
    for d in list {
        let d = d.trim().trim_end_matches('.').to_lowercase();
        if d.is_empty() {
            continue;
        }
        if !valid_domain(&d) {
            return Err(CoreError::invalid(format!("{field}: invalid domain {d:?}")));
        }
        out.insert(d);
    }
    if out.len() > MAX_DOMAINS {
        return Err(CoreError::invalid(format!(
            "{field}: at most {MAX_DOMAINS} domains"
        )));
    }
    Ok(out.into_iter().collect())
}

fn seal(p: &str) -> CoreResult<String> {
    if !valid_relay_password(p) {
        return Err(CoreError::invalid(
            "password: 1-256 printable characters without spaces",
        ));
    }
    crypto::encrypt(p)
}

impl Values {
    fn check(&self) -> CoreResult<()> {
        if !valid_host(&self.host) {
            return Err(CoreError::invalid("host: a host name or an IP address"));
        }
        if !self.username.is_empty() && !valid_relay_user(&self.username) {
            return Err(CoreError::invalid("username: invalid login name"));
        }
        if !self.username.is_empty() && self.password.is_empty() {
            return Err(CoreError::invalid("password: required with a login"));
        }
        let tls = RelayTls::parse(&self.tls).unwrap_or(RelayTls::Encrypt);
        if !self.username.is_empty() && !tls.allows_login() {
            return Err(CoreError::invalid(
                "tls: a login is only sent over TLS (encrypt or tls)",
            ));
        }
        Ok(())
    }

    /// Other relays and the sources must not use the same next hop (their TLS and login lines
    /// share one key), and a domain has one rule of a kind.
    async fn check_conflicts(&self, conn: &mut PgConnection, id: i64) -> CoreResult<()> {
        let hop = nexthop(&self.host, u16::try_from(self.port).unwrap_or(0));
        let others: Vec<(String, i32)> =
            sqlx::query_as("SELECT host, port FROM mail_relays WHERE id <> $1")
                .bind(id)
                .fetch_all(&mut *conn)
                .await?;
        let sources: Vec<(String, i32)> =
            sqlx::query_as("SELECT host, relay_port FROM mail_sources")
                .fetch_all(&mut *conn)
                .await?;
        for (h, p) in others {
            if nexthop(&h, u16::try_from(p).unwrap_or(0)) == hop {
                return Err(CoreError::conflict(format!(
                    "another relay already sends through {hop}"
                )));
            }
        }
        for (h, p) in sources {
            if nexthop(&h, u16::try_from(p).unwrap_or(0)) == hop {
                return Err(CoreError::conflict(format!(
                    "a mail source relays through {hop}; use that source's relay login"
                )));
            }
        }
        let rules: Vec<(String, String)> =
            sqlx::query_as("SELECT kind, domain FROM mail_relay_rules WHERE relay_id <> $1")
                .bind(id)
                .fetch_all(&mut *conn)
                .await?;
        for (kind, domain) in rules {
            let taken = match kind.as_str() {
                "recipient" => self.recipients.contains(&domain),
                "sender" => self.senders.contains(&domain),
                _ => self.default,
            };
            if taken {
                return Err(CoreError::conflict(if kind == "default" {
                    "another relay is already the default".to_string()
                } else {
                    format!("another relay already has a {kind} rule for {domain}")
                }));
            }
        }
        Ok(())
    }
}

async fn save_rules(conn: &mut PgConnection, id: i64, v: &Values) -> CoreResult<()> {
    sqlx::query("DELETE FROM mail_relay_rules WHERE relay_id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    let rules = v
        .recipients
        .iter()
        .map(|d| ("recipient", d.as_str()))
        .chain(v.senders.iter().map(|d| ("sender", d.as_str())))
        .chain(v.default.then_some(("default", "")));
    for (kind, domain) in rules {
        sqlx::query("INSERT INTO mail_relay_rules (relay_id, kind, domain) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(kind)
            .bind(domain)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

fn log_values(log: &mut Entry, v: &Values) {
    log.detail("host", &v.host);
    log.detail("port", v.port);
    log.detail("tls", &v.tls);
    log.detail("recipient_domains", v.recipients.len());
    log.detail("sender_domains", v.senders.len());
    log.detail("is_default", v.default);
}

pub async fn create_relay(
    core: &Core,
    actor: &Actor,
    input: NewMailRelay,
) -> CoreResult<MailRelay> {
    access::require_admin(actor)?;
    let mut log = Entry::new("mail_relay.create");
    let result = async {
        let name = valid_name(&input.name)?;
        log.label(&name);
        let v = Values {
            name,
            host: input.host.trim().trim_end_matches('.').to_lowercase(),
            port: port(input.port.unwrap_or(587))?,
            tls: tls(input.tls.as_deref().unwrap_or("encrypt"))?,
            username: input.username.unwrap_or_default().trim().to_string(),
            password: match input.password.as_deref() {
                Some(p) if !p.is_empty() => seal(p)?,
                _ => String::new(),
            },
            recipients: domains("recipient_domains", input.recipient_domains)?,
            senders: domains("sender_domains", input.sender_domains)?,
            default: input.is_default,
        };
        v.check()?;
        log_values(&mut log, &v);
        let mut tx = core.db.begin().await?;
        lock_mail(&mut tx).await?;
        v.check_conflicts(&mut tx, 0).await?;
        let taken: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mail_relays WHERE name = $1)")
                .bind(&v.name)
                .fetch_one(&mut *tx)
                .await?;
        if taken {
            return Err(CoreError::conflict("a relay with this name exists"));
        }
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO mail_relays (name, host, port, tls, username, password)
             VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
        )
        .bind(&v.name)
        .bind(&v.host)
        .bind(v.port)
        .bind(&v.tls)
        .bind(&v.username)
        .bind(&v.password)
        .fetch_one(&mut *tx)
        .await?;
        log.set_target("mail_relay", id);
        save_rules(&mut tx, id, &v).await?;
        apply(core, &mut tx).await?;
        tx.commit().await?;
        find_relay(core, &id.to_string()).await
    }
    .await;
    log.finish(core, actor, result).await
}

pub async fn update_relay(
    core: &Core,
    actor: &Actor,
    id: i64,
    input: MailRelayChanges,
) -> CoreResult<MailRelay> {
    access::require_admin(actor)?;
    let mut log = Entry::new("mail_relay.update");
    log.set_target("mail_relay", id);
    log.detail(
        "password_changed",
        input.password.as_deref().is_some_and(|p| !p.is_empty()),
    );
    let result = async {
        let cur = find_relay(core, &id.to_string()).await?;
        log.label(&cur.name);
        let stored: String = sqlx::query_scalar("SELECT password FROM mail_relays WHERE id = $1")
            .bind(id)
            .fetch_one(&core.db)
            .await?;
        let username = input
            .username
            .map(|u| u.trim().to_string())
            .unwrap_or(cur.username.clone());
        let v = Values {
            name: match &input.name {
                Some(n) => valid_name(n)?,
                None => cur.name.clone(),
            },
            host: input
                .host
                .map(|h| h.trim().trim_end_matches('.').to_lowercase())
                .unwrap_or(cur.host.clone()),
            port: match input.port {
                Some(p) => port(p)?,
                None => cur.port,
            },
            tls: tls(input.tls.as_deref().unwrap_or(&cur.tls))?,
            password: if username.is_empty() {
                String::new()
            } else {
                match input.password.as_deref() {
                    Some(p) if !p.is_empty() => seal(p)?,
                    _ => stored,
                }
            },
            username,
            recipients: match input.recipient_domains {
                Some(l) => domains("recipient_domains", l)?,
                None => cur.recipient_domains.clone(),
            },
            senders: match input.sender_domains {
                Some(l) => domains("sender_domains", l)?,
                None => cur.sender_domains.clone(),
            },
            default: input.is_default.unwrap_or(cur.is_default),
        };
        v.check()?;
        log_values(&mut log, &v);
        let mut tx = core.db.begin().await?;
        lock_mail(&mut tx).await?;
        v.check_conflicts(&mut tx, id).await?;
        let taken: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM mail_relays WHERE name = $1 AND id <> $2)",
        )
        .bind(&v.name)
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if taken {
            return Err(CoreError::conflict("a relay with this name exists"));
        }
        sqlx::query(
            "UPDATE mail_relays SET name = $2, host = $3, port = $4, tls = $5, username = $6,
                 password = $7, updated_at = now() WHERE id = $1",
        )
        .bind(id)
        .bind(&v.name)
        .bind(&v.host)
        .bind(v.port)
        .bind(&v.tls)
        .bind(&v.username)
        .bind(&v.password)
        .execute(&mut *tx)
        .await?;
        save_rules(&mut tx, id, &v).await?;
        apply(core, &mut tx).await?;
        tx.commit().await?;
        find_relay(core, &id.to_string()).await
    }
    .await;
    log.finish(core, actor, result).await
}

pub async fn remove_relay(core: &Core, actor: &Actor, id: i64) -> CoreResult<MailRelay> {
    access::require_admin(actor)?;
    let mut log = Entry::new("mail_relay.remove");
    log.set_target("mail_relay", id);
    let result = async {
        let cur = find_relay(core, &id.to_string()).await?;
        log.label(&cur.name);
        let mut tx = core.db.begin().await?;
        lock_mail(&mut tx).await?;
        sqlx::query("DELETE FROM mail_relays WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        apply(core, &mut tx).await?;
        tx.commit().await?;
        Ok(cur)
    }
    .await;
    log.finish(core, actor, result).await
}

#[derive(sqlx::FromRow)]
struct StateRow {
    id: i64,
    host: String,
    port: i32,
    tls: String,
    username: String,
    password: String,
}

/// The relays as the renderer wants them (passwords decrypted).
pub(super) async fn load(conn: &mut PgConnection) -> CoreResult<Vec<RelayState>> {
    let rows: Vec<StateRow> = sqlx::query_as(
        "SELECT id, host, port, tls, username, password FROM mail_relays ORDER BY id",
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let rules = rules_of(conn, r.id).await?;
        let login = if r.username.is_empty() || r.password.is_empty() {
            None
        } else {
            Some(RelayLogin {
                user: r.username,
                password: crypto::decrypt(&r.password)?,
            })
        };
        out.push(RelayState {
            id: r.id,
            host: r.host,
            port: u16::try_from(r.port).unwrap_or(0),
            tls: RelayTls::parse(&r.tls).unwrap_or(RelayTls::Encrypt),
            login,
            recipients: rules
                .iter()
                .filter(|x| x.kind == "recipient")
                .map(|x| x.domain.clone())
                .collect(),
            senders: rules
                .iter()
                .filter(|x| x.kind == "sender")
                .map(|x| x.domain.clone())
                .collect(),
            default: rules.iter().any(|x| x.kind == "default"),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domain_lists_are_normalised() {
        assert_eq!(
            domains(
                "x",
                vec![
                    " Hotmail.COM. ".into(),
                    "hotmail.com".into(),
                    "".into(),
                    "live.co.uk".into()
                ]
            )
            .unwrap(),
            ["hotmail.com", "live.co.uk"]
        );
        assert!(domains("x", vec!["bad domain".into()]).is_err());
        assert!(domains("x", vec!["a.test\nb".into()]).is_err());
        assert!(domains("x", (0..501).map(|i| format!("d{i}.test")).collect()).is_err());
    }

    #[test]
    fn logins_need_tls() {
        let v = |tls: &str, user: &str, pw: &str| Values {
            name: "x".into(),
            host: "smtp-relay.brevo.com".into(),
            port: 587,
            tls: tls.into(),
            username: user.into(),
            password: pw.into(),
            recipients: vec![],
            senders: vec![],
            default: false,
        };
        assert!(v("encrypt", "u@x.test", "sealed").check().is_ok());
        assert!(v("tls", "u@x.test", "sealed").check().is_ok());
        assert!(v("may", "u@x.test", "sealed").check().is_err());
        assert!(v("encrypt", "u@x.test", "").check().is_err());
        assert!(v("none", "", "").check().is_ok());
        let mut bad = v("encrypt", "", "");
        bad.host = "a b".into();
        assert!(bad.check().is_err());
    }
}
