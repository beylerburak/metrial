//! The certificate of `webmail.<domain>` on its own, for a mail domain with webmail whose
//! domain certificate does not cover that name: a custom certificate for the domain and `www.`
//! only, or no certificate at all because the apex points elsewhere (proxied by Cloudflare, not
//! validatable). It is ordered for `webmail.<domain>` alone, independent of the domain's order:
//! DNS-01 when the domain has a DNS provider with an API, otherwise HTTP-01 once the reachability
//! probe gets the challenge file back through that name. Stored under `webmail.<domain>` in the
//! TLS store, recorded in `webmail_certificates`, renewed by the daily renewal pass.
//!
//! Without a covering certificate the webmail block stays on plain HTTP: nginx never presents
//! another name's certificate for it (`domains::render::webmail_certificate`; unknown SNI names
//! reach the installer's default server, which rejects the handshake).

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::PgConnection;

use super::ssl::{TLS, acme_contact, tls_blocking, tls_error};
use super::{apply_confs, certificate, conf, domain_row, lock_owner};
use crate::core::{Actor, Core, CoreError, CoreResult, access, actions::Entry, dns_providers};
use crate::hosting::{
    tls::{CertificateInfo, IssueRequest, StoredCertificate, name_covered, needs_renewal},
    webmail_host,
};

/// The webmail certificate state of one mail domain.
#[derive(Debug, Clone, Serialize)]
pub struct WebmailCertificate {
    pub domain_id: i64,
    pub domain: String,
    /// `webmail.<domain>`.
    pub host: String,
    /// `domain` (the domain's certificate covers the name), `own` (a certificate of its own),
    /// `none` (served on plain HTTP).
    pub covered_by: &'static str,
    pub issuer: Option<String>,
    pub expires_at: Option<DateTime<Utc>>,
    /// Why the last attempt failed (`null` after a success).
    pub last_error: Option<String>,
    pub last_attempt_at: Option<DateTime<Utc>>,
}

#[derive(Debug, sqlx::FromRow)]
struct Row {
    issuer: Option<String>,
    names: Vec<String>,
    expires_at: Option<DateTime<Utc>>,
    private_key_path: Option<String>,
    fullchain_path: Option<String>,
    last_error: Option<String>,
    last_attempt_at: DateTime<Utc>,
}

impl Row {
    fn stored(&self) -> Option<StoredCertificate> {
        Some(StoredCertificate {
            private_key: self.private_key_path.clone()?.into(),
            fullchain: self.fullchain_path.clone()?.into(),
            info: CertificateInfo {
                domains: self.names.clone(),
                expires_at: self.expires_at?.timestamp(),
                issuer: self.issuer.clone().unwrap_or_default(),
            },
        })
    }
}

async fn row(conn: &mut PgConnection, domain_id: i64) -> CoreResult<Option<Row>> {
    Ok(
        sqlx::query_as::<_, Row>("SELECT * FROM webmail_certificates WHERE domain_id = $1")
            .bind(domain_id)
            .fetch_optional(conn)
            .await?,
    )
}

/// The webmail certificates of the named domains (those with one), by domain name.
pub(crate) async fn stored_by_name(
    conn: &mut PgConnection,
    names: &[String],
) -> CoreResult<HashMap<String, StoredCertificate>> {
    if names.is_empty() {
        return Ok(HashMap::new());
    }
    #[derive(sqlx::FromRow)]
    struct Named {
        domain_name: String,
        #[sqlx(flatten)]
        row: Row,
    }
    let rows: Vec<Named> = sqlx::query_as(
        "SELECT d.name AS domain_name, w.* FROM webmail_certificates w
         JOIN domains d ON d.id = w.domain_id WHERE d.name = ANY($1)",
    )
    .bind(names)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|n| Some((n.domain_name, n.row.stored()?)))
        .collect())
}

