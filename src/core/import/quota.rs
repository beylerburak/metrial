//! Mailbox quota of an imported mailbox: what the source enforces, never made smaller.
//!
//! On Plesk a mailbox either has its own quota (`mail.mbox_quota` > 0, bytes, rounded up to MB by
//! the parser) or `-1` = "default value". `-1` becomes `0` = unlimited within the subscription's
//! disk (`mail::mailboxes::check_quota`, shared pool), whatever the subscription's own
//! `mbox_quota` limit says: the mailbox never ends up with a smaller quota than it had (operators
//! saw "unlimited" in Plesk for these). An own quota is taken over as it was. Only a quota above
//! the plan's disk limit becomes `0`: it could never be reached, and `0` is the plan's whole disk,
//! which is never less than Plesk allowed.

use serde::{Deserialize, Serialize};

/// Largest quota here (1 TiB), as in `mail::mailboxes`.
const MAX_QUOTA_MB: i64 = 1_048_576;

/// Where a mailbox quota in the plan came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuotaSource {
    /// The mailbox's own quota on the source.
    Source,
    /// No longer produced (a mailbox without its own quota is `Unlimited`); kept so plans made by
    /// an older version still read.
    SubscriptionDefault,
    /// No quota on the source and none on the subscription.
    Unlimited,
    /// Above the plan's disk limit: unlimited, i.e. the whole disk of the plan.
    PlanDisk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resolved {
    /// MB, `0` = unlimited.
    pub quota_mb: i32,
    pub source: QuotaSource,
}

/// `explicit`: the mailbox's own quota (MB); `subscription`: the source subscription's mailbox
/// quota limit (`None` = unlimited); `plan_disk_mb`: disk limit of the plan here (0 = none).
pub fn resolve(explicit: Option<i64>, subscription: Option<i64>, plan_disk_mb: i32) -> Resolved {
    let clamp = |q: i64| q.clamp(1, MAX_QUOTA_MB) as i32;
    let (wanted, source) = match (explicit, subscription) {
        (Some(q), _) => (Some(clamp(q)), QuotaSource::Source),
        (None, _) => (None, QuotaSource::Unlimited),
    };
    match wanted {
        Some(q) if plan_disk_mb > 0 && q > plan_disk_mb => Resolved {
            quota_mb: 0,
            source: QuotaSource::PlanDisk,
        },
        Some(q) => Resolved {
            quota_mb: q,
            source,
        },
        None => Resolved {
            quota_mb: 0,
            source,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_quota_wins() {
        let r = resolve(Some(1024), Some(20480), 0);
        assert_eq!(
            r,
            Resolved {
                quota_mb: 1024,
                source: QuotaSource::Source
            }
        );
    }

    #[test]
    fn plesk_default_is_unlimited() {
        // `-1` on the mailbox: unlimited here even when the Plesk subscription has a limit.
        let r = resolve(None, Some(20480), 0);
        assert_eq!((r.quota_mb, r.source), (0, QuotaSource::Unlimited));
        let r = resolve(None, Some(10240), 51200);
        assert_eq!((r.quota_mb, r.source), (0, QuotaSource::Unlimited));
    }

    #[test]
    fn nothing_anywhere_is_unlimited() {
        let r = resolve(None, None, 0);
        assert_eq!(r.quota_mb, 0);
        assert_eq!(r.source, QuotaSource::Unlimited);
        // Also next to a disk limit: unlimited inside the subscription's disk, never a share.
        let r = resolve(None, None, 51200);
        assert_eq!((r.quota_mb, r.source), (0, QuotaSource::Unlimited));
    }

    #[test]
    fn a_disk_limit_never_shrinks_a_quota() {
        // 10 GB fits a 50 GB plan and stays 10 GB (no equal share).
        let r = resolve(Some(10240), None, 51200);
        assert_eq!((r.quota_mb, r.source), (10240, QuotaSource::Source));
        let r = resolve(Some(100), None, 51200);
        assert_eq!((r.quota_mb, r.source), (100, QuotaSource::Source));
        // Exactly the disk stays; above it becomes unlimited (the whole disk).
        assert_eq!(resolve(Some(51200), None, 51200).quota_mb, 51200);
        let r = resolve(Some(61440), None, 51200);
        assert_eq!((r.quota_mb, r.source), (0, QuotaSource::PlanDisk));
        let r = resolve(Some(99_999_999), None, 0);
        assert_eq!(r.quota_mb, MAX_QUOTA_MB as i32);
    }
}
