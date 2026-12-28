//! The evaluator: every minute, one query per metric for all enabled monitors, the pure
//! transition ([`super::eval::decide`]), one batched update and, for the few that change, a
//! notification delivered through the notification channels.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::json;

use super::eval::{
    self, Current, DISK_INTERVAL_MINUTES, Decision, Event, Metric, Observation, Rule, State,
    UptimeFacts,
};
use super::{FIRING, RESOLVED};
use crate::core::{
    Core, CoreResult,
    notifications::{self, NewNotification},
};

/// Held for a whole run, so the ticker and `metrial monitor evaluate` never overlap.
const LOCK: i64 = 1_900_000_001;

/// What one run did.
#[derive(Debug, Default, Serialize)]
pub struct Summary {
    /// Monitors looked at.
    pub evaluated: usize,
    /// Notifications created for monitors that started firing.
    pub fired: usize,
    /// Notifications created for monitors that are back to normal.
    pub resolved: usize,
    /// Another run was in progress: nothing was done.
    pub skipped: bool,
}

#[derive(Debug, sqlx::FromRow)]
struct Row {
    id: i64,
    subscription_id: i64,
    metric: String,
    threshold: f64,
    duration_minutes: i32,
    state: String,
    firing_since: Option<DateTime<Utc>>,
    pending_since: Option<DateTime<Utc>>,
    domain: String,
    cpu_percent: i32,
    memory_mb: i32,
    disk_mb: i32,
    /// The stored measurement of the home (`subscriptions.disk_used_bytes`).
    disk_used_bytes: Option<i64>,
    disk_checked_at: Option<DateTime<Utc>>,
}

#[derive(Debug, sqlx::FromRow)]
struct UptimeRow {
    subscription_id: i64,
    last_at: Option<DateTime<Utc>>,
    last_up_at: Option<DateTime<Utc>>,
    first_down_at: Option<DateTime<Utc>>,
}

/// Evaluates every minute for as long as the panel runs.
pub fn spawn_ticker(core: &Core) {
    let core = core.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(60));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            if let Err(e) = evaluate(&core).await {
                eprintln!("monitors: {e}");
            }
        }
    });
}

/// Runs the evaluator once.
pub async fn evaluate(core: &Core) -> CoreResult<Summary> {
    evaluate_at(core, Utc::now()).await
}

