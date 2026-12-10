//! Where each subscription stands with its restore tests: for the attention list
//! (`core::server::attention`) and for the job that decides what to test next.
use super::{Core, CoreResult};
use chrono::{DateTime, Duration, Utc};
use serde::Serialize;

/// A subscription with backups and no passed restore test for this long needs a look (the weekly
/// job tests every week, so two weeks without a pass means it could not).
pub const STALE_AFTER_DAYS: i64 = 14;

/// A subscription is tested again this long after its last passed test.
const EVERY_DAYS: i64 = 7;

/// ... and this long after a failed one (it may have been fixed; a manual test is always possible).
const RETRY_FAILED_HOURS: i64 = 24;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, sqlx::FromRow)]
pub struct DrillStatus {
    pub subscription_id: i64,
    /// At least one succeeded backup exists.
    pub has_backups: bool,
    /// When the oldest succeeded backup was made.
    pub backups_since: Option<DateTime<Utc>>,
    /// The last finished test (`ok` | `failed`); a running one does not count.
    pub last_status: Option<String>,
    pub last_finished_at: Option<DateTime<Utc>>,
    pub last_backup_id: Option<i64>,
    /// Why the last test failed (text that is safe to show to customers).
    pub last_error: Option<String>,
    /// A test is running now.
    pub running: bool,
}

/// The state of the given subscriptions, or of all of them (`None`).
pub async fn drill_status(
    core: &Core,
    subscriptions: Option<&[i64]>,
) -> CoreResult<Vec<DrillStatus>> {
    Ok(sqlx::query_as(
        "SELECT s.id AS subscription_id,
                EXISTS(SELECT 1 FROM backups b WHERE b.subscription_id = s.id AND b.status = 'succeeded') AS has_backups,
                (SELECT MIN(b.created_at) FROM backups b WHERE b.subscription_id = s.id AND b.status = 'succeeded') AS backups_since,
                l.status AS last_status, l.finished_at AS last_finished_at, l.backup_id AS last_backup_id,
                l.error AS last_error,
                EXISTS(SELECT 1 FROM backup_drills r WHERE r.subscription_id = s.id AND r.status = 'running') AS running
         FROM subscriptions s
         LEFT JOIN LATERAL (
             SELECT d.status, d.finished_at, d.backup_id, d.error FROM backup_drills d
             WHERE d.subscription_id = s.id AND d.status IN ('ok', 'failed')
             ORDER BY d.id DESC LIMIT 1) l ON true
         WHERE ($1::bigint[] IS NULL OR s.id = ANY($1))
         ORDER BY s.id",
    )
    .bind(subscriptions)
    .fetch_all(&core.db)
    .await?)
}

/// What is wrong with a subscription's restore tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Finding {
    /// The latest finished test failed (it is critical: the backup may not restore).
    Failed,
    /// The backups were not tested for [`STALE_AFTER_DAYS`] days (a warning); `last` is the last
    /// passed test, `None` when they never were (counted from the first backup).
    Untested { last: Option<DateTime<Utc>> },
}

/// What the attention list should show for a subscription. A subscription without backups has
/// nothing to test.
pub fn finding(s: &DrillStatus, now: DateTime<Utc>) -> Option<Finding> {
    if !s.has_backups {
        return None;
    }
    if s.last_status.as_deref() == Some("failed") {
        return Some(Finding::Failed);
    }
    let tested = s
        .last_status
        .is_some()
        .then_some(s.last_finished_at)
        .flatten();
    let since = tested.or(s.backups_since)?;
    ((now - since).num_days() >= STALE_AFTER_DAYS).then_some(Finding::Untested { last: tested })
}

/// Whether the weekly job should test this subscription now.
pub fn due(s: &DrillStatus, now: DateTime<Utc>) -> bool {
    if !s.has_backups || s.running {
        return false;
    }
    match (s.last_status.as_deref(), s.last_finished_at) {
        (Some("ok"), Some(at)) => now - at >= Duration::days(EVERY_DAYS),
        (Some(_), Some(at)) => now - at >= Duration::hours(RETRY_FAILED_HOURS),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> DateTime<Utc> {
        s.parse().unwrap()
    }

    fn status() -> DrillStatus {
        DrillStatus {
            subscription_id: 1,
            has_backups: true,
            backups_since: Some(at("2026-10-01T00:00:00Z")),
            last_status: Some("ok".into()),
            last_finished_at: Some(at("2026-11-01T00:00:00Z")),
            last_backup_id: Some(5),
            last_error: None,
            running: false,
        }
    }

    #[test]
    fn a_failed_test_is_a_finding_and_needs_backups() {
        let now = at("2026-11-02T00:00:00Z");
        let s = DrillStatus {
            last_status: Some("failed".into()),
            ..status()
        };
        assert_eq!(finding(&s, now), Some(Finding::Failed));
        let none = DrillStatus {
            has_backups: false,
            ..s
        };
        assert_eq!(finding(&none, now), None);
    }

    #[test]
    fn stale_after_fourteen_days_without_a_pass() {
        let s = status();
        assert_eq!(finding(&s, at("2026-11-14T23:59:00Z")), None);
        assert_eq!(
            finding(&s, at("2026-11-15T00:00:00Z")),
            Some(Finding::Untested {
                last: Some(at("2026-11-01T00:00:00Z"))
            })
        );
        // A recent pass resets it.
        assert_eq!(finding(&s, at("2026-11-02T00:00:00Z")), None);
    }

    #[test]
    fn never_tested_counts_from_the_first_backup() {
        let s = DrillStatus {
            last_status: None,
            last_finished_at: None,
            last_backup_id: None,
            ..status()
        };
        assert_eq!(finding(&s, at("2026-10-10T00:00:00Z")), None);
        assert_eq!(
            finding(&s, at("2026-10-16T00:00:00Z")),
            Some(Finding::Untested { last: None })
        );
        // No first backup date and no test: nothing to compare with.
        let unknown = DrillStatus {
            backups_since: None,
            ..s
        };
        assert_eq!(finding(&unknown, at("2027-01-01T00:00:00Z")), None);
    }

    #[test]
    fn the_job_tests_weekly_and_retries_failures_daily() {
        let s = status();
        assert!(!due(&s, at("2026-11-07T23:59:00Z")));
        assert!(due(&s, at("2026-11-08T00:00:00Z")));
        let failed = DrillStatus {
            last_status: Some("failed".into()),
            ..s.clone()
        };
        assert!(!due(&failed, at("2026-11-01T23:00:00Z")));
        assert!(due(&failed, at("2026-11-02T00:00:00Z")));
        let never = DrillStatus {
            last_status: None,
            last_finished_at: None,
            ..s.clone()
        };
        assert!(due(&never, at("2026-11-01T00:00:00Z")));
        let running = DrillStatus {
            running: true,
            ..never.clone()
        };
        assert!(!due(&running, at("2026-11-01T00:00:00Z")));
        let empty = DrillStatus {
            has_backups: false,
            ..never
        };
        assert!(!due(&empty, at("2026-11-01T00:00:00Z")));
    }
}
