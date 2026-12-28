//! `metrial build ...`: a site's build memory and the server-wide build queue.

use super::args::Args;
use super::output::{Table, fields, opt_time, time};
use super::run::show;
use crate::core::{
    Actor, Core, CoreResult,
    builds::{self, QueueView, SetBuildMemory, SiteBuild},
    domains,
};

#[derive(Debug, PartialEq)]
pub enum BuildsOp {
    Show(String),
    /// `None`: back to the default.
    Memory {
        domain: String,
        memory_mb: Option<u32>,
    },
    Queue,
}

pub fn parse(verb: &str, a: &mut Args) -> Result<BuildsOp, String> {
    Ok(match verb {
        "show" => BuildsOp::Show(a.required("domain")?),
        "memory" => {
            let domain = a.required("domain")?;
            let value = a.required("memory in MB (or default)")?;
            let memory_mb = match value.as_str() {
                "default" => None,
                v => Some(
                    v.trim_end_matches(['M', 'm'])
                        .parse::<u32>()
                        .map_err(|_| "build memory: a number of MB or `default`".to_string())?,
                ),
            };
            BuildsOp::Memory { domain, memory_mb }
        }
        "queue" => BuildsOp::Queue,
        _ => return Err(format!("unknown command 'build {verb}'")),
    })
}

pub async fn run(core: &Core, op: BuildsOp, as_json: bool) -> CoreResult<()> {
    match op {
        BuildsOp::Show(key) => {
            let id = domains::resolve(core, &key).await?;
            show(as_json, &builds::show(core, id).await?, site_fields);
        }
        BuildsOp::Memory { domain, memory_mb } => {
            let domain_id = domains::resolve(core, &domain).await?;
            let input = SetBuildMemory {
                domain_id,
                memory_mb,
            };
            let done = builds::set_memory(core, &Actor::Cli, input).await?;
            show(as_json, &done, site_fields);
        }
        BuildsOp::Queue => show(
            as_json,
            &builds::queue(core, &crate::core::Actor::Cli).await?,
            queue_table,
        ),
    }
    Ok(())
}

fn mb(v: Option<u32>) -> String {
    v.map_or_else(|| "-".into(), |m| format!("{m} MB"))
}

fn site_fields(b: &SiteBuild) -> String {
    fields(&[
        ("domain", b.domain.clone()),
        (
            "memory",
            match b.memory_mb {
                Some(m) => format!("{m} MB"),
                None => format!("default ({} MB)", b.default_mb),
            },
        ),
        ("effective", format!("{} MB", b.effective_mb)),
        ("plan limit", mb(b.plan_memory_mb)),
        ("learned peak", mb(b.learned_peak_mb)),
        ("expected", format!("{} MB", b.expected_mb)),
    ])
}

/// `waiting for memory (needs 4096 MB, 1200 MB free)` and friends.
pub fn reason_text(reason: &str, need: Option<i32>, free: Option<i32>) -> String {
    match reason {
        "slots" => "all build slots of the server are busy".into(),
        "subscription" => "the project's builds are at their limit".into(),
        "group" => "another site of the repository warms the package cache first".into(),
        "memory" => format!(
            "waiting for memory (needs {} MB, {} MB free)",
            need.unwrap_or(0),
            free.unwrap_or(0)
        ),
        "queue" => "behind a build that waits for memory".into(),
        other => other.into(),
    }
}

fn queue_table(q: &QueueView) -> String {
    let l = &q.limits;
    let mut out = fields(&[
        (
            "limits",
            format!(
                "{} at once, {} per project, {} MB reserve, default build memory {} MB",
                l.global, l.per_subscription, l.reserve_mb, l.default_memory_mb
            ),
        ),
        (
            "server",
            format!(
                "{} cores, {} MB memory, {} MB available",
                l.cores, l.total_mb, l.available_mb
            ),
        ),
    ]);
    let mut t = Table::new(&[
        "ID",
        "KIND",
        "DOMAIN",
        "STATUS",
        "MEMORY",
        "DEPLOYMENT",
        "SINCE",
        "STARTED",
    ]);
    for b in &q.builds {
        let status = match (&b.reason, b.position) {
            (Some(r), Some(p)) => format!("#{p} {}", reason_text(r, b.need_mb, b.free_mb)),
            _ => b.status.clone(),
        };
        let memory = match b.current_mb {
            Some(c) => format!("{c}/{} MB (expects {})", b.cap_mb, b.expected_mb),
            None => format!("expects {} of {} MB", b.expected_mb, b.cap_mb),
        };
        t.row(vec![
            b.id.to_string(),
            b.kind.clone(),
            b.domain.clone(),
            status,
            memory,
            b.deployment_id
                .map_or_else(|| "-".into(), |d| d.to_string()),
            time(&b.created_at),
            opt_time(&b.started_at),
        ]);
    }
    out.push('\n');
    out.push_str(&t.render());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(words: &str) -> Result<BuildsOp, String> {
        let raw: Vec<String> = words.split_whitespace().map(String::from).collect();
        let mut a = Args::parse(&raw[1..])?;
        let op = parse(&raw[0], &mut a)?;
        a.finish()?;
        Ok(op)
    }

    #[test]
    fn build_commands() {
        assert_eq!(p("show a.test").unwrap(), BuildsOp::Show("a.test".into()));
        assert_eq!(
            p("memory a.test 6144").unwrap(),
            BuildsOp::Memory {
                domain: "a.test".into(),
                memory_mb: Some(6144)
            }
        );
        assert_eq!(
            p("memory a.test default").unwrap(),
            BuildsOp::Memory {
                domain: "a.test".into(),
                memory_mb: None
            }
        );
        assert!(p("memory a.test lots").is_err());
        assert_eq!(p("queue").unwrap(), BuildsOp::Queue);
        assert!(p("nope").is_err());
    }
}
