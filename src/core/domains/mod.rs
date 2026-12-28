//! Domains of a subscription (main, additional domains, subdomains, aliases, redirects) and
//! their TLS certificates. Every domain has its own nginx vhost; served domains share the
//! subscription's PHP pool and Linux user. Suspend/resume/remove follow the subscription.

pub(crate) mod address;
mod challenge;
pub mod coverage;
mod dns;
pub mod expiry;
mod manage;
mod ownership;
mod private_dns;
mod probe;
pub use private_dns::{PrivateDnsInput, PublishResult, publish_private_dns};
mod renew;
pub(crate) mod reservation;
mod selfsigned;
pub(crate) mod ssl;
pub(crate) mod tailnet;
mod update;
pub mod webmail_cert;
pub(crate) mod wildcard;

pub use challenge::SslIssue;
pub use dns::{DnsCheck, DnsRecord, check_dns, required_records};
pub(crate) use manage::add_existing;
pub use manage::{NewDomain, RemoveDomain, add, remove};
pub use probe::{ProbeResult, probe};
pub use renew::{renew_due, start_renewal};
pub(crate) use selfsigned::self_signed_for_import;
pub use selfsigned::{replace_due, self_signed, start_replacement};
pub use ssl::{
    CertificateOverview, SslOptions, UploadCertificate, configure, issue_with, list_certificates,
    remove_certificate, upload,
};
pub(crate) use tailnet::restore_private;
pub use tailnet::{SetPrivate, set_private};
pub(crate) use update::restore_hosts;
pub use update::{DomainUpdate, update};
pub use wildcard::{IssueWildcard, WildcardResult, issue_wildcard, verify_wildcard};

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::PgConnection;

use super::{Core, CoreError, CoreResult, as_id, blocking};
use crate::hosting::{
    HostingConfig,
    domains::{AccessLogQuery, DomainConf, Target},
    private_name::is_private,
    tls::{CertificateInfo, StoredCertificate},
};

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Domain {
    pub id: i64,
    pub subscription_id: i64,
    pub name: String,
    /// What it is named after on the server when that is not `name`: a project whose address was
    /// added later keeps the units, releases and logs it had (see [`address`]).
    #[serde(skip)]
    pub site_key: Option<String>,
    /// `main`, `domain`, `subdomain`, `alias` or `redirect`.
    pub kind: String,
    /// Relative to the subscription home; `null` for redirects.
    pub docroot: Option<String>,
    pub www: bool,
    /// Extra host names the vhost answers on (see `domain hosts`); never for a redirect.
    pub hosts: Vec<String>,
    pub redirect_url: Option<String>,
    pub redirect_code: Option<i16>,
    /// Redirects append the request path and query to `redirect_url`.
    pub redirect_keep_path: bool,
    pub force_https: bool,
    pub hsts: bool,
    pub http3: bool,
    /// What the access log keeps of the request URI: `full` (default), `strip` (no query
    /// string) or `off` (no log, no traffic statistics).
    pub access_log_query: String,
    /// DNS provider for wildcard certificates; `null` = manual.
    pub dns_provider_id: Option<i64>,
    /// How the Let's Encrypt certificate proves control: `http-01` (default) or `dns-01`
    /// through `dns_provider_id`. Issuance and automatic renewal follow it.
    pub acme_challenge: String,
    pub created_at: DateTime<Utc>,
    /// The public names resolved only to Cloudflare addresses at the last DNS check (proxied,
    /// orange cloud): the DNS records cannot show this server, and Let's Encrypt goes through
    /// Cloudflare (see `probe`).
    pub behind_cloudflare: bool,
    /// Served only over the server's private network (Tailscale), see [`tailnet`]. Not to be
    /// confused with [`DomainView::private`] (a project without a domain).
    pub tailnet_only: bool,
}

impl Domain {
    pub(crate) fn key(&self) -> &str {
        self.site_key.as_deref().unwrap_or(&self.name)
    }

    /// The main site of a project that has no address yet.
    pub(crate) fn is_private(&self) -> bool {
        is_private(&self.name)
    }
}

/// Certificates, DNS and checks from outside need a public name.
pub(crate) fn require_public(d: &Domain) -> CoreResult<()> {
    if d.is_private() {
        return Err(CoreError::conflict(
            "the project has no domain yet; add one first",
        ));
    }
    Ok(())
}