pub(super) async fn evaluate_at(core: &Core, now: DateTime<Utc>) -> CoreResult<Summary> {
    // The lock lives as long as this transaction, which also carries the writes.
    let mut tx = core.db.begin().await?;
    let locked: bool = sqlx::query_scalar("SELECT pg_try_advisory_xact_lock($1)")
        .bind(LOCK)
        .fetch_one(&mut *tx)
        .await?;
    if !locked {
        return Ok(Summary {
            skipped: true,
            ..Summary::default()
        });
    }
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT m.id, m.subscription_id, m.metric, m.threshold, m.duration_minutes, m.state,
                m.firing_since, m.pending_since, COALESCE(s.name, s.domain) AS domain,
                p.cpu_percent, p.memory_mb, p.disk_mb, s.disk_used_bytes, s.disk_checked_at
         FROM monitors m
         JOIN subscriptions s ON s.id = m.subscription_id
         JOIN effective_limits p ON p.subscription_id = s.id
         WHERE m.enabled AND s.status = 'active' ORDER BY m.id",
    )
    .fetch_all(&mut *tx)
    .await?;
    if rows.is_empty() {
        return Ok(Summary::default());
    }

    let mut observed: BTreeMap<i64, Observation> = BTreeMap::new();
    observe_resources(&mut tx, &rows, now, &mut observed).await?;
    observe_traffic(&mut tx, &rows, now, &mut observed).await?;
    observe_uptime(&mut tx, &rows, now, &mut observed).await?;
    let stale_disks = observe_disk(&rows, now, &mut observed);

    let mut batch = Batch::default();
    for r in &rows {
        // Disk monitors that were not measured this time are left alone.
        let (Some(obs), Some(metric)) = (observed.get(&r.id), Metric::parse(&r.metric)) else {
            continue;
        };
        let rule = Rule {
            metric,
            threshold: r.threshold,
            duration_minutes: r.duration_minutes,
        };
        let cur = Current {
            state: State::parse(&r.state),
            firing_since: r.firing_since,
            pending_since: r.pending_since,
        };
        batch.push(r, rule, cur, eval::decide(rule, cur, *obs, now));
    }
    let evaluated = batch.ids.len();
    let changed: BTreeSet<i64> = sqlx::query_scalar(
        "UPDATE monitors m
         SET state = u.state, firing_since = u.firing_since, pending_since = u.pending_since,
             last_value = coalesce(u.value, m.last_value), last_evaluated_at = $7
         FROM unnest($1::bigint[], $2::text[], $3::timestamptz[], $4::timestamptz[],
                     $5::float8[], $6::text[]) AS u(id, state, firing_since, pending_since, value, old_state)
         WHERE m.id = u.id AND m.enabled AND m.state = u.old_state
         RETURNING m.id",
    )
    .bind(&batch.ids)
    .bind(&batch.states)
    .bind(&batch.firing_since)
    .bind(&batch.pending_since)
    .bind(&batch.values)
    .bind(&batch.old_states)
    .bind(now)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .collect();
    tx.commit().await?;
    // Walks of the homes happen outside the transaction; the next run reads what they stored.
    refresh_disks(core, &stale_disks).await;

    // Only monitors whose row really changed (not disabled or edited meanwhile) notify.
    let mut summary = Summary {
        evaluated,
        ..Summary::default()
    };
    for event in batch.events.into_iter().filter(|e| changed.contains(&e.id)) {
        let (kind, label, suffix) = match event.kind {
            Event::Firing => (
                FIRING,
                eval::firing_label(&event.domain, event.rule, event.value),
                "",
            ),
            Event::Resolved => (
                RESOLVED,
                eval::resolved_label(&event.domain, event.rule, event.value),
                ":resolved",
            ),
        };
        let created = notifications::push(
            core,
            NewNotification {
                kind,
                subscription_id: Some(event.subscription_id),
                label,
                detail: json!({
                    "monitor_id": event.id,
                    "metric": event.rule.metric.as_str(),
                    "threshold": event.rule.threshold,
                    "duration_minutes": event.rule.duration_minutes,
                    "value": event.value,
                }),
                // One alert per firing period, however many runs see it.
                dedupe_key: Some(format!(
                    "monitor:{}:{}{suffix}",
                    event.id,
                    event.since.timestamp()
                )),
            },
        )
        .await;
        if created {
            match event.kind {
                Event::Firing => summary.fired += 1,
                Event::Resolved => summary.resolved += 1,
            }
        }
    }
    Ok(summary)
}

struct Notify {
    id: i64,
    subscription_id: i64,
    domain: String,
    rule: Rule,
    kind: Event,
    value: Option<f64>,
    /// The start of the firing period the event belongs to.
    since: DateTime<Utc>,
}

/// Parallel arrays for the batched update.
#[derive(Default)]
struct Batch {
    ids: Vec<i64>,
    states: Vec<String>,
    old_states: Vec<String>,
    firing_since: Vec<Option<DateTime<Utc>>>,
    pending_since: Vec<Option<DateTime<Utc>>>,
    values: Vec<Option<f64>>,
    events: Vec<Notify>,
}

impl Batch {
    fn push(&mut self, r: &Row, rule: Rule, cur: Current, d: Decision) {
        self.ids.push(r.id);
        self.states.push(d.state.as_str().into());
        self.old_states.push(cur.state.as_str().into());
        self.firing_since.push(d.firing_since);
        self.pending_since.push(d.pending_since);
        self.values.push(d.value);
        let since = match d.event {
            Some(Event::Firing) => d.firing_since,
            Some(Event::Resolved) => cur.firing_since,
            None => None,
        };
        if let (Some(kind), Some(since)) = (d.event, since) {
            self.events.push(Notify {
                id: r.id,
                subscription_id: r.subscription_id,
                domain: r.domain.clone(),
                rule,
                kind,
                value: d.value,
                since,
            });
        }
    }
}

