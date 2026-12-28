//! Threshold alerts per subscription ("monitors"): a metric that stays above a threshold for a
//! duration raises a `monitor.firing` notification (delivered to the notification channels) and
//! a `monitor.resolved` one when it is back. Built only on data the panel already collects:
//! `resource_samples` (CPU, memory), `traffic_hours` (5xx), `uptime_results` and a live disk
//! measurement. The rules are pure ([`eval`]); the evaluator ([`run`]) reads each metric for all
//! monitors in one query and runs every minute.

mod eval;
mod run;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::{Actor, Core, CoreError, CoreResult, access, actions::Entry};
pub use run::{Summary, evaluate, spawn_ticker};

use eval::{Metric, PlanLimits, Rule};

pub const FIRING: &str = "monitor.firing";
pub const RESOLVED: &str = "monitor.resolved";

/// Most monitors one subscription may have.
pub const MAX_PER_SUBSCRIPTION: i64 = 20;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Monitor {
    pub id: i64,
    pub subscription_id: i64,
    pub metric: String,
    pub threshold: f64,
    pub duration_minutes: i32,
    pub enabled: bool,
    /// `ok`, `firing` or `no_data`.
    pub state: String,
    pub firing_since: Option<DateTime<Utc>>,
    pub last_value: Option<f64>,
    pub last_evaluated_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// The columns of [`Monitor`], as a literal so queries can be built with `concat!`.
macro_rules! columns {
    () => {
        "id, subscription_id, metric, threshold, duration_minutes, enabled, state,
    firing_since, last_value, last_evaluated_at, created_at, updated_at"
    };
}

impl Monitor {
    fn rule(&self) -> Option<Rule> {
        Some(Rule {
            metric: Metric::parse(&self.metric)?,
            threshold: self.threshold,
            duration_minutes: self.duration_minutes,
        })
    }

    /// `5xx above 5% for 10 min`, for the action log.
    fn describe(&self) -> String {
        self.rule()
            .map(|r| eval::condition(r, None))
            .unwrap_or_else(|| self.metric.clone())
    }
}

/// A monitor to create.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewMonitor {
    /// Set by the adapter from the path or the key.
    #[serde(default)]
    pub subscription_id: i64,
    pub metric: String,
    pub threshold: f64,
    pub duration_minutes: i32,
    pub enabled: Option<bool>,
}

/// Changes to a monitor; absent fields stay. The metric cannot change (remove and add).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct MonitorChanges {
    #[serde(skip)]
    pub id: i64,
    pub threshold: Option<f64>,
    pub duration_minutes: Option<i32>,
    pub enabled: Option<bool>,
}

/// A monitor that is firing now (for the dashboard).
#[derive(Debug, Clone, Serialize)]
pub struct Firing {
    pub subscription_id: i64,
    /// The subscription's main domain.
    pub domain: String,
    /// `shop.example.com: 5xx 12% (above 5%) for 10 min`.
    pub label: String,
    pub since: DateTime<Utc>,
    pub metric: &'static str,
    pub threshold: f64,
    pub duration_minutes: i32,
    pub last_value: Option<f64>,
}

/// The monitors of a subscription, oldest first.
pub async fn list(core: &Core, actor: &Actor, subscription_id: i64) -> CoreResult<Vec<Monitor>> {
    access::require_operator(actor)?;
    access::view_subscription(core, actor, subscription_id).await?;
    Ok(sqlx::query_as::<_, Monitor>(concat!(
        "SELECT ",
        columns!(),
        " FROM monitors WHERE subscription_id = $1 ORDER BY id"
    ))
    .bind(subscription_id)
    .fetch_all(&core.db)
    .await?)
}

async fn row(core: &Core, id: i64) -> CoreResult<Monitor> {
    sqlx::query_as::<_, Monitor>(concat!(
        "SELECT ",
        columns!(),
        " FROM monitors WHERE id = $1"
    ))
    .bind(id)
    .fetch_optional(&core.db)
    .await?
    .ok_or_else(|| CoreError::not_found("monitor"))
}