/// Mail domains whose `webmail.<domain>` the panel serves (same rule as
/// `mail::patch_confs`): `(id, name, subscription_id)`.
async fn served(core: &Core, only: Option<i64>) -> CoreResult<Vec<(i64, String, i64)>> {
    if !core.hosting.webmail {
        return Ok(Vec::new());
    }
    Ok(sqlx::query_as(
        "SELECT d.id, d.name, d.subscription_id FROM mail_domains md
         JOIN domains d ON d.id = md.domain_id
         WHERE md.enabled AND d.kind = ANY($1) AND d.redirect_url IS NULL
           AND ($2::BIGINT IS NULL OR d.id = $2)
           AND NOT EXISTS (SELECT 1 FROM domains t WHERE t.name = 'webmail.' || d.name)
         ORDER BY d.name",
    )
    .bind(crate::core::mail::MAIL_KINDS.map(String::from).to_vec())
    .bind(only)
    .fetch_all(&core.db)
    .await?)
}

/// What to do for one served domain.
#[derive(Debug, PartialEq)]
enum Need {
    /// The domain's certificate covers the name: no certificate of its own (one is dropped).
    Covered,
    /// Order one (none yet, or due for renewal).
    Order,
    /// Its own certificate is fine.
    Fine,
}

fn need(
    domain_names: Option<&[String]>,
    own: Option<&CertificateInfo>,
    host: &str,
    now: i64,
) -> Need {
    if domain_names.is_some_and(|n| name_covered(n, host)) {
        return Need::Covered;
    }
    match own {
        Some(info) if name_covered(&info.domains, host) && !needs_renewal(info, now) => Need::Fine,
        _ => Need::Order,
    }
}

/// `metrial mail webmail-cert issue <domain>`: orders (or renews) the certificate of
/// `webmail.<domain>` now. Nothing is ordered when the domain's certificate covers the name.
pub async fn issue(core: &Core, actor: &Actor, domain_id: i64) -> CoreResult<WebmailCertificate> {
    access::require_admin(actor)?;
    access::domain(core, actor, domain_id).await?;
    let mut log = Entry::new("webmail_cert.issue");
    log.set_target("domain", domain_id);
    let result = async {
        let _guard = TLS.lock().await;
        obtain(
            core,
            &mut log,
            domain_id,
            true,
            super::reservation::user_request(actor),
        )
        .await
    }
    .await;
    log.finish(core, actor, result).await
}

/// The webmail certificate state of a domain (`webmail-cert show`).
pub async fn show(core: &Core, actor: &Actor, domain_id: i64) -> CoreResult<WebmailCertificate> {
    access::require_admin(actor)?;
    access::domain(core, actor, domain_id).await?;
    state(core, domain_id).await
}

async fn state(core: &Core, domain_id: i64) -> CoreResult<WebmailCertificate> {
    let mut conn = core.db.acquire().await?;
    let d = domain_row(&mut conn, domain_id).await?;
    let cert = certificate(&mut conn, domain_id).await?;
    let own = row(&mut conn, domain_id).await?;
    let host = webmail_host(&d.name);
    let covered_by = if cert.as_ref().is_some_and(|c| name_covered(&c.names, &host)) {
        "domain"
    } else if own
        .as_ref()
        .and_then(Row::stored)
        .is_some_and(|s| name_covered(&s.info.domains, &host))
    {
        "own"
    } else {
        "none"
    };
    Ok(WebmailCertificate {
        domain_id,
        domain: d.name,
        host,
        covered_by,
        issuer: own.as_ref().and_then(|r| r.issuer.clone()),
        expires_at: own.as_ref().and_then(|r| r.expires_at),
        last_error: own.as_ref().and_then(|r| r.last_error.clone()),
        last_attempt_at: own.as_ref().map(|r| r.last_attempt_at),
    })
}

/// Background trigger after a change that can leave `webmail.<domain>` uncovered (mail
/// enabled, a domain certificate issued, uploaded or removed): orders when needed. Logged as a
/// system action when something was attempted.
pub(crate) fn ensure_later(core: &Core, domain_id: i64) {
    if !core.hosting.webmail {
        return;
    }
    let worker = core.clone();
    core.spawn(async move {
        if let Err(e) = ensure(&worker, Some(domain_id)).await {
            eprintln!("webmail certificate: {e}");
        }
    });
}

