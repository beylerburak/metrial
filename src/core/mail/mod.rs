//! Email hosting: mail per domain, mailboxes, aliases/forwarders, catch-all, auto-replies and
//! DKIM. The tables are the source of truth; every write re-renders the server files from the
//! whole state inside its transaction ([`apply`]), so a failed render rolls the change back.
//! See `docs/mail.md`.

mod aliases;
mod dns;
mod dns_judge;
mod domains;
mod mailboxes;
pub mod migration;
mod relays;
pub(crate) mod resolver;
pub mod spam;
pub mod system;
mod webmail;
pub mod webmail_sso;

pub use aliases::{NewAlias, create_alias, remove_alias, update_alias};
pub use dns::{MailDnsCheck, MailRecord, MailRecordCheck, SET_MAIL_HOSTNAME, check_dns, records};
pub(crate) use domains::enable_for_import;
pub use domains::{RemoveMailDomain, disable, enable, remove_domain, rotate_dkim, set_catch_all};
pub use mailboxes::{
    AutoReplyInput, ForwardInput, MailboxChanges, MailboxCredentials, NewMailbox, RemoveMailbox,
    SetPassword, create_imported_mailbox, create_mailbox, remove_mailbox, set_imported_password,
    set_password, update_mailbox,
};

pub use relays::{
    MailRelay, MailRelayChanges, NewMailRelay, create_relay, find_relay, list_relays, remove_relay,
    update_relay,
};
pub(crate) use webmail::patch_confs;
pub use webmail::{Webmail, WebmailStatus, certificate_wants_webmail, status as webmail_status};

use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use sqlx::PgConnection;

use super::{Core, CoreError, CoreResult, as_id, blocking};
use crate::hosting::mail::{
    self as host, AliasState, AutoReply, Dkim, DomainState, MailState, MailboxState, TlsSource,
};

/// Domain kinds that can receive mail (aliases and redirects only serve web traffic).
pub(crate) const MAIL_KINDS: [&str; 3] = ["main", "domain", "subdomain"];

/// Client settings for a domain's mailboxes. The user name is the full address.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ClientSetup {
    /// IMAP/POP3/SMTP host: `mail.<domain>` when the panel has a certificate for it, else the
    /// server's mail host name; `null` while the server has no fully qualified mail host name
    /// (Tools & Settings > Mail server).
    pub host: Option<String>,
    pub imap_port: u16,
    pub pop3_port: u16,
    /// SMTP submission with implicit TLS.
    pub smtps_port: u16,
    /// SMTP submission with STARTTLS.
    pub submission_port: u16,
}

impl ClientSetup {
    fn new(host: Option<String>) -> Self {
        Self {
            host,
            imap_port: 993,
            pop3_port: 995,
            smtps_port: 465,
            submission_port: 587,
        }
    }
}

/// Mail settings of a domain that has mail.
#[derive(Debug, Clone, Serialize)]
pub struct MailSettings {
    pub enabled: bool,
    pub catch_all: Vec<String>,
    pub dkim_selector: Option<String>,
    pub mailboxes: i64,
    pub aliases: i64,
    pub client: ClientSetup,
    /// Where the domain's Roundcube answers; `null` when the server has no webmail or mail is
    /// switched off for the domain.
    pub webmail: Option<Webmail>,
    pub created_at: DateTime<Utc>,
}

