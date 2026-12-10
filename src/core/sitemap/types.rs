//! The JSON of the site map. Names and shapes are a contract with the web UI.

use serde::Serialize;

use crate::core::apps::AppStatus;

#[derive(Debug, Clone, Serialize)]
pub struct SiteMap {
    pub subscription_id: i64,
    pub nodes: Vec<MapNode>,
    pub edges: Vec<MapEdge>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeKind {
    Domain,
    Redirect,
    App,
    Process,
    Service,
    Database,
    Mail,
    Cron,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EdgeKind {
    Route,
    Uses,
    Depends,
    Alias,
    Redirect,
    Mail,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MapRedirect {
    pub code: i16,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MapStack {
    pub id: i64,
    pub name: String,
}

/// Every field is always present (`null` or `[]` when it does not apply).
#[derive(Debug, Clone, Serialize)]
pub struct MapNode {
    /// `domain:<id>` (also redirects), `app:<domain id>`, `process:<domain id>:<name>`,
    /// `service:<stack id>:<name>`, `database:<id>`, `mail:<domain id>`, `cron`.
    pub id: String,
    pub kind: NodeKind,
    pub name: String,
    /// Domain id (domain, redirect, app, process, mail), stack id (service), database id.
    pub ref_id: Option<i64>,
    /// Domain: `static`, `php`, `node`, `container`, `stack`; app and process: `node` or
    /// `container`.
    pub runtime: Option<&'static str>,
    /// Logo key: `wordpress`, `php`, `node`, `docker`, `postgres`, `mariadb`, `mysql`, `redis`,
    /// `mongo`, `nginx`, `static`.
    pub tech: Option<&'static str>,
    /// PHP version of a php domain; image tag of a service or container.
    pub version: Option<String>,
    pub image: Option<String>,
    pub ports: Vec<u16>,
    /// Live state of an app, process or service (the object `/apps` and `/stacks` give).
    pub status: Option<AppStatus>,
    /// Configured memory limit in MiB.
    pub memory_mb: Option<u64>,
    /// Domain and redirect: `letsencrypt`, `custom`, `selfsigned` or `none`.
    pub https: Option<&'static str>,
    pub redirect: Option<MapRedirect>,
    /// The subscription is suspended (domains) or the app or stack is stopped on purpose.
    pub suspended: bool,
    /// Service: the named volumes it mounts.
    pub volumes: Vec<String>,
    /// A service's stack, or the stack a domain is routed to.
    pub stack: Option<MapStack>,
    /// Mail: mailboxes; cron: jobs.
    pub count: Option<i64>,
}

impl MapNode {
    pub fn new(id: String, kind: NodeKind, name: &str, ref_id: Option<i64>) -> Self {
        Self {
            id,
            kind,
            name: name.to_string(),
            ref_id,
            runtime: None,
            tech: None,
            version: None,
            image: None,
            ports: Vec::new(),
            status: None,
            memory_mb: None,
            https: None,
            redirect: None,
            suspended: false,
            volumes: Vec::new(),
            stack: None,
            count: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MapEdge {
    pub from: String,
    pub to: String,
    pub kind: EdgeKind,
    /// Route: the path prefix (`/` for the whole domain); otherwise `null`.
    pub path: Option<String>,
    /// Uses and depends: what proves the link (variable names, `wp-config.php`, `.env`,
    /// `depends_on`). Always empty for customers.
    pub via: Vec<String>,
}