/// One pass (the renewal ticker, or [`ensure_later`] for one domain): drops certificates of
/// their own that are no longer needed and orders the missing or due ones whose name resolves.
/// Returns the `(host, result)` of every order attempted.
pub(crate) async fn ensure(
    core: &Core,
    only: Option<i64>,
) -> CoreResult<Vec<(String, CoreResult<()>)>> {
    let mut out = Vec::new();
    let now = Utc::now().timestamp();
    for (id, name, _) in served(core, only).await? {
        let host = webmail_host(&name);
        let todo = {
            let mut conn = core.db.acquire().await?;
            let cert = certificate(&mut conn, id).await?;
            let own = row(&mut conn, id).await?.and_then(|r| r.stored());
            need(
                cert.as_ref().map(|c| c.names.as_slice()),
                own.as_ref().map(|s| &s.info),
                &host,
                now,
            )
        };
        match todo {
            Need::Fine => {}
            Need::Covered => {
                let _guard = TLS.lock().await;
                if let Err(e) = drop_own(core, id, &host).await {
                    eprintln!("webmail certificate of {host}: {e}");
                }
            }
            // A name with no A/AAAA record cannot be reached by anyone (nor by HTTP-01): the
            // background pass waits for DNS instead of logging the same failure on every
            // apply. An explicit `issue` still tries.
            Need::Order if !super::dns::resolves(&host).await => {}
            Need::Order => {
                let mut log = Entry::new("webmail_cert.issue");
                log.set_target("domain", id);
                let result = async {
                    let _guard = TLS.lock().await;
                    // Scheduled and post-render orders follow the existing mail setup.
                    obtain(core, &mut log, id, false, None).await
                }
                .await;
                let result = log.finish(core, &Actor::System, result).await.map(|_| ());
                out.push((host, result));
            }
        }
    }
    Ok(out)
}

/// Orders and serves the certificate of `webmail.<domain>`; called with [`TLS`] held. With
/// `force` a certificate that is still fine is renewed too.
async fn obtain(
    core: &Core,
    log: &mut Entry,
    id: i64,
    force: bool,
    requested_by: Option<&Actor>,
) -> CoreResult<WebmailCertificate> {
    let d = {
        let mut conn = core.db.acquire().await?;
        domain_row(&mut conn, id).await?
    };
    let host = webmail_host(&d.name);
    log.label(&host);
    log.set_subscription(d.subscription_id);
    if served(core, Some(id)).await?.is_empty() {
        return Err(CoreError::invalid(format!(
            "{host} is not served: the domain needs mail on (and the server webmail)"
        )));
    }
    let (cert, own) = {
        let mut conn = core.db.acquire().await?;
        (
            certificate(&mut conn, id).await?,
            row(&mut conn, id).await?.and_then(|r| r.stored()),
        )
    };
    let now = Utc::now().timestamp();
    match need(
        cert.as_ref().map(|c| c.names.as_slice()),
        own.as_ref().map(|s| &s.info),
        &host,
        now,
    ) {
        Need::Covered => {
            log.detail("covered_by", "domain");
            drop_own(core, id, &host).await?;
            return state(core, id).await;
        }
        Need::Fine if !force => {
            log.detail("covered_by", "own");
            return state(core, id).await;
        }
        _ => {}
    }
    let result = async {
        if let Some(actor) = requested_by {
            super::ownership::check_certificate(core, std::slice::from_ref(&host), actor).await?;
        }
        order(core, log, &d, &host).await
    }
    .await;
    let stored = match result {
        Ok(s) => s,
        Err(e) => {
            record_error(core, id, &e).await;
            return Err(e);
        }
    };
    if let Err(e) = install(core, id, stored).await {
        record_error(core, id, &e).await;
        return Err(e);
    }
    let s = state(core, id).await?;
    log.detail("issuer", s.issuer.clone().unwrap_or_default());
    if let Some(at) = s.expires_at {
        log.detail("expires_at", at);
    }
    Ok(s)
}

