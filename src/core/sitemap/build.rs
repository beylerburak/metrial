//! The graph of the site map from plain data: no database, no files, so every rule is
//! unit-tested. `collect.rs` gathers the [`Input`].

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::links::{
    clean_image, image_tag, matching_keys, names_database, names_service, tech_of_image,
};
use super::types::{EdgeKind, MapEdge, MapNode, MapRedirect, MapStack, NodeKind, SiteMap};
use crate::core::apps::AppStatus;

/// The name the UI gives the main app of a node or container site.
pub(super) const MAIN_APP: &str = "web";

pub(super) struct Input {
    pub subscription_id: i64,
    /// The subscription is suspended.
    pub suspended: bool,
    /// The reader is a customer: no variable names or file names in `via`.
    pub customer: bool,
    pub php_version: Option<String>,
    pub domains: Vec<DomainIn>,
    pub apps: Vec<AppIn>,
    pub stacks: Vec<StackIn>,
    pub databases: Vec<DbIn>,
    /// Mail-enabled domains: (domain id, mailboxes).
    pub mail: Vec<(i64, i64)>,
    pub cron_jobs: usize,
    /// What the files of php domains say, by domain id.
    pub php_files: HashMap<i64, PhpFiles>,
}

pub(super) struct DomainIn {
    pub id: i64,
    pub name: String,
    /// `main`, `domain`, `subdomain`, `alias` or `redirect`.
    pub kind: String,
    pub www: bool,
    pub redirect: Option<(i16, String)>,
    /// `letsencrypt`, `custom`, `selfsigned` or `none`.
    pub https: &'static str,
}

pub(super) struct AppIn {
    pub domain_id: i64,
    pub runtime: String,
    pub running: bool,
    pub port: Option<i32>,
    pub memory_mb: Option<i32>,
    pub status: Option<AppStatus>,
    pub container: Option<ContainerIn>,
    pub processes: Vec<ProcessIn>,
    /// Shared and own variables (node and container only).
    pub env: BTreeMap<String, String>,
}

pub(super) struct ContainerIn {
    /// Registry reference (`None` for a build).
    pub image: Option<String>,
    pub port: i32,
}

pub(super) struct ProcessIn {
    pub name: String,
    pub port: Option<i32>,
    pub running: bool,
    /// Route paths as the UI writes them (`/api/`, `= /health`).
    pub routes: Vec<String>,
    pub status: Option<AppStatus>,
    pub env: BTreeMap<String, String>,
}

pub(super) struct StackIn {
    pub id: i64,
    pub name: String,
    pub running: bool,
    pub services: Vec<ServiceIn>,
    /// (domain id, path, service)
    pub routes: Vec<(i64, String, String)>,
}

pub(super) struct ServiceIn {
    pub name: String,
    /// As compose views show it (`postgres:17`, `build <context>`, `image of <service>`).
    pub image: String,
    pub ports: Vec<u16>,
    pub volumes: Vec<String>,
    pub depends_on: Vec<String>,
    pub memory_mb: Option<u64>,
    pub status: Option<AppStatus>,
    /// Empty when the compose file cannot be read.
    pub env: BTreeMap<String, String>,
}

pub(super) struct DbIn {
    pub id: i64,
    pub name: String,
    /// Logo key of the engine.
    pub tech: &'static str,
}

/// What the document root of a php domain holds.
#[derive(Default)]
pub(super) struct PhpFiles {
    pub wordpress: bool,
    /// (file that proves a link, value that may name a database)
    pub values: Vec<(&'static str, String)>,
}

/// Edges keyed by (from, to, kind, path) with their merged `via`.
#[derive(Default)]
struct Edges {
    order: Vec<(String, String, EdgeKind, Option<String>)>,
    via: HashMap<(String, String, EdgeKind, Option<String>), BTreeSet<String>>,
}

impl Edges {
    fn add(&mut self, from: &str, to: &str, kind: EdgeKind, path: Option<&str>, via: &[String]) {
        let key = (
            from.to_string(),
            to.to_string(),
            kind,
            path.map(str::to_string),
        );
        let slot = self.via.entry(key.clone()).or_insert_with(|| {
            self.order.push(key);
            BTreeSet::new()
        });
        slot.extend(via.iter().cloned());
    }

