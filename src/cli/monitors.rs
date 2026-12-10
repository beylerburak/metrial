//! `metrial monitor ...`: threshold alerts of a subscription over the core.

use super::args::Args;
use super::output::{Table, fields, opt_time, time};
use super::parse::confirmed;
use super::run::show;
use crate::core::{
    Actor, Core, CoreResult,
    monitors::{self, Firing, Monitor, MonitorChanges, NewMonitor, Summary},
    subscriptions,
};

#[derive(Debug, PartialEq)]
pub enum MonitorOp {
    List(String),
    Add(String, NewMonitor),
    Update(MonitorChanges),
    Remove(i64),
    Evaluate,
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
        .map_err(|_| "monitor id must be a number".to_string())
}

pub fn parse(verb: &str, a: &mut Args) -> Result<MonitorOp, String> {
    Ok(match verb {
        "list" => MonitorOp::List(a.required("subscription")?),
        "add" => {
            let sub = a.required("subscription")?;
            MonitorOp::Add(
                sub,
                NewMonitor {
                    subscription_id: 0,
                    metric: a.required_value("metric")?,
                    threshold: a
                        .number("above")?
                        .ok_or("missing --above <threshold>".to_string())?,
                    duration_minutes: a
                        .number("for")?
                        .ok_or("missing --for <minutes>".to_string())?,
                    enabled: on_off(a, "enabled")?,
                },
            )
        }
        "update" => {
            let changes = MonitorChanges {
                id: id(a)?,
                threshold: a.number("above")?,
                duration_minutes: a.number("for")?,
                enabled: on_off(a, "enabled")?,
            };
            if changes
                == (MonitorChanges {
                    id: changes.id,
                    ..Default::default()
                })
            {
                return Err("nothing to change".into());
            }
            MonitorOp::Update(changes)
        }
        "remove" => {
            let id = id(a)?;
            confirmed(a, "monitor remove")?;
            MonitorOp::Remove(id)
        }
        "evaluate" => MonitorOp::Evaluate,
        _ => return Err(format!("unknown command 'monitor {verb}'")),
    })
}

pub async fn run(core: &Core, op: MonitorOp, as_json: bool) -> CoreResult<()> {
    let actor = &Actor::Cli;
    match op {
        MonitorOp::List(key) => {
            let id = subscriptions::resolve(core, &key).await?;
            show(as_json, &monitors::list(core, actor, id).await?, |l| {
                table(l)
            });
        }
        MonitorOp::Add(key, mut input) => {
            input.subscription_id = subscriptions::resolve(core, &key).await?;
            show(
                as_json,
                &monitors::create(core, actor, input).await?,
                monitor_fields,
            );
        }
        MonitorOp::Update(changes) => show(
            as_json,
            &monitors::update(core, actor, changes).await?,
            monitor_fields,
        ),
        MonitorOp::Remove(id) => show(as_json, &monitors::remove(core, actor, id).await?, |m| {
            format!("removed monitor {} ({})\n", m.id, m.metric)
        }),
        MonitorOp::Evaluate => {
            let summary = monitors::evaluate(core).await?;
            let firing = monitors::firing(core, None).await?;
            show(as_json, &Evaluated { summary, firing }, evaluated_text);
        }
    }
    Ok(())
}

#[derive(serde::Serialize)]
struct Evaluated {
    #[serde(flatten)]
    summary: Summary,
    /// Every monitor firing now, not only the ones that started in this run.
    firing: Vec<Firing>,
}

fn evaluated_text(e: &Evaluated) -> String {
    if e.summary.skipped {
        return "another evaluation is running; nothing done\n".into();
    }
    let mut out = format!(
        "evaluated {} monitor(s): {} started firing, {} resolved\n",
        e.summary.evaluated, e.summary.fired, e.summary.resolved
    );
    for f in &e.firing {
        out.push_str(&format!("  firing since {}: {}\n", time(&f.since), f.label));
    }
    out
}

fn value(m: &Monitor) -> String {
    match (m.last_value, m.metric.as_str()) {
        (None, _) => "-".into(),
        (Some(v), "uptime_down_minutes") => format!("{v:.1} min"),
        (Some(v), _) => format!("{v:.1}%"),
    }
}

fn threshold(m: &Monitor) -> String {
    let unit = if m.metric == "uptime_down_minutes" {
        " min"
    } else {
        "%"
    };
    format!("{}{unit}", m.threshold)
}

fn table(monitors: &[Monitor]) -> String {
    let mut t = Table::new(&[
        "ID", "METRIC", "ABOVE", "FOR", "STATE", "VALUE", "SINCE", "ENABLED",
    ]);
    for m in monitors {
        t.row(vec![
            m.id.to_string(),
            m.metric.clone(),
            threshold(m),
            format!("{} min", m.duration_minutes),
            m.state.clone(),
            value(m),
            opt_time(&m.firing_since),
            if m.enabled { "on" } else { "off" }.into(),
        ]);
    }
    t.render()
}

fn monitor_fields(m: &Monitor) -> String {
    fields(&[
        ("id", m.id.to_string()),
        ("subscription", m.subscription_id.to_string()),
        ("metric", m.metric.clone()),
        ("above", threshold(m)),
        ("for", format!("{} min", m.duration_minutes)),
        ("enabled", if m.enabled { "on" } else { "off" }.into()),
        ("state", m.state.clone()),
        ("value", value(m)),
        ("firing since", opt_time(&m.firing_since)),
        ("evaluated", opt_time(&m.last_evaluated_at)),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_args(verb: &str, raw: &[&str]) -> Result<MonitorOp, String> {
        let raw: Vec<String> = raw.iter().map(|s| s.to_string()).collect();
        let mut a = Args::parse(&raw).unwrap();
        let op = parse(verb, &mut a)?;
        a.finish().map(|_| op)
    }

    #[test]
    fn monitor_commands() {
        assert_eq!(
            parse_args(
                "add",
                &[
                    "a.test",
                    "--metric",
                    "http_5xx_percent",
                    "--above",
                    "5",
                    "--for",
                    "10"
                ]
            ),
            Ok(MonitorOp::Add(
                "a.test".into(),
                NewMonitor {
                    subscription_id: 0,
                    metric: "http_5xx_percent".into(),
                    threshold: 5.0,
                    duration_minutes: 10,
                    enabled: None,
                }
            ))
        );
        assert!(parse_args("add", &["a.test", "--metric", "cpu_percent", "--for", "5"]).is_err());
        assert!(
            parse_args(
                "add",
                &[
                    "a.test",
                    "--metric",
                    "cpu_percent",
                    "--above",
                    "x",
                    "--for",
                    "5"
                ]
            )
            .is_err()
        );
        assert_eq!(
            parse_args("update", &["4", "--above", "7.5", "--enabled", "off"]),
            Ok(MonitorOp::Update(MonitorChanges {
                id: 4,
                threshold: Some(7.5),
                duration_minutes: None,
                enabled: Some(false),
            }))
        );
        assert!(parse_args("update", &["4"]).is_err());
        assert!(parse_args("remove", &["4"]).is_err());
        assert_eq!(
            parse_args("remove", &["4", "--yes"]),
            Ok(MonitorOp::Remove(4))
        );
        assert_eq!(
            parse_args("list", &["a.test"]),
            Ok(MonitorOp::List("a.test".into()))
        );
        assert_eq!(parse_args("evaluate", &[]), Ok(MonitorOp::Evaluate));
        assert!(parse_args("show", &["4"]).is_err());
    }
}
