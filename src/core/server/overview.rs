//! The dashboard in one read: record counts and what needs the admin's attention.

use chrono::Duration;
use serde::Serialize;

use super::attention::{self, Attention, CertificateCounts};
use crate::core::{Actor, Core, CoreResult, projects::term::EXPIRY_WARNING_DAYS, today};

#[derive(Debug, Serialize)]
pub struct Overview {
    pub subscriptions: ProjectCounts,
    pub customers: i64,
    pub plans: i64,
    pub domains: i64,
    pub databases: i64,
    pub certificates: CertificateCounts,
    /// Most severe first.
    pub attention: Vec<Attention>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ProjectCounts {
    pub total: i64,
    pub active: i64,
    /// Suspended by hand.
    pub suspended: i64,
    /// Suspended because the term ended.
    pub expired: i64,
    /// Active and ending within the warning window (7 days).
    pub expiring: i64,
}

#[derive(sqlx::FromRow)]
struct Counts {
    customers: i64,
    plans: i64,
    domains: i64,
    databases: i64,
}

/// Counted without what does not exist for `actor` (staff: admin only projects).
pub async fn overview(core: &Core, actor: &Actor) -> CoreResult<Overview> {
    // For admins and staff this is the whole server.
    let scope = attention::scope_for(core, actor, None).await?;
    let without = scope.absent_projects();
    let today = today();
    let warn_until = today + Duration::days(EXPIRY_WARNING_DAYS);
    let subscriptions = sqlx::query_as::<_, ProjectCounts>(
        "SELECT count(*) AS total,
                count(*) FILTER (WHERE status = 'active') AS active,
                count(*) FILTER (WHERE status = 'suspended'
                                 AND suspend_reason IS DISTINCT FROM 'expired') AS suspended,
                count(*) FILTER (WHERE status = 'suspended' AND suspend_reason = 'expired') AS expired,
                count(*) FILTER (WHERE status = 'active' AND ends_at IS NOT NULL
                                 AND ends_at <= $1) AS expiring
         FROM subscriptions WHERE NOT id = ANY($2)",
    )
    .bind(warn_until)
    .bind(without)
    .fetch_one(&core.db)
    .await?;
    let counts = sqlx::query_as::<_, Counts>(
        "SELECT (SELECT count(*) FROM customers) AS customers,
                (SELECT count(*) FROM plans) AS plans,
                (SELECT count(*) FROM domains WHERE NOT subscription_id = ANY($1)) AS domains,
                (SELECT count(*) FROM databases WHERE NOT subscription_id = ANY($1)) AS databases",
    )
    .bind(without)
    .fetch_one(&core.db)
    .await?;

    let (attention, certificates) = attention::collect_with_certificates(core, &scope).await?;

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
