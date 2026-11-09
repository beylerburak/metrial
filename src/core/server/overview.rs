//! The dashboard in one read: record counts and what needs the admin's attention.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::Serialize;

use crate::core::{
    Core, CoreResult, domains, notifications,
    subscriptions::term::{self, EXPIRY_WARNING_DAYS},
    today,
};

/// Certificates are flagged this many days (or fewer) before they expire.
pub const CERT_WARNING_DAYS: i64 = 14;
/// Failed provisioning stays on the list this long unless its notification is read.
const PROVISION_FAILURE_DAYS: i32 = 30;
/// A failed backup stays on the list this long unless a newer one succeeds.
const BACKUP_FAILURE_DAYS: i32 = 30;

#[derive(Debug, Serialize)]
pub struct Overview {
    pub subscriptions: SubscriptionCounts,
    pub customers: i64,
    pub plans: i64,
    pub domains: i64,
    pub databases: i64,
    pub certificates: CertificateCounts,
    /// Most severe first.
    pub attention: Vec<Attention>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct SubscriptionCounts {
    pub total: i64,
    pub active: i64,
    /// Suspended by hand.
    pub suspended: i64,
    /// Suspended because the term ended.
    pub expired: i64,
    /// Active and ending within the warning window (7 days).
    pub expiring: i64,
}

#[derive(Debug, Default, Serialize)]
pub struct CertificateCounts {
    pub total: i64,
    /// Valid but expiring within 14 days.
    pub expiring: i64,
    /// Expired or with a failed renewal.
    pub failing: i64,
}

/// One thing to look at. `kind` is one of `subscription.expiring`, `subscription.expired`,
/// `certificate.expiring`, `certificate.expired`, `certificate.renew_failed`,
/// `deployment.failed`, `subscription.provision_failed`, `subscription.suspended`,
/// `backup.failed`.
#[derive(Debug, Serialize, PartialEq)]
pub struct Attention {
    pub kind: &'static str,
    /// `critical` (broken now) or `warning` (will break).
    pub severity: &'static str,
    /// The domain or subscription it is about.
    pub label: String,
    pub subscription_id: Option<i64>,
    pub domain_id: Option<i64>,
    pub deployment_id: Option<i64>,
    pub notification_id: Option<i64>,
    /// When it happened or happens (expiry, failure).
    pub at: Option<DateTime<Utc>>,
    pub days_left: Option<i64>,
    pub error: Option<String>,
}

impl Attention {
    fn new(kind: &'static str, severity: &'static str, label: String) -> Self {
        Self {
            kind,
            severity,
            label,
            subscription_id: None,
            domain_id: None,
            deployment_id: None,
            notification_id: None,
            at: None,
            days_left: None,
            error: None,
        }
    }
}

#[derive(sqlx::FromRow)]
struct Counts {
    customers: i64,
    plans: i64,
    domains: i64,
    databases: i64,
}

pub async fn overview(core: &Core) -> CoreResult<Overview> {
    let today = today();
    let warn_until = today + Duration::days(EXPIRY_WARNING_DAYS);
    let subscriptions = sqlx::query_as::<_, SubscriptionCounts>(
        "SELECT count(*) AS total,
                count(*) FILTER (WHERE status = 'active') AS active,
                count(*) FILTER (WHERE status = 'suspended'
                                 AND suspend_reason IS DISTINCT FROM 'expired') AS suspended,
                count(*) FILTER (WHERE status = 'suspended' AND suspend_reason = 'expired') AS expired,
                count(*) FILTER (WHERE status = 'active' AND ends_at IS NOT NULL
                                 AND ends_at <= $1) AS expiring
         FROM subscriptions",
    )
    .bind(warn_until)
    .fetch_one(&core.db)
    .await?;
    let counts = sqlx::query_as::<_, Counts>(
        "SELECT (SELECT count(*) FROM customers) AS customers,
                (SELECT count(*) FROM plans) AS plans,
                (SELECT count(*) FROM domains) AS domains,
                (SELECT count(*) FROM databases) AS databases",
    )
    .fetch_one(&core.db)
    .await?;

    let mut attention = Vec::new();
    terms(core, today, warn_until, &mut attention).await?;
    let certificates = certificates(core, &mut attention).await?;
    deployments(core, &mut attention).await?;
    provisioning(core, &mut attention).await?;
    backups(core, &mut attention).await?;
    suspended(core, &mut attention).await?;
    // Stable: within a severity the sources keep their order.
    attention.sort_by_key(|a| a.severity != "critical");

    Ok(Overview {
        subscriptions,
        customers: counts.customers,
        plans: counts.plans,
        domains: counts.domains,
        databases: counts.databases,
        certificates,
        attention,
    })
}

async fn terms(
    core: &Core,
    today: NaiveDate,
    warn_until: NaiveDate,
    out: &mut Vec<Attention>,
) -> CoreResult<()> {
    let rows: Vec<(i64, String, String, Option<NaiveDate>)> = sqlx::query_as(
        "SELECT id, domain, status, ends_at FROM subscriptions
         WHERE (status = 'active' AND ends_at IS NOT NULL AND ends_at <= $1)
            OR (status = 'suspended' AND suspend_reason = 'expired')
         ORDER BY ends_at NULLS LAST, id",
    )
    .bind(warn_until)
    .fetch_all(&core.db)
    .await?;
    for (id, domain, status, ends_at) in rows {
        let expired = status != "active" || term::is_expired(ends_at, today);
        let mut a = if expired {
            Attention::new("subscription.expired", "critical", domain)
        } else {
            Attention::new("subscription.expiring", "warning", domain)
        };
        a.subscription_id = Some(id);
        a.days_left = term::days_left(ends_at, today);
        a.at = ends_at
            .and_then(|d| d.and_hms_opt(0, 0, 0))
            .map(|t| t.and_utc());
        out.push(a);
    }
    Ok(())
}

async fn certificates(core: &Core, out: &mut Vec<Attention>) -> CoreResult<CertificateCounts> {
    let now = Utc::now();
    let all = domains::list_certificates(core).await?;
    let mut counts = CertificateCounts {
        total: all.len() as i64,
        ..Default::default()
    };
    for c in all {
        let days = (c.expires_at - now).num_days();
        let (kind, severity) = match (&c.last_renewal_error, c.expires_at <= now) {
            (_, true) => ("certificate.expired", "critical"),
            (Some(_), false) => ("certificate.renew_failed", "critical"),
            (None, false) if days <= CERT_WARNING_DAYS => ("certificate.expiring", "warning"),
            _ => continue,
        };
        if severity == "critical" {
            counts.failing += 1;
        } else {
            counts.expiring += 1;
        }
        let mut a = Attention::new(kind, severity, c.domain);
        a.subscription_id = Some(c.subscription_id);
        a.domain_id = Some(c.domain_id);
        a.at = Some(c.expires_at);
        a.days_left = Some(days.max(0));
        a.error = c.last_renewal_error;
        out.push(a);
    }
    Ok(counts)
}

/// Subscriptions whose latest deployment failed.
async fn deployments(core: &Core, out: &mut Vec<Attention>) -> CoreResult<()> {
    let rows: Vec<(i64, i64, String, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT id, subscription_id, domain, finished_at FROM (
             SELECT DISTINCT ON (d.subscription_id) d.id, d.subscription_id, s.domain,
                    d.status, d.finished_at
             FROM deployments d JOIN subscriptions s ON s.id = d.subscription_id
             ORDER BY d.subscription_id, d.id DESC
         ) latest WHERE status = 'failed' ORDER BY finished_at DESC NULLS LAST",
    )
    .fetch_all(&core.db)
    .await?;
    for (id, subscription_id, domain, finished_at) in rows {
        let mut a = Attention::new("deployment.failed", "critical", domain);
        a.subscription_id = Some(subscription_id);
        a.deployment_id = Some(id);
        a.at = finished_at;
        out.push(a);
    }
    Ok(())
}

impl Attention {
    /// A subscription whose latest finished backup failed.
    fn backup_failed(subscription_id: i64, domain: String, at: Option<DateTime<Utc>>) -> Self {
        let mut a = Attention::new("backup.failed", "critical", domain);
        a.subscription_id = Some(subscription_id);
        a.at = at;
        a
    }