/// The ACME order for the name alone: DNS-01 with the domain's DNS provider when it has an API,
/// else HTTP-01 after the probe got the challenge file back through the name.
async fn order(
    core: &Core,
    log: &mut Entry,
    d: &super::Domain,
    host: &str,
) -> CoreResult<StoredCertificate> {
    let request = IssueRequest {
        domain: host.to_string(),
        include_www: false,
        ca_root: core.hosting.acme_ca_root.clone(),
        wildcard: false,
        include_webmail: false,
        extra_hosts: Vec::new(),
    };
    log.detail("directory", &core.hosting.acme_directory_url);
    if let Some(provider_id) = d.dns_provider_id {
        let loaded = dns_providers::load(core, provider_id).await?;
        if let Some(dns) = loaded.automatic() {
            log.detail("method", "dns-01");
            return super::wildcard::issue_with_provider(core, &request, dns)
                .await
                .map_err(tls_error);
        }
    }
    log.detail("method", "http-01");
    // nginx reloads asynchronously: right after the webmail block was added (mail switched on)
    // the old workers may still answer the name with the default server. Retry briefly.
    let mut probe = super::probe::name_reachable(core, host).await?;
    for _ in 0..3 {
        if !probe.blocks_order() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        probe = super::probe::name_reachable(core, host).await?;
    }
    if probe.behind_cloudflare {
        log.detail("behind_cloudflare", true);
    }
    log.detail("probe", probe.hint.unwrap_or("ok"));
    if probe.blocks_order() {
        return Err(super::probe::unreachable_error(&probe));
    }
    // A good answer only proves that one new worker runs: the old ones accept requests until
    // nginx has told them to stop, and the CA's request must not reach one of them.
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    let contact = acme_contact(core).await;
    let h = core.host();
    tls_blocking(move || h.tls_issue(&request, contact.as_deref())).await
}

/// Puts a stored certificate into service: the domain's vhost is rendered with it (nginx tested
/// and reloaded) before the record is committed; older generations go afterwards. On failure
/// the new generation is deleted and the old one keeps serving.
async fn install(core: &Core, id: i64, stored: StoredCertificate) -> CoreResult<()> {
    let host_name;
    let result = async {
        let mut tx = core.db.begin().await?;
        let d = domain_row(&mut tx, id).await?;
        let owner = lock_owner(&mut tx, d.subscription_id).await?;
        let cert = certificate(&mut tx, id).await?;
        let expires = DateTime::from_timestamp(stored.info.expires_at, 0)
            .ok_or_else(|| CoreError::invalid("certificate expiry out of range"))?;
        let mut c = conf(&owner, &d, cert.as_ref());
        c.webmail_cert = Some(stored.clone());
        apply_confs(core, vec![c]).await?;
        sqlx::query(
            "INSERT INTO webmail_certificates (domain_id, issuer, names, expires_at,
                 private_key_path, fullchain_path, issued_at, last_attempt_at, last_error)
             VALUES ($1, $2, $3, $4, $5, $6, now(), now(), NULL)
             ON CONFLICT (domain_id) DO UPDATE SET
                 issuer = EXCLUDED.issuer, names = EXCLUDED.names,
                 expires_at = EXCLUDED.expires_at,
                 private_key_path = EXCLUDED.private_key_path,
                 fullchain_path = EXCLUDED.fullchain_path, issued_at = now(),
                 last_attempt_at = now(), last_error = NULL",
        )
        .bind(id)
        .bind(&stored.info.issuer)
        .bind(&stored.info.domains)
        .bind(expires)
        .bind(stored.private_key.display().to_string())
        .bind(stored.fullchain.display().to_string())
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok::<_, CoreError>(webmail_host(&d.name))
    }
    .await;
    let h = core.host();
    match result {
        Ok(name) => {
            host_name = name;
            let keep = stored.fullchain.clone();
            if let Err(e) = tls_blocking(move || h.tls_retire(&host_name, &keep)).await {
                eprintln!("tls: cannot retire old webmail certificates: {e}");
            }
            Ok(())
        }
        Err(e) => {
            let current: Option<String> = sqlx::query_scalar(
                "SELECT fullchain_path FROM webmail_certificates WHERE domain_id = $1",
            )
            .bind(id)
            .fetch_optional(&core.db)
            .await
            .ok()
            .flatten()
            .flatten();
            // The store folder of the new generation (`<tls_dir>/webmail.<domain>/<gen>/`).
            let name = stored
                .fullchain
                .parent()
                .and_then(|g| g.parent())
                .and_then(|s| s.file_name())
                .map(|n| n.to_string_lossy().into_owned());
            if let Some(name) = name {
                let keep: std::path::PathBuf = current.unwrap_or_default().into();
                let _ = tls_blocking(move || h.tls_retire(&name, &keep)).await;
            }
            Err(e)
        }
    }
}

