//! Certificates per domain: Let's Encrypt (HTTP-01 or DNS-01), uploaded certificates, removal and the
//! force-HTTPS / HSTS / HTTP/3 toggles.
//!
//! Order for a new certificate: obtain it into a new immutable generation (no DB lock held
//! during ACME), then lock the subscription row, render + test + reload nginx with it, store
//! the metadata and commit; only then are older generations deleted. A failure before the
//! commit deletes the new generation and leaves the old certificate serving.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use super::challenge::{self, SslIssue};
use super::{Certificate, DomainView, apply_confs, certificate, conf, domain_row, get, lock_owner};
use crate::core::{Actor, Core, CoreError, CoreResult, actions::Entry};
use crate::hosting::tls::{IssueRequest, StoredCertificate, TlsError};

/// Serializes certificate changes in this process (the engine's file lock is per state dir
/// and an ACME order holds it for its whole duration).
pub(crate) static TLS: Mutex<()> = Mutex::const_new(());

pub(crate) fn tls_error(e: TlsError) -> CoreError {
    match e {
        TlsError::Invalid(m) => CoreError::invalid(m),
        TlsError::Acme(e) => CoreError::invalid(format!("ACME: {e}")),
        TlsError::Dns(m) => CoreError::invalid(format!("DNS: {m}")),
        other => CoreError::Internal(other.to_string()),
    }
}

/// The ACME contact the panel's settings choose (the helper's own default when unset).
pub(super) async fn acme_contact(core: &Core) -> Option<String> {
    crate::core::settings::effective_hosting(core)
        .await
        .acme_contact
}

/// Runs a blocking call to the TLS engine (through the helper) off the async runtime.
pub(super) async fn tls_run<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, TlsError> + Send + 'static,
) -> Result<T, TlsError> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| TlsError::Io(std::io::Error::other(e.to_string())))?
}

pub(crate) async fn tls_blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, TlsError> + Send + 'static,
) -> CoreResult<T> {
    tls_run(f).await.map_err(tls_error)
}

fn entry(action: &'static str, id: i64) -> Entry {
    let mut log = Entry::new(action);
    log.set_target("domain", id);
    log
}

/// Puts a freshly stored certificate into service (see the module docs).
pub(super) async fn install(
    core: &Core,
    id: i64,
    stored: StoredCertificate,
    source: &'static str,
    renewal: bool,
    wildcard: bool,
) -> CoreResult<Certificate> {
    let result = async {
        let mut tx = core.db.begin().await?;
        let d = domain_row(&mut tx, id).await?;
        let owner = lock_owner(&mut tx, d.subscription_id).await?;
        let previous = certificate(&mut tx, id).await?;
        let auto_renew = match &previous {
            Some(p) if p.source == source => p.auto_renew,
            // A self-signed certificate is always replaced (by Let's Encrypt).
            _ => source == "letsencrypt" || source == "selfsigned",
        };
        let new = Certificate {
            domain_id: id,
            source: source.into(),
            issuer: stored.info.issuer.clone(),
            names: stored.info.domains.clone(),
            expires_at: DateTime::from_timestamp(stored.info.expires_at, 0)
                .ok_or_else(|| CoreError::invalid("certificate expiry out of range"))?,
            auto_renew,
            issued_at: Utc::now(),
            last_renewal_at: renewal.then(Utc::now),
            last_renewal_error: None,
            wildcard,
            private_key_path: stored.private_key.display().to_string(),
            fullchain_path: stored.fullchain.display().to_string(),
        };
        apply_confs(core, vec![conf(&owner, &d, Some(&new))]).await?;
        let row = sqlx::query_as::<_, Certificate>(
            "INSERT INTO certificates (domain_id, source, issuer, names, expires_at, auto_renew,
                                       private_key_path, fullchain_path, issued_at,
                                       last_renewal_at, last_renewal_error, wildcard)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, NULL, $11)
             ON CONFLICT (domain_id) DO UPDATE SET
                source = EXCLUDED.source, issuer = EXCLUDED.issuer, names = EXCLUDED.names,
                expires_at = EXCLUDED.expires_at, auto_renew = EXCLUDED.auto_renew,
                private_key_path = EXCLUDED.private_key_path,
                fullchain_path = EXCLUDED.fullchain_path, issued_at = EXCLUDED.issued_at,
                last_renewal_at = COALESCE(EXCLUDED.last_renewal_at, certificates.last_renewal_at),
                last_renewal_error = NULL, wildcard = EXCLUDED.wildcard
             RETURNING *",
        )
        .bind(id)
        .bind(&new.source)
        .bind(&new.issuer)
        .bind(&new.names)
        .bind(new.expires_at)
        .bind(new.auto_renew)
        .bind(&new.private_key_path)
        .bind(&new.fullchain_path)
        .bind(new.issued_at)
        .bind(new.last_renewal_at)
        .bind(new.wildcard)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok::<_, CoreError>((d.name, row, previous))
    }
    .await;
    let host = core.host();
    match result {
        Ok((name, row, _)) => {
            let keep = stored.fullchain.clone();
            // Old generations are no longer referenced; failing to delete them is harmless.
            if let Err(e) = tls_blocking(move || host.tls_retire(&name, &keep)).await {
                eprintln!("tls: cannot retire old certificates: {e}");
            }
            // Mail serves copies of the certificates (mail.<domain>, the host name).
            crate::core::mail::refresh_tls(core).await;
            // webmail.<domain>: covered now, or a certificate of its own is needed.
            super::webmail_cert::ensure_later(core, id);
            Ok(row)
        }
        Err(e) => {
            // Drop the unused new generation; keep whatever is still configured.
            if let Ok(d) = get(core, id).await {
                let keep: std::path::PathBuf = d
                    .certificate
                    .map(|c| c.fullchain_path.into())
                    .unwrap_or_default();
                let name = d.domain.name;
                let _ = tls_blocking(move || host.tls_retire(&name, &keep)).await;
            }
            Err(e)
        }
    }
}

