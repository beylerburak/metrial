//! The expiry job: suspends active subscriptions whose term ended and warns about those that
//! end within a week. Runs at startup and every few minutes in the server process.

use std::time::Duration;

use chrono::NaiveDate;
use serde::Serialize;
use serde_json::json;

use super::{lifecycle::expire, term};
use crate::core::{
    Actor, Core, CoreResult,
    notifications::{self, NewNotification},
    today,
};

/// How often the server runs [`check_expiry`].
pub const INTERVAL: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Default, Serialize)]
pub struct ExpiryReport {
    /// Domains suspended because their term ended.
    pub expired: Vec<String>,
    /// Domains whose expiry could not be applied (the hosting change failed); retried next run.
    pub failed: Vec<String>,
    /// New "expiring soon" notifications.
    pub warned: Vec<String>,
}

#[derive(sqlx::FromRow)]
struct Due {
    id: i64,
    domain: String,
    ends_at: Option<NaiveDate>,
}

/// One run of the job. Each expiry is its own `subscription.expire` action by `actor` (the
/// server's ticker uses `system`). Notifications are sent once per subscription and end date,
/// so a renewed subscription is warned again before its new end.
pub async fn check_expiry(core: &Core, actor: &Actor) -> CoreResult<ExpiryReport> {
    crate::core::access::require_admin(actor)?;
    let today = today();
    let mut report = ExpiryReport::default();
    let warn_until = today + chrono::Duration::days(term::EXPIRY_WARNING_DAYS);
    let due = sqlx::query_as::<_, Due>(
        "SELECT id, COALESCE(name, domain) AS domain, ends_at FROM subscriptions
         WHERE status = 'active' AND ends_at IS NOT NULL AND ends_at <= $1 ORDER BY id",
    )
    .bind(warn_until)
    .fetch_all(&core.db)
    .await?;

    for s in due {
        let end = s.ends_at.map(|d| d.to_string()).unwrap_or_default();
        if term::is_expired(s.ends_at, today) {
            // `expire` sends the "expired" notification itself.
            match expire(core, actor, s.id).await {
                Ok(_) => report.expired.push(s.domain),
                Err(_) => report.failed.push(s.domain),
            }
        } else if term::expiring_soon(s.ends_at, today) {
            let pushed = notifications::push(
                core,
                NewNotification {
                    kind: notifications::EXPIRING,
                    subscription_id: Some(s.id),
                    label: s.domain.clone(),
                    detail: json!({
                        "ends_at": end,
                        "days_left": term::days_left(s.ends_at, today),
                    }),
                    dedupe_key: Some(format!("expiring:{}:{end}", s.id)),
                },
            )
            .await;
            if pushed {
                report.warned.push(s.domain);
            }
        }
    }
    Ok(report)
}

/// Starts the job in the background of the server: once now, then every [`INTERVAL`].
pub fn spawn_expiry_ticker(core: &Core) {
    let job = core.clone();
    core.spawn(async move {
        let mut ticks = tokio::time::interval(INTERVAL);
        loop {
            ticks.tick().await;
            match check_expiry(&job, &Actor::System).await {
                Ok(r) if !r.expired.is_empty() || !r.failed.is_empty() => {
                    eprintln!("expiry: suspended {:?}, failed {:?}", r.expired, r.failed)
                }
                Ok(_) => {}
                Err(e) => eprintln!("expiry: {e}"),
            }
        }
    });
}