/// A domain of a subscription and its mail (`null` = mail never switched on).
#[derive(Debug, Clone, Serialize)]
pub struct MailDomain {
    pub domain_id: i64,
    pub subscription_id: i64,
    pub name: String,
    /// Domain kind (`main`, `domain`, `subdomain`, ...).
    pub kind: String,
    /// Whether this kind of domain can have mail.
    pub supported: bool,
    pub mail: Option<MailSettings>,
    /// Set when the domain's mail is (or was) moved from another server: `remote` while it is
    /// still there (logins proxied, mail relayed), `local` after the cutover.
    pub migration: Option<migration::DomainMigration>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct AutoReplyView {
    pub enabled: bool,
    pub subject: String,
    pub body: String,
    pub until: Option<NaiveDate>,
}

/// Forwarding of a mailbox: copies of its incoming mail go to `to`.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ForwardView {
    /// Local or external addresses; empty = no forwarding.
    pub to: Vec<String>,
    /// Also keep a copy in the mailbox (without targets it always delivers there).
    pub keep_copy: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Mailbox {
    pub id: i64,
    pub domain_id: i64,
    pub subscription_id: i64,
    pub domain: String,
    pub local_part: String,
    pub address: String,
    /// 0 = unlimited.
    pub quota_mb: i32,
    /// Bytes stored; `null` before the first message arrived.
    pub used_bytes: Option<u64>,
    pub autoreply: AutoReplyView,
    pub forward: ForwardView,
    /// `metrial` or `plesk`: the folder layout and POP3 ids its clients see (docs/mail.md ›
    /// Client compatibility).
    pub client_layout: String,
    /// CRAM-MD5/DIGEST-MD5 logins can work (the password was set since they are kept).
    pub legacy_auth_ready: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct MailAlias {
    pub id: i64,
    pub domain_id: i64,
    pub subscription_id: i64,
    pub domain: String,
    pub local_part: String,
    pub address: String,
    pub targets: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Everything the subscription's Mail tab shows.
#[derive(Debug, Serialize)]
pub struct MailOverview {
    pub subscription_id: i64,
    /// The subscription is suspended: mail is answered with a temporary failure.
    pub suspended: bool,
    /// The server runs the mail stack (`METRIAL_MAIL=1`); off in dev mode.
    pub server_enabled: bool,
    pub max_mailboxes: i32,
    /// Plan disk in MB (0 = unlimited); mailbox quotas together must fit in it.
    pub disk_mb: i32,
    /// Sum of the mailbox quotas.
    /// Bytes the subscription's mailboxes use (from `maildirsize`).
    pub mail_used_bytes: u64,
    pub domains: Vec<MailDomain>,
    pub mailboxes: Vec<Mailbox>,
    pub aliases: Vec<MailAlias>,
}

#[derive(sqlx::FromRow)]
struct MailboxRow {
    id: i64,
    domain_id: i64,
    subscription_id: i64,
    domain: String,
    local_part: String,
    quota_mb: i32,
    autoreply_enabled: bool,
    autoreply_subject: String,
    autoreply_body: String,
    autoreply_until: Option<NaiveDate>,
    forward_to: Vec<String>,
    forward_keep_copy: bool,
    client_layout: String,
    legacy_auth_ready: bool,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

macro_rules! mailbox_select {
    () => {
        "SELECT m.id, m.domain_id, d.subscription_id, d.name AS domain, m.local_part, m.quota_mb,
                m.autoreply_enabled, m.autoreply_subject, m.autoreply_body, m.autoreply_until,
                m.forward_to, m.forward_keep_copy,
                m.client_layout, m.legacy_hashes <> '' AS legacy_auth_ready,
                m.created_at, m.updated_at
         FROM mailboxes m JOIN domains d ON d.id = m.domain_id"
    };
}

macro_rules! alias_select {
    () => {
        "SELECT a.id, a.domain_id, d.subscription_id, d.name AS domain, a.local_part,
                a.local_part || '@' || d.name AS address, a.targets, a.created_at, a.updated_at
         FROM mail_aliases a JOIN domains d ON d.id = a.domain_id"
    };
}

async fn with_usage(core: &Core, rows: Vec<MailboxRow>) -> CoreResult<Vec<Mailbox>> {
    let priv_host = core.host();
    let keys: Vec<(String, String)> = rows
        .iter()
        .map(|r| (r.domain.clone(), r.local_part.clone()))
        .collect();
    // The helper answers at most `MAX_USAGE_ITEMS` per request.
    let used = blocking("reading mailbox usage failed", move || {
        let mut used = Vec::with_capacity(keys.len());
        for chunk in keys.chunks(crate::privsep::ops::mail::MAX_USAGE_ITEMS) {
            used.extend(priv_host.mail_usage(chunk)?);
        }
        Ok(used)
    })
    .await?;
    Ok(rows
        .into_iter()
        .zip(used)
        .map(|(r, used_bytes)| Mailbox {
            address: format!("{}@{}", r.local_part, r.domain),
            id: r.id,
            domain_id: r.domain_id,
            subscription_id: r.subscription_id,
            domain: r.domain,
            local_part: r.local_part,
            quota_mb: r.quota_mb,
            used_bytes,
            autoreply: AutoReplyView {
                enabled: r.autoreply_enabled,
                subject: r.autoreply_subject,
                body: r.autoreply_body,
                until: r.autoreply_until,
            },
            forward: ForwardView {
                to: r.forward_to,
                keep_copy: r.forward_keep_copy,
            },
            client_layout: r.client_layout,
            legacy_auth_ready: r.legacy_auth_ready,
            created_at: r.created_at,
            updated_at: r.updated_at,
        })
        .collect())
}

/// All mailboxes, or those of one subscription; by domain, then address.
pub async fn list_mailboxes(core: &Core, subscription_id: Option<i64>) -> CoreResult<Vec<Mailbox>> {
    let rows = sqlx::query_as::<_, MailboxRow>(concat!(
        mailbox_select!(),
        " WHERE ($1::BIGINT IS NULL OR d.subscription_id = $1) ORDER BY d.name, m.local_part"
    ))
    .bind(subscription_id)
    .fetch_all(&core.db)
    .await?;
    with_usage(core, rows).await
}

pub async fn get_mailbox(core: &Core, id: i64) -> CoreResult<Mailbox> {
    let row = sqlx::query_as::<_, MailboxRow>(concat!(mailbox_select!(), " WHERE m.id = $1"))
        .bind(id)
        .fetch_optional(&core.db)
        .await?
        .ok_or_else(|| CoreError::not_found("mailbox"))?;
    Ok(with_usage(core, vec![row]).await?.remove(0))
}

/// The aliases of a subscription (or all).
pub async fn list_aliases(core: &Core, subscription_id: Option<i64>) -> CoreResult<Vec<MailAlias>> {
    Ok(sqlx::query_as::<_, MailAlias>(concat!(
        alias_select!(),
        " WHERE ($1::BIGINT IS NULL OR d.subscription_id = $1) ORDER BY d.name, a.local_part"
    ))
    .bind(subscription_id)
    .fetch_all(&core.db)
    .await?)
}

pub async fn get_alias(core: &Core, id: i64) -> CoreResult<MailAlias> {
    sqlx::query_as::<_, MailAlias>(concat!(alias_select!(), " WHERE a.id = $1"))
        .bind(id)
        .fetch_optional(&core.db)
        .await?
        .ok_or_else(|| CoreError::not_found("mail alias"))
}

/// Id of a hosted address (mailbox or alias table) named by `key`: an id or `local@domain`.
async fn resolve_address(core: &Core, key: &str, table: &'static str) -> CoreResult<Option<i64>> {
    if let Some(id) = as_id(key) {
        return Ok(Some(id));
    }
    let Some((local, domain)) = host::validate::split_address(key) else {
        return Err(CoreError::invalid("invalid email address"));
    };
    let sql = match table {
        "mailboxes" => {
            "SELECT t.id FROM mailboxes t JOIN domains d ON d.id = t.domain_id
             WHERE d.name = $1 AND t.local_part = $2"
        }
        _ => {
            "SELECT t.id FROM mail_aliases t JOIN domains d ON d.id = t.domain_id
             WHERE d.name = $1 AND t.local_part = $2"
        }
    };
    Ok(sqlx::query_scalar(sql)
        .bind(domain)
        .bind(local)
        .fetch_optional(&core.db)
        .await?)
}

/// The mailbox named by `key`: an id or an address.
pub async fn resolve_mailbox(core: &Core, key: &str) -> CoreResult<i64> {
    resolve_address(core, key, "mailboxes")
        .await?
        .ok_or_else(|| CoreError::not_found("mailbox"))
}

/// The alias named by `key`: an id or an address.
pub async fn resolve_alias(core: &Core, key: &str) -> CoreResult<i64> {
    resolve_address(core, key, "mail_aliases")
        .await?
        .ok_or_else(|| CoreError::not_found("mail alias"))
}

/// The domain named by `key` (an id or a name): its id.
pub async fn resolve_domain(core: &Core, key: &str) -> CoreResult<i64> {
    if let Some(id) = as_id(key) {
        return Ok(id);
    }
    let name = key.trim().trim_end_matches('.').to_lowercase();
    sqlx::query_scalar("SELECT id FROM domains WHERE name = $1")
        .bind(name)
        .fetch_optional(&core.db)
        .await?
        .ok_or_else(|| CoreError::not_found("domain"))
}

#[derive(sqlx::FromRow)]
struct DomainRow {
    domain_id: i64,
    subscription_id: i64,
    name: String,
    kind: String,
    enabled: Option<bool>,
    catch_all: Option<Vec<String>>,
    dkim_selector: Option<String>,
    mailboxes: i64,
    aliases: i64,
    created_at: Option<DateTime<Utc>>,
    migration_id: Option<i64>,
    migration_state: Option<String>,
    migration_source: Option<String>,
    migration_progress: Option<String>,
    migration_error: Option<String>,
}

/// Certificates the panel holds, as `(names, key, fullchain)`: the domains' and the webmail
/// certificates of their own. The names are the certificates' SANs.
async fn certificates(conn: &mut PgConnection) -> CoreResult<Vec<(Vec<String>, String, String)>> {
    Ok(sqlx::query_as(
        "SELECT names, private_key_path, fullchain_path FROM (
             SELECT names, private_key_path, fullchain_path, expires_at FROM certificates
             UNION ALL
             SELECT names, private_key_path, fullchain_path, expires_at FROM webmail_certificates
             WHERE fullchain_path IS NOT NULL
         ) c ORDER BY expires_at DESC",
    )
    .fetch_all(conn)
    .await?)
}

/// `mail.<domain>` when a certificate covers it, else the server's mail host name (`None`
/// while it is not a fully qualified name).
fn mail_host(
    hostname: Option<&str>,
    certs: &[(Vec<String>, String, String)],
    domain: &str,
) -> Option<String> {
    let own = format!("mail.{domain}");
    if certs
        .iter()
        .any(|(names, _, _)| crate::hosting::tls::name_covered(names, &own))
    {
        Some(own)
    } else {
        hostname.map(str::to_string)
    }
}

/// The domains of a subscription with their mail settings.
pub async fn domains_of(core: &Core, subscription_id: i64) -> CoreResult<Vec<MailDomain>> {
    let mut conn = core.db.acquire().await?;
    let rows = sqlx::query_as::<_, DomainRow>(concat!(
        "SELECT d.id AS domain_id, d.subscription_id, d.name, d.kind, md.enabled, md.catch_all,
                md.dkim_selector, md.created_at,
                (SELECT count(*) FROM mailboxes m WHERE m.domain_id = d.id) AS mailboxes,
                (SELECT count(*) FROM mail_aliases a WHERE a.domain_id = d.id) AS aliases,
                r.id AS migration_id, r.state AS migration_state, ms.name AS migration_source,
                r.progress AS migration_progress, r.last_sync_error AS migration_error
         FROM domains d LEFT JOIN mail_domains md ON md.domain_id = d.id
         LEFT JOIN mail_remote_domains r ON r.name = d.name
         LEFT JOIN mail_sources ms ON ms.id = r.source_id
         WHERE d.subscription_id = $1 AND ",
        crate::is_public_sql!("d.name"),
        "
         ORDER BY d.kind <> 'main', d.name"
    ))
    .bind(subscription_id)
    .fetch_all(&mut *conn)
    .await?;
    let certs = certificates(&mut conn).await?;
    drop(conn);
    let hostname = crate::core::network::mail_hostname(core).await;
    Ok(rows
        .into_iter()
        .map(|r| MailDomain {
            supported: MAIL_KINDS.contains(&r.kind.as_str()),
            mail: r.enabled.map(|enabled| MailSettings {
                enabled,
                catch_all: r.catch_all.clone().unwrap_or_default(),
                dkim_selector: r.dkim_selector.clone(),
                mailboxes: r.mailboxes,
                aliases: r.aliases,
                client: ClientSetup::new(mail_host(hostname.as_deref(), &certs, &r.name)),
                webmail: enabled
                    .then(|| webmail::address(core, &certs, &r.name))
                    .flatten(),
                created_at: r.created_at.unwrap_or_default(),
            }),
            migration: r.migration_id.map(|id| migration::DomainMigration {
                id,
                state: r.migration_state.clone().unwrap_or_default(),
                source: r.migration_source.clone().unwrap_or_default(),
                progress: r.migration_progress.clone(),
                last_sync_error: r.migration_error.clone(),
            }),
            domain_id: r.domain_id,
            subscription_id: r.subscription_id,
            name: r.name,
            kind: r.kind,
        })
        .collect())
}

/// One domain with its mail settings.
pub async fn get_domain(core: &Core, domain_id: i64) -> CoreResult<MailDomain> {
    let sub: i64 = sqlx::query_scalar("SELECT subscription_id FROM domains WHERE id = $1")
        .bind(domain_id)
        .fetch_optional(&core.db)
        .await?
        .ok_or_else(|| CoreError::not_found("domain"))?;
    domains_of(core, sub)
        .await?
        .into_iter()
        .find(|d| d.domain_id == domain_id)
        .ok_or_else(|| CoreError::not_found("domain"))
}

/// Bytes the subscription uses against its disk limit: its mailboxes plus its home (files,
/// databases' dumps...). A home that cannot be measured counts as 0 (the mail part still gates).
pub(crate) async fn subscription_used_bytes(core: &Core, subscription_id: i64) -> u64 {
    let mail = list_mailboxes(core, Some(subscription_id))
        .await
        .map(|l| l.iter().filter_map(|m| m.used_bytes).sum::<u64>())
        .unwrap_or(0);
    let home = crate::core::files::usage(core, subscription_id)
        .await
        .map(|u| u.bytes)
        .unwrap_or(0);
    mail.saturating_add(home)
}

/// The Mail tab of a subscription.
pub async fn overview(core: &Core, subscription_id: i64) -> CoreResult<MailOverview> {
    let (status, max_mailboxes, disk_mb): (String, i32, i32) = sqlx::query_as(
        "SELECT s.status, p.max_mailboxes, p.disk_mb FROM subscriptions s
         JOIN effective_limits p ON p.subscription_id = s.id WHERE s.id = $1",
    )
    .bind(subscription_id)
    .fetch_optional(&core.db)
    .await?
    .ok_or_else(|| CoreError::not_found("subscription"))?;
    let mailboxes = list_mailboxes(core, Some(subscription_id)).await?;
    Ok(MailOverview {
        subscription_id,
        suspended: status != "active",
        server_enabled: core.mail.enabled,
        max_mailboxes,
        disk_mb,
        mail_used_bytes: mailboxes.iter().filter_map(|m| m.used_bytes).sum(),
        domains: domains_of(core, subscription_id).await?,
        aliases: list_aliases(core, Some(subscription_id)).await?,
        mailboxes,
    })
}

// --- Writes: shared plumbing ---

/// Serialises every mail render (one global transaction-scoped advisory lock). Always taken
/// after the subscription row lock, never before.
async fn lock_mail(conn: &mut PgConnection) -> CoreResult<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(7460016)")
        .execute(conn)
        .await?;
    Ok(())
}

/// The domain a write is about, with its subscription (row locked) and plan.
#[derive(Debug, sqlx::FromRow)]
struct Target {
    domain_id: i64,
    name: String,
    kind: String,
    subscription_id: i64,
    max_mailboxes: i32,
    disk_mb: i32,
    has_mail: bool,
}

async fn lock_target(conn: &mut PgConnection, domain_id: i64) -> CoreResult<Target> {
    // Lock first, read the limits after it (see `projects::lock_row`).
    sqlx::query(
        "SELECT s.id FROM domains d JOIN subscriptions s ON s.id = d.subscription_id
         WHERE d.id = $1 FOR UPDATE OF s",
    )
    .bind(domain_id)
    .execute(&mut *conn)
    .await?;
    let t = sqlx::query_as::<_, Target>(
        "SELECT d.id AS domain_id, d.name, d.kind, s.id AS subscription_id, p.max_mailboxes,
                p.disk_mb, EXISTS (SELECT 1 FROM mail_domains md WHERE md.domain_id = d.id)
                AS has_mail
         FROM domains d JOIN subscriptions s ON s.id = d.subscription_id
         JOIN effective_limits p ON p.subscription_id = s.id
         WHERE d.id = $1 FOR UPDATE OF s",
    )
    .bind(domain_id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| CoreError::not_found("domain"))?;
    if crate::hosting::private_name::is_private(&t.name) {
        return Err(CoreError::conflict(
            "the project has no domain yet; add one first",
        ));
    }
    lock_mail(conn).await?;
    Ok(t)
}

impl Target {
    fn require_mail(&self) -> CoreResult<()> {
        if self.has_mail {
            Ok(())
        } else {
            Err(CoreError::conflict("mail is not enabled for this domain"))
        }
    }
}

#[derive(sqlx::FromRow)]
struct StateDomain {
    domain_id: i64,
    name: String,
    enabled: bool,
    active: bool,
    catch_all: Vec<String>,
    dkim_selector: Option<String>,
}

#[derive(sqlx::FromRow)]
struct StateMailbox {
    id: i64,
    domain_id: i64,
    local_part: String,
    password_hash: String,
    quota_mb: i32,
    /// The plan's disk limit (MB, 0 = none), for the effective quota.
    disk_mb: i32,
    autoreply_enabled: bool,
    autoreply_subject: String,
    autoreply_body: String,
    autoreply_until: Option<NaiveDate>,
    forward_to: Vec<String>,
    forward_keep_copy: bool,
    client_layout: String,
    legacy_hashes: String,
}

#[derive(sqlx::FromRow)]
struct StateAlias {
    domain_id: i64,
    local_part: String,
    targets: Vec<String>,
}

/// The whole mail state as the transaction sees it.
async fn load_state(core: &Core, conn: &mut PgConnection) -> CoreResult<MailState> {
    let domains = sqlx::query_as::<_, StateDomain>(
        "SELECT md.domain_id, d.name, md.enabled, s.status = 'active' AS active, md.catch_all,
                md.dkim_selector
         FROM mail_domains md JOIN domains d ON d.id = md.domain_id
         JOIN subscriptions s ON s.id = d.subscription_id ORDER BY d.name",
    )
    .fetch_all(&mut *conn)
    .await?;
    let mailboxes = sqlx::query_as::<_, StateMailbox>(
        "SELECT m.id, m.domain_id, m.local_part, m.password_hash, m.quota_mb, p.disk_mb,
                m.autoreply_enabled, m.autoreply_subject, m.autoreply_body, m.autoreply_until,
                m.forward_to, m.forward_keep_copy, m.client_layout, m.legacy_hashes
         FROM mailboxes m JOIN domains d ON d.id = m.domain_id
         JOIN subscriptions s ON s.id = d.subscription_id JOIN effective_limits p ON p.subscription_id = s.id
         ORDER BY m.local_part",
    )
    .fetch_all(&mut *conn)
    .await?;
    let aliases = sqlx::query_as::<_, StateAlias>(
        "SELECT domain_id, local_part, targets FROM mail_aliases ORDER BY local_part",
    )
    .fetch_all(&mut *conn)
    .await?;
    let spam_defaults = spam::load_defaults(conn).await?;
    let (mut spam_domains, mut spam_mailboxes) = spam::load_overrides(conn).await?;
    let mut by_domain: HashMap<i64, DomainState> = HashMap::new();
    let mut order = Vec::new();
    for d in domains {
        order.push(d.domain_id);
        by_domain.insert(
            d.domain_id,
            DomainState {
                name: d.name,
                enabled: d.enabled,
                active: d.active,
                catch_all: d.catch_all,
                dkim: d.dkim_selector.map(|selector| Dkim { selector }),
                mailboxes: Vec::new(),
                aliases: Vec::new(),
                spam: spam_domains.remove(&d.domain_id),
            },
        );
    }
    for m in mailboxes {
        if let Some(d) = by_domain.get_mut(&m.domain_id) {
            d.mailboxes.push(MailboxState {
                local: m.local_part,
                password_hash: m.password_hash,
                quota_mb: mailboxes::effective_quota_mb(m.quota_mb, m.disk_mb),
                autoreply: m.autoreply_enabled.then_some(AutoReply {
                    subject: m.autoreply_subject,
                    body: m.autoreply_body,
                    until: m.autoreply_until,
                }),
                forward_to: m.forward_to,
                forward_keep_copy: m.forward_keep_copy,
                layout: host::Layout::parse(&m.client_layout).unwrap_or_default(),
                legacy_hashes: if m.legacy_hashes.is_empty() {
                    None
                } else {
                    Some(super::crypto::decrypt(&m.legacy_hashes)?)
                },
                spam: spam_mailboxes.remove(&m.id),
            });
        }
    }
    for a in aliases {
        if let Some(d) = by_domain.get_mut(&a.domain_id) {
            d.aliases.push(AliasState {
                local: a.local_part,
                targets: a.targets,
            });
        }
    }
    let (sources, remote) = migration::load(conn).await?;
    let relays = relays::load(conn).await?;
    let legacy_auth: Option<String> =
        sqlx::query_scalar("SELECT value FROM panel_settings WHERE key = 'mail_legacy_auth'")
            .fetch_optional(&mut *conn)
            .await?;
    Ok(MailState {
        domains: order
            .into_iter()
            .filter_map(|id| by_domain.remove(&id))
            .collect(),
        sources,
        remote,
        relays,
        legacy_auth: legacy_auth.as_deref() == Some("on"),
        spam: Some(spam_defaults),
        system: system::load(core, conn).await?,
        senders: Some(system::sender_owners(core, conn).await?),
    })
}

/// Certificates for the mail host names: the server's host name, `mail.<domain>` of every
/// domain with mail on, and the mail host aliases (their own certificate first).
fn tls_sources(
    hostname: Option<&str>,
    state: &MailState,
    certs: &[(Vec<String>, String, String)],
    aliases: &[(String, String, String)],
) -> Vec<TlsSource> {
    let mut names: Vec<String> = hostname.map(str::to_string).into_iter().collect();
    names.extend(
        state
            .domains
            .iter()
            .filter(|d| d.enabled)
            .map(|d| format!("mail.{}", d.name)),
    );
    // An alias's own certificate wins over a hosted certificate of the same name.
    names.retain(|n| Some(n.as_str()) == hostname || !aliases.iter().any(|(a, _, _)| a == n));
    let mut out: Vec<TlsSource> = aliases
        .iter()
        .filter(|(name, _, _)| Some(name.as_str()) != hostname)
        .map(|(name, key, chain)| TlsSource {
            name: name.clone(),
            key: key.into(),
            fullchain: chain.into(),
            default: false,
        })
        .collect();
    out.extend(names.into_iter().filter_map(|name| {
        let (_, key, chain) = certs
            .iter()
            .find(|(n, _, _)| crate::hosting::tls::name_covered(n, &name))?;
        Some(TlsSource {
            default: Some(name.as_str()) == hostname,
            name,
            key: key.into(),
            fullchain: chain.into(),
        })
    }));
    out
}

/// Renders the whole mail state again (after a setting the files depend on changed).
pub(crate) async fn rerender(core: &Core) -> CoreResult<()> {
    let mut tx = core.db.begin().await?;
    lock_mail(&mut tx).await?;
    apply(core, &mut tx).await?;
    tx.commit().await?;
    Ok(())
}

/// Renders the server files from the transaction's state. Callers hold [`lock_mail`].
async fn apply(core: &Core, conn: &mut PgConnection) -> CoreResult<()> {
    let state = load_state(core, conn).await?;
    let mut certs = certificates(conn).await?;
    // The panel's own certificate first: it is the one for the server's mail name.
    if let Ok(panel) = crate::core::setup::panel_state(core).await
        && let Some(c) = panel.certificate
    {
        certs.insert(
            0,
            (
                c.names,
                c.key.display().to_string(),
                c.fullchain.display().to_string(),
            ),
        );
    }
    let aliases = migration::alias_certificates(conn).await?;
    let hostname = crate::core::network::mail_hostname(core).await;
    let tls = tls_sources(hostname.as_deref(), &state, &certs, &aliases);
    let priv_host = core.host();
    blocking("updating the mail configuration failed", move || {
        priv_host.mail_apply(&state, &tls)
    })
    .await
}

/// Deletes mail data on disk after the rows are gone (inside the transaction, so a failure
/// keeps the rows).
async fn remove_data(core: &Core, domain: String, local: Option<String>) -> CoreResult<()> {
    let priv_host = core.host();
    blocking("deleting mail data failed", move || match &local {
        Some(l) => priv_host.mail_remove_mailbox(&domain, l),
        None => priv_host.mail_remove_domain(&domain),
    })
    .await
}

// --- Hooks for subscriptions, domains and certificates (inside their transactions) ---

async fn has_mail(conn: &mut PgConnection, subscription_id: i64) -> CoreResult<bool> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM mail_domains md JOIN domains d ON d.id = md.domain_id
                        WHERE d.subscription_id = $1)",
    )
    .bind(subscription_id)
    .fetch_one(conn)
    .await?)
}

