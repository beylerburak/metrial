//! MCP tools for cron jobs (`cron_*`).

use serde::Deserialize;
use serde_json::{Value, json};

use super::{Key, Kind, Tool, boolean, confirm, integer, out, parse, string, sub};
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    cron::{self, CronChanges, NewCronJob},
};

fn job() -> Value {
    integer("Cron job id.")
}

pub fn all() -> Vec<Tool> {
    use Kind::*;
    vec![
        Tool::new("cron_list", Read, "List the cron jobs of a subscription with schedule, a readable description, command, enabled and the last run.")
            .param("subscription", super::subscription()),
        Tool::new("cron_show", Read, "Show one cron job with its last run.")
            .param("id", job()),
        Tool::new("cron_add", Write, "Add a cron job: runs the shell command as the subscription user in its home (inside the plan's CPU/memory/process limits) on a schedule, in server time.")
            .param("subscription", super::subscription())
            .param("schedule", string("5-field cron expression (minute hour day-of-month month day-of-week), or @hourly, @daily, @weekly, @monthly, @yearly."))
            .param("command", string("Shell command, run with /bin/sh -c in the subscription home."))
            .optional("timeout_secs", integer("Kill the run after this many seconds (1-86400, default 3600)."))
            .optional("enabled", boolean("Schedule it (default true).")),
        Tool::new("cron_update", Write, "Change a cron job's schedule, command, timeout or enabled. Only given fields change.")
            .param("id", job())
            .optional("schedule", string("5-field cron expression or @hourly/@daily/@weekly/@monthly/@yearly."))
            .optional("command", string("Shell command."))
            .optional("timeout_secs", integer("Timeout in seconds (1-86400)."))
            .optional("enabled", boolean("Schedule it.")),
        Tool::new("cron_enable", Write, "Turn a cron job's schedule on.")
            .param("id", job()),
        Tool::new("cron_disable", Write, "Turn a cron job's schedule off (a running command is not killed).")
            .param("id", job()),
        Tool::new("cron_run", Write, "Start a cron job now without waiting for it; see cron_runs for the result. Refused while the subscription is suspended.")
            .param("id", job()),
        Tool::new("cron_runs", Read, "The latest runs of a cron job (newest first): start, duration, exit code, result and output tail. Empty when the server has no systemd journal.")
            .param("id", job())
            .optional("limit", integer("How many runs, 1-50 (default 20).")),
        Tool::new("cron_remove", Destructive, "Delete a cron job and its timer.")
            .param("id", job()),
        Tool::new("cron_preview", Read, "Check a cron schedule without saving: readable description and the systemd calendar values.")
            .param("schedule", string("5-field cron expression or @hourly/@daily/...")),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SubOnly {
    subscription: Key,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IdOnly {
    id: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfirmedId {
    id: i64,
    #[serde(default)]
    confirm: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddArgs {
    subscription: Key,
    schedule: String,
    command: String,
    timeout_secs: Option<i32>,
    enabled: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateArgs {
    id: i64,
    schedule: Option<String>,
    command: Option<String>,
    timeout_secs: Option<i32>,
    enabled: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RunsArgs {
    id: i64,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PreviewArgs {
    schedule: String,
}

pub async fn dispatch(core: &Core, actor: &Actor, name: &str, args: Value) -> CoreResult<Value> {
    match name {
        "cron_list" => {
            let a: SubOnly = parse(args)?;
            out(crate::core::conceal::view(
                core,
                actor,
                cron::list(core, sub(core, &a.subscription).await?).await?,
            )
            .await?)
        }
        "cron_show" => {
            let a: IdOnly = parse(args)?;
            out(crate::core::conceal::view(core, actor, cron::get(core, a.id).await?).await?)
        }
        "cron_add" => {
            let a: AddArgs = parse(args)?;
            let input = NewCronJob {
                subscription_id: sub(core, &a.subscription).await?,
                schedule: a.schedule,
                command: a.command,
                timeout_secs: a.timeout_secs,
                enabled: a.enabled,
            };
            out(cron::create(core, actor, input).await?)
        }
        "cron_update" => {
            let a: UpdateArgs = parse(args)?;
            let changes = CronChanges {
                id: a.id,
                schedule: a.schedule,
                command: a.command,
                timeout_secs: a.timeout_secs,
                enabled: a.enabled,
            };
            out(cron::update(core, actor, changes).await?)
        }
        "cron_enable" | "cron_disable" => {
            let a: IdOnly = parse(args)?;
            out(cron::set_enabled(core, actor, a.id, name == "cron_enable").await?)
        }
        "cron_run" => {
            let a: IdOnly = parse(args)?;
            out(cron::run_now(core, actor, a.id).await?)
        }
        "cron_runs" => {
            let a: RunsArgs = parse(args)?;
            out(cron::runs(core, a.id, a.limit).await?)
        }
        "cron_remove" => {
            let a: ConfirmedId = parse(args)?;
            confirm(a.confirm, name)?;
            out(cron::remove(core, actor, a.id).await?)
        }
        "cron_preview" => {
            let a: PreviewArgs = parse(args)?;
            out(cron::preview(&a.schedule)?)
        }
        _ => Err(CoreError::Internal(format!(
            "tool {name} is listed but not handled"
        ))),
    }
    .map(|v| if v.is_null() { json!({}) } else { v })
}
