use std::collections::{BTreeMap, HashMap};

use super::*;

fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn domain(id: i64, name: &str, kind: &str) -> DomainIn {
    DomainIn {
        id,
        name: name.into(),
        kind: kind.into(),
        www: false,
        redirect: None,
        https: "letsencrypt",
    }
}

fn app(domain_id: i64, runtime: &str) -> AppIn {
    AppIn {
        domain_id,
        runtime: runtime.into(),
        running: true,
        port: None,
        memory_mb: None,
        status: None,
        container: None,
        processes: Vec::new(),
        env: BTreeMap::new(),
    }
}

fn db(id: i64, name: &str) -> DbIn {
    DbIn {
        id,
        name: name.into(),
        tech: "mariadb",
    }
}

fn service(name: &str, image: &str) -> ServiceIn {
    ServiceIn {
        name: name.into(),
        image: image.into(),
        ports: Vec::new(),
        volumes: Vec::new(),
        depends_on: Vec::new(),
        memory_mb: None,
        status: None,
        env: BTreeMap::new(),
    }
}

fn input(domains: Vec<DomainIn>) -> Input {
    Input {
        subscription_id: 12,
        suspended: false,
        customer: false,
        php_version: Some("8.3".into()),
        apps: domains
            .iter()
            .filter(|d| d.redirect.is_none())
            .map(|d| app(d.id, "php"))
            .collect(),
        domains,
        stacks: Vec::new(),
        databases: Vec::new(),
        mail: Vec::new(),
        cron_jobs: 0,
        php_files: HashMap::new(),
    }
}

fn node<'a>(m: &'a SiteMap, id: &str) -> &'a MapNode {
    m.nodes
        .iter()
        .find(|n| n.id == id)
        .unwrap_or_else(|| panic!("no node {id}"))
}

fn edges<'a>(m: &'a SiteMap, from: &str, to: &str) -> Vec<&'a MapEdge> {
    m.edges
        .iter()
        .filter(|e| e.from == from && e.to == to)
        .collect()
}

fn via(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn php_wordpress_domain_uses_its_database() {
    let mut i = input(vec![domain(5, "example.com", "main")]);
    i.databases = vec![db(3, "m12_wp"), db(4, "m12_other")];
    i.php_files.insert(
        5,
        PhpFiles {
            wordpress: true,
            values: vec![
                ("wp-config.php", "m12_wp".into()),
                (".env", "mysql://u:p@127.0.0.1/m12_wp".into()),
                (".env", "production".into()),
            ],
        },
    );
    let m = build(i);
    let d = node(&m, "domain:5");
    assert_eq!(d.kind, NodeKind::Domain);
    assert_eq!(
        (d.runtime, d.tech, d.version.as_deref()),
        (Some("php"), Some("wordpress"), Some("8.3"))
    );
    assert_eq!(d.https, Some("letsencrypt"));
    // Merged and sorted: one edge, both proofs.
    let e = edges(&m, "domain:5", "database:3");
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].kind, EdgeKind::Uses);
    assert_eq!(e[0].via, via(&[".env", "wp-config.php"]));
    assert!(edges(&m, "domain:5", "database:4").is_empty());
    // No separate app node for a php domain.
    assert!(m.nodes.iter().all(|n| n.kind != NodeKind::App));
    assert_eq!(node(&m, "database:3").tech, Some("mariadb"));
}

#[test]
fn plain_php_and_static_domains() {
    let mut i = input(vec![
        domain(1, "example.com", "main"),
        domain(2, "files.example.com", "subdomain"),
    ]);
    i.apps[1].runtime = "static".into();
    let m = build(i);
    let php = node(&m, "domain:1");
    assert_eq!(
        (php.tech, php.version.as_deref()),
        (Some("php"), Some("8.3"))
    );
    let st = node(&m, "domain:2");
    assert_eq!(
        (st.runtime, st.tech, st.version.as_deref()),
        (Some("static"), Some("static"), None)
    );
}

