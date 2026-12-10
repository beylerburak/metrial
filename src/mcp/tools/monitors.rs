//! MCP tools for threshold alerts (`monitor_*`). Admin and staff only.

use serde::Deserialize;
use serde_json::{Value, json};

use super::{Key, Kind, Tool, boolean, confirm, integer, out, parse, string, sub};
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    monitors::{self, MonitorChanges, NewMonitor},
};

fn monitor() -> Value {
    integer("Monitor id.")
}

fn threshold() -> Value {
    json!({
        "type": "number",
        "description": "The alert fires above this: a percentage (0-100), or minutes for uptime_down_minutes."
    })
}

fn duration() -> Value {
    integer("How long, in minutes: 5, 10, 15, 30 or 60 (disk: at least 15).")
}

pub fn all() -> Vec<Tool> {
    use Kind::*;
    vec![
        Tool::new("monitor_list", Read, "List the threshold alerts of a subscription: condition, state (ok, firing, no_data), the last value and when it started firing.")
            .param("subscription", super::subscription()),
        Tool::new("monitor_create", Write, "Add a threshold alert: a notification (to the notification channels) when the metric stays above the threshold for the duration, another when it is back. Percent-of-plan metrics need a plan limit that is not unlimited.")
            .param("subscription", super::subscription())
            .param("metric", string("cpu_percent (mean CPU as % of the plan's CPU), memory_percent (mean memory as % of the plan), disk_percent (disk use as % of the plan, measured every ~15 minutes), http_5xx_percent (5xx share of all requests, needs 20 requests in the window) or uptime_down_minutes (the main domain's consecutive down time, needs uptime checks)."))
            .param("threshold", threshold())
            .param("duration_minutes", duration())
            .optional("enabled", boolean("Evaluate it (default true).")),
        Tool::new("monitor_update", Write, "Change a threshold alert's threshold, duration or enabled. Only given fields change; disabling one that is firing clears it without a notification.")
            .param("id", monitor())
            .optional("threshold", threshold())
            .optional("duration_minutes", duration())
            .optional("enabled", boolean("Evaluate it.")),
        Tool::new("monitor_remove", Destructive, "Delete a threshold alert.")
            .param("id", monitor()),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SubOnly {
    subscription: Key,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateArgs {
    subscription: Key,
    metric: String,
    threshold: f64,
    duration_minutes: i32,
    enabled: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateArgs {
    id: i64,
    threshold: Option<f64>,
    duration_minutes: Option<i32>,
    enabled: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfirmedId {
    id: i64,
    #[serde(default)]
    confirm: bool,
}

pub async fn dispatch(core: &Core, actor: &Actor, name: &str, args: Value) -> CoreResult<Value> {
    match name {
        "monitor_list" => {
            let a: SubOnly = parse(args)?;
            out(monitors::list(core, actor, sub(core, &a.subscription).await?).await?)
        }
        "monitor_create" => {
            let a: CreateArgs = parse(args)?;
            let input = NewMonitor {
                subscription_id: sub(core, &a.subscription).await?,
                metric: a.metric,
                threshold: a.threshold,
                duration_minutes: a.duration_minutes,
                enabled: a.enabled,
            };
            out(monitors::create(core, actor, input).await?)
        }
        "monitor_update" => {
            let a: UpdateArgs = parse(args)?;
            let changes = MonitorChanges {
                id: a.id,
                threshold: a.threshold,
                duration_minutes: a.duration_minutes,
                enabled: a.enabled,
            };
            out(monitors::update(core, actor, changes).await?)
        }
        "monitor_remove" => {
            let a: ConfirmedId = parse(args)?;
            confirm(a.confirm, name)?;
            out(monitors::remove(core, actor, a.id).await?)
        }
        _ => Err(CoreError::Internal(format!(
            "tool {name} is listed but not handled"
        ))),
    }
}