/// Advisory lock serializing every change of the names domains answer on (extra host names).
pub(crate) const NAMES_LOCK: i64 = 0x6d74_686e; // "mthn"

/// Certificate metadata. Key material stays on disk; paths are not exposed.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Certificate {
    pub domain_id: i64,
    /// `letsencrypt`, `custom` or `selfsigned` (temporary, replaced by Let's Encrypt once the
    /// DNS points here).
    pub source: String,
    pub issuer: String,
    pub names: Vec<String>,
    pub expires_at: DateTime<Utc>,
    pub auto_renew: bool,
    pub issued_at: DateTime<Utc>,
    pub last_renewal_at: Option<DateTime<Utc>>,
    pub last_renewal_error: Option<String>,
    /// Covers `*.<domain>` (issued with DNS-01).
    pub wildcard: bool,
    #[serde(skip)]
    pub private_key_path: String,
    #[serde(skip)]
    pub fullchain_path: String,
}

impl Certificate {
    fn stored(&self) -> StoredCertificate {
        StoredCertificate {
            private_key: self.private_key_path.clone().into(),
            fullchain: self.fullchain_path.clone().into(),
            info: CertificateInfo {
                domains: self.names.clone(),
                expires_at: self.expires_at.timestamp(),
                issuer: self.issuer.clone(),
            },
        }
    }
}

/// A domain as the UI shows it: row, certificate, absolute docroot and DNS records to set.
#[derive(Debug, Serialize)]
pub struct DomainView {
    #[serde(flatten)]
    pub domain: Domain,
    pub certificate: Option<Certificate>,
    /// Absolute document root as configured; `null` for redirects.
    pub docroot_path: Option<String>,
    /// `true`: the main site of a project without a domain; `name` never resolves.
    pub private: bool,
    pub dns_records: Vec<DnsRecord>,
    /// Name of the DNS provider used for wildcard certificates (`null` = manual).
    pub dns_provider: Option<String>,
    /// TXT records of a started manual wildcard order, waiting to be published and verified.
    pub dns_challenge: Vec<crate::hosting::tls::dns01::TxtRecord>,
}

/// The subscription a domain belongs to, locked for the rest of a transaction.
#[derive(Debug, sqlx::FromRow)]
pub(crate) struct Owner {
    pub id: i64,
    /// `None`: one of the platform owner's own projects.
    pub customer_id: Option<i64>,
    pub domain: String,
    pub sys_user: String,
    pub status: String,
    pub php_enabled: bool,
    pub max_domains: i32,
}

pub(crate) async fn lock_owner(conn: &mut PgConnection, id: i64) -> CoreResult<Owner> {
    super::projects::lock_row(conn, id).await?;
    sqlx::query_as::<_, Owner>(
        "SELECT s.id, s.customer_id, s.domain, s.sys_user, s.status, s.php_enabled, p.max_domains
         FROM subscriptions s JOIN effective_limits p ON p.subscription_id = s.id
         WHERE s.id = $1 FOR UPDATE OF s",
    )
    .bind(id)
    .fetch_optional(conn)
    .await?
    .ok_or_else(|| CoreError::not_found("subscription"))
}

async fn domains_of(conn: &mut PgConnection, subscription_id: i64) -> CoreResult<Vec<Domain>> {
    Ok(sqlx::query_as::<_, Domain>(
        "SELECT * FROM domains WHERE subscription_id = $1
         ORDER BY kind <> 'main', name",
    )
    .bind(subscription_id)
    .fetch_all(conn)
    .await?)
}

async fn certificate(conn: &mut PgConnection, domain_id: i64) -> CoreResult<Option<Certificate>> {
    Ok(
        sqlx::query_as::<_, Certificate>("SELECT * FROM certificates WHERE domain_id = $1")
            .bind(domain_id)
            .fetch_optional(conn)
            .await?,
    )
}

async fn certificates_of(
    conn: &mut PgConnection,
    subscription_id: i64,
) -> CoreResult<Vec<Certificate>> {
    Ok(sqlx::query_as::<_, Certificate>(
        "SELECT c.* FROM certificates c JOIN domains d ON d.id = c.domain_id
         WHERE d.subscription_id = $1",
    )
    .bind(subscription_id)
    .fetch_all(conn)
    .await?)
}

async fn domain_row(conn: &mut PgConnection, id: i64) -> CoreResult<Domain> {
    sqlx::query_as::<_, Domain>("SELECT * FROM domains WHERE id = $1")
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or_else(|| CoreError::not_found("domain"))
}