/// Requests a Let's Encrypt certificate for the domain (and `www.` when served) and serves it,
/// with the challenge the domain has stored (HTTP-01 unless set to DNS-01); an explicit
/// `dns-01` (operators only) with a DNS provider is remembered for the domain once the order
/// succeeded, so renewals use it too. Takes as long as the ACME order (usually seconds).
pub async fn issue_with(core: &Core, actor: &Actor, input: SslIssue) -> CoreResult<DomainView> {
    crate::core::access::domain(core, actor, input.id).await?;
    let mut log = entry("ssl.issue", input.id);
    let requested_by = super::reservation::user_request(actor);
    let id = input.id;
    let result = obtain_with(
        core,
        &mut log,
        id,
        false,
        requested_by,
        Some((actor, input)),
    )
    .await;
    log.finish(core, actor, result).await
}

/// Shared by [`issue_with`] and the maintenance jobs. Only explicit issuance has a requester
/// for the preflight, including when the user reissues an existing wildcard.
pub(super) async fn obtain(
    core: &Core,
    log: &mut Entry,
    id: i64,
    renewal: bool,
    requested_by: Option<&Actor>,
) -> CoreResult<DomainView> {
    obtain_with(core, log, id, renewal, requested_by, None).await
}

async fn obtain_with(
    core: &Core,
    log: &mut Entry,
    id: i64,
    renewal: bool,
    requested_by: Option<&Actor>,
    explicit: Option<(&Actor, SslIssue)>,
) -> CoreResult<DomainView> {
    let _guard = TLS.lock().await;
    let view = get(core, id).await?;
    let d = view.domain;
    log.label(&d.name);
    log.set_subscription(d.subscription_id);
    super::require_public(&d)?;
    log.detail("directory", &core.hosting.acme_directory_url);
    // A wildcard certificate renews through DNS-01 with the domain's provider.
    if view.certificate.is_some_and(|c| c.wildcard) {
        if explicit
            .as_ref()
            .is_some_and(|(_, i)| i.challenge.is_some() || i.provider.is_some())
        {
            return Err(CoreError::invalid(
                "this domain has a wildcard certificate (always DNS-01); \
                 use the wildcard issue command to change its provider",
            ));
        }
        return super::wildcard::renew(core, log, &d, renewal, requested_by).await;
    }
    let (actor, input) = match &explicit {
        Some((a, i)) => (Some(*a), i.clone()),
        None => (None, SslIssue::default()),
    };
    let (choice, remember) = challenge::effective(core, actor, &d, &input).await?;
    log.detail("challenge", choice.challenge);
    if d.tailnet_only && choice.challenge != challenge::DNS_01 {
        return Err(CoreError::invalid(format!(
            "{} is private: Let's Encrypt cannot reach it over HTTP; use the dns-01 challenge with a DNS provider",
            d.name
        )));
    }
    let request = IssueRequest {
        domain: d.name.clone(),
        include_www: if choice.challenge == challenge::DNS_01 {
            d.www
        } else {
            www_in_order(&d, log).await
        },
        ca_root: core.hosting.acme_ca_root.clone(),
        wildcard: false,
        // A mail domain's certificate also names webmail.<domain> once that name resolves.
        include_webmail: crate::core::mail::certificate_wants_webmail(core, id).await,
        extra_hosts: if choice.challenge == challenge::DNS_01 {
            d.hosts.clone()
        } else {
            hosts_in_order(&d, log).await
        },
    };
    super::ownership::check_order(core, &request, requested_by).await?;
    if choice.challenge == challenge::DNS_01 {
        // The panel publishes the TXT records through the provider; the site need not be
        // reachable from the internet, so no reachability probe.
        let loaded = challenge::load_provider(core, choice.provider).await?;
        let Some(provider) = loaded.automatic() else {
            return Err(CoreError::invalid(
                "DNS: dns-01 needs an automatic DNS provider, not a manual one",
            ));
        };
        let stored = super::wildcard::issue_with_provider(core, &request, provider)
            .await
            .map_err(tls_error)?;
        let cert = install(core, id, stored, "letsencrypt", renewal, false).await?;
        if remember {
            challenge::persist(core, id, &choice).await?;
        }
        log.detail("issuer", &cert.issuer);
        log.detail("expires_at", cert.expires_at);
        return get(core, id).await;
    }
    // Behind Cloudflare the HTTP-01 request goes through Cloudflare's settings; check that the
    // file comes back before asking Let's Encrypt (failed orders count against rate limits).
    if behind_cloudflare(core, id).await {
        let probe = super::probe::reachable(core, id).await?;
        log.detail("behind_cloudflare", true);
        log.detail("probe", probe.hint.unwrap_or("ok"));
        if probe.blocks_order() {
            return Err(super::probe::unreachable_error(&probe));
        }
    }
    let contact = acme_contact(core).await;
    let host = core.host();
    let stored = tls_blocking(move || host.tls_issue(&request, contact.as_deref())).await?;
    let cert = install(core, id, stored, "letsencrypt", renewal, false).await?;
    if remember {
        challenge::persist(core, id, &choice).await?;
    }
    log.detail("issuer", &cert.issuer);
    log.detail("expires_at", cert.expires_at);
    get(core, id).await
}

