//! Automatic renewal of Let's Encrypt certificates: a daily pass over certificates with
//! auto-renew on, using the engine's renewal rule (less than 30 days left).

use std::time::Duration;

use chrono::Utc;
use serde::Serialize;

use super::ssl::obtain;
use crate::core::{
    Actor, Core, CoreResult,
    actions::Entry,
    notifications::{self, NewNotification},
};
use crate::hosting::tls::{CertificateInfo, needs_renewal};

/// Notification kind for a failed automatic renewal.
pub const RENEW_FAILED: &str = "certificate.renew_failed";

#[derive(Debug, Default, Serialize)]
pub struct RenewFailure {
    pub domain: String,
    pub error: String,
}

#[derive(Debug, Default, Serialize)]
pub struct RenewReport {
    /// Auto-renewing certificates looked at.
    pub checked: usize,
    pub renewed: Vec<String>,
    pub failed: Vec<RenewFailure>,
}

/// Renews every due certificate. Each attempt is one `ssl.renew` action-log entry (failures
/// included) and the error is kept on the certificate for the UI. First the stored names are
/// read again from the certificates; last, `webmail.<domain>` names no certificate covers get
/// one of their own and those due are renewed (`webmail_cert.issue` entries).
pub async fn renew_due(core: &Core, actor: &Actor) -> CoreResult<RenewReport> {
    crate::core::access::require_operator(actor)?;
    if let Err(e) = super::ssl::refresh_names(core).await {
        eprintln!("tls: cannot refresh certificate names: {e}");
    }
    let mut due: Vec<(i64, String, chrono::DateTime<Utc>, i64)> = sqlx::query_as(
        "SELECT c.domain_id, d.name, c.expires_at, d.subscription_id FROM certificates c
         JOIN domains d ON d.id = c.domain_id
         WHERE c.source = 'letsencrypt' AND c.auto_renew
         ORDER BY c.expires_at",
    )
    .fetch_all(&core.db)
    .await?;
    // Staff leave trusted subscriptions to the scheduled renewal and to admins.
    let hidden = crate::core::access::hidden_subscriptions(core, actor).await?;
    due.retain(|d| !hidden.contains(&d.3));
    let now = Utc::now().timestamp();
    let mut report = RenewReport {
        checked: due.len(),
        ..Default::default()
    };
    for (id, name, expires_at, subscription_id) in due {
        let info = CertificateInfo {
            domains: vec![],
            expires_at: expires_at.timestamp(),
            issuer: String::new(),
        };
        if !needs_renewal(&info, now) {
            continue;
        }
        let mut log = Entry::new("ssl.renew");
        log.set_target("domain", id);
        log.label(&name);
        log.detail("expires_at", expires_at);
        // The operator who runs `ssl renew` is recorded for audit. Renewal uses the
        // existing configuration with the same preflight policy as the scheduled job.
        let attempt = obtain(core, &mut log, id, true, None).await;
        match log.finish(core, actor, attempt).await {
            Ok(_) => report.renewed.push(name),
            Err(e) => {
                let error = e.to_string();
                let _ = sqlx::query(
                    "UPDATE certificates SET last_renewal_at = now(), last_renewal_error = $2
                     WHERE domain_id = $1",
                )
                .bind(id)
                .bind(&error)
                .execute(&core.db)
                .await;
                // At most one notification per domain and day.
                notifications::push(
                    core,
                    NewNotification {
                        kind: RENEW_FAILED,
                        subscription_id: Some(subscription_id),
                        label: name.clone(),
                        detail: serde_json::json!({
                            "error": error,
                            "expires_at": expires_at,
                            "domain_id": id,
                        }),
                        dedupe_key: Some(format!(
                            "{RENEW_FAILED}:{id}:{}",
                            Utc::now().date_naive()
                        )),
                    },
                )
                .await;
                report.failed.push(RenewFailure {
                    domain: name,
                    error,
                });
            }
        }
    }
    for (host, result) in super::webmail_cert::ensure(core, None).await? {
        report.checked += 1;
        match result {
            Ok(()) => report.renewed.push(host),
            Err(e) => report.failed.push(RenewFailure {
                domain: host,
                error: e.to_string(),
            }),
        }
    }
    Ok(report)
}

/// Starts the background renewal ticker: first pass a minute after startup, then daily.
pub fn start_renewal(core: &Core) {
    let worker = core.clone();
    core.spawn(async move {
        let mut first = true;
        loop {
            let wait = if first { 60 } else { 24 * 60 * 60 };
            first = false;
            tokio::time::sleep(Duration::from_secs(wait)).await;
            match renew_due(&worker, &Actor::System).await {
                Ok(r) if !r.renewed.is_empty() || !r.failed.is_empty() => eprintln!(
                    "tls renewal: {} renewed, {} failed",
                    r.renewed.len(),
                    r.failed.len()
                ),
                Ok(_) => {}
                Err(e) => eprintln!("tls renewal: {e}"),
            }
            crate::core::mail::migration::renew_hosts(&worker).await;
            match crate::core::setup::renew_panel_certificate(&worker, &Actor::System).await {
                Ok(true) => eprintln!("tls renewal: panel certificate renewed"),
                Ok(false) => {}
                Err(e) => eprintln!("tls renewal: panel certificate: {e}"),
            }
        }
    });
}
