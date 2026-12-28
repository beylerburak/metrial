//! Temporary self-signed certificates: HTTPS for a domain the panel cannot get Let's Encrypt for
//! yet (an imported site tested through the hosts file before the DNS moves: WordPress and most
//! applications redirect to `https://`, so a site without any certificate cannot be tried).
//!
//! The panel generates the key and certificate (ECDSA P-256, 90 days, the domain and `www.`),
//! stores them like an upload with source `selfsigned` and serves them. Browsers warn once. An
//! hourly pass replaces every self-signed certificate with Let's Encrypt as soon as the domain's
//! A/AAAA records point here, and makes a fresh self-signed one when the old one gets close to
//! its end while the DNS still points elsewhere. Never replaces a real certificate.

use std::time::Duration;

use chrono::Utc;
use serde::Serialize;

use super::{
    DomainView, check_dns, get,
    ssl::{TLS, install, obtain, tls_blocking},
};
use crate::core::{Actor, Core, CoreError, CoreResult, actions::Entry};

/// Validity of a generated certificate; renewed below 30 days like Let's Encrypt.
const VALID_DAYS: i64 = 90;
const RENEW_BELOW_DAYS: i64 = 30;

/// `(key PEM, certificate PEM)` for `names` (the first one is the subject).
pub(crate) fn generate(names: &[String]) -> Result<(String, String), String> {
    let key = rcgen::KeyPair::generate().map_err(|e| e.to_string())?;
    let mut params = rcgen::CertificateParams::new(names.to_vec()).map_err(|e| e.to_string())?;
    let ymd = |d: chrono::DateTime<Utc>| {
        use chrono::Datelike;
        rcgen::date_time_ymd(d.year(), d.month() as u8, d.day() as u8)
    };
    params.not_before = ymd(Utc::now() - chrono::Duration::days(1));
    params.not_after = ymd(Utc::now() + chrono::Duration::days(VALID_DAYS));
    params.distinguished_name = rcgen::DistinguishedName::new();
    if let Some(first) = names.first() {
        params
            .distinguished_name
            .push(rcgen::DnType::CommonName, first.as_str());
    }
    params.distinguished_name.push(
        rcgen::DnType::OrganizationName,
        "metrial temporary self-signed",
    );
    let cert = params.self_signed(&key).map_err(|e| e.to_string())?;
    Ok((key.serialize_pem(), cert.pem()))
}

/// Generates and serves a self-signed certificate for the domain (and `www.` when served).
/// Called with [`TLS`] held.
async fn install_generated(
    core: &Core,
    id: i64,
    requested_by: Option<&Actor>,
) -> CoreResult<DomainView> {
    let d = get(core, id).await?.domain;
    let mut names = vec![d.name.clone()];
    if d.www {
        names.push(format!("www.{}", d.name));
    }
    names.extend(d.hosts.iter().cloned());
    if let Some(actor) = requested_by {
        super::ownership::check_certificate(core, &names, actor).await?;
    }
    let (key, chain) = generate(&names).map_err(CoreError::Internal)?;
    let host = core.host();
    let (name, www) = (d.name.clone(), d.www);
    let stored = tls_blocking(move || host.tls_upload(&name, www, &key, &chain)).await?;
    install(core, id, stored, "selfsigned", false, false).await?;
    get(core, id).await
}

/// Serves the domain over HTTPS with a temporary self-signed certificate. Refused when it
/// already has a Let's Encrypt or uploaded certificate (a real one is never downgraded); a
/// self-signed one is generated anew.
pub async fn self_signed(core: &Core, actor: &Actor, id: i64) -> CoreResult<DomainView> {
    self_signed_with_request(core, actor, id, super::reservation::user_request(actor)).await
}

/// Provides temporary HTTPS for an imported site, including before DNS cutover.
pub(crate) async fn self_signed_for_import(
    core: &Core,
    actor: &Actor,
    id: i64,
) -> CoreResult<DomainView> {
    self_signed_with_request(core, actor, id, None).await
}

async fn self_signed_with_request(
    core: &Core,
    actor: &Actor,
    id: i64,
    requested_by: Option<&Actor>,
) -> CoreResult<DomainView> {
    crate::core::access::domain(core, actor, id).await?;
    let mut log = Entry::new("ssl.self_signed");
    log.set_target("domain", id);
    let result = async {
        let _guard = TLS.lock().await;
        let v = get(core, id).await?;
        log.label(&v.domain.name);
        log.set_subscription(v.domain.subscription_id);
        super::require_public(&v.domain)?;
        if v.domain.kind == "redirect" {
            return Err(CoreError::invalid("a redirect has no certificate"));
        }
        if let Some(c) = &v.certificate
            && c.source != "selfsigned"
        {
            return Err(CoreError::conflict(
                "the domain already has a certificate; remove it first",
            ));
        }
        install_generated(core, id, requested_by).await
    }
    .await;
    log.finish(core, actor, result).await
}

#[derive(Debug, Default, Serialize)]
pub struct ReplaceReport {
    pub checked: usize,
    /// Replaced by Let's Encrypt.
    pub replaced: Vec<String>,
    /// Still pointing elsewhere: a fresh self-signed certificate.
    pub regenerated: Vec<String>,
}

