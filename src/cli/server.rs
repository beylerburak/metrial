//! `metrial server status|overview` and `metrial search <term>`.

use super::args::Args;
use super::output::{Table, fields};
use super::run::show;
use crate::core::{
    Core, CoreResult,
    server::{
        self, Health, Overview, SearchHit, SearchQuery,
        attention::{Attention, AttentionList},
    },
};

#[derive(Debug, PartialEq)]
pub enum ServerOp {
    Status,
    Tailscale,
    Overview,
    /// `metrial attention`: what needs looking at across the server.
    Attention,
    Search(SearchQuery),
}

pub fn parse(verb: &str, _a: &mut Args) -> Result<ServerOp, String> {
    match verb {
        "tailscale" => Ok(ServerOp::Tailscale),
        "status" => Ok(ServerOp::Status),
        "overview" => Ok(ServerOp::Overview),
        _ => Err(format!("unknown command 'server {verb}'")),
    }
}

/// `metrial search <term> [--limit 5]`: the term sits where the verb would.
pub fn parse_search(term: String, a: &mut Args) -> Result<ServerOp, String> {
    Ok(ServerOp::Search(SearchQuery {
        q: term,
        limit: a.number("limit")?,
    }))
}

pub async fn run(core: &Core, op: ServerOp, as_json: bool) -> CoreResult<()> {
    match op {
        ServerOp::Tailscale => show(
            as_json,
            &server::tailscale_status(core, &crate::core::Actor::Cli).await?,
            |status| {
                fields(&[
                    ("Tailscale", status.message.into()),
                    (
                        "tailnet",
                        status.identity.tailnet.clone().unwrap_or_default(),
                    ),
                    ("server", status.identity.server.clone().unwrap_or_default()),
                    (
                        "addresses",
                        status
                            .identity
                            .addresses
                            .iter()
                            .map(ToString::to_string)
                            .collect::<Vec<_>>()
                            .join(", "),
                    ),
                    ("access", status.access.into()),
                ])
            },
        ),
        ServerOp::Status => show(as_json, &server::status(core).await?, status_text),
        ServerOp::Overview => show(
            as_json,
            &server::overview(core, &crate::core::Actor::Cli).await?,
            overview_text,
        ),
        ServerOp::Attention => {
            let items = server::attention::for_actor(core, &crate::core::Actor::Cli, None).await?;
            show(as_json, &AttentionList::new(items), |l| {
                attention_text(&l.items)
            })
        }
        ServerOp::Search(q) => show(as_json, &server::search(core, &q).await?, |hits| {
            hits_table(hits)
        }),
    }
    Ok(())
}

/// `1536 MiB`-style sizes, base 1024.
fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut v = bytes as f64;
    let mut unit = 0;
    while v >= 1024.0 && unit < UNITS.len() - 1 {
        v /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", UNITS[unit])
    }
}

fn percent(part: u64, total: u64) -> String {
    if total == 0 {
        "-".into()
    } else {
        format!("{:.0}%", part as f64 * 100.0 / total as f64)
    }
}

fn uptime(seconds: u64) -> String {
    let (d, h, m) = (seconds / 86400, seconds % 86400 / 3600, seconds % 3600 / 60);
    match d {
        0 => format!("{h}h {m}m"),
        _ => format!("{d}d {h}h {m}m"),
    }
}

fn status_text(h: &Health) -> String {
    let m = &h.memory;
    let mut out = fields(&[
        ("host", h.hostname.clone()),
        ("os", format!("{} (kernel {})", h.os, h.kernel)),
        ("uptime", uptime(h.uptime_seconds)),
        (
            "load",
            format!(
                "{:.2} {:.2} {:.2} ({} CPUs)",
                h.load[0], h.load[1], h.load[2], h.cpus
            ),
        ),
        (
            "memory",
            format!(
                "{} of {} used ({})",
                size(m.used_bytes),
                size(m.total_bytes),
                percent(m.used_bytes, m.total_bytes)
            ),
        ),
        (
            "swap",
            format!(
                "{} of {}",
                size(m.swap_used_bytes),
                size(m.swap_total_bytes)
            ),
        ),
        (
            "panel",
            format!(
                "metrial {} (pid {}, {} RSS)",
                h.panel.version,
                h.panel.pid,
                size(h.panel.rss_bytes)
            ),
        ),
    ]);
    let mut disks = Table::new(&["MOUNT", "FS", "USED", "SIZE", "FREE", "USE"]);
    for d in &h.disks {
        disks.row(vec![
            d.mount.clone(),
            d.fs_type.clone(),
            size(d.used_bytes),
            size(d.total_bytes),
            size(d.available_bytes),
            format!("{}%", d.percent),
        ]);
    }
    let mut services = Table::new(&["SERVICE", "STATE", "VERSION"]);
    for s in &h.services {
        services.row(vec![
            s.name.clone(),
            s.state.clone(),
            s.version.clone().unwrap_or_else(|| "-".into()),
        ]);
    }
    out.push('\n');
    out.push_str(&disks.render());
    out.push('\n');
    out.push_str(&services.render());
    out
}

fn overview_text(o: &Overview) -> String {
    let s = &o.subscriptions;
    let c = &o.certificates;
    let mut out = fields(&[
        (
            "projects",
            format!(
                "{} active, {} suspended, {} expired, {} expiring",
                s.active, s.suspended, s.expired, s.expiring
            ),
        ),
        ("customers", o.customers.to_string()),
        ("plans", o.plans.to_string()),
        ("domains", o.domains.to_string()),
        ("databases", o.databases.to_string()),
        (
            "certificates",
            format!(
                "{} total, {} expiring, {} failing",
                c.total, c.expiring, c.failing
            ),
        ),
    ]);
    out.push_str("\nneeds attention\n");
    out.push_str(&attention_table(&o.attention));
    out
}

/// Severity, kind, what it is about (the subscription's domain in brackets when it differs)
/// and a short detail.
pub(super) fn attention_table(items: &[Attention]) -> String {
    let mut t = Table::new(&["SEVERITY", "KIND", "TARGET", "DETAIL"]);
    for a in items {
        let detail = match (&a.error, a.days_left, a.percent) {
            (Some(e), _, _) => e.lines().next().unwrap_or_default().to_string(),
            (None, _, Some(p)) => format!("{p}% of the disk limit"),
            (None, Some(d), _) => format!("{d} day(s) left"),
            _ => String::new(),
        };
        let target = match &a.subscription_domain {
            Some(s) if *s != a.label => format!("{} ({s})", a.label),
            _ => a.label.clone(),
        };
        t.row(vec![a.severity.into(), a.kind.into(), target, detail]);
    }
    t.render()
}

fn attention_text(items: &[Attention]) -> String {
    if items.is_empty() {
        return "all good\n".into();
    }
    attention_table(items)
}

fn hits_table(hits: &[SearchHit]) -> String {
    let mut t = Table::new(&["KIND", "ID", "NAME", "DETAIL"]);
    for h in hits {
        t.row(vec![
            h.kind.clone(),
            h.id.to_string(),
            h.label.clone(),
            h.detail.clone().unwrap_or_default(),
        ]);
    }
    t.render()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_sizes_and_uptime() {
        assert_eq!(size(512), "512 B");
        assert_eq!(size(1536 * 1024 * 1024), "1.5 GiB");
        assert_eq!(uptime(90061), "1d 1h 1m");
        assert_eq!(uptime(3660), "1h 1m");
        assert_eq!(percent(1, 4), "25%");
        assert_eq!(percent(1, 0), "-");
    }
}
