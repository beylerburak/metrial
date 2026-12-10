//! The pure part of the monitors: metrics, validation, window math, the no-data rule and the
//! state transitions. No IO here, so every rule is unit-tested.

use chrono::{DateTime, Duration, Utc};

use crate::core::{CoreError, CoreResult};

/// Durations a monitor may use, in minutes.
pub const DURATIONS: [i32; 5] = [5, 10, 15, 30, 60];

/// Fewer requests than this in the window make `http_5xx_percent` meaningless (`no_data`).
pub const MIN_REQUESTS: u64 = 20;

/// The disk of a home is measured at most this often (a tree walk is too heavy for every
/// minute); slightly under 15 so a 15-minute duration is reached at the second measurement.
pub const DISK_INTERVAL_MINUTES: i64 = 14;

/// The newest uptime result may be this old; checks stop while disabled or suspended.
const UPTIME_STALE_MINUTES: i64 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Metric {
    CpuPercent,
    MemoryPercent,
    DiskPercent,
    Http5xxPercent,
    UptimeDownMinutes,
}

impl Metric {
    pub const ALL: [Metric; 5] = [
        Metric::CpuPercent,
        Metric::MemoryPercent,
        Metric::DiskPercent,
        Metric::Http5xxPercent,
        Metric::UptimeDownMinutes,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Metric::CpuPercent => "cpu_percent",
            Metric::MemoryPercent => "memory_percent",
            Metric::DiskPercent => "disk_percent",
            Metric::Http5xxPercent => "http_5xx_percent",
            Metric::UptimeDownMinutes => "uptime_down_minutes",
        }
    }

    pub fn parse(s: &str) -> Option<Metric> {
        Metric::ALL.into_iter().find(|m| m.as_str() == s)
    }

    /// Shortest duration the metric's data can support, in minutes.
    pub fn min_duration(self) -> i32 {
        match self {
            // Samples every minute, collected traffic every three, checks every minute.
            Metric::CpuPercent
            | Metric::MemoryPercent
            | Metric::Http5xxPercent
            | Metric::UptimeDownMinutes => 5,
            // A home is measured every ~15 minutes.
            Metric::DiskPercent => 15,
        }
    }

    pub fn is_percent(self) -> bool {
        self != Metric::UptimeDownMinutes
    }

    fn unit(self) -> &'static str {
        if self.is_percent() { "%" } else { " min" }
    }

    /// The short name in labels: `5xx 12% (above 5%) for 10 min`.
    fn short(self) -> &'static str {
        match self {
            Metric::CpuPercent => "CPU",
            Metric::MemoryPercent => "memory",
            Metric::DiskPercent => "disk",
            Metric::Http5xxPercent => "5xx",
            Metric::UptimeDownMinutes => "down",
        }
    }
}

/// The limits of a plan, as stored (0 = unlimited).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanLimits {
    pub cpu_percent: i32,
    pub memory_mb: i32,
    pub disk_mb: i32,
}

/// Validation of a monitor's three numbers; the plan check is [`check_plan`].
pub fn validate(metric: Metric, threshold: f64, duration: i32) -> CoreResult<()> {
    let ok = threshold.is_finite()
        && if metric.is_percent() {
            (0.0..=100.0).contains(&threshold)
        } else {
            (1.0..=10_080.0).contains(&threshold)
        };
    if !ok {
        return Err(CoreError::invalid(if metric.is_percent() {
            "monitor threshold must be a percentage between 0 and 100"
        } else {
            "monitor threshold must be between 1 and 10080 minutes"
        }));
    }
    if !DURATIONS.contains(&duration) {
        return Err(CoreError::invalid(
            "monitor duration must be 5, 10, 15, 30 or 60 minutes",
        ));
    }
    if duration < metric.min_duration() {
        return Err(CoreError::invalid(format!(
            "monitor duration must be at least {} minutes for this metric: its data is not finer than that",
            metric.min_duration()
        )));
    }
    Ok(())
}

