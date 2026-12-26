//! "Is it OK?" for one subscription: status, certificate, last backup, uptime, disk, PHP and
//! the subscription's attention items, in one read. Read-only, no action-log entry; every
//! value comes from what the panel already stores (no DNS, no network, no disk walk).
//!
//! Also the hourly pass that keeps the stored DNS state and disk measurements fresh, which
//! the attention list reads ([`crate::core::server::attention`]).

use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::Serialize;

use super::{find, get};
use crate::core::{
    Actor, Core, CoreResult, access, domains,
    server::attention::{self, Attention, CERT_WARNING_DAYS},
};

#[derive(Debug, Serialize, PartialEq)]
pub struct CertificateHealth {
    /// `valid`, `expiring` (within 14 days), `expired`, `selfsigned` or `none`.
    pub state: &'static str,
    pub days_left: Option<i64>,
    /// The main domain the certificate is for.
    pub domain: String,
}

#[derive(Debug, Serialize)]
pub struct LastBackup {
    pub at: DateTime<Utc>,
    /// `succeeded`, `failed` or `running`.
    pub status: String,
}

#[derive(Debug, Serialize)]
pub struct UptimeHealth {
    /// Share of up results of the main domain in the last 7 days; `None` before any result.
    pub percent_7d: Option<f64>,
    /// The latest result; `None` before any.
    pub up: Option<bool>,
    pub checked_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize)]
pub struct DiskHealth {
    /// At the last measurement; `None` when the home was never measured.
    pub used_bytes: Option<i64>,
    /// The plan's limit; `None` when unlimited.
    pub limit_bytes: Option<i64>,
    pub percent: Option<i64>,
    pub checked_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize)]
pub struct Health {
    /// `active` or `suspended`.
    pub status: String,
    /// `manual` or `expired` while suspended.
    pub suspend_reason: Option<String>,
    pub certificate: CertificateHealth,
    pub last_backup: Option<LastBackup>,
    /// Only while an uptime check of the main domain is enabled.
    pub uptime: Option<UptimeHealth>,
    pub disk: DiskHealth,
    /// The version the site runs; `None` when PHP is off.
    pub php_version: Option<String>,
    pub attention: Vec<Attention>,
}