#[test]
fn node_site_with_processes_and_database_links() {
    let mut i = input(vec![domain(7, "api.example.com", "domain")]);
    let mut a = app(7, "node");
    a.port = Some(3101);
    a.memory_mb = Some(312);
    a.env = env(&[
        ("DATABASE_URL", "postgres://u:p@h/m12_shop"),
        ("NODE_ENV", "production"),
    ]);
    a.processes = vec![
        ProcessIn {
            name: "api".into(),
            port: Some(3102),
            running: true,
            routes: vec!["/api/".into(), "= /health".into()],
            status: None,
            env: env(&[
                ("DATABASE_URL", "postgres://u:p@h/m12_shop"),
                ("Q", "m12_queue"),
            ]),
        },
        ProcessIn {
            name: "worker".into(),
            port: None,
            running: false,
            routes: vec![],
            status: None,
            env: env(&[]),
        },
    ];
    i.apps = vec![a];
    i.databases = vec![db(3, "m12_shop"), db(4, "m12_queue")];
    let m = build(i);

    let d = node(&m, "domain:7");
    assert_eq!((d.runtime, d.tech), (Some("node"), None));
    let web = node(&m, "app:7");
    assert_eq!(web.kind, NodeKind::App);
    assert_eq!(
        (web.name.as_str(), web.runtime, web.tech, web.memory_mb),
        ("web", Some("node"), Some("node"), Some(312))
    );
    assert_eq!(web.ports, vec![3101]);
    let root = edges(&m, "domain:7", "app:7");
    assert_eq!(root.len(), 1);
    assert_eq!(root[0].kind, EdgeKind::Route);
    assert_eq!(root[0].path.as_deref(), Some("/"));

    let api = node(&m, "process:7:api");
    assert_eq!(
        (api.kind, api.memory_mb, api.suspended),
        (NodeKind::Process, Some(312), false)
    );
    let routes = edges(&m, "domain:7", "process:7:api");
    assert_eq!(
        routes.iter().map(|e| e.path.as_deref()).collect::<Vec<_>>(),
        [Some("/api/"), Some("= /health")]
    );
    // A process without routes stays a node, no route edge; it is stopped on purpose.
    let worker = node(&m, "process:7:worker");
    assert!(worker.suspended);
    assert!(m.edges.iter().all(|e| e.to != "process:7:worker"));

    let uses = edges(&m, "app:7", "database:3");
    assert_eq!(uses[0].via, via(&["DATABASE_URL"]));
    assert_eq!(edges(&m, "process:7:api", "database:4")[0].via, via(&["Q"]));
    assert!(edges(&m, "app:7", "database:4").is_empty());
    // The domain itself does not use databases.
    assert!(edges(&m, "domain:7", "database:3").is_empty());
}

#[test]
fn container_site() {
    let mut i = input(vec![domain(2, "app.example.com", "domain")]);
    let mut a = app(2, "container");
    a.memory_mb = Some(512);
    a.container = Some(ContainerIn {
        image: Some("docker.io/library/redis:7-alpine".into()),
        port: 6379,
    });
    i.apps = vec![a];
    let m = build(i);
    let c = node(&m, "app:2");
    assert_eq!(c.runtime, Some("container"));
    assert_eq!(c.tech, Some("redis"));
    assert_eq!(c.image.as_deref(), Some("redis:7-alpine"));
    assert_eq!(c.version.as_deref(), Some("7-alpine"));
    assert_eq!(c.ports, vec![6379]);
    assert_eq!(c.memory_mb, Some(512));
    assert_eq!(edges(&m, "domain:2", "app:2")[0].path.as_deref(), Some("/"));
    assert_eq!(node(&m, "domain:2").runtime, Some("container"));
}

