//! Human output of `metrial subscription map`: one block per domain, its routes and the
//! databases and services behind them indented below.

use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use crate::core::sitemap::{EdgeKind, MapEdge, MapNode, NodeKind, SiteMap};

pub fn text(map: &SiteMap) -> String {
    let nodes: HashMap<&str, &MapNode> = map.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut out_edges: HashMap<&str, Vec<&MapEdge>> = HashMap::new();
    for e in &map.edges {
        out_edges.entry(e.from.as_str()).or_default().push(e);
    }
    let mut r = Render {
        nodes,
        out_edges,
        shown: HashSet::new(),
        out: String::new(),
    };
    let entries = map
        .nodes
        .iter()
        .filter(|n| matches!(n.kind, NodeKind::Domain | NodeKind::Redirect));
    for n in entries {
        r.shown.insert(n.id.as_str());
        let _ = writeln!(r.out, "{}  {}", n.name, domain_facts(n).join(" · "));
        r.children(n, 1, &mut vec![n.id.as_str()]);
    }
    // What no domain reaches: services without a route, unused databases, cron.
    for n in &map.nodes {
        if r.shown.contains(n.id.as_str()) {
            continue;
        }
        match n.kind {
            NodeKind::Cron => {
                let _ = writeln!(r.out, "cron  {} job(s)", n.count.unwrap_or(0));
            }
            NodeKind::Mail | NodeKind::Domain | NodeKind::Redirect => {}
            _ => {
                let _ = writeln!(r.out, "{}", target_label(n));
                r.shown.insert(n.id.as_str());
                r.children(n, 1, &mut vec![n.id.as_str()]);
            }
        }
    }
    if r.out.is_empty() {
        "nothing to show: the subscription has no domains\n".into()
    } else {
        r.out
    }
}

struct Render<'a> {
    nodes: HashMap<&'a str, &'a MapNode>,
    out_edges: HashMap<&'a str, Vec<&'a MapEdge>>,
    shown: HashSet<&'a str>,
    out: String,
}

impl<'a> Render<'a> {
    /// The edges leaving `from`, indented; `path` guards against cycles (depends_on <-> uses).
    fn children(&mut self, from: &'a MapNode, depth: usize, path: &mut Vec<&'a str>) {
        let edges = self
            .out_edges
            .get(from.id.as_str())
            .cloned()
            .unwrap_or_default();
        for e in edges {
            let Some(&to) = self.nodes.get(e.to.as_str()) else {
                continue;
            };
            let pad = "  ".repeat(depth);
            let via = if e.via.is_empty() {
                String::new()
            } else {
                format!(" via {}", e.via.join(", "))
            };
            let line = match e.kind {
                EdgeKind::Route => format!(
                    "{} -> {}",
                    e.path.as_deref().unwrap_or("/"),
                    target_label(to)
                ),
                EdgeKind::Uses => format!("uses {}{via}", target_label(to)),
                EdgeKind::Depends => format!("depends on {}{via}", target_label(to)),
                EdgeKind::Alias => format!("alias of {}", to.name),
                EdgeKind::Redirect => format!("redirects to {}", to.name),
                EdgeKind::Mail => format!("mail: {} mailbox(es)", to.count.unwrap_or(0)),
            };
            let _ = writeln!(self.out, "{pad}{line}");
            self.shown.insert(to.id.as_str());
            let follows = matches!(
                to.kind,
                NodeKind::App | NodeKind::Process | NodeKind::Service
            );
            if follows && !path.contains(&to.id.as_str()) {
                path.push(to.id.as_str());
                self.children(to, depth + 1, path);
                path.pop();
            }
        }
    }
}

fn domain_facts(n: &MapNode) -> Vec<String> {
    let mut facts = Vec::new();
    if let Some(r) = &n.redirect {
        facts.push(format!("redirect {} -> {}", r.code, r.url));
    } else {
        match (n.runtime, &n.version, &n.stack) {
            (Some("php"), Some(v), _) => facts.push(format!("php {v}")),
            (Some("stack"), _, Some(s)) => facts.push(format!("stack {}", s.name)),
            (Some(rt), _, _) => facts.push(rt.to_string()),
            _ => {}
        }
        if let Some(t) = n.tech
            && Some(t) != n.runtime
            && t != "static"
        {
            facts.push(t.to_string());
        }
    }
    match n.https {
        Some("none") => facts.push("no https".into()),
        Some("selfsigned") => facts.push("https (self-signed)".into()),
        Some(_) => facts.push("https".into()),
        None => {}
    }
    if n.suspended {
        facts.push("suspended".into());
    }
    facts
}

