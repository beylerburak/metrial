//! When a plan runs (UTC). One run per slot; a slot stays open for the rest of its hour, so a
//! short outage or a restart does not skip it.
use super::{Plan, parse_time};
use chrono::{DateTime, Datelike, Duration, DurationRound, Timelike, Utc};

/// The slot `now` falls in, if the plan is due.
pub fn due_slot(p: &Plan, now: DateTime<Utc>) -> Option<String> {
    let (h, m) = (now.hour() as i32, now.minute() as i32);
    let day = now.format("%Y-%m-%d");
    match p.frequency.as_str() {
        "hours" => {
            let n = p.every_hours.max(1);
            ((h - p.hour).rem_euclid(n) == 0 && m >= p.minute)
                .then(|| now.format("%Y-%m-%dT%H").to_string())
        }
        "times" => p
            .times
            .iter()
            .filter_map(|t| parse_time(t).map(|(th, tm)| (t, th as i32, tm as i32)))
            .filter(|(_, th, tm)| *th == h && m >= *tm)
            // Two times in one hour: the later one once the earlier ran (distinct slots).
            .max_by_key(|(_, _, tm)| *tm)
            .map(|(t, _, _)| format!("{day}T{t}")),
        "daily" => (h == p.hour && m >= p.minute).then(|| day.to_string()),
        "weekly" => {
            (h == p.hour && m >= p.minute && now.weekday().number_from_monday() as i32 == p.weekday)
                .then(|| day.to_string())
        }
        "monthly" => (h == p.hour && m >= p.minute && now.day() as i32 == p.day_of_month)
            .then(|| now.format("%Y-%m").to_string()),
        _ => None,
    }
}

/// The next time the plan starts after `now` (shown in the UI), within about two months.
pub fn next_run(p: &Plan, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    let hour = now.duration_trunc(Duration::hours(1)).ok()?;
    let current = due_slot(p, now);
    for i in 0..(24 * 62) {
        let base = hour + Duration::hours(i);
        let minutes: Vec<u32> = if p.frequency == "times" {
            p.times
                .iter()
                .filter_map(|t| parse_time(t))
                .filter(|(th, _)| *th == base.hour())
                .map(|(_, tm)| tm)
                .collect()
        } else {
            vec![p.minute as u32]
        };
        for m in minutes {
            let at = base + Duration::minutes(m as i64);
            if at <= now {
                continue;
            }
            if let Some(slot) = due_slot(p, at)
                && Some(&slot) != current.as_ref()
            {
                return Some(at);
            }
        }
    }
    None
}

/// Whether an enabled plan is in a due slot now or starts within `window`.
pub fn starts_within(p: &Plan, now: DateTime<Utc>, window: Duration) -> bool {
    p.enabled && (due_slot(p, now).is_some() || next_run(p, now).is_some_and(|t| t - now <= window))
}