fn analytics_stack() -> StackIn {
    let mut web = service("web", "ghcr.io/acme/web:1.2");
    web.depends_on = vec!["db".into(), "redis".into(), "queue".into()];
    web.env = env(&[
        ("DATABASE_URL", "postgres://u:p@db:5432/app"),
        ("REDIS_HOST", "redis"),
        ("NODE_ENV", "production"),
        ("SELF", "web"),
    ]);
    web.ports = vec![3000];
    let mut pg = service("db", "docker.io/library/postgres:17-alpine");
    pg.volumes = vec!["pgdata".into()];
    pg.memory_mb = Some(256);
    let redis = service("redis", "redis:7");
    let prod = service("prod", "busybox");
    let queue = service("queue", "rabbitmq:3");
    StackIn {
        id: 3,
        name: "analytics".into(),
        running: true,
        services: vec![web, pg, redis, prod, queue],
        routes: vec![
            (9, "/".into(), "web".into()),
            (9, "/api/".into(), "web".into()),
        ],
    }
}

#[test]
fn stack_routes_services_and_links() {
    let mut i = input(vec![domain(9, "stats.example.com", "domain")]);
    i.apps[0].runtime = "static".into();
    i.stacks = vec![analytics_stack()];
    let m = build(i);

    let d = node(&m, "domain:9");
    assert_eq!(d.runtime, Some("stack"));
    assert_eq!(
        d.stack.as_ref().map(|s| (s.id, s.name.as_str())),
        Some((3, "analytics"))
    );
    let routes = edges(&m, "domain:9", "service:3:web");
    assert_eq!(
        routes.iter().map(|e| e.path.as_deref()).collect::<Vec<_>>(),
        [Some("/"), Some("/api/")]
    );
    // Every service is a node, routed or not.
    let pg = node(&m, "service:3:db");
    assert_eq!(pg.kind, NodeKind::Service);
    assert_eq!(
        (pg.tech, pg.version.as_deref(), pg.image.as_deref()),
        (
            Some("postgres"),
            Some("17-alpine"),
            Some("postgres:17-alpine")
        )
    );
    assert_eq!(pg.volumes, via(&["pgdata"]));
    assert_eq!(pg.memory_mb, Some(256));
    assert_eq!(pg.ref_id, Some(3));
    assert_eq!(node(&m, "service:3:web").tech, Some("docker"));
    assert_eq!(node(&m, "service:3:web").ports, vec![3000]);

    // `uses` wins over `depends` for the same pair and carries both proofs.
    let to_db = edges(&m, "service:3:web", "service:3:db");
    assert_eq!(to_db.len(), 1);
    assert_eq!(to_db[0].kind, EdgeKind::Uses);
    assert_eq!(to_db[0].via, via(&["DATABASE_URL", "depends_on"]));
    // Only depends_on: a depends edge.
    let to_queue = edges(&m, "service:3:web", "service:3:queue");
    assert_eq!(to_queue.len(), 1);
    assert_eq!(to_queue[0].kind, EdgeKind::Depends);
    assert_eq!(to_queue[0].via, via(&["depends_on"]));
    let to_redis = edges(&m, "service:3:web", "service:3:redis");
    assert_eq!(to_redis.len(), 1);
    assert_eq!(to_redis[0].kind, EdgeKind::Uses);
    assert_eq!(to_redis[0].via, via(&["REDIS_HOST", "depends_on"]));
    // `NODE_ENV=production` is not the service `prod`; the self value is not a link.
    assert!(edges(&m, "service:3:web", "service:3:prod").is_empty());
    assert!(edges(&m, "service:3:web", "service:3:web").is_empty());
}

#[test]
fn service_env_names_a_database() {
    let mut i = input(vec![domain(1, "example.com", "main")]);
    let mut s = analytics_stack();
    s.services[0].env = env(&[("DB", "m12_shop")]);
    i.stacks = vec![s];
    i.databases = vec![db(8, "m12_shop")];
    let m = build(i);
    assert_eq!(
        edges(&m, "service:3:web", "database:8")[0].via,
        via(&["DB"])
    );
}

#[test]
fn stopped_stack_and_suspended_subscription() {
    let mut i = input(vec![domain(1, "example.com", "main")]);
    let mut s = analytics_stack();
    s.running = false;
    i.stacks = vec![s];
    let mut j = input(vec![domain(1, "example.com", "main")]);
    j.suspended = true;
    let m = build(i);
    assert!(node(&m, "service:3:db").suspended);
    assert!(!node(&m, "domain:1").suspended);
    assert!(node(&build(j), "domain:1").suspended);
}