/// `(subscription, window)` pairs of the monitors of these metrics, without repeats.
fn windows(rows: &[Row], metrics: &[Metric]) -> (Vec<i64>, Vec<i32>) {
    let pairs: BTreeSet<(i64, i32)> = rows
        .iter()
        .filter(|r| Metric::parse(&r.metric).is_some_and(|m| metrics.contains(&m)))
        .map(|r| (r.subscription_id, r.duration_minutes))
        .collect();
    pairs.into_iter().unzip()
}

fn of(rows: &[Row], metric: Metric) -> impl Iterator<Item = &Row> {
    rows.iter()
        .filter(move |r| Metric::parse(&r.metric) == Some(metric))
}

type Tx<'a> = sqlx::Transaction<'a, sqlx::Postgres>;

/// CPU and memory: the mean over the window, one query for both metrics.
async fn observe_resources(
    tx: &mut Tx<'_>,
    rows: &[Row],
    now: DateTime<Utc>,
    out: &mut BTreeMap<i64, Observation>,
) -> CoreResult<()> {
    let (subs, minutes) = windows(rows, &[Metric::CpuPercent, Metric::MemoryPercent]);
    if subs.is_empty() {
        return Ok(());
    }
    let found: Vec<(i64, i32, f64, f64, i64)> = sqlx::query_as(
        "SELECT w.sub, w.minutes, sum(r.cpu_percent)::float8, sum(r.memory_bytes::float8),
                count(*)
         FROM unnest($1::bigint[], $2::int[]) AS w(sub, minutes)
         JOIN resource_samples r ON r.subscription_id = w.sub
          AND r.sampled_at > $3 - make_interval(mins => w.minutes) AND r.sampled_at <= $3
         GROUP BY w.sub, w.minutes",
    )
    .bind(&subs)
    .bind(&minutes)
    .bind(now)
    .fetch_all(&mut **tx)
    .await?;
    let found: BTreeMap<(i64, i32), (f64, f64, u64)> = found
        .into_iter()
        .map(|(s, m, cpu, mem, n)| ((s, m), (cpu, mem, n.max(0) as u64)))
        .collect();
    for r in of(rows, Metric::CpuPercent) {
        let obs = match found.get(&(r.subscription_id, r.duration_minutes)) {
            // The plan's CPU limit is a percentage of one core, like the samples.
            Some((cpu, _, n)) => {
                eval::mean_percent(*cpu, *n, r.duration_minutes, f64::from(r.cpu_percent))
            }
            None => Observation::NoData,
        };
        out.insert(r.id, obs);
    }
    for r in of(rows, Metric::MemoryPercent) {
        let obs = match found.get(&(r.subscription_id, r.duration_minutes)) {
            Some((_, mem, n)) => eval::mean_percent(
                *mem,
                *n,
                r.duration_minutes,
                f64::from(r.memory_mb) * 1024.0 * 1024.0,
            ),
            None => Observation::NoData,
        };
        out.insert(r.id, obs);
    }
    Ok(())
}

/// 5xx share over all the subscription's domains. Traffic is stored per hour, so the window
/// is the hours it touches: from the start of the hour `duration` ago until now.
async fn observe_traffic(
    tx: &mut Tx<'_>,
    rows: &[Row],
    now: DateTime<Utc>,
    out: &mut BTreeMap<i64, Observation>,
) -> CoreResult<()> {
    let (subs, minutes) = windows(rows, &[Metric::Http5xxPercent]);
    if subs.is_empty() {
        return Ok(());
    }
    let found: Vec<(i64, i32, i64, i64)> = sqlx::query_as(
        "SELECT w.sub, w.minutes,
                coalesce(sum((h.data->>'requests')::bigint), 0)::bigint,
                coalesce(sum((h.data->'statuses'->>4)::bigint), 0)::bigint
         FROM unnest($1::bigint[], $2::int[]) AS w(sub, minutes)
         JOIN domains d ON d.subscription_id = w.sub
         JOIN traffic_hours h ON h.domain_id = d.id
          AND h.hour >= date_trunc('hour', $3 - make_interval(mins => w.minutes), 'UTC')
          AND h.hour <= $3
         GROUP BY w.sub, w.minutes",
    )
    .bind(&subs)
    .bind(&minutes)
    .bind(now)
    .fetch_all(&mut **tx)
    .await?;
    let found: BTreeMap<(i64, i32), (u64, u64)> = found
        .into_iter()
        .map(|(s, m, req, err)| ((s, m), (req.max(0) as u64, err.max(0) as u64)))
        .collect();
    for r in of(rows, Metric::Http5xxPercent) {
        let obs = match found.get(&(r.subscription_id, r.duration_minutes)) {
            Some((requests, errors)) => eval::error_percent(*requests, *errors),
            None => Observation::NoData,
        };
        out.insert(r.id, obs);
    }
    Ok(())
}