/// A percentage of the plan needs that limit to exist.
pub fn check_plan(metric: Metric, plan: PlanLimits) -> CoreResult<()> {
    let missing = match metric {
        Metric::CpuPercent => (plan.cpu_percent <= 0).then_some("CPU"),
        Metric::MemoryPercent => (plan.memory_mb <= 0).then_some("memory"),
        Metric::DiskPercent => (plan.disk_mb <= 0).then_some("disk"),
        _ => None,
    };
    match missing {
        Some(what) => Err(CoreError::invalid(format!(
            "monitor needs a plan limit: the plan has unlimited {what}, so there is no percentage to watch"
        ))),
        None => Ok(()),
    }
}

/// What the data says right now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Observation {
    NoData,
    Value(f64),
}

/// Mean of the samples in a window, as a percentage of `limit`. Needs samples for at least half
/// of the window, so one spike after a quiet stretch (or a restarted sampler) is not an alert.
pub fn mean_percent(sum: f64, count: u64, window_minutes: i32, limit: f64) -> Observation {
    let needed = (window_minutes as u64).div_ceil(2);
    if count == 0 || count < needed || limit <= 0.0 || !sum.is_finite() {
        return Observation::NoData;
    }
    Observation::Value(sum / count as f64 / limit * 100.0)
}

/// 5xx share of the requests in the (whole-hour) window.
pub fn error_percent(requests: u64, errors: u64) -> Observation {
    if requests < MIN_REQUESTS {
        return Observation::NoData;
    }
    Observation::Value(errors.min(requests) as f64 / requests as f64 * 100.0)
}

/// Used share of the plan's disk.
pub fn disk_percent(used_bytes: u64, quota_bytes: Option<u64>) -> Observation {
    match quota_bytes {
        Some(q) if q > 0 => Observation::Value(used_bytes as f64 / q as f64 * 100.0),
        _ => Observation::NoData,
    }
}

/// The newest uptime results of the main domain: when the last check ran, when the last
/// successful one ran and when the first failure after it ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UptimeFacts {
    pub last_at: Option<DateTime<Utc>>,
    pub last_up_at: Option<DateTime<Utc>>,
    pub first_down_at: Option<DateTime<Utc>>,
}