async fn plan_of(core: &Core, subscription_id: i64) -> CoreResult<PlanLimits> {
    let (cpu_percent, memory_mb, disk_mb): (i32, i32, i32) = sqlx::query_as(
        "SELECT p.cpu_percent, p.memory_mb, p.disk_mb
         FROM subscriptions s JOIN effective_limits p ON p.subscription_id = s.id WHERE s.id = $1",
    )
    .bind(subscription_id)
    .fetch_optional(&core.db)
    .await?
    .ok_or_else(|| CoreError::not_found("subscription"))?;
    Ok(PlanLimits {
        cpu_percent,
        memory_mb,
        disk_mb,
    })
}

/// Adds a monitor. It starts `ok` and is evaluated within a minute.
pub async fn create(core: &Core, actor: &Actor, input: NewMonitor) -> CoreResult<Monitor> {
    let mut log = Entry::new("monitor.create");
    log.set_target("subscription", input.subscription_id);
    log.detail("metric", &input.metric);
    log.detail("threshold", input.threshold);
    log.detail("duration_minutes", input.duration_minutes);
    let result = async {
        access::require_operator(actor)?;
        access::subscription(core, actor, input.subscription_id).await?;
        log.set_subscription(input.subscription_id);
        let metric = Metric::parse(&input.metric).ok_or_else(|| {
            CoreError::invalid(
                "monitor metric must be cpu_percent, memory_percent, disk_percent, http_5xx_percent or uptime_down_minutes",
            )
        })?;
        eval::validate(metric, input.threshold, input.duration_minutes)?;
        eval::check_plan(metric, plan_of(core, input.subscription_id).await?)?;
        let count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM monitors WHERE subscription_id = $1")
                .bind(input.subscription_id)
                .fetch_one(&core.db)
                .await?;
        if count >= MAX_PER_SUBSCRIPTION {
            return Err(CoreError::conflict(format!(
                "a project can have at most {MAX_PER_SUBSCRIPTION} monitors"
            )));
        }
        let monitor = sqlx::query_as::<_, Monitor>(concat!(
            "INSERT INTO monitors (subscription_id, metric, threshold, duration_minutes, enabled)
             VALUES ($1, $2, $3, $4, $5) RETURNING ",
            columns!()
        ))
        .bind(input.subscription_id)
        .bind(metric.as_str())
        .bind(input.threshold)
        .bind(input.duration_minutes)
        .bind(input.enabled.unwrap_or(true))
        .fetch_one(&core.db)
        .await?;
        log.set_target("monitor", monitor.id);
        log.label(monitor.describe());
        Ok(monitor)
    }
    .await;
    log.finish(core, actor, result).await
}