/// The main domain's consecutive down time, one query for all subscriptions.
async fn observe_uptime(
    tx: &mut Tx<'_>,
    rows: &[Row],
    now: DateTime<Utc>,
    out: &mut BTreeMap<i64, Observation>,
) -> CoreResult<()> {
    let subs: Vec<i64> = of(rows, Metric::UptimeDownMinutes)
        .map(|r| r.subscription_id)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if subs.is_empty() {
        return Ok(());
    }
    let found: Vec<UptimeRow> = sqlx::query_as(
        "SELECT d.subscription_id, a.last_at, a.last_up_at,
                (SELECT min(r.checked_at) FROM uptime_results r
                  WHERE r.domain_id = d.id AND NOT r.up
                    AND r.checked_at > coalesce(a.last_up_at, $2 - interval '7 days'))
                AS first_down_at
         FROM domains d
         LEFT JOIN LATERAL (
             SELECT max(checked_at) AS last_at, max(checked_at) FILTER (WHERE up) AS last_up_at
             FROM uptime_results WHERE domain_id = d.id AND checked_at > $2 - interval '7 days'
         ) a ON true
         WHERE d.kind = 'main' AND d.subscription_id = ANY($1)",
    )
    .bind(&subs)
    .bind(now)
    .fetch_all(&mut **tx)
    .await?;
    let found: BTreeMap<i64, UptimeFacts> = found
        .into_iter()
        .map(|r| {
            (
                r.subscription_id,
                UptimeFacts {
                    last_at: r.last_at,
                    last_up_at: r.last_up_at,
                    first_down_at: r.first_down_at,
                },
            )
        })
        .collect();
    for r in of(rows, Metric::UptimeDownMinutes) {
        let obs = found
            .get(&r.subscription_id)
            .map_or(Observation::NoData, |f| eval::down_minutes(*f, now));
        out.insert(r.id, obs);
    }
    Ok(())
}

/// Disk: the stored measurement of the home (written by the file manager's usage call, the
/// hourly health pass and [`refresh_disks`]), never a walk inside the evaluator's transaction.
/// A measurement older than twice [`DISK_INTERVAL_MINUTES`] is no observation (the monitor is
/// left alone); returns the subscriptions whose measurement is due again.
fn observe_disk(
    rows: &[Row],
    now: DateTime<Utc>,
    out: &mut BTreeMap<i64, Observation>,
) -> BTreeSet<i64> {
    let due = now - chrono::Duration::minutes(DISK_INTERVAL_MINUTES);
    let usable = now - chrono::Duration::minutes(DISK_INTERVAL_MINUTES * 2);
    let mut stale = BTreeSet::new();
    for r in of(rows, Metric::DiskPercent) {
        if r.disk_checked_at.is_none_or(|at| at <= due) {
            stale.insert(r.subscription_id);
        }
        if let (Some(used), Some(at)) = (r.disk_used_bytes, r.disk_checked_at)
            && at > usable
        {
            let quota = (r.disk_mb > 0).then(|| r.disk_mb as u64 * 1024 * 1024);
            out.insert(r.id, eval::disk_percent(used.max(0) as u64, quota));
        }
    }
    stale
}

/// Measures the homes whose stored disk use is due (at most a few per run), outside any
/// transaction; a failure leaves the old measurement.
async fn refresh_disks(core: &Core, subscriptions: &BTreeSet<i64>) {
    for &sub in subscriptions.iter().take(DISK_REFRESH_PER_RUN) {
        if let Err(e) = crate::core::files::usage(core, sub).await {
            eprintln!("monitors: disk of project {sub}: {e}");
        }
    }
}

/// Homes measured per run for disk monitors.
const DISK_REFRESH_PER_RUN: usize = 5;