#[test]
fn redirects_and_aliases() {
    let mut main = domain(1, "example.com", "main");
    main.www = true;
    let mut to_main = domain(2, "old.example.net", "redirect");
    to_main.redirect = Some((301, "https://Example.com/shop?x=1".into()));
    let mut to_www = domain(3, "www.example.org", "redirect");
    to_www.redirect = Some((302, "https://www.example.com".into()));
    let mut outside = domain(4, "other.example.org", "redirect");
    outside.redirect = Some((301, "https://elsewhere.test".into()));
    to_www.https = "none";
    let alias = domain(5, "example.net", "alias");
    let m = build(input(vec![main, to_main, to_www, outside, alias]));

    let r = node(&m, "domain:2");
    assert_eq!(r.kind, NodeKind::Redirect);
    assert_eq!(
        r.redirect,
        Some(MapRedirect {
            code: 301,
            url: "https://Example.com/shop?x=1".into()
        })
    );
    assert_eq!((r.runtime, r.tech), (None, None));
    assert_eq!(
        edges(&m, "domain:2", "domain:1")[0].kind,
        EdgeKind::Redirect
    );
    // www.<domain> of a domain that has www.
    assert_eq!(
        edges(&m, "domain:3", "domain:1")[0].kind,
        EdgeKind::Redirect
    );
    assert_eq!(node(&m, "domain:3").https, Some("none"));
    assert!(m.edges.iter().all(|e| e.from != "domain:4"));
    let a = edges(&m, "domain:5", "domain:1");
    assert_eq!((a.len(), a[0].kind), (1, EdgeKind::Alias));
    assert_eq!(node(&m, "domain:5").kind, NodeKind::Domain);
}

#[test]
fn alias_does_not_repeat_the_files_of_its_main_domain() {
    let mut i = input(vec![
        domain(1, "example.com", "main"),
        domain(5, "example.net", "alias"),
    ]);
    i.databases = vec![db(3, "m12_wp")];
    for id in [1, 5] {
        i.php_files.insert(
            id,
            PhpFiles {
                wordpress: false,
                values: vec![(".env", "m12_wp".into())],
            },
        );
    }
    let m = build(i);
    assert_eq!(edges(&m, "domain:1", "database:3").len(), 1);
    assert!(edges(&m, "domain:5", "database:3").is_empty());
}

#[test]
fn mail_and_cron() {
    let mut i = input(vec![
        domain(1, "example.com", "main"),
        domain(2, "b.example.com", "domain"),
    ]);
    i.mail = vec![(1, 3), (99, 1)];
    i.cron_jobs = 4;
    let m = build(i);
    let mail = node(&m, "mail:1");
    assert_eq!(
        (mail.kind, mail.name.as_str(), mail.count, mail.ref_id),
        (NodeKind::Mail, "example.com", Some(3), Some(1))
    );
    assert_eq!(edges(&m, "domain:1", "mail:1")[0].kind, EdgeKind::Mail);
    assert!(
        m.nodes
            .iter()
            .all(|n| n.id != "mail:99" && n.id != "mail:2")
    );
    let cron = node(&m, "cron");
    assert_eq!(
        (cron.kind, cron.count, cron.ref_id),
        (NodeKind::Cron, Some(4), None)
    );
    assert!(m.edges.iter().all(|e| e.from != "cron" && e.to != "cron"));
    assert!(build(input(vec![])).nodes.is_empty());
}

#[test]
fn customers_never_see_what_proves_a_link() {
    let mut i = input(vec![domain(1, "example.com", "main")]);
    i.customer = true;
    i.databases = vec![db(3, "m12_wp")];
    i.php_files.insert(
        1,
        PhpFiles {
            wordpress: true,
            values: vec![("wp-config.php", "m12_wp".into())],
        },
    );
    i.stacks = vec![analytics_stack()];
    let m = build(i);
    assert!(!m.edges.is_empty());
    assert!(m.edges.iter().all(|e| e.via.is_empty()));
    // The link is still there.
    assert_eq!(edges(&m, "domain:1", "database:3").len(), 1);
    assert_eq!(
        edges(&m, "service:3:web", "service:3:redis")[0].kind,
        EdgeKind::Uses
    );
}