/// The hourly pass (see the module docs). Each replacement or regeneration is one action-log
/// entry; a failed Let's Encrypt attempt keeps the self-signed certificate and its error.
pub async fn replace_due(core: &Core, actor: &Actor) -> CoreResult<ReplaceReport> {
    crate::core::access::require_admin(actor)?;
    let rows: Vec<(i64, String, chrono::DateTime<Utc>, String, bool, bool)> = sqlx::query_as(
        "SELECT c.domain_id, d.name, c.expires_at, d.acme_challenge, c.auto_renew, d.tailnet_only
         FROM certificates c
         JOIN domains d ON d.id = c.domain_id
         WHERE c.source = 'selfsigned' ORDER BY d.name",
    )
    .fetch_all(&core.db)
    .await?;
    let mut report = ReplaceReport {
        checked: rows.len(),
        ..Default::default()
    };
    for (id, name, expires_at, challenge, auto_renew, private) in rows {
        // Automatic renewal off (a mail-only domain, a site served elsewhere): the self-signed
        // certificate is only kept fresh, Let's Encrypt is never asked.
        if !auto_renew {
            if expires_at - Utc::now() < chrono::Duration::days(RENEW_BELOW_DAYS) {
                let mut log = Entry::new("ssl.self_signed");
                log.set_target("domain", id);
                log.label(&name);
                let result = async {
                    let _guard = TLS.lock().await;
                    install_generated(core, id, None).await
                }
                .await;
                if log.finish(core, actor, result).await.is_ok() {
                    report.regenerated.push(name);
                }
            }
            continue;
        }
        let dns = check_dns(core, id).await.ok();
        // A dns-01 domain needs no DNS pointing here: its order never reaches the server. A
        // private one cannot be verified over HTTP, wherever its DNS points.
        let mut points_here =
            challenge == "dns-01" || (!private && dns.as_ref().is_some_and(|c| c.status == "ok"));
        // Behind Cloudflare the records show Cloudflare: the probe tells whether Let's Encrypt
        // reaches this server through it. A failure is kept on the certificate, unlogged (hourly).
        if !points_here && dns.as_ref().is_some_and(|c| c.behind_cloudflare) {
            match super::probe::reachable(core, id).await {
                Ok(p) if p.reachable => points_here = true,
                Ok(p) => {
                    let _ = sqlx::query(
                        "UPDATE certificates SET last_renewal_error = $2
                         WHERE domain_id = $1 AND source = 'selfsigned'",
                    )
                    .bind(id)
                    .bind(super::probe::unreachable_error(&p).to_string())
                    .execute(&core.db)
                    .await;
                }
                Err(e) => eprintln!("tls probe {name}: {e}"),
            }
        }
        if points_here {
            let mut log = Entry::new("ssl.issue");
            log.set_target("domain", id);
            log.detail("replaces", "selfsigned");
            // The DNS readiness check above is part of maintenance. The user-request
            // preflight is skipped for both automatic replacement and regeneration.
            let attempt = obtain(core, &mut log, id, false, None).await;
            match log.finish(core, actor, attempt).await {
                Ok(_) => report.replaced.push(name),
                Err(e) => {
                    let _ = sqlx::query(
                        "UPDATE certificates SET last_renewal_at = now(), last_renewal_error = $2
                         WHERE domain_id = $1 AND source = 'selfsigned'",
                    )
                    .bind(id)
                    .bind(e.to_string())
                    .execute(&core.db)
                    .await;
                }
            }
        } else if expires_at - Utc::now() < chrono::Duration::days(RENEW_BELOW_DAYS) {
            let mut log = Entry::new("ssl.self_signed");
            log.set_target("domain", id);
            log.label(&name);
            let result = async {
                let _guard = TLS.lock().await;
                install_generated(core, id, None).await
            }
            .await;
            if log.finish(core, actor, result).await.is_ok() {
                report.regenerated.push(name);
            }
        }
    }
    Ok(report)
}

/// Starts the hourly pass (first one five minutes after startup).
pub fn start_replacement(core: &Core) {
    let worker = core.clone();
    core.spawn(async move {
        let mut wait = 5 * 60;
        loop {
            tokio::time::sleep(Duration::from_secs(wait)).await;
            wait = 60 * 60;
            match replace_due(&worker, &Actor::System).await {
                Ok(r) if !r.replaced.is_empty() || !r.regenerated.is_empty() => eprintln!(
                    "tls: {} self-signed replaced by Let's Encrypt, {} regenerated",
                    r.replaced.len(),
                    r.regenerated.len()
                ),
                Ok(_) => {}
                Err(e) => eprintln!("tls self-signed pass: {e}"),
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_certificate_passes_the_store_checks() {
        let names = vec!["a.example".to_string(), "www.a.example".to_string()];
        let (key, chain) = generate(&names).unwrap();
        let now = Utc::now().timestamp();
        let info = crate::hosting::tls::validate_pem(&key, &chain, &names, now).unwrap();
        assert!(info.expires_at > now + 80 * 86_400);
        assert!(info.domains.contains(&"www.a.example".to_string()));
        // The import's usability check leaves such a certificate behind (it is not public).
        assert_eq!(
            crate::core::import::cert::usable(&chain, "a.example").unwrap_err(),
            "self-signed certificate"
        );
    }
}
