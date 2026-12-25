//! One-click webmail: opens Roundcube already logged in as one mailbox, without the mailbox's
//! password (like Plesk's webmail button and the panel's phpMyAdmin link).
//!
//! **A click** ([`open`]) stores a random single-use token (only its SHA-256) bound to the
//! mailbox, to its `webmail.<domain>` host and, when made in the web UI, to the panel client's
//! address, valid for [`TOKEN_SECONDS`]. The browser opens `https://webmail.<domain>/?_metrial_sso=<token>`.
//! Roundcube's `metrial_sso` plugin (installed by `scripts/webmail-setup.sh`) redeems it
//! ([`redeem`]) at the panel's loopback-only endpoint `POST /internal/webmail/redeem` with the
//! secret only Roundcube's pool can read, gets the address back and logs in through Dovecot's
//! master user (`<address>*metrial-webmail`, allowed from loopback only, password readable by
//! root and Roundcube's pool user only). Roundcube's session belongs to the mailbox (its own
//! identity) and ends with a normal logout. Logged as `mail.webmail_sso`.

use std::net::IpAddr;
use std::path::PathBuf;

use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use sha2::{Digest, Sha256};

use super::MAIL_KINDS;
use crate::core::{Actor, Core, CoreError, CoreResult, access, actions::Entry};
use crate::hosting::webmail_host;

/// A login link works this long.
pub const TOKEN_SECONDS: i64 = 60;
/// Minimum length of the shared secret (the installer writes 64 hex characters).
const MIN_SECRET_LEN: usize = 32;
/// The query parameter Roundcube's plugin reads.
pub const QUERY_PARAM: &str = "_metrial_sso";

/// The file with the secret Roundcube's plugin sends when redeeming
/// (`METRIAL_WEBMAIL_SSO_SECRET_FILE`, written by `webmail-setup.sh`).
pub fn secret_file() -> PathBuf {
    std::env::var("METRIAL_WEBMAIL_SSO_SECRET_FILE")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/etc/metrial/webmail-sso.secret".into())
        .into()
}

fn secret_ready(file: &std::path::Path) -> bool {
    std::fs::read_to_string(file).is_ok_and(|s| s.trim().len() >= MIN_SECRET_LEN)
}

/// The link the browser opens.
#[derive(Debug, Serialize)]
pub struct WebmailLink {
    pub address: String,
    /// `https://webmail.<domain>/?_metrial_sso=<token>` (`http://` without a covering certificate).
    pub url: String,
    pub expires_at: DateTime<Utc>,
}

/// What Roundcube's plugin gets for a valid token.
#[derive(Debug, Serialize, PartialEq)]
pub struct Redeemed {
    /// The mailbox to log in as.
    pub address: String,
}

fn hash(token: &str) -> String {
    let d = Sha256::digest(token.as_bytes());
    d.iter().map(|b| format!("{b:02x}")).collect()
}