#[test]
fn edges_are_unique_per_from_to_kind_path() {
    let mut e = Edges::default();
    e.add("a", "b", EdgeKind::Route, Some("/"), &[]);
    e.add("a", "b", EdgeKind::Route, Some("/"), &[]);
    e.add("a", "b", EdgeKind::Route, Some("/x/"), &[]);
    e.add("a", "b", EdgeKind::Uses, None, &via(&["B", "A"]));
    e.add("a", "b", EdgeKind::Uses, None, &via(&["A", "C"]));
    let list = e.finish(false);
    assert_eq!(list.len(), 3);
    assert_eq!(list[2].via, via(&["A", "B", "C"]));
}

#[test]
fn url_hosts() {
    assert_eq!(
        url_host("https://Example.com/a?b").as_deref(),
        Some("example.com")
    );
    assert_eq!(
        url_host("http://u:p@example.com:8080/").as_deref(),
        Some("example.com")
    );
    assert_eq!(url_host("example.com/x").as_deref(), Some("example.com"));
    assert_eq!(url_host("https://").as_deref(), None);
    assert_eq!(url_host("").as_deref(), None);
}

#[test]
fn json_shape_is_the_contract() {
    let mut i = input(vec![domain(5, "example.com", "main")]);
    i.databases = vec![db(3, "wp_example")];
    i.php_files.insert(
        5,
        PhpFiles {
            wordpress: true,
            values: vec![("wp-config.php", "wp_example".into())],
        },
    );
    i.mail = vec![(5, 2)];
    let json = serde_json::to_value(build(i)).unwrap();
    let node_keys = [
        "id",
        "kind",
        "name",
        "ref_id",
        "runtime",
        "tech",
        "version",
        "image",
        "ports",
        "status",
        "memory_mb",
        "https",
        "redirect",
        "suspended",
        "volumes",
        "stack",
        "count",
    ];
    for n in json["nodes"].as_array().unwrap() {
        let keys: Vec<&str> = n.as_object().unwrap().keys().map(String::as_str).collect();
        let mut want = node_keys.to_vec();
        want.sort_unstable();
        let mut got = keys.clone();
        got.sort_unstable();
        assert_eq!(got, want, "{n}");
    }
    assert_eq!(
        json,
        serde_json::json!({
            "subscription_id": 12,
            "nodes": [
                {
                    "id": "domain:5", "kind": "domain", "name": "example.com", "ref_id": 5,
                    "runtime": "php", "tech": "wordpress", "version": "8.3", "image": null,
                    "ports": [], "status": null, "memory_mb": null, "https": "letsencrypt",
                    "redirect": null, "suspended": false, "volumes": [], "stack": null,
                    "count": null
                },
                {
                    "id": "database:3", "kind": "database", "name": "wp_example", "ref_id": 3,
                    "runtime": null, "tech": "mariadb", "version": null, "image": null,
                    "ports": [], "status": null, "memory_mb": null, "https": null,
                    "redirect": null, "suspended": false, "volumes": [], "stack": null,
                    "count": null
                },
                {
                    "id": "mail:5", "kind": "mail", "name": "example.com", "ref_id": 5,
                    "runtime": null, "tech": null, "version": null, "image": null,
                    "ports": [], "status": null, "memory_mb": null, "https": null,
                    "redirect": null, "suspended": false, "volumes": [], "stack": null,
                    "count": 2
                }
            ],
            "edges": [
                { "from": "domain:5", "to": "database:3", "kind": "uses", "path": null,
                  "via": ["wp-config.php"] },
                { "from": "domain:5", "to": "mail:5", "kind": "mail", "path": null, "via": [] }
            ]
        })
    );
}
