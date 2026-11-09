//! `metrial cron ...`: cron jobs of a subscription over the core.

use super::args::Args;
use super::output::{Table, fields, time};
use super::parse::confirmed;
use super::run::show;
use crate::core::{
    Actor, Core, CoreResult,
    cron::{self, CronChanges, CronJobView, CronRun, NewCronJob},
    subscriptions,
};

#[derive(Debug, PartialEq)]
pub enum CronOp {
    List(String),
    Show(i64),
    Add(String, NewCronJob),
    Update(CronChanges),
    Enable(i64, bool),
    Run(i64),
    Runs(i64, Option<usize>),
    Remove(i64),
    Preview(String),
}

fn on_off(a: &mut Args, name: &str) -> Result<Option<bool>, String> {
    a.value(name)?
        .map(|v| match v.as_str() {
            "on" => Ok(true),
            "off" => Ok(false),
            _ => Err(format!("--{name} must be on or off")),
        })
        .transpose()
}

fn id(a: &mut Args) -> Result<i64, String> {
    a.required("id")?
        .parse()
        .map_err(|_| "cron job id must be a number".to_string())
}

pub fn parse(verb: &str, a: &mut Args) -> Result<CronOp, String> {
    Ok(match verb {
        "list" => CronOp::List(a.required("subscription")?),
        "show" => CronOp::Show(id(a)?),
        "add" => {
            let sub = a.required("subscription")?;
            CronOp::Add(
                sub,
                NewCronJob {
                    subscription_id: 0,
                    schedule: a.required_value("schedule")?,
                    command: a.required_value("command")?,
                    timeout_secs: a.number("timeout")?,
                    enabled: on_off(a, "enabled")?,
                },
            )
        }
        "update" => {
            let changes = CronChanges {
                id: id(a)?,
                schedule: a.value("schedule")?,
                command: a.value("command")?,
                timeout_secs: a.number("timeout")?,
                enabled: on_off(a, "enabled")?,
            };
            if changes
                == (CronChanges {
                    id: changes.id,
                    ..Default::default()
                })
            {
                return Err("nothing to change".into());
            }
            CronOp::Update(changes)
        }
        "enable" => CronOp::Enable(id(a)?, true),
        "disable" => CronOp::Enable(id(a)?, false),
        "run" => CronOp::Run(id(a)?),
        "runs" => CronOp::Runs(id(a)?, a.number("limit")?),
        "remove" => {
            let id = id(a)?;
            confirmed(a, "cron remove")?;
            CronOp::Remove(id)
        }
        "preview" => CronOp::Preview(a.required("schedule")?),
        _ => return Err(format!("unknown command 'cron {verb}'")),
    })
}

pub async fn run(core: &Core, op: CronOp, as_json: bool) -> CoreResult<()> {
    let actor = &Actor::Cli;
    match op {
        CronOp::List(key) => {
            let id = subscriptions::resolve(core, &key).await?;
            show(as_json, &cron::list(core, id).await?, |l| table(l));
        }
        CronOp::Show(id) => show(as_json, &cron::get(core, id).await?, job_fields),
        CronOp::Add(key, mut input) => {
            input.subscription_id = subscriptions::resolve(core, &key).await?;
            show(
                as_json,
                &cron::create(core, actor, input).await?,
                job_fields,
            );
        }
        CronOp::Update(changes) => show(
            as_json,
            &cron::update(core, actor, changes).await?,
            job_fields,
        ),
        CronOp::Enable(id, on) => show(
            as_json,
            &cron::set_enabled(core, actor, id, on).await?,
            job_fields,
        ),
        CronOp::Run(id) => show(as_json, &cron::run_now(core, actor, id).await?, |j| {
            format!("started cron job {} ({})\n", j.job.id, j.job.command)
        }),
        CronOp::Runs(id, limit) => show(as_json, &cron::runs(core, id, limit).await?, |r| {
            runs_text(r)
        }),
        CronOp::Remove(id) => show(as_json, &cron::remove(core, actor, id).await?, |j| {
            format!("removed cron job {} ({})\n", j.id, j.command)
        }),
        CronOp::Preview(schedule) => show(as_json, &cron::preview(&schedule)?, |p| {
            let mut out = format!("{}\n", p.description);
            for c in &p.on_calendar {
                out.push_str(&format!("  OnCalendar={c}\n"));
            }
            out
        }),
    }
    Ok(())
}