fn random_token() -> CoreResult<String> {
    let mut buf = [0u8; 32];
    getrandom::fill(&mut buf).map_err(|e| CoreError::Internal(e.to_string()))?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

/// 64 lowercase hex characters; anything else is not a token.
fn well_formed(token: &str) -> bool {
    token.len() == 64
        && token
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Whether Roundcube's visitor may use a link made by panel client `bound` (`None`: made on the
/// CLI/MCP, not bound). IPv4: the same address; IPv6: the same /64 (privacy addresses rotate
/// inside it). IPv4-mapped IPv6 addresses count as IPv4.
pub fn same_client(bound: Option<IpAddr>, visitor: Option<IpAddr>) -> bool {
    let Some(bound) = bound else { return true };
    let Some(visitor) = visitor else { return false };
    let canon = |ip: IpAddr| match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(ip, IpAddr::V4),
        v4 => v4,
    };
    match (canon(bound), canon(visitor)) {
        (IpAddr::V4(a), IpAddr::V4(b)) => a == b,
        (IpAddr::V6(a), IpAddr::V6(b)) => a.segments()[..4] == b.segments()[..4],
        _ => false,
    }
}

#[derive(sqlx::FromRow)]
struct Target {
    address: String,
    domain: String,
    subscription_id: i64,
    mail_enabled: bool,
    active: bool,
    remote: bool,
    own_site: bool,
}

async fn target(core: &Core, mailbox_id: i64) -> CoreResult<Target> {
    sqlx::query_as::<_, Target>(
        "SELECT m.local_part || '@' || d.name AS address, d.name AS domain, d.subscription_id,
                COALESCE(md.enabled AND d.kind = ANY($2), false) AS mail_enabled,
                s.status = 'active' AS active,
                EXISTS (SELECT 1 FROM mail_remote_domains r WHERE r.name = d.name
                        AND r.state <> 'local') AS remote,
                EXISTS (SELECT 1 FROM domains w WHERE w.name = 'webmail.' || d.name) AS own_site
         FROM mailboxes m JOIN domains d ON d.id = m.domain_id
         JOIN subscriptions s ON s.id = d.subscription_id
         LEFT JOIN mail_domains md ON md.domain_id = d.id
         WHERE m.id = $1",
    )
    .bind(mailbox_id)
    .bind(MAIL_KINDS.map(String::from).to_vec())
    .fetch_optional(&core.db)
    .await?
    .ok_or_else(|| CoreError::not_found("mailbox"))
}

/// Why a mailbox cannot be opened in webmail right now; `None` when it can.
fn refusal(core: &Core, t: &Target, secret_ok: bool) -> Option<&'static str> {
    if !core.hosting.webmail {
        Some("webmail is not set up on this server")
    } else if !secret_ok {
        Some(
            "webmail single sign-on is not set up on this server; run the installer again with --mail",
        )
    } else if !t.mail_enabled {
        Some("mail is not enabled for this domain")
    } else if !t.active {
        Some("the subscription is suspended")
    } else if t.remote {
        Some("this domain's mail is still on the old server")
    } else if t.own_site {
        Some("webmail.<domain> is a site of its own here, not the webmail")
    } else {
        None
    }
}

/// Opens one mailbox in webmail: a single-use login link. Admins may open any mailbox, a
/// customer only their own subscriptions' mailboxes. `bind_ip` is the panel client's address
/// (web UI); CLI and MCP links pass `None`. Logged as `mail.webmail_sso` (never the token).
pub async fn open(
    core: &Core,
    actor: &Actor,
    mailbox_id: i64,
    bind_ip: Option<IpAddr>,
) -> CoreResult<WebmailLink> {
    access::mailbox(core, actor, mailbox_id).await?;
    let mut log = Entry::new("mail.webmail_sso");
    log.set_target("mailbox", mailbox_id);
    let result = open_inner(core, &mut log, mailbox_id, bind_ip).await;
    log.finish(core, actor, result).await
}