/// After a status change of the subscription (row already locked and updated): a suspended
/// subscription's mail is deferred with a temporary failure and its users cannot log in.
pub(crate) async fn sync(
    core: &Core,
    conn: &mut PgConnection,
    subscription_id: i64,
) -> CoreResult<()> {
    if !has_mail(conn, subscription_id).await? {
        return Ok(());
    }
    lock_mail(conn).await?;
    apply(core, conn).await
}

/// Before the subscription is deleted: removes its mail rows, the server config and all mail
/// data of its domains. Returns the domains whose mail was removed.
pub(crate) async fn teardown(
    core: &Core,
    conn: &mut PgConnection,
    subscription_id: i64,
) -> CoreResult<Vec<String>> {
    if !has_mail(conn, subscription_id).await? {
        return Ok(Vec::new());
    }
    lock_mail(conn).await?;
    let names: Vec<String> = sqlx::query_scalar(
        "DELETE FROM mail_domains md USING domains d
         WHERE d.id = md.domain_id AND d.subscription_id = $1 RETURNING d.name",
    )
    .bind(subscription_id)
    .fetch_all(&mut *conn)
    .await?;
    apply(core, conn).await?;
    for n in &names {
        remove_data(core, n.clone(), None).await?;
    }
    Ok(names)
}

