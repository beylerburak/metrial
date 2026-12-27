//! The subscription term: it runs from `starts_at` through `ends_at` (both inclusive); no
//! `ends_at` means it never ends. Pure date logic, shared by create, update and the expiry job.

use chrono::NaiveDate;

use crate::core::{CoreError, CoreResult};

/// A subscription is notified this many days (or fewer) before its last day.
pub const EXPIRY_WARNING_DAYS: i64 = 7;

pub fn validate(starts_at: NaiveDate, ends_at: Option<NaiveDate>) -> CoreResult<()> {
    match ends_at {
        Some(end) if end < starts_at => Err(CoreError::invalid(
            "the end date must not be before the start date",
        )),
        _ => Ok(()),
    }
}

/// True once the last day of the term has passed.
pub fn is_expired(ends_at: Option<NaiveDate>, today: NaiveDate) -> bool {
    ends_at.is_some_and(|end| end < today)
}

/// Days left until the last day (0 on the last day), `None` without an end or once expired.
pub fn days_left(ends_at: Option<NaiveDate>, today: NaiveDate) -> Option<i64> {
    let end = ends_at?;
    let days = (end - today).num_days();
    (days >= 0).then_some(days)
}

/// True when the term ends within [`EXPIRY_WARNING_DAYS`] and has not ended yet.
pub fn expiring_soon(ends_at: Option<NaiveDate>, today: NaiveDate) -> bool {
    days_left(ends_at, today).is_some_and(|d| d <= EXPIRY_WARNING_DAYS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    #[test]
    fn validates_order() {
        assert!(validate(d("2026-01-01"), None).is_ok());
        assert!(validate(d("2026-01-01"), Some(d("2026-01-01"))).is_ok());
        assert!(validate(d("2026-01-01"), Some(d("2027-01-01"))).is_ok());
        assert!(matches!(
            validate(d("2026-01-02"), Some(d("2026-01-01"))),
            Err(CoreError::Invalid(_))
        ));
    }

    #[test]
    fn expires_after_the_last_day() {
        let today = d("2026-11-05");
        assert!(!is_expired(None, today));
        assert!(
            !is_expired(Some(d("2026-11-05")), today),
            "last day still runs"
        );
        assert!(is_expired(Some(d("2026-11-04")), today));
        assert!(!is_expired(Some(d("2026-12-01")), today));
    }

    #[test]
    fn warns_within_seven_days() {
        let today = d("2026-11-05");
        assert_eq!(days_left(None, today), None);
        assert_eq!(days_left(Some(d("2026-11-05")), today), Some(0));
        assert_eq!(days_left(Some(d("2026-11-12")), today), Some(7));
        assert_eq!(days_left(Some(d("2026-11-04")), today), None);
        assert!(expiring_soon(Some(d("2026-11-05")), today));
        assert!(expiring_soon(Some(d("2026-11-12")), today));
        assert!(!expiring_soon(Some(d("2026-11-13")), today));
        assert!(
            !expiring_soon(Some(d("2026-11-04")), today),
            "expired, not expiring"
        );
        assert!(!expiring_soon(None, today));
    }
}