fn view(
    cfg: &HostingConfig,
    owner_domain: &str,
    d: Domain,
    cert: Option<Certificate>,
    webmail: bool,
    addrs: &crate::core::network::PublicAddresses,
) -> DomainView {
    let docroot_path = d.docroot.as_ref().map(|rel| {
        cfg.vhosts_root
            .join(owner_domain)
            .join(rel)
            .display()
            .to_string()
    });
    DomainView {
        dns_records: {
            let mut records = if d.is_private() {
                Vec::new()
            } else {
                required_records(&d.name, d.www, addrs)
            };
            for h in &d.hosts {
                records.extend(required_records(h, false, addrs));
            }
            // A mail domain with webmail also needs `webmail.<domain>` to point here.
            if webmail {
                records.extend(required_records(
                    &crate::hosting::webmail_host(&d.name),
                    false,
                    addrs,
                ));
            }
            records
        },
        dns_provider: None,
        dns_challenge: Vec::new(),
        docroot_path,
        certificate: cert,
        private: d.is_private(),
        domain: d,
    }
}

/// All domains of a subscription, the main one first.
pub async fn list(core: &Core, subscription_id: i64) -> CoreResult<Vec<DomainView>> {
    let mut conn = core.db.acquire().await?;
    let main: String = sqlx::query_scalar("SELECT domain FROM subscriptions WHERE id = $1")
        .bind(subscription_id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| CoreError::not_found("subscription"))?;
    let domains = domains_of(&mut conn, subscription_id).await?;
    let mut certs = certificates_of(&mut conn, subscription_id).await?;
    let ids: Vec<i64> = domains.iter().map(|d| d.id).collect();
    let mut extras = wildcard::extras(&mut conn, &ids).await?;
    let webmail_ids = webmail_domains(core, &mut conn, &ids).await?;
    drop(conn);
    let addrs = crate::core::network::public_addresses(core).await;
    let tail = match domains.iter().any(|d| d.tailnet_only) {
        true => Some(tailnet::dns_addresses(core).await),
        false => None,
    };
    Ok(domains
        .into_iter()
        .map(|d| {
            let cert = certs
                .iter()
                .position(|c| c.domain_id == d.id)
                .map(|i| certs.swap_remove(i));
            let extra = extras.remove(&d.id);
            let webmail = webmail_ids.contains(&d.id);
            let addrs = tail.as_ref().filter(|_| d.tailnet_only).unwrap_or(&addrs);
            let mut v = view(&core.hosting, &main, d, cert, webmail, addrs);
            if let Some((provider, challenge)) = extra {
                v.dns_provider = provider;
                v.dns_challenge = challenge;
            }
            v
        })
        .collect())
}

/// Which of the domains have a `webmail.<domain>` (mail on, server with Roundcube).
async fn webmail_domains(
    core: &Core,
    conn: &mut PgConnection,
    ids: &[i64],
) -> CoreResult<std::collections::HashSet<i64>> {
    if !core.hosting.webmail {
        return Ok(Default::default());
    }
    let rows: Vec<i64> = sqlx::query_scalar(
        "SELECT domain_id FROM mail_domains WHERE enabled AND domain_id = ANY($1)",
    )
    .bind(ids)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().collect())
}

pub async fn get(core: &Core, id: i64) -> CoreResult<DomainView> {
    let mut conn = core.db.acquire().await?;
    let d = domain_row(&mut conn, id).await?;
    let main: String = sqlx::query_scalar("SELECT domain FROM subscriptions WHERE id = $1")
        .bind(d.subscription_id)
        .fetch_one(&mut *conn)
        .await?;
    let cert = certificate(&mut conn, id).await?;
    let mut extras = wildcard::extras(&mut conn, &[id]).await?;
    let webmail = webmail_domains(core, &mut conn, &[id]).await?.contains(&id);
    drop(conn);
    let addrs = match d.tailnet_only {
        true => tailnet::dns_addresses(core).await,
        false => crate::core::network::public_addresses(core).await,
    };
    let mut v = view(&core.hosting, &main, d, cert, webmail, &addrs);
    if let Some((provider, challenge)) = extras.remove(&id) {
        v.dns_provider = provider;
        v.dns_challenge = challenge;
    }
    Ok(v)
}