    /// Merges a `depends` edge into a `uses` edge of the same pair, then lists the edges.
    fn finish(mut self, customer: bool) -> Vec<MapEdge> {
        let depends: Vec<_> = self
            .order
            .iter()
            .filter(|k| k.2 == EdgeKind::Depends)
            .cloned()
            .collect();
        for k in depends {
            let uses = (k.0.clone(), k.1.clone(), EdgeKind::Uses, None);
            if self.via.contains_key(&uses) {
                let via = self.via.remove(&k).unwrap_or_default();
                self.via.entry(uses).or_default().extend(via);
                self.order.retain(|o| *o != k);
            }
        }
        self.order
            .into_iter()
            .map(|k| {
                let via = if customer {
                    Vec::new()
                } else {
                    self.via
                        .get(&k)
                        .map(|v| v.iter().cloned().collect())
                        .unwrap_or_default()
                };
                MapEdge {
                    from: k.0,
                    to: k.1,
                    kind: k.2,
                    path: k.3,
                    via,
                }
            })
            .collect()
    }
}

fn mib(v: Option<i32>) -> Option<u64> {
    v.and_then(|m| u64::try_from(m).ok()).filter(|m| *m > 0)
}

/// Host of a redirect target, lowercase, without scheme, credentials, port and path.
pub(super) fn url_host(url: &str) -> Option<String> {
    let rest = url.trim().split_once("://").map_or(url.trim(), |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = if host.starts_with('[') {
        host.to_string()
    } else {
        host.split(':').next().unwrap_or_default().to_string()
    };
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

pub(super) fn build(input: Input) -> SiteMap {
    let mut b = Builder {
        nodes: Vec::new(),
        edges: Edges::default(),
        input: &input,
    };
    b.domains();
    b.stacks();
    b.databases();
    b.uses();
    b.mail();
    b.cron();
    let customer = input.customer;
    SiteMap {
        subscription_id: input.subscription_id,
        nodes: b.nodes,
        edges: b.edges.finish(customer),
    }
}

struct Builder<'a> {
    nodes: Vec<MapNode>,
    edges: Edges,
    input: &'a Input,
}

fn domain_id(id: i64) -> String {
    format!("domain:{id}")
}

fn database_id(id: i64) -> String {
    format!("database:{id}")
}

fn service_id(stack: i64, name: &str) -> String {
    format!("service:{stack}:{name}")
}

/// The stack a domain is routed to (with whether the route is `/`), its `/` route first.
fn stack_of(input: &Input, domain: i64) -> Option<(&StackIn, bool)> {
    let mut found = None;
    for s in &input.stacks {
        for (d, path, _) in &s.routes {
            if *d != domain {
                continue;
            }
            if path == "/" {
                return Some((s, true));
            }
            found.get_or_insert((s, false));
        }
    }
    found
}

fn app_of(input: &Input, domain: i64) -> Option<&AppIn> {
    input.apps.iter().find(|a| a.domain_id == domain)
}

impl Builder<'_> {
    fn domains(&mut self) {
        let input = self.input;
        let main = input.domains.iter().find(|d| d.kind == "main");
        for d in &input.domains {
            let mut n = MapNode::new(
                domain_id(d.id),
                if d.redirect.is_some() {
                    NodeKind::Redirect
                } else {
                    NodeKind::Domain
                },
                &d.name,
                Some(d.id),
            );
            n.https = Some(d.https);
            n.suspended = input.suspended;
            if let Some((code, url)) = &d.redirect {
                n.redirect = Some(MapRedirect {
                    code: *code,
                    url: url.clone(),
                });
                self.nodes.push(n);
                self.redirect_edge(d);
                continue;
            }
            let app = app_of(input, d.id);
            let routed = stack_of(input, d.id);
            n.stack = routed.map(|(s, _)| MapStack {
                id: s.id,
                name: s.name.clone(),
            });
            let runtime = match (routed, app) {
                (Some((_, true)), _) => "stack",
                (_, Some(a)) => match a.runtime.as_str() {
                    "php" => "php",
                    "node" => "node",
                    "container" => "container",
                    _ => "static",
                },
                _ => "static",
            };
            n.runtime = Some(runtime);
            match runtime {
                "static" => n.tech = Some("static"),
                "php" => {
                    n.tech = Some(if input.php_files.get(&d.id).is_some_and(|f| f.wordpress) {
                        "wordpress"
                    } else {
                        "php"
                    });
                    n.version = input.php_version.clone();
                }
                _ => {}
            }
            self.nodes.push(n);
            if d.kind == "alias"
                && let Some(m) = main
            {
                self.edges.add(
                    &domain_id(d.id),
                    &domain_id(m.id),
                    EdgeKind::Alias,
                    None,
                    &[],
                );
            }
            if runtime == "node" || runtime == "container" {
                self.app_nodes(d);
            }
        }
    }

    fn redirect_edge(&mut self, d: &DomainIn) {
        let Some((_, url)) = &d.redirect else { return };
        let Some(host) = url_host(url) else { return };
        let target = self.input.domains.iter().find(|o| {
            o.id != d.id
                && (o.name.eq_ignore_ascii_case(&host)
                    || (o.www
                        && host.strip_prefix("www.") == Some(o.name.to_ascii_lowercase().as_str())))
        });
        if let Some(t) = target {
            self.edges.add(
                &domain_id(d.id),
                &domain_id(t.id),
                EdgeKind::Redirect,
                None,
                &[],
            );
        }
    }

    /// The main app and the extra processes of a node or container site.
    fn app_nodes(&mut self, d: &DomainIn) {
        let input = self.input;
        let Some(a) = app_of(input, d.id) else { return };
        let container = a.container.as_ref().filter(|_| a.runtime == "container");
        let id = format!("app:{}", d.id);
        let mut n = MapNode::new(id.clone(), NodeKind::App, MAIN_APP, Some(d.id));
        n.suspended = input.suspended || !a.running;
        n.status = a.status.clone();
        match container {
            Some(c) => {
                n.runtime = Some("container");
                let image = c.image.as_deref().and_then(clean_image);
                n.tech = Some(tech_of_image(image.as_deref().unwrap_or("")));
                n.version = image.as_deref().and_then(image_tag);
                n.image = image;
                n.ports = u16::try_from(c.port).ok().into_iter().collect();
            }
            None => {
                n.runtime = Some("node");
                n.tech = Some("node");
                n.ports = a
                    .port
                    .and_then(|p| u16::try_from(p).ok())
                    .into_iter()
                    .collect();
            }
        }
        n.memory_mb = mib(a.memory_mb);
        self.nodes.push(n);
        self.edges
            .add(&domain_id(d.id), &id, EdgeKind::Route, Some("/"), &[]);
        if container.is_some() {
            return;
        }
        for p in &a.processes {
            let pid = format!("process:{}:{}", d.id, p.name);
            let mut n = MapNode::new(pid.clone(), NodeKind::Process, &p.name, Some(d.id));
            n.runtime = Some("node");
            n.tech = Some("node");
            n.ports = p
                .port
                .and_then(|p| u16::try_from(p).ok())
                .into_iter()
                .collect();
            n.status = p.status.clone();
            n.memory_mb = mib(a.memory_mb);
            n.suspended = input.suspended || !a.running || !p.running;
            self.nodes.push(n);
            for path in &p.routes {
                self.edges
                    .add(&domain_id(d.id), &pid, EdgeKind::Route, Some(path), &[]);
            }
        }
    }

    fn stacks(&mut self) {
        let input = self.input;
        let domains: BTreeSet<i64> = input.domains.iter().map(|d| d.id).collect();
        for s in &input.stacks {
            for svc in &s.services {
                let id = service_id(s.id, &svc.name);
                let mut n = MapNode::new(id, NodeKind::Service, &svc.name, Some(s.id));
                let image = clean_image(&svc.image);
                n.tech = Some(tech_of_image(image.as_deref().unwrap_or("")));
                n.version = image.as_deref().and_then(image_tag);
                n.image = image;
                n.ports = svc.ports.clone();
                n.volumes = svc.volumes.clone();
                n.status = svc.status.clone();
                n.memory_mb = svc.memory_mb.filter(|m| *m > 0);
                n.suspended = input.suspended || !s.running;
                n.stack = Some(MapStack {
                    id: s.id,
                    name: s.name.clone(),
                });
                self.nodes.push(n);
            }
            for (d, path, service) in &s.routes {
                if domains.contains(d) && s.services.iter().any(|x| &x.name == service) {
                    self.edges.add(
                        &domain_id(*d),
                        &service_id(s.id, service),
                        EdgeKind::Route,
                        Some(path),
                        &[],
                    );
                }
            }
            for svc in &s.services {
                for dep in svc.depends_on.iter().filter(|dep| *dep != &svc.name) {
                    if s.services.iter().any(|x| &x.name == dep) {
                        self.edges.add(
                            &service_id(s.id, &svc.name),
                            &service_id(s.id, dep),
                            EdgeKind::Depends,
                            None,
                            &["depends_on".to_string()],
                        );
                    }
                }
            }
        }
    }

    fn databases(&mut self) {
        for db in &self.input.databases {
            let mut n = MapNode::new(
                database_id(db.id),
                NodeKind::Database,
                &db.name,
                Some(db.id),
            );
            n.tech = Some(db.tech);
            self.nodes.push(n);
        }
    }

    /// `uses` edges: which database or service a part of the site names in its settings.
    fn uses(&mut self) {
        let input = self.input;
        // php domains: wp-config.php and .env of the document root.
        for d in input.domains.iter().filter(|d| d.kind != "alias") {
            let Some(files) = input.php_files.get(&d.id) else {
                continue;
            };
            if !self
                .nodes
                .iter()
                .any(|n| n.id == domain_id(d.id) && n.runtime == Some("php"))
            {
                continue;
            }
            for db in &input.databases {
                let via: BTreeSet<String> = files
                    .values
                    .iter()
                    .filter(|(_, v)| names_database(v, &db.name))
                    .map(|(file, _)| file.to_string())
                    .collect();
                if !via.is_empty() {
                    let via: Vec<String> = via.into_iter().collect();
                    self.edges.add(
                        &domain_id(d.id),
                        &database_id(db.id),
                        EdgeKind::Uses,
                        None,
                        &via,
                    );
                }
            }
        }
        // Node and container apps, extra processes.
        for a in &input.apps {
            let on_map = |id: &str| self.nodes.iter().any(|n| n.id == id);
            let app_id = format!("app:{}", a.domain_id);
            let mut users: Vec<(String, &BTreeMap<String, String>)> = Vec::new();
            if on_map(&app_id) {
                users.push((app_id, &a.env));
                users.extend(
                    a.processes
                        .iter()
                        .map(|p| (format!("process:{}:{}", a.domain_id, p.name), &p.env)),
                );
            }
            for (from, env) in users {
                for db in &input.databases {
                    let via = matching_keys(env, |_, v| names_database(v, &db.name));
                    if !via.is_empty() {
                        self.edges
                            .add(&from, &database_id(db.id), EdgeKind::Uses, None, &via);
                    }
                }
            }
        }
        // Stack services: databases and sibling services.
        for s in &input.stacks {
            for svc in &s.services {
                let from = service_id(s.id, &svc.name);
                for db in &input.databases {
                    let via = matching_keys(&svc.env, |_, v| names_database(v, &db.name));
                    if !via.is_empty() {
                        self.edges
                            .add(&from, &database_id(db.id), EdgeKind::Uses, None, &via);
                    }
                }
                for other in s.services.iter().filter(|o| o.name != svc.name) {
                    let via = matching_keys(&svc.env, |k, v| names_service(k, v, &other.name));
                    if !via.is_empty() {
                        self.edges.add(
                            &from,
                            &service_id(s.id, &other.name),
                            EdgeKind::Uses,
                            None,
                            &via,
                        );
                    }
                }
            }
        }
    }

    fn mail(&mut self) {
        for (domain, mailboxes) in &self.input.mail {
            if !self.input.domains.iter().any(|d| d.id == *domain) {
                continue;
            }
            let name = self
                .input
                .domains
                .iter()
                .find(|d| d.id == *domain)
                .map(|d| d.name.clone())
                .unwrap_or_default();
            let id = format!("mail:{domain}");
            let mut n = MapNode::new(id.clone(), NodeKind::Mail, &name, Some(*domain));
            n.count = Some(*mailboxes);
            self.nodes.push(n);
            self.edges
                .add(&domain_id(*domain), &id, EdgeKind::Mail, None, &[]);
        }
    }

    fn cron(&mut self) {
        if self.input.cron_jobs > 0 {
            let mut n = MapNode::new("cron".into(), NodeKind::Cron, "cron", None);
            n.count = Some(self.input.cron_jobs as i64);
            self.nodes.push(n);
        }
    }
}

#[cfg(test)]
#[path = "build_tests.rs"]
mod tests;
