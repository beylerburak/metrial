use super::args::Args;
use crate::core::{
    Actor, Core, CoreResult, domains,
    observability::{self as obs, LogQuery, UptimeConfig},
    subscriptions,
};
#[derive(Debug, PartialEq)]
pub enum ObsOp {
    Logs(String, LogQuery, bool),
    Stats(String, Option<String>, i32),
    Resources(String),
    Uptime(String),
    Configure(String, UptimeConfig),
}
pub fn parse(noun: &str, verb: &str, a: &mut Args) -> Result<ObsOp, String> {
    Ok(match (noun, verb) {
        ("logs", "tail" | "follow") => ObsOp::Logs(
            a.required("domain")?,
            LogQuery {
                kind: a.value("kind")?,
                lines: a.number("lines")?,
                filter: a.value("filter")?,
                status: a.number("status")?,
            },
            verb == "follow",
        ),
        ("stats", "show") => ObsOp::Stats(
            a.required("subscription")?,
            a.value("domain")?,
            a.number("days")?.unwrap_or(1),
        ),
        ("stats", "resources") => ObsOp::Resources(a.required("subscription")?),
        ("uptime", "show") => ObsOp::Uptime(a.required("domain")?),
        ("uptime", "set") => ObsOp::Configure(
            a.required("domain")?,
            UptimeConfig {
                enabled: match a.value("enabled")?.as_deref() {
                    Some("on") => true,
                    Some("off") => false,
                    _ => return Err("--enabled on|off is required".into()),
                },
                https: match a.value("https")?.as_deref() {
                    Some("off") => false,
                    Some("on") | None => true,
                    _ => return Err("--https on|off".into()),
                },
                expected_status: a.number("status")?.unwrap_or(200),
                timeout_ms: a.number("timeout-ms")?.unwrap_or(5000),
            },
        ),
        _ => return Err(format!("unknown command '{noun} {verb}'")),
    })
}
pub async fn run(core: &Core, op: ObsOp, json: bool) -> CoreResult<()> {
    let actor = &Actor::Cli;
    match op {
        ObsOp::Logs(key, q, follow) => {
            let id = domains::resolve(core, &key).await?;
            let mut cursor = obs::LogCursor::default();
            loop {
                let (value, next) = obs::follow_logs(core, actor, id, q.clone(), cursor).await?;
                super::run::show(json, &value, |v| {
                    v.lines.iter().map(|s| format!("{s}\n")).collect()
                });
                cursor = next;
                if !follow {
                    break;
                }
                tokio::select! {_=tokio::signal::ctrl_c()=>break,_=tokio::time::sleep(std::time::Duration::from_secs(1))=>{}}
            }
        }
        ObsOp::Stats(key, domain, days) => {
            let id = subscriptions::resolve(core, &key).await?;
            let domain = match domain {
                Some(d) => Some(domains::resolve(core, &d).await?),
                None => None,
            };
            super::run::show(
                json,
                &obs::stats(core, actor, id, domain, days).await?,
                super::output::json,
            );
        }
        ObsOp::Resources(key) => {
            let id = subscriptions::resolve(core, &key).await?;
            super::run::show(
                json,
                &obs::resources(core, actor, id).await?,
                super::output::json,
            );
        }
        ObsOp::Uptime(key) => {
            let id = domains::resolve(core, &key).await?;
            super::run::show(
                json,
                &obs::uptime(core, actor, id).await?,
                super::output::json,
            );
        }
        ObsOp::Configure(key, input) => {
            let id = domains::resolve(core, &key).await?;
            super::run::show(
                json,
                &obs::configure(core, actor, id, input).await?,
                super::output::json,
            );
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses() {
        let mut a = Args::parse(&["a.test".into(), "--lines".into(), "20".into()]).unwrap();
        assert!(matches!(
            parse("logs", "tail", &mut a).unwrap(),
            ObsOp::Logs(_, _, false)
        ));
        a.finish().unwrap();
    }
}