/// Consecutive down minutes of the main domain; 0 while it is up.
pub fn down_minutes(f: UptimeFacts, now: DateTime<Utc>) -> Observation {
    let Some(last) = f.last_at else {
        return Observation::NoData;
    };
    if now - last > Duration::minutes(UPTIME_STALE_MINUTES) {
        return Observation::NoData;
    }
    if f.last_up_at == Some(last) {
        return Observation::Value(0.0);
    }
    match f.first_down_at {
        Some(first) => Observation::Value((last - first).num_seconds().max(0) as f64 / 60.0),
        None => Observation::NoData,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Ok,
    Firing,
    NoData,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Ok => "ok",
            State::Firing => "firing",
            State::NoData => "no_data",
        }
    }

    pub fn parse(s: &str) -> State {
        match s {
            "firing" => State::Firing,
            "no_data" => State::NoData,
            _ => State::Ok,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Firing,
    Resolved,
}

/// A monitor as the transition sees it.
#[derive(Debug, Clone, Copy)]
pub struct Rule {
    pub metric: Metric,
    pub threshold: f64,
    pub duration_minutes: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Current {
    pub state: State,
    pub firing_since: Option<DateTime<Utc>>,
    pub pending_since: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Decision {
    pub state: State,
    pub firing_since: Option<DateTime<Utc>>,
    pub pending_since: Option<DateTime<Utc>>,
    /// The new value; `None` keeps the stored one.
    pub value: Option<f64>,
    pub event: Option<Event>,
}

/// The next state of a monitor. Notifications follow `firing_since` (ok/no_data to firing and
/// back), never a state change alone:
/// - no data keeps a firing monitor firing (nothing proves it is over) and otherwise says no data;
/// - firing again after no data is not a new alert.
pub fn decide(rule: Rule, cur: Current, obs: Observation, now: DateTime<Utc>) -> Decision {
    let Observation::Value(value) = obs else {
        return match cur.state {
            State::Firing => Decision {
                state: State::Firing,
                firing_since: cur.firing_since,
                pending_since: None,
                value: None,
                event: None,
            },
            _ => Decision {
                state: State::NoData,
                firing_since: None,
                pending_since: None,
                value: None,
                event: None,
            },
        };
    };
    let above = value > rule.threshold;
    let mut pending_since = None;
    let breached = match rule.metric {
        // The window already covers the duration.
        Metric::CpuPercent | Metric::MemoryPercent | Metric::Http5xxPercent => above,
        // Down for more than the threshold, and at least as long as the duration.
        Metric::UptimeDownMinutes => above && value >= f64::from(rule.duration_minutes),
        // Measured now and then: it must stay above across measurements (a minute of
        // tolerance for the schedule's jitter).
        Metric::DiskPercent => {
            if above {
                let since = cur.pending_since.unwrap_or(now);
                pending_since = Some(since);
                // Already firing and still above: it stays so, whatever the pending start
                // is (it is cleared by a no-data run or an edit).
                cur.state == State::Firing
                    || now - since >= Duration::minutes(i64::from(rule.duration_minutes) - 1)
            } else {
                false
            }
        }
    };
    let (state, firing_since, event) = match (breached, cur.state) {
        (true, State::Firing) => (State::Firing, cur.firing_since, None),
        (true, _) => (State::Firing, Some(now), Some(Event::Firing)),
        (false, State::Firing) => (State::Ok, None, Some(Event::Resolved)),
        (false, _) => (State::Ok, None, None),
    };
    Decision {
        state,
        firing_since,
        pending_since,
        value: Some(value),
        event,
    }
}

/// A measured value: whole numbers from 10, one decimal below.
fn number(v: f64) -> String {
    let s = if v.abs() >= 10.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    };
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

/// A threshold as typed: up to two decimals, no trailing zeros.
fn limit(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// `5xx 12% (above 5%) for 10 min`, without the domain.
pub fn condition(rule: Rule, value: Option<f64>) -> String {
    let unit = rule.metric.unit();
    let name = rule.metric.short();
    let threshold = limit(rule.threshold);
    match value {
        Some(v) => format!(
            "{name} {}{unit} (above {threshold}{unit}) for {} min",
            number(v),
            rule.duration_minutes
        ),
        None => format!(
            "{name} above {threshold}{unit} for {} min",
            rule.duration_minutes
        ),
    }
}

/// The notification label: `shop.example.com: 5xx 12% (above 5%) for 10 min`.
pub fn firing_label(domain: &str, rule: Rule, value: Option<f64>) -> String {
    format!("{domain}: {}", condition(rule, value))
}

/// `shop.example.com: 5xx back to 2% (below 5%)`.
pub fn resolved_label(domain: &str, rule: Rule, value: Option<f64>) -> String {
    let unit = rule.metric.unit();
    let threshold = limit(rule.threshold);
    let name = rule.metric.short();
    match (rule.metric, value) {
        (Metric::UptimeDownMinutes, _) => format!("{domain}: up again"),
        (_, Some(v)) => format!(
            "{domain}: {name} back to {}{unit} (below {threshold}{unit})",
            number(v)
        ),
        (_, None) => format!("{domain}: {name} back below {threshold}{unit}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(minute: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000 + minute * 60, 0).unwrap()
    }

    fn rule(metric: Metric, threshold: f64, duration: i32) -> Rule {
        Rule {
            metric,
            threshold,
            duration_minutes: duration,
        }
    }

    fn cur(state: State, since: Option<i64>) -> Current {
        Current {
            state,
            firing_since: since.map(at),
            pending_since: None,
        }
    }

    #[test]
    fn metric_names_round_trip() {
        for m in Metric::ALL {
            assert_eq!(Metric::parse(m.as_str()), Some(m));
        }
        assert_eq!(Metric::parse("load"), None);
    }

    #[test]
    fn validates_numbers() {
        assert!(validate(Metric::Http5xxPercent, 5.0, 10).is_ok());
        assert!(validate(Metric::Http5xxPercent, 0.0, 5).is_ok());
        assert!(validate(Metric::Http5xxPercent, 101.0, 10).is_err());
        assert!(validate(Metric::Http5xxPercent, -1.0, 10).is_err());
        assert!(validate(Metric::Http5xxPercent, f64::NAN, 10).is_err());
        assert!(validate(Metric::CpuPercent, f64::INFINITY, 10).is_err());
        assert!(validate(Metric::UptimeDownMinutes, 5.0, 5).is_ok());
        assert!(validate(Metric::UptimeDownMinutes, 0.0, 5).is_err());
        assert!(validate(Metric::UptimeDownMinutes, 20_000.0, 5).is_err());
        assert!(validate(Metric::CpuPercent, 80.0, 7).is_err());
        assert!(validate(Metric::CpuPercent, 80.0, 120).is_err());
    }

    #[test]
    fn disk_duration_is_not_finer_than_its_measurements() {
        let err = validate(Metric::DiskPercent, 90.0, 10).unwrap_err();
        assert!(err.to_string().contains("at least 15 minutes"), "{err}");
        assert!(validate(Metric::DiskPercent, 90.0, 15).is_ok());
        assert!(validate(Metric::DiskPercent, 90.0, 60).is_ok());
    }

    #[test]
    fn percent_of_plan_needs_a_limit() {
        let unlimited = PlanLimits {
            cpu_percent: 0,
            memory_mb: 0,
            disk_mb: 0,
        };
        let limited = PlanLimits {
            cpu_percent: 100,
            memory_mb: 1024,
            disk_mb: 10_240,
        };
        for m in [
            Metric::CpuPercent,
            Metric::MemoryPercent,
            Metric::DiskPercent,
        ] {
            assert!(check_plan(m, unlimited).is_err(), "{m:?}");
            assert!(check_plan(m, limited).is_ok(), "{m:?}");
        }
        assert!(check_plan(Metric::Http5xxPercent, unlimited).is_ok());
        assert!(check_plan(Metric::UptimeDownMinutes, unlimited).is_ok());
        let only_cpu = PlanLimits {
            cpu_percent: 50,
            ..unlimited
        };
        assert!(check_plan(Metric::CpuPercent, only_cpu).is_ok());
        assert!(check_plan(Metric::MemoryPercent, only_cpu).is_err());
    }

    #[test]
    fn window_means() {
        // 10 samples of 150% CPU against a 200% quota.
        assert_eq!(
            mean_percent(1500.0, 10, 10, 200.0),
            Observation::Value(75.0)
        );
        // Needs half the window: 4 of 10 minutes is no data, 5 is enough.
        assert_eq!(mean_percent(400.0, 4, 10, 100.0), Observation::NoData);
        assert_eq!(mean_percent(500.0, 5, 10, 100.0), Observation::Value(100.0));
        assert_eq!(mean_percent(0.0, 0, 5, 100.0), Observation::NoData);
        // An unlimited plan never divides by zero.
        assert_eq!(mean_percent(500.0, 5, 10, 0.0), Observation::NoData);
        // One spike among few samples is not an alert.
        assert_eq!(mean_percent(100.0, 1, 5, 100.0), Observation::NoData);
    }

    #[test]
    fn error_share_needs_enough_requests() {
        assert_eq!(error_percent(19, 19), Observation::NoData);
        assert_eq!(error_percent(20, 5), Observation::Value(25.0));
        assert_eq!(error_percent(1000, 0), Observation::Value(0.0));
        assert_eq!(error_percent(100, 500), Observation::Value(100.0));
    }

    #[test]
    fn disk_share() {
        assert_eq!(disk_percent(512, Some(1024)), Observation::Value(50.0));
        assert_eq!(disk_percent(512, None), Observation::NoData);
        assert_eq!(disk_percent(512, Some(0)), Observation::NoData);
    }

    #[test]
    fn down_minutes_from_results() {
        let now = at(100);
        let facts = |last: Option<i64>, up: Option<i64>, down: Option<i64>| UptimeFacts {
            last_at: last.map(at),
            last_up_at: up.map(at),
            first_down_at: down.map(at),
        };
        // Nothing recorded, or checks stopped: no data.
        assert_eq!(
            down_minutes(facts(None, None, None), now),
            Observation::NoData
        );
        assert_eq!(
            down_minutes(facts(Some(90), Some(90), None), now),
            Observation::NoData
        );
        // Up now: zero.
        assert_eq!(
            down_minutes(facts(Some(100), Some(100), None), now),
            Observation::Value(0.0)
        );
        // Down since minute 92, last check at 100: eight minutes.
        assert_eq!(
            down_minutes(facts(Some(100), Some(91), Some(92)), now),
            Observation::Value(8.0)
        );
        // Never up in the window.
        assert_eq!(
            down_minutes(facts(Some(100), None, Some(60)), now),
            Observation::Value(40.0)
        );
    }

    #[test]
    fn ok_to_firing_notifies_once() {
        let r = rule(Metric::Http5xxPercent, 5.0, 10);
        let d = decide(r, cur(State::Ok, None), Observation::Value(12.0), at(0));
        assert_eq!(d.state, State::Firing);
        assert_eq!(d.firing_since, Some(at(0)));
        assert_eq!(d.event, Some(Event::Firing));
        // Still above: no repeat, firing_since unchanged.
        let again = decide(
            r,
            cur(State::Firing, Some(0)),
            Observation::Value(13.0),
            at(1),
        );
        assert_eq!(again.state, State::Firing);
        assert_eq!(again.firing_since, Some(at(0)));
        assert_eq!(again.event, None);
        assert_eq!(again.value, Some(13.0));
    }

    #[test]
    fn at_the_threshold_is_not_above() {
        let r = rule(Metric::CpuPercent, 80.0, 5);
        let d = decide(r, cur(State::Ok, None), Observation::Value(80.0), at(0));
        assert_eq!((d.state, d.event), (State::Ok, None));
    }

    #[test]
    fn firing_to_ok_resolves() {
        let r = rule(Metric::Http5xxPercent, 5.0, 10);
        let d = decide(
            r,
            cur(State::Firing, Some(0)),
            Observation::Value(1.0),
            at(30),
        );
        assert_eq!(d.state, State::Ok);
        assert_eq!(d.firing_since, None);
        assert_eq!(d.event, Some(Event::Resolved));
    }

    #[test]
    fn no_data_while_firing_neither_resolves_nor_repeats() {
        let r = rule(Metric::Http5xxPercent, 5.0, 10);
        let nd = decide(r, cur(State::Firing, Some(0)), Observation::NoData, at(5));
        assert_eq!(nd.state, State::Firing);
        assert_eq!(nd.firing_since, Some(at(0)));
        assert_eq!((nd.event, nd.value), (None, None));
        // Back above: still the same firing, no second notification.
        let back = decide(r, cur(nd.state, Some(0)), Observation::Value(9.0), at(6));
        assert_eq!((back.state, back.event), (State::Firing, None));
        assert_eq!(back.firing_since, Some(at(0)));
        // Back below: the one resolved.
        let ok = decide(r, cur(nd.state, Some(0)), Observation::Value(1.0), at(6));
        assert_eq!((ok.state, ok.event), (State::Ok, Some(Event::Resolved)));
    }

    #[test]
    fn no_data_from_ok_and_back() {
        let r = rule(Metric::CpuPercent, 80.0, 5);
        let nd = decide(r, cur(State::Ok, None), Observation::NoData, at(0));
        assert_eq!((nd.state, nd.event), (State::NoData, None));
        let fire = decide(r, cur(State::NoData, None), Observation::Value(90.0), at(1));
        assert_eq!(
            (fire.state, fire.event),
            (State::Firing, Some(Event::Firing))
        );
        let calm = decide(r, cur(State::NoData, None), Observation::Value(10.0), at(1));
        assert_eq!((calm.state, calm.event), (State::Ok, None));
    }

    #[test]
    fn uptime_needs_threshold_and_duration() {
        // "Down above 2 min" with a 10 minute duration: not before ten minutes of downtime.
        let r = rule(Metric::UptimeDownMinutes, 2.0, 10);
        let early = decide(r, cur(State::Ok, None), Observation::Value(9.0), at(0));
        assert_eq!(early.state, State::Ok);
        let late = decide(r, cur(State::Ok, None), Observation::Value(10.0), at(1));
        assert_eq!(late.event, Some(Event::Firing));
        // A long threshold wins over a short duration.
        let r = rule(Metric::UptimeDownMinutes, 30.0, 5);
        let d = decide(r, cur(State::Ok, None), Observation::Value(20.0), at(0));
        assert_eq!(d.state, State::Ok);
        let d = decide(r, cur(State::Ok, None), Observation::Value(31.0), at(0));
        assert_eq!(d.event, Some(Event::Firing));
        // Up again: resolved.
        let d = decide(
            r,
            cur(State::Firing, Some(0)),
            Observation::Value(0.0),
            at(40),
        );
        assert_eq!(d.event, Some(Event::Resolved));
    }

    #[test]
    fn disk_must_stay_above_across_measurements() {
        let r = rule(Metric::DiskPercent, 90.0, 15);
        let first = decide(r, cur(State::Ok, None), Observation::Value(95.0), at(0));
        assert_eq!((first.state, first.event), (State::Ok, None));
        assert_eq!(first.pending_since, Some(at(0)));
        let pending = Current {
            pending_since: first.pending_since,
            ..cur(State::Ok, None)
        };
        // 14 minutes later (the measurement interval) it fires.
        let second = decide(r, pending, Observation::Value(95.0), at(14));
        assert_eq!(second.event, Some(Event::Firing));
        assert_eq!(second.firing_since, Some(at(14)));
        // Dipping below clears the pending start.
        let dip = decide(r, pending, Observation::Value(50.0), at(14));
        assert_eq!((dip.state, dip.pending_since), (State::Ok, None));
        // Longer durations wait for more measurements.
        let r60 = rule(Metric::DiskPercent, 90.0, 60);
        let early = decide(r60, pending, Observation::Value(95.0), at(28));
        assert_eq!((early.state, early.event), (State::Ok, None));
        let due = decide(r60, pending, Observation::Value(95.0), at(59));
        assert_eq!(due.event, Some(Event::Firing));
    }

    #[test]
    fn a_firing_disk_stays_firing_without_a_pending_start() {
        let r = rule(Metric::DiskPercent, 90.0, 15);
        // After a no-data run (or an edit) the pending start is gone.
        let d = decide(
            r,
            cur(State::Firing, Some(0)),
            Observation::Value(95.0),
            at(30),
        );
        assert_eq!((d.state, d.event), (State::Firing, None));
        assert_eq!(d.firing_since, Some(at(0)));
        assert_eq!(d.pending_since, Some(at(30)));
        // Below the threshold it resolves once.
        let d = decide(
            r,
            cur(State::Firing, Some(0)),
            Observation::Value(50.0),
            at(30),
        );
        assert_eq!((d.state, d.event), (State::Ok, Some(Event::Resolved)));
    }

    #[test]
    fn labels() {
        let r = rule(Metric::Http5xxPercent, 5.0, 10);
        assert_eq!(
            firing_label("shop.example.com", r, Some(12.0)),
            "shop.example.com: 5xx 12% (above 5%) for 10 min"
        );
        assert_eq!(
            firing_label(
                "shop.example.com",
                rule(Metric::CpuPercent, 80.5, 5),
                Some(92.34)
            ),
            "shop.example.com: CPU 92% (above 80.5%) for 5 min"
        );
        assert_eq!(
            firing_label(
                "a.test",
                rule(Metric::UptimeDownMinutes, 5.0, 10),
                Some(11.0)
            ),
            "a.test: down 11 min (above 5 min) for 10 min"
        );
        assert_eq!(
            resolved_label("shop.example.com", r, Some(2.0)),
            "shop.example.com: 5xx back to 2% (below 5%)"
        );
        assert_eq!(condition(r, None), "5xx above 5% for 10 min");
    }
}