async fn record_error(core: &Core, id: i64, error: &CoreError) {
    let _ = sqlx::query(
        "INSERT INTO webmail_certificates (domain_id, last_attempt_at, last_error)
         VALUES ($1, now(), $2)
         ON CONFLICT (domain_id) DO UPDATE SET last_attempt_at = now(), last_error = $2",
    )
    .bind(id)
    .bind(error.to_string())
    .execute(&core.db)
    .await;
}

/// Drops the certificate of its own (the domain's covers the name now): the vhost is rendered
/// without it, then the record and the stored files go. Called with [`TLS`] held.
async fn drop_own(core: &Core, id: i64, host: &str) -> CoreResult<()> {
    let mut tx = core.db.begin().await?;
    let Some(own) = row(&mut tx, id).await? else {
        return Ok(());
    };
    let d = domain_row(&mut tx, id).await?;
    let owner = lock_owner(&mut tx, d.subscription_id).await?;
    sqlx::query("DELETE FROM webmail_certificates WHERE domain_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if own.fullchain_path.is_some() {
        let cert = certificate(&mut tx, id).await?;
        // patch_confs loads webmail certificates from the database: commit the delete first.
        tx.commit().await?;
        apply_confs(core, vec![conf(&owner, &d, cert.as_ref())]).await?;
        let (h, name) = (core.host(), host.to_string());
        tls_blocking(move || h.tls_remove(&name)).await?;
    } else {
        tx.commit().await?;
    }
    Ok(())
}

/// Webmail certificate stores to delete with the given domains (their records go with the
/// domain rows): `webmail.<name>` of those that have one, unless a domain of that name owns the
/// folder now.
pub(crate) async fn stores_of(
    conn: &mut PgConnection,
    domain_ids: &[i64],
) -> CoreResult<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT 'webmail.' || d.name FROM webmail_certificates w JOIN domains d ON d.id = w.domain_id
         WHERE w.domain_id = ANY($1) AND w.fullchain_path IS NOT NULL
           AND NOT EXISTS (SELECT 1 FROM domains t WHERE t.name = 'webmail.' || d.name)",
    )
    .bind(domain_ids)
    .fetch_all(conn)
    .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(names: &[&str], expires_at: i64) -> CertificateInfo {
        CertificateInfo {
            domains: names.iter().map(|n| n.to_string()).collect(),
            expires_at,
            issuer: String::new(),
        }
    }

    #[test]
    fn a_certificate_of_its_own_only_when_the_domains_does_not_cover_webmail() {
        let host = "webmail.a.test";
        let now = 1_000_000_000;
        let later = now + 90 * 86_400;
        let names = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // A wildcard or a certificate ordered with webmail covers it.
        let wild = names(&["*.a.test", "a.test"]);
        assert_eq!(need(Some(&wild), None, host, now), Need::Covered);
        let own = info(&[host], later);
        assert_eq!(
            need(
                Some(&names(&["a.test", "webmail.a.test"])),
                Some(&own),
                host,
                now
            ),
            Need::Covered
        );
        // A custom certificate for the domain and www only, or none at all (apex elsewhere).
        let custom = names(&["a.test", "www.a.test"]);
        assert_eq!(need(Some(&custom), None, host, now), Need::Order);
        assert_eq!(need(None, None, host, now), Need::Order);
        assert_eq!(need(None, Some(&own), host, now), Need::Fine);
        assert_eq!(need(Some(&custom), Some(&own), host, now), Need::Fine);
        // Due for renewal, or for another name.
        assert_eq!(
            need(None, Some(&info(&[host], now + 86_400)), host, now),
            Need::Order
        );
        assert_eq!(
            need(None, Some(&info(&["webmail.b.test"], later)), host, now),
            Need::Order
        );
    }
}