fn last_run(r: &Option<CronRun>) -> String {
    match r {
        None => "-".into(),
        Some(r) => format!(
            "{} {}{}",
            time(&r.started_at),
            r.result,
            r.exit_code.map(|c| format!(" ({c})")).unwrap_or_default()
        ),
    }
}

fn table(jobs: &[CronJobView]) -> String {
    let mut t = Table::new(&["ID", "SCHEDULE", "WHEN", "COMMAND", "ENABLED", "LAST RUN"]);
    for j in jobs {
        t.row(vec![
            j.job.id.to_string(),
            j.job.schedule.clone(),
            j.description.clone(),
            j.job.command.clone(),
            if j.job.enabled { "on" } else { "off" }.into(),
            last_run(&j.last_run),
        ]);
    }
    t.render()
}

fn job_fields(j: &CronJobView) -> String {
    fields(&[
        ("id", j.job.id.to_string()),
        (
            "schedule",
            format!("{} ({})", j.job.schedule, j.description),
        ),
        ("command", j.job.command.clone()),
        ("timeout", format!("{}s", j.job.timeout_secs)),
        ("enabled", if j.job.enabled { "on" } else { "off" }.into()),
        ("last run", last_run(&j.last_run)),
        ("updated", time(&j.job.updated_at)),
    ])
}

fn runs_text(runs: &[CronRun]) -> String {
    if runs.is_empty() {
        return "no runs recorded (journald is read only on a server with systemd)\n".into();
    }
    let mut out = String::new();
    for r in runs {
        let duration = r
            .duration_ms
            .map(|ms| format!("{:.1}s", ms as f64 / 1000.0))
            .unwrap_or_else(|| "-".into());
        out.push_str(&format!(
            "{}  {}  exit {}  {}\n",
            time(&r.started_at),
            r.result,
            r.exit_code.map_or("-".into(), |c| c.to_string()),
            duration
        ));
        for line in r.output.lines() {
            out.push_str(&format!("    {line}\n"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_args(verb: &str, raw: &[&str]) -> Result<CronOp, String> {
        let raw: Vec<String> = raw.iter().map(|s| s.to_string()).collect();
        let mut a = Args::parse(&raw).unwrap();
        let op = parse(verb, &mut a)?;
        a.finish().map(|_| op)
    }

    #[test]
    fn cron_commands() {
        let Ok(CronOp::Add(sub, job)) = parse_args(
            "add",
            &[
                "a.test",
                "--schedule",
                "0 3 * * *",
                "--command",
                "php x.php",
                "--timeout",
                "60",
            ],
        ) else {
            panic!()
        };
        assert_eq!(sub, "a.test");
        assert_eq!(job.schedule, "0 3 * * *");
        assert_eq!(job.timeout_secs, Some(60));
        assert_eq!(job.enabled, None);
        assert!(parse_args("add", &["a.test", "--schedule", "@daily"]).is_err());
        assert_eq!(
            parse_args("update", &["4", "--enabled", "off"]),
            Ok(CronOp::Update(CronChanges {
                id: 4,
                enabled: Some(false),
                ..Default::default()
            }))
        );
        assert!(parse_args("update", &["4"]).is_err());
        assert!(parse_args("remove", &["4"]).is_err());
        assert_eq!(parse_args("remove", &["4", "--yes"]), Ok(CronOp::Remove(4)));
        assert_eq!(parse_args("disable", &["4"]), Ok(CronOp::Enable(4, false)));
        assert_eq!(
            parse_args("preview", &["*/5 * * * *"]),
            Ok(CronOp::Preview("*/5 * * * *".into()))
        );
        assert!(parse_args("show", &["x"]).is_err());
    }
}