/// `process web (running, 312 MB limit)`, `database wp_example (mariadb)`.
fn target_label(n: &MapNode) -> String {
    let word = match (n.kind, n.runtime) {
        (NodeKind::App, Some("container")) => "container",
        (NodeKind::App | NodeKind::Process, _) => "process",
        (NodeKind::Service, _) => "service",
        (NodeKind::Database, _) => "database",
        (NodeKind::Mail, _) => "mail",
        (NodeKind::Cron, _) => "cron",
        (NodeKind::Domain, _) => "domain",
        (NodeKind::Redirect, _) => "redirect",
    };
    let mut details = Vec::new();
    if let Some(s) = &n.stack
        && n.kind == NodeKind::Service
    {
        details.push(format!("stack {}", s.name));
    }
    if let Some(t) = n.tech.filter(|_| n.kind == NodeKind::Database) {
        details.push(t.to_string());
    }
    if let Some(s) = &n.status
        && s.live
    {
        details.push(if s.state == "active" {
            "running".into()
        } else {
            s.state.clone()
        });
    } else if n.suspended
        && matches!(
            n.kind,
            NodeKind::App | NodeKind::Process | NodeKind::Service
        )
    {
        details.push("stopped".into());
    }
    if let Some(m) = n.memory_mb {
        details.push(format!("{m} MB limit"));
    }
    if details.is_empty() {
        format!("{word} {}", n.name)
    } else {
        format!("{word} {} ({})", n.name, details.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::apps::AppStatus;
    use crate::core::sitemap::types::MapStack;

    fn running() -> AppStatus {
        AppStatus {
            installed: true,
            state: "active".into(),
            sub_state: "running".into(),
            pid: Some(1),
            memory_bytes: None,
            uptime_secs: None,
            restarts: 0,
            live: true,
            unit: None,
        }
    }

    fn edge(from: &str, to: &str, kind: EdgeKind, path: Option<&str>, via: &[&str]) -> MapEdge {
        MapEdge {
            from: from.into(),
            to: to.into(),
            kind,
            path: path.map(Into::into),
            via: via.iter().map(|v| v.to_string()).collect(),
        }
    }

    #[test]
    fn renders_blocks_with_indented_children() {
        let mut php = MapNode::new("domain:1".into(), NodeKind::Domain, "example.com", Some(1));
        php.runtime = Some("php");
        php.tech = Some("wordpress");
        php.version = Some("8.3".into());
        php.https = Some("letsencrypt");
        let mut db = MapNode::new(
            "database:3".into(),
            NodeKind::Database,
            "wp_example",
            Some(3),
        );
        db.tech = Some("mariadb");
        let mut node = MapNode::new(
            "domain:2".into(),
            NodeKind::Domain,
            "api.example.com",
            Some(2),
        );
        node.runtime = Some("node");
        node.tech = Some("node");
        node.https = Some("none");
        let mut web = MapNode::new("app:2".into(), NodeKind::App, "web", Some(2));
        web.status = Some(running());
        web.memory_mb = Some(312);
        let mut api = MapNode::new("process:2:api".into(), NodeKind::Process, "api", Some(2));
        api.status = Some(running());
        let mut svc = MapNode::new(
            "service:7:redis".into(),
            NodeKind::Service,
            "redis",
            Some(7),
        );
        svc.stack = Some(MapStack {
            id: 7,
            name: "cache".into(),
        });
        svc.suspended = true;
        let mut cron = MapNode::new("cron".into(), NodeKind::Cron, "cron", None);
        cron.count = Some(2);
        let map = SiteMap {
            subscription_id: 1,
            nodes: vec![php, node, web, api, svc, db, cron],
            edges: vec![
                edge(
                    "domain:1",
                    "database:3",
                    EdgeKind::Uses,
                    None,
                    &["wp-config.php"],
                ),
                edge("domain:2", "app:2", EdgeKind::Route, Some("/"), &[]),
                edge(
                    "domain:2",
                    "process:2:api",
                    EdgeKind::Route,
                    Some("/api/"),
                    &[],
                ),
                edge(
                    "process:2:api",
                    "database:3",
                    EdgeKind::Uses,
                    None,
                    &["DATABASE_URL"],
                ),
            ],
        };
        let expected = "\
example.com  php 8.3 · wordpress · https
  uses database wp_example (mariadb) via wp-config.php
api.example.com  node · no https
  / -> process web (running, 312 MB limit)
  /api/ -> process api (running)
    uses database wp_example (mariadb) via DATABASE_URL
service redis (stack cache, stopped)
cron  2 job(s)
";
        assert_eq!(text(&map), expected);
    }

    #[test]
    fn cycles_do_not_loop() {
        let a = MapNode::new("service:1:a".into(), NodeKind::Service, "a", Some(1));
        let b = MapNode::new("service:1:b".into(), NodeKind::Service, "b", Some(1));
        let map = SiteMap {
            subscription_id: 1,
            nodes: vec![a, b],
            edges: vec![
                edge("service:1:a", "service:1:b", EdgeKind::Uses, None, &[]),
                edge(
                    "service:1:b",
                    "service:1:a",
                    EdgeKind::Depends,
                    None,
                    &["depends_on"],
                ),
            ],
        };
        let out = text(&map);
        assert!(out.lines().count() < 10, "{out}");
    }

    #[test]
    fn empty_map() {
        let map = SiteMap {
            subscription_id: 1,
            nodes: vec![],
            edges: vec![],
        };
        assert!(text(&map).starts_with("nothing to show"));
    }
}
