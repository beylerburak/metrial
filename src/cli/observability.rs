use super::args::Args;
use crate::core::{
    Actor, Core, CoreResult, domains,
    observability::{self as obs, LogQuery, SearchInput, UptimeConfig},
    subscriptions,
};
#[derive(Debug, PartialEq)]
pub enum ObsOp {
    Logs(String, LogQuery, bool),
    Stats(String, Option<String>, i32),
    Resources(String),
    Uptime(String),
    Configure(String, UptimeConfig),
    Search(SearchInput),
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
        ("logs", "search") => ObsOp::Search(parse_search(a)?),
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
/// `metrial logs search`: the flags become the same tokens the search box takes.
fn parse_search(a: &mut Args) -> Result<SearchInput, String> {
    let mut q = Vec::new();
    for (flag, token) in [
        ("site", "site"),
        ("status", "status"),
        ("kind", "kind"),
        ("method", "method"),
        ("path", "path"),
    ] {
        if let Some(v) = a.value(flag)? {
            q.push(format!("{token}:{}", quote(&v)?));
        }
    }
    while let Some(word) = a.next() {
        q.push(quote(&word)?);
    }
    let time = |s: Option<String>, flag: &str| {
        s.map(|s| {
            chrono::DateTime::parse_from_rfc3339(&s)
                .map(|t| t.with_timezone(&chrono::Utc))
                .map_err(|_| format!("--{flag} must be an RFC 3339 time"))
        })
        .transpose()
    };
    Ok(SearchInput {
        q: Some(q.join(" ")),
        range: a.value("range")?,
        limit: a.number("limit")?,
        before: a.value("before")?,
        from: time(a.value("from")?, "from")?,
        to: time(a.value("to")?, "to")?,
    })
}
/// The query has no escape for a double quote, so a value holding one cannot be sent.
fn quote(s: &str) -> Result<String, String> {
    if s.contains('"') {
        return Err("search values cannot contain a double quote".into());
    }
    Ok(if s.is_empty() || s.contains(char::is_whitespace) {
        format!("\"{s}\"")
    } else {
        s.to_string()
    })
}
fn search_line(l: &obs::SearchLine) -> String {
    let time = l.time.format("%Y-%m-%d %H:%M:%S");
    match l.kind {
        obs::SearchKind::Access => format!(
            "{time} {} {} {} {}",
            l.site,
            l.status.map_or("-".into(), |s| s.to_string()),
            l.method.as_deref().unwrap_or("-"),
            l.path.as_deref().unwrap_or("-")
        ),
        obs::SearchKind::Error => format!(
            "{time} {} error {}",
            l.site,
            l.message.as_deref().unwrap_or(&l.raw)
        ),
    }
}
fn search_text(r: &obs::Search) -> String {
    let mut out: String = r.lines.iter().map(|l| search_line(l) + "\n").collect();
    out.push_str(&format!(
        "# {} lines, scanned {:.1} MB in {} files\n",
        r.lines.len(),
        r.scanned_bytes as f64 / 1_048_576.0,
        r.files
    ));
    match r.truncated {
        Some("limit") => out.push_str(&format!(
            "# more lines match: --before {}\n",
            r.next_before.as_deref().unwrap_or("")
        )),
        Some(_) => out.push_str(
            "# the scan limit (size or time) was reached before the start of the range\n",
        ),
        None => {}
    }
    out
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
        ObsOp::Search(input) => {
            let found = obs::search(core, actor, input).await?;
            super::run::show(json, &found, search_text);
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

    #[test]
    fn search_flags_become_tokens() {
        let raw: Vec<String> = [
            "--site",
            "a.test",
            "--status",
            "5xx",
            "--range",
            "6h",
            "--limit",
            "50",
            "slow",
            "two words",
        ]
        .map(String::from)
        .to_vec();
        let mut a = Args::parse(&raw).unwrap();
        let ObsOp::Search(i) = parse("logs", "search", &mut a).unwrap() else {
            panic!("not a search")
        };
        a.finish().unwrap();
        assert_eq!(
            i.q.as_deref(),
            Some("site:a.test status:5xx slow \"two words\"")
        );
        assert_eq!((i.range.as_deref(), i.limit), (Some("6h"), Some(50)));
        let mut a = Args::parse(&["--from".into(), "yesterday".into()]).unwrap();
        assert!(parse("logs", "search", &mut a).is_err());
        let mut a = Args::parse(&["say \"hi\"".into()]).unwrap();
        assert!(parse("logs", "search", &mut a).is_err());
    }
}