/// Whether the order names `www.<name>`: only when the domain serves it and the name resolves.
/// A name without a DNS record fails the whole order ("ACME order is not ready"); the
/// certificate then covers the domain alone and the next renewal adds `www.` once it resolves.
async fn www_in_order(d: &super::Domain, log: &mut Entry) -> bool {
    if !d.www {
        return false;
    }
    let www = format!("www.{}", d.name);
    if super::dns::resolves(&www).await {
        return true;
    }
    log.detail("www_skipped", format!("{www} has no DNS record"));
    false
}

/// The extra host names of the order: only those that resolve (a name without a DNS record fails
/// the whole order), like `www.`. The others stay out until a later order.
async fn hosts_in_order(d: &super::Domain, log: &mut Entry) -> Vec<String> {
    let ok = super::probe::resolving_hosts(&d.hosts).await;
    let skipped: Vec<&String> = d.hosts.iter().filter(|h| !ok.contains(h)).collect();
    if !skipped.is_empty() {
        log.detail(
            "hosts_skipped",
            skipped
                .iter()
                .map(|h| h.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        );
    }
    ok
}

/// The domain's names resolve to Cloudflare now (falls back to the last check's answer).
pub(super) async fn behind_cloudflare(core: &Core, id: i64) -> bool {
    match super::check_dns(core, id).await {
        Ok(c) => c.behind_cloudflare,
        Err(_) => get(core, id)
            .await
            .is_ok_and(|d| d.domain.behind_cloudflare),
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct UploadCertificate {
    #[serde(default)]
    pub id: i64,
    /// PEM private key (never logged or returned).
    pub private_key: String,
    /// PEM certificate chain, leaf first.
    pub certificate: String,
}

/// Validates and serves a custom certificate (key must match, chain ordered, names covered).
pub async fn upload(
    core: &Core,
    actor: &Actor,
    input: UploadCertificate,
) -> CoreResult<DomainView> {
    crate::core::access::domain(core, actor, input.id).await?;
    let mut log = entry("ssl.upload", input.id);
    let result = store_upload(core, &mut log, input).await;
    log.finish(core, actor, result).await
}

async fn store_upload(
    core: &Core,
    log: &mut Entry,
    input: UploadCertificate,
) -> CoreResult<DomainView> {
    let _guard = TLS.lock().await;
    let d = get(core, input.id).await?.domain;
    log.label(&d.name);
    log.set_subscription(d.subscription_id);
    if input.private_key.len() > 64 * 1024 || input.certificate.len() > 256 * 1024 {
        return Err(CoreError::invalid("certificate or key is too large"));
    }
    let host = core.host();
    let (name, www) = (d.name.clone(), d.www);
    let stored =
        tls_blocking(move || host.tls_upload(&name, www, &input.private_key, &input.certificate))
            .await?;
    let cert = install(core, input.id, stored, "custom", false, false).await?;
    log.detail("issuer", &cert.issuer);
    log.detail("expires_at", cert.expires_at);
    get(core, input.id).await
}

/// Stops serving HTTPS for the domain and deletes its stored certificates.
pub async fn remove_certificate(core: &Core, actor: &Actor, id: i64) -> CoreResult<DomainView> {
    crate::core::access::domain(core, actor, id).await?;
    let mut log = entry("ssl.remove", id);
    let result = async {
        let _guard = TLS.lock().await;
        let mut tx = core.db.begin().await?;
        let d = domain_row(&mut tx, id).await?;
        log.label(&d.name);
        log.set_subscription(d.subscription_id);
        let owner = lock_owner(&mut tx, d.subscription_id).await?;
        if certificate(&mut tx, id).await?.is_none() {
            return Err(CoreError::not_found("certificate"));
        }
        apply_confs(core, vec![conf(&owner, &d, None)]).await?;
        sqlx::query("DELETE FROM certificates WHERE domain_id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        crate::core::mail::refresh_tls(core).await;
        let host = core.host();
        let name = d.name.clone();
        tls_blocking(move || host.tls_remove(&name)).await?;
        super::webmail_cert::ensure_later(core, id);
        get(core, id).await
    }
    .await;
    log.finish(core, actor, result).await
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SslOptions {
    #[serde(default)]
    pub id: i64,
    pub force_https: Option<bool>,
    pub hsts: Option<bool>,
    pub http3: Option<bool>,
    /// Only for Let's Encrypt certificates.
    pub auto_renew: Option<bool>,
}

/// Changes the HTTPS toggles (kept even without a certificate; they apply once one exists).
pub async fn configure(core: &Core, actor: &Actor, input: SslOptions) -> CoreResult<DomainView> {
    crate::core::access::domain(core, actor, input.id).await?;
    let mut log = entry("ssl.configure", input.id);
    for (key, value) in [
        ("force_https", input.force_https),
        ("hsts", input.hsts),
        ("http3", input.http3),
        ("auto_renew", input.auto_renew),
    ] {
        if let Some(v) = value {
            log.detail(key, v);
        }
    }
    let result = async {
        let _guard = TLS.lock().await;
        let mut tx = core.db.begin().await?;
        let d = domain_row(&mut tx, input.id).await?;
        log.label(&d.name);
        log.set_subscription(d.subscription_id);
        let owner = lock_owner(&mut tx, d.subscription_id).await?;
        let cert = certificate(&mut tx, input.id).await?;
        if d.tailnet_only && input.http3 == Some(true) {
            return Err(CoreError::invalid(format!(
                "{} is private: private domains have no HTTP/3",
                d.name
            )));
        }
        if let Some(auto) = input.auto_renew {
            match &cert {
                // Self-signed: off means "never replace it with Let's Encrypt".
                Some(c) if c.source == "letsencrypt" || c.source == "selfsigned" => {
                    sqlx::query("UPDATE certificates SET auto_renew = $2 WHERE domain_id = $1")
                        .bind(input.id)
                        .bind(auto)
                        .execute(&mut *tx)
                        .await?;
                }
                _ => {
                    return Err(CoreError::invalid(
                        "auto-renew applies to Let's Encrypt and temporary self-signed certificates only",
                    ));
                }
            }
        }
        let d = sqlx::query_as::<_, super::Domain>(
            "UPDATE domains SET force_https = COALESCE($2, force_https),
                                hsts = COALESCE($3, hsts), http3 = COALESCE($4, http3)
             WHERE id = $1 RETURNING *",
        )
        .bind(input.id)
        .bind(input.force_https)
        .bind(input.hsts)
        .bind(input.http3)
        .fetch_one(&mut *tx)
        .await?;
        apply_confs(core, vec![conf(&owner, &d, cert.as_ref())]).await?;
        tx.commit().await?;
        get(core, input.id).await
    }
    .await;
    log.finish(core, actor, result).await
}

/// One certificate in the admin overview.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct CertificateOverview {
    pub domain_id: i64,
    pub domain: String,
    pub kind: String,
    pub subscription_id: i64,
    pub subscription_domain: String,
    pub source: String,
    pub issuer: String,
    pub names: Vec<String>,
    pub expires_at: DateTime<Utc>,
    pub auto_renew: bool,
    pub issued_at: DateTime<Utc>,
    pub last_renewal_at: Option<DateTime<Utc>>,
    pub last_renewal_error: Option<String>,
    pub wildcard: bool,
}

/// Every certificate, soonest expiry first.
pub async fn list_certificates(core: &Core) -> CoreResult<Vec<CertificateOverview>> {
    Ok(sqlx::query_as::<_, CertificateOverview>(
        "SELECT c.domain_id, d.name AS domain, d.kind, d.subscription_id,
                COALESCE(s.name, s.domain) AS subscription_domain, c.source, c.issuer, c.names, c.expires_at,
                c.auto_renew, c.issued_at, c.last_renewal_at, c.last_renewal_error,
                c.wildcard
         FROM certificates c
         JOIN domains d ON d.id = c.domain_id
         JOIN subscriptions s ON s.id = d.subscription_id
         ORDER BY c.expires_at, d.name",
    )
    .fetch_all(&core.db)
    .await?)
}

/// Certificates recorded before the stored names were read from the certificate itself list
/// the requested names (an uploaded certificate covering `webmail.<domain>` or `*.<domain>`
/// did not say so). Reads the SANs of every stored chain (through the helper) and corrects the
/// records; the vhosts of changed domains are rendered again and mail picks its SNI
/// certificates anew. Cheap and idempotent: runs before every renewal pass.
pub(crate) async fn refresh_names(core: &Core) -> CoreResult<usize> {
    let mut changed: Vec<i64> = Vec::new();
    let tables = [
        (
            "SELECT c.domain_id, c.names, c.fullchain_path, d.subscription_id FROM certificates c
             JOIN domains d ON d.id = c.domain_id",
            "UPDATE certificates SET names = $2 WHERE domain_id = $1",
        ),
        (
            "SELECT c.domain_id, c.names, c.fullchain_path, d.subscription_id
             FROM webmail_certificates c JOIN domains d ON d.id = c.domain_id
             WHERE c.fullchain_path IS NOT NULL",
            "UPDATE webmail_certificates SET names = $2 WHERE domain_id = $1",
        ),
    ];
    for (select, update) in tables {
        let rows: Vec<(i64, Vec<String>, String, i64)> =
            sqlx::query_as(select).fetch_all(&core.db).await?;
        if rows.is_empty() {
            continue;
        }
        let paths: Vec<std::path::PathBuf> = rows.iter().map(|r| r.2.clone().into()).collect();
        let host = core.host();
        let names = tls_blocking(move || host.tls_names(&paths)).await?;
        for ((id, old, _, sub), new) in rows.into_iter().zip(names) {
            let Some(new) = new.filter(|n| !n.is_empty() && *n != old) else {
                continue;
            };
            sqlx::query(update)
                .bind(id)
                .bind(&new)
                .execute(&core.db)
                .await?;
            if !changed.contains(&sub) {
                changed.push(sub);
            }
        }
    }
    for sub in &changed {
        let mut tx = core.db.begin().await?;
        super::resync(core, &mut tx, *sub).await?;
        tx.commit().await?;
    }
    if !changed.is_empty() {
        crate::core::mail::refresh_tls(core).await;
    }
    Ok(changed.len())
}