/// Changes the threshold, the duration or turns a monitor on or off (disabling one that is
/// firing clears it without a notification).
pub async fn update(core: &Core, actor: &Actor, changes: MonitorChanges) -> CoreResult<Monitor> {
    let mut log = Entry::new("monitor.update");
    log.set_target("monitor", changes.id);
    if let Some(v) = changes.threshold {
        log.detail("threshold", v);
    }
    if let Some(v) = changes.duration_minutes {
        log.detail("duration_minutes", v);
    }
    if let Some(v) = changes.enabled {
        log.detail("enabled", v);
    }
    let result = async {
        access::require_operator(actor)?;
        let current = row(core, changes.id).await?;
        log.set_subscription(current.subscription_id);
        access::subscription(core, actor, current.subscription_id).await?;
        log.label(current.describe());
        let metric = Metric::parse(&current.metric)
            .ok_or_else(|| CoreError::Internal(format!("unknown metric {}", current.metric)))?;
        let threshold = changes.threshold.unwrap_or(current.threshold);
        let duration = changes.duration_minutes.unwrap_or(current.duration_minutes);
        eval::validate(metric, threshold, duration)?;
        let enabled = changes.enabled.unwrap_or(current.enabled);
        if enabled {
            eval::check_plan(metric, plan_of(core, current.subscription_id).await?)?;
        }
        // Another rule, another measurement: the disk's "since" starts over; a disabled
        // monitor forgets its state (and its firing alert) until it is turned on again.
        let reset =
            !enabled || threshold != current.threshold || duration != current.duration_minutes;
        let monitor = sqlx::query_as::<_, Monitor>(concat!(
            "UPDATE monitors SET threshold = $2, duration_minutes = $3, enabled = $4,
                    pending_since = CASE WHEN $5 THEN NULL ELSE pending_since END,
                    state = CASE WHEN $4 THEN state ELSE 'ok' END,
                    firing_since = CASE WHEN $4 THEN firing_since ELSE NULL END,
                    updated_at = now()
             WHERE id = $1 RETURNING ",
            columns!()
        ))
        .bind(changes.id)
        .bind(threshold)
        .bind(duration)
        .bind(enabled)
        .bind(reset)
        .fetch_one(&core.db)
        .await?;
        // The resulting rule, so the log can be worded in the reader's language.
        log.detail("metric", &monitor.metric);
        log.detail("threshold", monitor.threshold);
        log.detail("duration_minutes", monitor.duration_minutes);
        log.label(monitor.describe());
        Ok(monitor)
    }
    .await;
    log.finish(core, actor, result).await
}

/// Deletes a monitor.
pub async fn remove(core: &Core, actor: &Actor, id: i64) -> CoreResult<Monitor> {
    let mut log = Entry::new("monitor.remove");
    log.set_target("monitor", id);
    let result = async {
        access::require_operator(actor)?;
        let monitor = row(core, id).await?;
        log.set_subscription(monitor.subscription_id);
        access::subscription(core, actor, monitor.subscription_id).await?;
        log.detail("metric", &monitor.metric);
        log.detail("threshold", monitor.threshold);
        log.detail("duration_minutes", monitor.duration_minutes);
        log.label(monitor.describe());
        sqlx::query("DELETE FROM monitors WHERE id = $1")
            .bind(id)
            .execute(&core.db)
            .await?;
        Ok(monitor)
    }
    .await;
    log.finish(core, actor, result).await
}

#[derive(sqlx::FromRow)]
struct FiringRow {
    subscription_id: i64,
    domain: String,
    metric: String,
    threshold: f64,
    duration_minutes: i32,
    last_value: Option<f64>,
    firing_since: DateTime<Utc>,
}

/// The monitors firing now, newest alert first: of these subscriptions, or of all. Suspended
/// subscriptions are left out (their monitors are not evaluated, so their state is frozen).
pub async fn firing(core: &Core, subscriptions: Option<&[i64]>) -> CoreResult<Vec<Firing>> {
    let rows: Vec<FiringRow> = sqlx::query_as(
        "SELECT m.subscription_id, COALESCE(s.name, s.domain) AS domain, m.metric, m.threshold, m.duration_minutes,
                m.last_value, m.firing_since
         FROM monitors m JOIN subscriptions s ON s.id = m.subscription_id
         WHERE m.enabled AND m.state = 'firing' AND m.firing_since IS NOT NULL
           AND s.status = 'active'
           AND ($1::bigint[] IS NULL OR m.subscription_id = ANY($1))
         ORDER BY m.firing_since DESC, m.id",
    )
    .bind(subscriptions)
    .fetch_all(&core.db)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|r| {
            let rule = Rule {
                metric: Metric::parse(&r.metric)?,
                threshold: r.threshold,
                duration_minutes: r.duration_minutes,
            };
            Some(Firing {
                subscription_id: r.subscription_id,
                label: eval::firing_label(&r.domain, rule, r.last_value),
                domain: r.domain,
                since: r.firing_since,
                metric: rule.metric.as_str(),
                threshold: rule.threshold,
                duration_minutes: rule.duration_minutes,
                last_value: r.last_value,
            })
        })
        .collect())
}