/// The id of the domain named by `key`: an id, a domain name, or a project's name for its main
/// domain. A domain of that exact name comes first.
pub async fn resolve(core: &Core, key: &str) -> CoreResult<i64> {
    match resolve_exact(core, key).await {
        Err(CoreError::NotFound(_)) => {}
        found => return found,
    }
    sqlx::query_scalar(
        "SELECT d.id FROM domains d JOIN subscriptions s ON s.id = d.subscription_id
         WHERE d.kind = 'main' AND lower(s.name) = lower($1)",
    )
    .bind(key.split_whitespace().collect::<Vec<_>>().join(" "))
    .fetch_optional(&core.db)
    .await?
    .ok_or_else(|| CoreError::not_found("domain"))
}

/// Like `resolve`, without project names: for removing a domain, which has to be spelled out.
pub async fn resolve_exact(core: &Core, key: &str) -> CoreResult<i64> {
    if let Some(id) = as_id(key) {
        return Ok(id);
    }
    let name = normalize(key);
    sqlx::query_scalar("SELECT id FROM domains WHERE name = $1")
        .bind(name)
        .fetch_optional(&core.db)
        .await?
        .ok_or_else(|| CoreError::not_found("domain"))
}

pub(crate) fn normalize(name: &str) -> String {
    name.trim().trim_end_matches('.').to_lowercase()
}

/// Hosting description of one domain from DB state.
fn conf(owner: &Owner, d: &Domain, cert: Option<&Certificate>) -> DomainConf {
    let target = match (&d.redirect_url, d.redirect_code) {
        (Some(url), Some(code)) => Target::Redirect {
            url: url.clone(),
            code: code as u16,
            keep_path: d.redirect_keep_path,
        },
        _ => Target::Files {
            docroot: d.docroot.clone().unwrap_or_else(|| "httpdocs".into()),
        },
    };
    DomainConf {
        name: d.name.clone(),
        key: d.site_key.clone(),
        main: owner.domain.clone(),
        sys_user: owner.sys_user.clone(),
        target,
        www: d.www,
        hosts: d.hosts.clone(),
        force_https: d.force_https,
        hsts: d.hsts,
        http3: d.http3,
        cert: cert.map(Certificate::stored),
        suspended: owner.status == "suspended",
        php: owner.php_enabled,
        app: None,
        webmail: false,
        webmail_cert: None,
        site: Default::default(),
        access_log_query: AccessLogQuery::parse(&d.access_log_query).unwrap_or_default(),
        tailnet_only: d.tailnet_only,
    }
}

/// Renders and applies the given confs in one nginx test/reload, with the stored runtimes.
async fn apply_confs(core: &Core, mut confs: Vec<DomainConf>) -> CoreResult<()> {
    let mut conn = core.db.acquire().await?;
    super::apps::patch_confs(&mut conn, &mut confs).await?;
    super::mail::patch_confs(core, &mut conn, &mut confs).await?;
    super::security::render(core, &mut conn, confs).await
}

// --- Hooks for the subscription lifecycle (all run inside its transaction) ---

/// Records the main domain of a new subscription. A name already used by any domain of any
/// subscription fails with `Conflict` before anything is provisioned.
pub(crate) async fn insert_main(
    conn: &mut PgConnection,
    subscription_id: i64,
    domain: &str,
    www: bool,
) -> CoreResult<()> {
    sqlx::query(
        "INSERT INTO domains (subscription_id, name, kind, docroot, www)
         VALUES ($1, $2, 'main', 'httpdocs', $3)",
    )
    .bind(subscription_id)
    .bind(domain)
    .bind(www)
    .execute(conn)
    .await
    .map_err(|e| match CoreError::from(e) {
        CoreError::Conflict(_) => CoreError::conflict("this domain is already in use"),
        other => other,
    })?;
    Ok(())
}

/// Re-renders every vhost of the subscription from the DB state (after suspend/resume),
/// including the main one so its certificate and toggles survive. `status` is the new one.
pub(crate) async fn sync(
    core: &Core,
    conn: &mut PgConnection,
    subscription_id: i64,
    status: &str,
) -> CoreResult<()> {
    let confs = confs_of(core, conn, subscription_id, Some(status)).await?;
    super::security::render(core, conn, confs).await
}