/// Before a domain is deleted: removes its mail (rows, config, data).
pub(crate) async fn teardown_domain(
    core: &Core,
    conn: &mut PgConnection,
    domain_id: i64,
) -> CoreResult<()> {
    let name: Option<String> = sqlx::query_scalar(
        "SELECT d.name FROM mail_domains md JOIN domains d ON d.id = md.domain_id
         WHERE md.domain_id = $1",
    )
    .bind(domain_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(name) = name else { return Ok(()) };
    lock_mail(conn).await?;
    sqlx::query("DELETE FROM mail_domains WHERE domain_id = $1")
        .bind(domain_id)
        .execute(&mut *conn)
        .await?;
    apply(core, conn).await?;
    remove_data(core, name, None).await
}

/// After a certificate changed: the mail daemons get the new copy. Best effort (logged).
pub(crate) async fn refresh_tls(core: &Core) {
    refresh(core, "certificates").await
}

/// After a subscription or domain was created or removed, or a subscription changed its
/// customer: who may send as what (`local_senders`, the sender guard's owners) follows at once,
/// not on the next mail change. Best effort (logged).
pub(crate) async fn refresh_senders(core: &Core) {
    refresh(core, "local senders").await
}

/// Re-renders the mail config when the server has mail at all. Best effort (logged).
async fn refresh(core: &Core, what: &str) {
    let result: CoreResult<()> = async {
        let mut tx = core.db.begin().await?;
        let any: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM mail_domains)
                 OR EXISTS (SELECT 1 FROM mail_host_aliases)",
        )
        .fetch_one(&mut *tx)
        .await?;
        if !any && !core.mail.enabled {
            return Ok(());
        }
        lock_mail(&mut tx).await?;
        apply(core, &mut tx).await?;
        tx.commit().await?;
        Ok(())
    }
    .await;
    if let Err(e) = result {
        eprintln!("mail: cannot refresh {what}: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn domain(name: &str) -> DomainState {
        DomainState {
            name: name.into(),
            enabled: true,
            active: true,
            catch_all: vec![],
            dkim: None,
            mailboxes: vec![],
            aliases: vec![],
            spam: None,
        }
    }

    #[test]
    fn aliases_are_served_with_their_own_certificate() {
        let state = MailState {
            domains: vec![domain("a.test")],
            ..Default::default()
        };
        let certs = vec![(
            vec!["mail.a.test".to_string(), "host.test".to_string()],
            "/s/a/k".to_string(),
            "/s/a/c".to_string(),
        )];
        let aliases = vec![
            (
                "mail.old.test".to_string(),
                "/s/o/k".to_string(),
                "/s/o/c".to_string(),
            ),
            (
                "mail.a.test".to_string(),
                "/s/m/k".to_string(),
                "/s/m/c".to_string(),
            ),
            // The server's own name is never an alias's.
            (
                "host.test".to_string(),
                "/s/h/k".to_string(),
                "/s/h/c".to_string(),
            ),
        ];
        let tls = tls_sources(Some("host.test"), &state, &certs, &aliases);
        let by = |n: &str| tls.iter().find(|t| t.name == n).unwrap();
        assert_eq!(
            by("mail.old.test").fullchain,
            std::path::PathBuf::from("/s/o/c")
        );
        assert!(!by("mail.old.test").default);
        assert_eq!(
            by("mail.a.test").fullchain,
            std::path::PathBuf::from("/s/m/c")
        );
        assert_eq!(tls.iter().filter(|t| t.name == "mail.a.test").count(), 1);
        assert!(by("host.test").default);
        assert_eq!(
            by("host.test").fullchain,
            std::path::PathBuf::from("/s/a/c")
        );
    }
}