async fn open_inner(
    core: &Core,
    log: &mut Entry,
    mailbox_id: i64,
    bind_ip: Option<IpAddr>,
) -> CoreResult<WebmailLink> {
    let t = target(core, mailbox_id).await?;
    log.label(&t.address);
    log.set_subscription(t.subscription_id);
    log.detail("ip_bound", bind_ip.is_some());
    let file = secret_file();
    let secret_ok = tokio::task::spawn_blocking(move || secret_ready(&file))
        .await
        .unwrap_or(false);
    if let Some(why) = refusal(core, &t, secret_ok) {
        return Err(CoreError::conflict(why));
    }
    let webmail = {
        let mut conn = core.db.acquire().await?;
        let certs = super::certificates(&mut conn).await?;
        super::webmail::address(core, &certs, &t.domain)
            .ok_or_else(|| CoreError::conflict("webmail is not set up on this server"))?
    };
    let now = Utc::now();
    let expires_at = now + Duration::seconds(TOKEN_SECONDS);
    sqlx::query("DELETE FROM webmail_sso_tokens WHERE expires_at < $1")
        .bind(now)
        .execute(&core.db)
        .await?;
    let token = random_token()?;
    sqlx::query(
        "INSERT INTO webmail_sso_tokens (token_hash, mailbox_id, host, client_ip, expires_at)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(hash(&token))
    .bind(mailbox_id)
    .bind(&webmail.host)
    .bind(bind_ip.map(|ip| ip.to_string()))
    .bind(expires_at)
    .execute(&core.db)
    .await?;
    Ok(WebmailLink {
        address: t.address,
        url: format!("{}/?{QUERY_PARAM}={token}", webmail.url),
        expires_at,
    })
}

/// Exchanges a token for the mailbox address, once. `host` is the host Roundcube was opened on,
/// `visitor` the browser's address as Roundcube sees it. Every failure (malformed, unknown,
/// used, expired, other host, other client, mailbox no longer usable) is the same `NotFound`,
/// and the token is spent either way.
pub async fn redeem(
    core: &Core,
    token: &str,
    host: &str,
    visitor: Option<IpAddr>,
) -> CoreResult<Redeemed> {
    let none = || CoreError::not_found("token");
    if !well_formed(token) {
        return Err(none());
    }
    // Deleting first makes the token single use even when two requests race.
    let row: Option<(i64, String, Option<String>, DateTime<Utc>)> = sqlx::query_as(
        "DELETE FROM webmail_sso_tokens WHERE token_hash = $1
         RETURNING mailbox_id, host, client_ip, expires_at",
    )
    .bind(hash(token))
    .fetch_optional(&core.db)
    .await?;
    let (mailbox_id, bound_host, bound_ip, expires_at) = row.ok_or_else(none)?;
    if expires_at < Utc::now() {
        return Err(none());
    }
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    let host = host.rsplit_once(':').map_or(host.as_str(), |(h, port)| {
        if port.bytes().all(|b| b.is_ascii_digit()) {
            h
        } else {
            host.as_str()
        }
    });
    if host != bound_host {
        return Err(none());
    }
    let bound_ip = match bound_ip {
        Some(s) => Some(s.parse::<IpAddr>().map_err(|_| none())?),
        None => None,
    };
    if !same_client(bound_ip, visitor) {
        return Err(none());
    }
    let t = target(core, mailbox_id).await.map_err(|_| none())?;
    if refusal(core, &t, true).is_some() || webmail_host(&t.domain) != bound_host {
        return Err(none());
    }
    Ok(Redeemed { address: t.address })
}

/// Whether a request to the redeem endpoint may be answered at all: straight from this machine
/// (no forwarding headers) with Roundcube's secret. Same rules as the database UIs' endpoints.
pub fn may_redeem(from_loopback: bool, forwarded: bool, given: Option<&str>) -> bool {
    crate::core::databases::adminer::may_redeem(from_loopback, forwarded, given, &secret_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_64_hex() {
        let t = random_token().unwrap();
        assert!(well_formed(&t));
        assert_ne!(t, random_token().unwrap());
        assert!(!well_formed(&t[..63]));
        assert!(!well_formed(&t.to_uppercase()));
        assert!(!well_formed("../../etc/passwd"));
        assert_eq!(hash(&t).len(), 64);
        assert_ne!(hash(&t), t);
    }

    #[test]
    fn client_binding() {
        let ip = |s: &str| Some(s.parse::<IpAddr>().unwrap());
        // CLI/MCP links are not bound.
        assert!(same_client(None, None));
        assert!(same_client(None, ip("203.0.113.9")));
        // A bound link needs the visitor's address.
        assert!(!same_client(ip("203.0.113.9"), None));
        assert!(same_client(ip("203.0.113.9"), ip("203.0.113.9")));
        assert!(!same_client(ip("203.0.113.9"), ip("203.0.113.10")));
        assert!(same_client(ip("203.0.113.9"), ip("::ffff:203.0.113.9")));
        assert!(same_client(
            ip("2001:db8:1:2::5"),
            ip("2001:db8:1:2:abcd::1")
        ));
        assert!(!same_client(ip("2001:db8:1:2::5"), ip("2001:db8:1:3::5")));
        assert!(!same_client(ip("2001:db8:1:2::5"), ip("203.0.113.9")));
    }
}