/// The vhost configs of every domain of the subscription from the DB state (`status`: the new
/// one, or the stored one). Locks the subscription row.
async fn confs_of(
    core: &Core,
    conn: &mut PgConnection,
    subscription_id: i64,
    status: Option<&str>,
) -> CoreResult<Vec<DomainConf>> {
    let mut owner = lock_owner(conn, subscription_id).await?;
    if let Some(status) = status {
        owner.status = status.to_string();
    }
    let domains = domains_of(conn, subscription_id).await?;
    let certs = certificates_of(conn, subscription_id).await?;
    let mut confs: Vec<DomainConf> = domains
        .iter()
        .map(|d| conf(&owner, d, certs.iter().find(|c| c.domain_id == d.id)))
        .collect();
    // Through the caller's transaction, so a runtime changed in it is rendered.
    super::apps::patch_confs(conn, &mut confs).await?;
    super::mail::patch_confs(core, conn, &mut confs).await?;
    Ok(confs)
}

/// Re-renders every vhost of the subscription with its current status (after a change that
/// alters a vhost without touching the domains, e.g. mail switched on or off: webmail).
pub(crate) async fn resync(
    core: &Core,
    conn: &mut PgConnection,
    subscription_id: i64,
) -> CoreResult<()> {
    let status: String = sqlx::query_scalar("SELECT status FROM subscriptions WHERE id = $1")
        .bind(subscription_id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| CoreError::not_found("subscription"))?;
    sync(core, conn, subscription_id, &status).await
}

/// Vhosts per batch of [`resync_all`]: well below the helper's limit for one apply (2000).
const RESYNC_BATCH: usize = 1000;

/// Re-renders the vhosts of these subscriptions with their current status (an upgrade changed
/// what a vhost contains, e.g. the log paths). All of them go through the helper in one batch,
/// so the whole fleet costs one `nginx -t` and one reload (more only above [`RESYNC_BATCH`]
/// vhosts). One broken home aborts a whole batch, so when it fails every subscription is
/// retried on its own and the others still get through. The result is per subscription.
pub(crate) async fn resync_all(core: &Core, ids: &[i64]) -> Vec<(i64, CoreResult<()>)> {
    if ids.is_empty() {
        return Vec::new();
    }
    match resync_batches(core, ids).await {
        Ok(()) => ids.iter().map(|id| (*id, Ok(()))).collect(),
        Err(e) if ids.len() == 1 => vec![(ids[0], Err(e))],
        Err(e) => {
            eprintln!("re-rendering all vhosts at once failed ({e}); trying each project");
            let mut out = Vec::new();
            for id in ids {
                out.push((*id, resync_alone(core, *id).await));
            }
            out
        }
    }
}

async fn resync_batches(core: &Core, ids: &[i64]) -> CoreResult<()> {
    let mut ids = ids.iter().copied().peekable();
    while ids.peek().is_some() {
        let mut tx = core.db.begin().await?;
        let mut confs = Vec::new();
        while let Some(id) = ids.peek().copied() {
            let more = confs_of(core, &mut tx, id, None).await?;
            if !confs.is_empty() && confs.len() + more.len() > RESYNC_BATCH {
                break;
            }
            confs.extend(more);
            ids.next();
        }
        super::security::render(core, &mut tx, confs).await?;
        tx.commit().await?;
    }
    Ok(())
}

async fn resync_alone(core: &Core, id: i64) -> CoreResult<()> {
    let mut tx = core.db.begin().await?;
    resync(core, &mut tx, id).await?;
    tx.commit().await?;
    Ok(())
}

/// Removes the vhosts of the additional domains and every stored certificate before the
/// subscription itself is torn down. Idempotent.
pub(crate) async fn teardown(
    core: &Core,
    conn: &mut PgConnection,
    subscription_id: i64,
) -> CoreResult<()> {
    let domains = domains_of(conn, subscription_id).await?;
    let ids: Vec<i64> = domains.iter().map(|d| d.id).collect();
    let webmail_stores = webmail_cert::stores_of(conn, &ids).await?;
    let hosting = core.host();
    blocking("domain teardown failed", move || {
        let extra: Vec<String> = domains
            .iter()
            .filter(|d| d.kind != "main")
            .map(|d| d.key().to_string())
            .collect();
        hosting.site_vhosts_remove(&extra)?;
        for name in domains.iter().map(|d| &d.name).chain(&webmail_stores) {
            hosting.tls_remove(name).map_err(std::io::Error::other)?;
        }
        Ok(())
    })
    .await
}