/// The certificate state of a domain: `none` without one, then `expired`, `selfsigned`,
/// `expiring` (within [`CERT_WARNING_DAYS`]) or `valid`.
pub fn certificate_state(
    source: Option<&str>,
    expires_at: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> (&'static str, Option<i64>) {
    let (Some(source), Some(expires_at)) = (source, expires_at) else {
        return ("none", None);
    };
    let days = (expires_at - now).num_days().max(0);
    let state = if expires_at <= now {
        "expired"
    } else if source == "selfsigned" {
        "selfsigned"
    } else if days <= CERT_WARNING_DAYS {
        "expiring"
    } else {
        "valid"
    };
    (state, Some(days))
}

/// Share of up results as a percent with one decimal.
fn percent(up: i64, total: i64) -> Option<f64> {
    (total > 0).then(|| (up as f64 * 1000.0 / total as f64).round() / 10.0)
}

/// Whether a stored disk measurement should be taken now (never measured).
fn needs_first_measurement(checked_at: Option<DateTime<Utc>>) -> bool {
    checked_at.is_none()
}

/// The stored disk measurement: bytes used and when.
async fn stored_disk(core: &Core, id: i64) -> CoreResult<(Option<i64>, Option<DateTime<Utc>>)> {
    Ok(
        sqlx::query_as("SELECT disk_used_bytes, disk_checked_at FROM subscriptions WHERE id = $1")
            .bind(id)
            .fetch_one(&core.db)
            .await?,
    )
}

/// The health of subscription `id` as `actor` sees it (another customer's is `NotFound`).
pub async fn health(core: &Core, actor: &Actor, id: i64) -> CoreResult<Health> {
    access::view_subscription(core, actor, id).await?;
    let subscription = find(core, id).await?;
    // Measured here the first time only: the file manager's usage call and the hourly pass
    // keep it fresh afterwards.
    let mut stored = stored_disk(core, id).await?;
    if needs_first_measurement(stored.1) && subscription.status == "active" {
        let _ = crate::core::files::usage(core, id).await;
        stored = stored_disk(core, id).await?;
    }
    let (used, checked_at) = stored;
    let detail = get(core, id).await?;
    let limit_mb = detail.plan.disk_mb;
    let disk = DiskHealth {
        used_bytes: used,
        limit_bytes: (limit_mb > 0).then(|| i64::from(limit_mb) * 1024 * 1024),
        percent: used.and_then(|u| attention::disk_percent(u, limit_mb)),
        checked_at,
    };

    let (main_id, main_name): (i64, String) =
        sqlx::query_as("SELECT id, name FROM domains WHERE subscription_id = $1 AND kind = 'main'")
            .bind(id)
            .fetch_one(&core.db)
            .await?;
    let cert: Option<(String, DateTime<Utc>)> =
        sqlx::query_as("SELECT source, expires_at FROM certificates WHERE domain_id = $1")
            .bind(main_id)
            .fetch_optional(&core.db)
            .await?;
    let (state, days_left) = certificate_state(
        cert.as_ref().map(|c| c.0.as_str()),
        cert.as_ref().map(|c| c.1),
        Utc::now(),
    );
    let certificate = CertificateHealth {
        state,
        days_left,
        domain: main_name,
    };

    let last: Option<(String, DateTime<Utc>)> = sqlx::query_as(
        "SELECT status, coalesce(finished_at, created_at) FROM backups
         WHERE subscription_id = $1
         ORDER BY (status = 'running'), id DESC LIMIT 1",
    )
    .bind(id)
    .fetch_optional(&core.db)
    .await?;
    let last_backup = last.map(|(status, at)| LastBackup { at, status });

    let check: Option<(bool, Option<bool>, Option<DateTime<Utc>>)> =
        sqlx::query_as("SELECT enabled, up, checked_at FROM uptime_checks WHERE domain_id = $1")
            .bind(main_id)
            .fetch_optional(&core.db)
            .await?;
    let uptime = match check {
        Some((true, up, checked_at)) => {
            let (ups, total): (i64, i64) = sqlx::query_as(
                "SELECT count(*) FILTER (WHERE up), count(*) FROM uptime_results
                 WHERE domain_id = $1 AND checked_at > now() - interval '7 days'",
            )
            .bind(main_id)
            .fetch_one(&core.db)
            .await?;
            Some(UptimeHealth {
                percent_7d: percent(ups, total),
                up,
                checked_at,
            })
        }
        _ => None,
    };

    let attention = attention::for_actor(core, actor, Some(id)).await?;
    Ok(Health {
        status: subscription.status,
        suspend_reason: subscription.suspend_reason,
        certificate,
        last_backup,
        uptime,
        disk,
        php_version: subscription.php_enabled.then_some(detail.php_version),
        attention,
    })
}

// ---- Hourly pass -----------------------------------------------------------------------------

/// A DNS result younger than this is not looked up again by the pass.
const DNS_FRESH_MINUTES: i32 = 50;
/// Domains checked per pass (the oldest first); each lookup waits at most a few seconds.
const DNS_PER_PASS: i64 = 100;
/// A disk measurement younger than this is not repeated by the pass.
const DISK_FRESH_HOURS: i32 = 6;
/// Subscriptions measured per pass (the oldest first): measuring walks the whole home.
const DISK_PER_PASS: i64 = 10;

/// Refreshes the stored DNS state of served domains and the disk measurements of active
/// subscriptions, a bounded batch of the stalest ones. Returns (domains, subscriptions)
/// refreshed. Failures are skipped: the stored value stays.
pub async fn refresh_stored(core: &Core) -> CoreResult<(usize, usize)> {
    let domain_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT d.id FROM domains d JOIN subscriptions s ON s.id = d.subscription_id
         WHERE d.kind <> 'redirect' AND s.status = 'active'
           AND (d.dns_checked_at IS NULL
                OR d.dns_checked_at < now() - make_interval(mins => $1))
         ORDER BY d.dns_checked_at NULLS FIRST, d.id LIMIT $2",
    )
    .bind(DNS_FRESH_MINUTES)
    .bind(DNS_PER_PASS)
    .fetch_all(&core.db)
    .await?;
    let mut dns = 0;
    for id in domain_ids {
        // Writes the state itself.
        if domains::check_dns(core, id).await.is_ok() {
            dns += 1;
        }
    }
    let subscription_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM subscriptions
         WHERE status = 'active'
           AND (disk_checked_at IS NULL
                OR disk_checked_at < now() - make_interval(hours => $1))
         ORDER BY disk_checked_at NULLS FIRST, id LIMIT $2",
    )
    .bind(DISK_FRESH_HOURS)
    .bind(DISK_PER_PASS)
    .fetch_all(&core.db)
    .await?;
    let mut disk = 0;
    for id in subscription_ids {
        // Stores the measurement itself.
        if crate::core::files::usage(core, id).await.is_ok() {
            disk += 1;
        }
    }
    Ok((dns, disk))
}

/// Starts the hourly pass (first one ten minutes after startup).
pub fn spawn_refresh_ticker(core: &Core) {
    let worker = core.clone();
    core.spawn(async move {
        let mut wait = 10 * 60;
        loop {
            tokio::time::sleep(Duration::from_secs(wait)).await;
            wait = 60 * 60;
            if let Err(e) = refresh_stored(&worker).await {
                eprintln!("health refresh: {e}");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    fn in_days(n: i64) -> DateTime<Utc> {
        Utc::now() + Duration::days(n) + Duration::hours(1)
    }

    #[test]
    fn certificate_states() {
        let now = Utc::now();
        assert_eq!(certificate_state(None, None, now), ("none", None));
        assert_eq!(
            certificate_state(Some("letsencrypt"), Some(in_days(64)), now),
            ("valid", Some(64))
        );
        assert_eq!(
            certificate_state(Some("letsencrypt"), Some(in_days(9)), now),
            ("expiring", Some(9))
        );
        assert_eq!(
            certificate_state(Some("custom"), Some(in_days(14)), now),
            ("expiring", Some(14))
        );
        assert_eq!(
            certificate_state(Some("custom"), Some(in_days(15)), now).0,
            "valid"
        );
        assert_eq!(
            certificate_state(Some("selfsigned"), Some(in_days(80)), now).0,
            "selfsigned"
        );
        assert_eq!(
            certificate_state(Some("letsencrypt"), Some(now - Duration::days(2)), now),
            ("expired", Some(0))
        );
        // Expired wins over self-signed.
        assert_eq!(
            certificate_state(Some("selfsigned"), Some(now - Duration::days(1)), now).0,
            "expired"
        );
    }

    #[test]
    fn uptime_percent_has_one_decimal() {
        assert_eq!(percent(0, 0), None);
        assert_eq!(percent(1439, 1440), Some(99.9));
        assert_eq!(percent(10, 10), Some(100.0));
        assert_eq!(percent(0, 5), Some(0.0));
    }

    #[test]
    fn disk_is_measured_once_when_missing() {
        assert!(needs_first_measurement(None));
        assert!(!needs_first_measurement(Some(Utc::now())));
    }
}