    /// A subscription an admin suspended by hand (term expiry is `subscription.expired`).
    fn suspended(subscription_id: i64, domain: String) -> Self {
        let mut a = Attention::new("subscription.suspended", "warning", domain);
        a.subscription_id = Some(subscription_id);
        a
    }
}

/// Subscriptions whose latest finished backup of the last 30 days failed.
async fn backups(core: &Core, out: &mut Vec<Attention>) -> CoreResult<()> {
    let rows: Vec<(i64, String, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT subscription_id, domain, finished_at FROM (
             SELECT DISTINCT ON (b.subscription_id) b.subscription_id, s.domain,
                    b.status, b.finished_at
             FROM backups b JOIN subscriptions s ON s.id = b.subscription_id
             WHERE b.status IN ('failed', 'succeeded')
               AND b.created_at > now() - make_interval(days => $1)
             ORDER BY b.subscription_id, b.id DESC
         ) latest WHERE status = 'failed' ORDER BY finished_at DESC NULLS LAST",
    )
    .bind(BACKUP_FAILURE_DAYS)
    .fetch_all(&core.db)
    .await?;
    for (subscription_id, domain, finished_at) in rows {
        out.push(Attention::backup_failed(
            subscription_id,
            domain,
            finished_at,
        ));
    }
    Ok(())
}

/// Subscriptions suspended by hand: the site is offline until someone resumes it.
async fn suspended(core: &Core, out: &mut Vec<Attention>) -> CoreResult<()> {
    let rows: Vec<(i64, String)> = sqlx::query_as(
        "SELECT id, domain FROM subscriptions
         WHERE status = 'suspended' AND suspend_reason IS DISTINCT FROM 'expired'
         ORDER BY id",
    )
    .fetch_all(&core.db)
    .await?;
    for (id, domain) in rows {
        out.push(Attention::suspended(id, domain));
    }
    Ok(())
}

/// Unread "provisioning failed" notifications of the last 30 days whose domain was not
/// opened since.
async fn provisioning(core: &Core, out: &mut Vec<Attention>) -> CoreResult<()> {
    let rows: Vec<(i64, DateTime<Utc>, String, Option<String>)> = sqlx::query_as(
        "SELECT n.id, n.created_at, n.label, n.detail->>'error' FROM notifications n
         WHERE n.kind = $1 AND n.read_at IS NULL
           AND n.created_at > now() - make_interval(days => $2)
           AND NOT EXISTS (SELECT 1 FROM subscriptions s WHERE s.domain = n.label)
         ORDER BY n.id DESC LIMIT 20",
    )
    .bind(notifications::PROVISION_FAILED)
    .bind(PROVISION_FAILURE_DAYS)
    .fetch_all(&core.db)
    .await?;
    for (id, at, label, error) in rows {
        let mut a = Attention::new("subscription.provision_failed", "critical", label);
        a.notification_id = Some(id);
        a.at = Some(at);
        a.error = error;
        out.push(a);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_backup_points_at_its_subscription() {
        let a = Attention::backup_failed(3, "shop.example".into(), None);
        assert_eq!(a.kind, "backup.failed");
        assert_eq!(a.severity, "critical");
        assert_eq!(a.subscription_id, Some(3));
        assert_eq!(a.label, "shop.example");
    }

    #[test]
    fn manual_suspension_is_a_warning() {
        let a = Attention::suspended(3, "shop.example".into());
        assert_eq!(a.kind, "subscription.suspended");
        assert_eq!(a.severity, "warning");
        assert_eq!(a.subscription_id, Some(3));
        assert_eq!(a.domain_id, None);
    }
}
