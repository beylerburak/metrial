//! Staff and an `admin_only` project (see [`crate::core::access`]): for them it does not exist.
//! Generated from the route table so new routes are covered: every route naming one of its
//! records answers as for a missing id, every list and overview answers exactly as before the
//! project was there, and nothing mentions it. On a database of its own, made on the server of
//! `METRIAL_TEST_DATABASE_URL`. The MCP counterpart is in `mcp/tools/admin_only_tests.rs`.

use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicU32, Ordering},
};

use axum::{
    Router,
    body::Body,
    extract::Request,
    http::{Method, StatusCode, header},
};
use serde_json::Value;
use tower::ServiceExt;

use super::matrix_tests::{
    Fixture, Ids, app, call_json, concrete, fixture, id_for, ids, login, status,
};
use super::policy::{Scope, staff_scope, tests::protected_routes};
use super::trusted_tests::OWN_WRITES;
use crate::core::{Actor, access, access::absent::Absent, projects, scoped, terminal};

/// An id no record has.
const MISSING: i64 = 999_999_999;

pub(crate) struct Scratch {
    pub(crate) url: String,
    server: sqlx::PgPool,
    name: String,
}

impl Scratch {
    /// Counts and lists are compared, so no other test may write to the database.
    pub(crate) async fn new(server_url: &str) -> Self {
        let server = sqlx::PgPool::connect(server_url).await.unwrap();
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "admin_only_{}_{}",
            chrono::Utc::now().timestamp_micros(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE DATABASE {name}")))
            .execute(&server)
            .await
            .unwrap();
        let (base, _) = server_url.rsplit_once('/').unwrap();
        Self {
            url: format!("{base}/{name}"),
            server,
            name,
        }
    }

    pub(crate) async fn remove(self) {
        let name = &self.name;
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "DROP DATABASE {name} WITH (FORCE)"
        )))
        .execute(&self.server)
        .await
        .unwrap();
    }
}

/// Two customers' projects, a staff and an admin login; no platform-owned project yet.
pub(crate) struct World {
    pub(crate) f: Fixture,
    pub(crate) plan: i64,
    pub(crate) staff_id: i64,
    pub(crate) staff: String,
    pub(crate) admin: String,
}

fn write_log(f: &Fixture, site: &str, path: &str, referer: &str) {
    std::fs::create_dir_all(f.core.hosting.vhosts_root.join(site)).unwrap();
    let logs = crate::hosting::observability::sitelogs::root(&f.core.hosting).join(site);
    std::fs::create_dir_all(&logs).unwrap();
    let now = chrono::Utc::now().format("%d/%b/%Y:%H:%M:%S +0000");
    let line =
        format!("203.0.113.9 - - [{now}] \"GET {path} HTTP/1.1\" 200 1 \"{referer}\" \"t\"\n");
    use std::io::Write;
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(logs.join("access.log"))
        .unwrap()
        .write_all(line.as_bytes())
        .unwrap();
}

async fn queue_build(f: &Fixture, ids: &Ids, position: i32) {
    sqlx::query(
        "INSERT INTO build_jobs (kind, subscription_id, domain_id, status, expected_mb, cap_mb,
                                 owner, position, reason)
         VALUES ('container', $1, $2, 'queued', 100, 100, 'test', $3, 'slots')",
    )
    .bind(ids.subscription)
    .bind(ids.domain)
    .bind(position)
    .execute(&f.core.db)
    .await
    .unwrap();
}

pub(crate) async fn world(url: &str) -> World {
    let f = fixture(url).await;
    let db = &f.core.db;
    let plan: i64 = sqlx::query_scalar("SELECT plan_id FROM subscriptions WHERE id = $1")
        .bind(f.own.subscription)
        .fetch_one(db)
        .await
        .unwrap();
    for sql in [
        "DELETE FROM backups WHERE subscription_id = $1",
        "DELETE FROM databases WHERE subscription_id = $1",
        "DELETE FROM subscriptions WHERE id = $1",
    ] {
        sqlx::query(sql)
            .bind(f.platform.subscription)
            .execute(db)
            .await
            .unwrap();
    }
    write_log(&f, &format!("a{}.matrix.test", f.tag), "/visible", "-");
    queue_build(&f, &f.own, 1).await;
    sqlx::query(
        "INSERT INTO traffic_hours (domain_id, hour, data)
         VALUES ($1, date_trunc('hour', now()), '{\"requests\":1,\"bytes\":1,
             \"statuses\":[0,1,0,0,0],\"bots\":0,\"paths\":{},\"ips\":[],\"referrers\":{}}')",
    )
    .bind(f.own.domain)
    .execute(db)
    .await
    .unwrap();
    let (staff_id, staff) = login(&f.core, &f.tag, "staff", None).await;
    let (_, admin) = login(&f.core, &f.tag, "admin", None).await;
    World {
        f,
        plan,
        staff_id,
        staff,
        admin,
    }
}

pub(crate) struct Hidden {
    pub(crate) ids: Ids,
    pub(crate) domain: String,
    pub(crate) name: String,
    pub(crate) database: String,
    tag: String,
    user: String,
}

impl Hidden {
    /// The words of it found in `text`.
    pub(crate) fn leaks(&self, text: &str) -> Vec<String> {
        let lower = text.to_lowercase();
        let mut found: Vec<String> = ["nightjar", self.tag.as_str()]
            .iter()
            .filter(|w| lower.contains(*w))
            .map(|w| w.to_string())
            .collect();
        let user = Absent {
            names: vec![self.user.clone()],
            ..Absent::default()
        };
        if user.mentions(text) {
            found.push(self.user.clone());
        }
        found
    }
}

/// A platform-owned `admin_only` project with something in every list staff have, and with
/// traces of it elsewhere.
pub(crate) async fn hide(w: &World) -> Hidden {
    let f = &w.f;
    let db = &f.core.db;
    let tag = format!("zq{}", f.tag);
    let ids = ids(&f.core, None, w.plan, &tag).await;
    let domain = format!("{tag}.matrix.test");
    let name = format!("Nightjar {}", f.tag);
    let user = format!("m{}", ids.subscription);
    sqlx::query(
        "UPDATE subscriptions SET admin_only = true, name = $2, ends_at = current_date + 1,
                disk_used_bytes = 10485760, disk_checked_at = now() WHERE id = $1",
    )
    .bind(ids.subscription)
    .bind(&name)
    .execute(db)
    .await
    .unwrap();
    let text = |sql: &'static str, value: String| sqlx::query(sql).bind(value);
    let by_domain = |sql: &'static str| sqlx::query(sql).bind(ids.domain);
    by_domain("UPDATE domains SET dns_state = 'mismatch', dns_checked_at = now() WHERE id = $1")
        .execute(db)
        .await
        .unwrap();
    by_domain(
        "INSERT INTO certificates (domain_id, source, issuer, names, expires_at, auto_renew,
                                   private_key_path, fullchain_path)
         SELECT id, 'custom', 'x', ARRAY[name], now() + interval '2 days', false, '/k', '/c'
         FROM domains WHERE id = $1",
    )
    .execute(db)
    .await
    .unwrap();
    by_domain("INSERT INTO uptime_checks (domain_id, enabled, up, checked_at) VALUES ($1, true, false, now())")
        .execute(db)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE monitors SET state = 'firing', firing_since = now(), last_value = 99 WHERE id = $1",
    )
    .bind(ids.monitor)
    .execute(db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO backups (subscription_id, domain, status, error, manifest, finished_at)
         SELECT $1, $2, 'failed', 'no space for ' || $2, manifest, now() FROM backups WHERE id = $3",
    )
    .bind(ids.subscription)
    .bind(&domain)
    .bind(ids.backup)
    .execute(db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO backup_drills (subscription_id, backup_id, status, finished_at, error)
         VALUES ($1, $2, 'failed', now(), 'broken')",
    )
    .bind(ids.subscription)
    .bind(ids.backup)
    .execute(db)
    .await
    .unwrap();
    // Ahead of the visible one in line.
    queue_build(f, &ids, 1).await;
    sqlx::query("UPDATE build_jobs SET position = 2 WHERE subscription_id = $1")
        .bind(f.own.subscription)
        .execute(db)
        .await
        .unwrap();
    // The action log: by its id, and naming it only in free text.
    for (kind, label, of, error, detail) in [
        (
            "subscription",
            Some(domain.clone()),
            Some(ids.subscription),
            None,
            "{}".into(),
        ),
        (
            "subscription",
            Some(domain.clone()),
            None,
            None,
            "{}".into(),
        ),
        (
            "server",
            None,
            None,
            Some(format!("vhost of {name} failed")),
            "{}".into(),
        ),
        (
            "server",
            None,
            None,
            None,
            format!(r#"{{"note":["copied from {domain}"]}}"#),
        ),
        (
            "server",
            None,
            None,
            None,
            format!(r#"{{"user":"{user}"}}"#),
        ),
    ] {
        sqlx::query(
            "INSERT INTO action_log (actor_kind, actor_label, action, target_type, target_label,
                                     subscription_id, result, error, detail)
             VALUES ('cli', 'cli', 'test.trace', $1, $2, $3, 'ok', $4, $5::jsonb)",
        )
        .bind(kind)
        .bind(label)
        .bind(of)
        .bind(error)
        .bind::<String>(detail)
        .execute(db)
        .await
        .unwrap();
    }
    text(
        "INSERT INTO notifications (kind, label, detail)
         VALUES ('subscription.provision_failed', 'new.example.test', jsonb_build_object('error', $1::text))",
        format!("{domain} is already taken"),
    )
    .execute(db)
    .await
    .unwrap();
    write_log(f, &domain, "/secret", "-");
    sqlx::query(
        "UPDATE traffic_hours SET data = jsonb_set(data, '{referrers}',
             jsonb_build_object('https://' || $2::text || '/', 1)) WHERE domain_id = $1",
    )
    .bind(f.own.domain)
    .bind(&domain)
    .execute(db)
    .await
    .unwrap();
    // A visible site's log names it too.
    write_log(
        f,
        &format!("a{}.matrix.test", f.tag),
        "/from-it",
        &format!("https://{domain}/"),
    );
    Hidden {
        ids,
        database: format!("mx{tag}"),
        domain,
        name,
        tag,
        user,
    }
}

pub(crate) fn missing() -> Ids {
    Ids {
        subscription: MISSING,
        domain: MISSING,
        cron: MISSING,
        database: MISSING,
        deployment: MISSING,
        backup: MISSING,
        mailbox: MISSING,
        alias: MISSING,
        key: MISSING,
        stack: MISSING,
        destination: MISSING,
        monitor: MISSING,
    }
}

/// Without what changes between two reads by itself.
pub(crate) fn settled(mut v: Value) -> Value {
    fn walk(v: &mut Value) {
        match v {
            Value::Object(map) => {
                // The window of a log search; the live figures of the server.
                for key in [
                    "from",
                    "to",
                    "server",
                    "host",
                    "checked_at",
                    "available_mb",
                    "scanned_bytes",
                ] {
                    map.remove(key);
                }
                map.values_mut().for_each(walk);
            }
            Value::Array(items) => items.iter_mut().for_each(walk),
            _ => {}
        }
    }
    walk(&mut v);
    v
}

/// The reads of a visible project's records: none may mention or count the hidden one.
fn visible_reads(w: &World) -> Vec<String> {
    protected_routes()
        .into_iter()
        // A followed log never ends its body; a download or an export needs real data (and an
        // export is logged).
        .filter(|(m, p)| {
            m == Method::GET
                && !["/follow", "/download", "/export"]
                    .iter()
                    .any(|end| p.ends_with(end))
        })
        .filter_map(|(m, p)| {
            let scope = staff_scope(&m, &p).filter(|s| *s != Scope::Own)?;
            Some(format!("/api{}", concrete(&p, id_for(scope, &w.f.own))))
        })
        .collect()
}

/// The reads without a record in the path, with the queries they need.
fn own_reads(w: &World) -> Vec<String> {
    let mut uris = Vec::new();
    for (m, p) in protected_routes() {
        if m != Method::GET || staff_scope(&m, &p) != Some(Scope::Own) {
            continue;
        }
        let uri = format!("/api{}", concrete(&p, 1));
        match p.as_str() {
            // The live figures of this machine; checked for mentions below.
            "/server/status" => {}
            "/search" => {
                for q in ["matrix.test", "nightjar", &format!("zq{}", w.f.tag)] {
                    uris.push(format!("{uri}?q={q}"));
                }
            }
            "/cron/preview" => uris.push(format!("{uri}?schedule=%40daily")),
            "/logs/search" => {
                uris.push(format!("{uri}?range=24h"));
                uris.push(format!("{uri}?range=24h&q=matrix.test"));
            }
            _ => uris.push(uri),
        }
    }
    uris
}

/// The status alone: a followed log never ends its body.
async fn status_only(app: &Router, uri: &str, cookie: &str) -> StatusCode {
    let request = Request::builder()
        .uri(uri)
        .header(header::COOKIE, format!("metrial_session={cookie}"))
        .body(Body::empty())
        .unwrap();
    app.clone().oneshot(request).await.unwrap().status()
}

async fn read_all(app: &Router, uris: &[String], cookie: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for uri in uris {
        let (s, body) = status(app, &Method::GET, uri, Some(cookie)).await;
        assert!(!s.is_server_error(), "{uri}: {s} {body}");
        let body = serde_json::from_str::<Value>(&body)
            .map(|v| settled(v).to_string())
            .unwrap_or(body);
        out.insert(uri.clone(), format!("{s} {body}"));
    }
    out
}

/// Lists the admin must find the project in: else the walk checks nothing.
const SHOWING: &[&str] = &[
    "/api/projects",
    "/api/databases",
    "/api/certificates",
    "/api/deployments",
    "/api/backups",
    "/api/mailboxes",
    "/api/actions",
    "/api/search?q=nightjar",
    "/api/logs/search?range=24h",
    "/api/attention",
    "/api/builds",
    "/api/backups/drills",
];

#[tokio::test]
async fn staff_see_nothing_of_an_admin_only_project() {
    let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
        return;
    };
    let scratch = Scratch::new(&url).await;
    let w = world(&scratch.url).await;
    let app = app(w.f.core.clone(), None);
    let mut uris = own_reads(&w);
    uris.extend(visible_reads(&w));
    let before = read_all(&app, &uris, &w.staff).await;
    let admin_before = read_all(&app, &uris, &w.admin).await;

    let h = hide(&w).await;
    // Every list, count and overview reads as if it were not there.
    let after = read_all(&app, &uris, &w.staff).await;
    for (uri, answer) in &after {
        assert_eq!(h.leaks(answer), Vec::<String>::new(), "{uri}: {answer}");
        assert_eq!(
            answer, &before[uri],
            "{uri} changed with the hidden project"
        );
    }
    let admin_after = read_all(&app, &uris, &w.admin).await;
    for uri in SHOWING {
        let answer = &admin_after[*uri];
        assert!(!h.leaks(answer).is_empty(), "admin, {uri}: {answer}");
        assert_ne!(answer, &admin_before[*uri], "admin, {uri}");
    }
    // New admin surfaces refuse staff before reading the server or contacting a provider.
    for (method, path) in [
        (Method::GET, "/api/server/tailscale".into()),
        (
            Method::GET,
            format!("/api/projects/{}/backup-plans", h.ids.subscription),
        ),
        (
            Method::PUT,
            format!("/api/projects/{}/backup-plans/1", h.ids.subscription),
        ),
        (
            Method::POST,
            format!("/api/domains/{}/private-dns", h.ids.domain),
        ),
    ] {
        assert_eq!(
            status(&app, &method, &path, Some(&w.staff)).await.0,
            StatusCode::FORBIDDEN,
            "{method} {path}"
        );
    }
    let (_, live) = status(&app, &Method::GET, "/api/server/status", Some(&w.staff)).await;
    assert_eq!(h.leaks(&live), Vec::<String>::new(), "{live}");

    // Every route with an id answers for its records exactly as for ids that do not exist.
    let (mut compared, mut admin_found) = (0, 0);
    for (m, p) in protected_routes() {
        if !p.contains("{id}") {
            continue;
        }
        let scope = staff_scope(&m, &p);
        if scope == Some(Scope::Own) {
            continue;
        }
        let id = |ids: &Ids| scope.map_or(ids.subscription, |s| id_for(s, ids));
        let (hidden, absent) = (
            format!("/api{}", concrete(&p, id(&h.ids))),
            format!("/api{}", concrete(&p, id(&missing()))),
        );
        let mut pairs = vec![(hidden.clone(), absent.clone())];
        if let Some(rest) = hidden.strip_prefix("/api/projects") {
            let old = absent.strip_prefix("/api/projects").unwrap();
            pairs.push((
                format!("/api/subscriptions{rest}"),
                format!("/api/subscriptions{old}"),
            ));
        }
        for (hidden, absent) in pairs {
            let got = status(&app, &m, &hidden, Some(&w.staff)).await;
            let want = status(&app, &m, &absent, Some(&w.staff)).await;
            assert_eq!(got, want, "{m} {hidden} differs from {absent}");
            assert_eq!(
                h.leaks(&got.1),
                Vec::<String>::new(),
                "{m} {hidden}: {}",
                got.1
            );
            let refused = if scope.is_some() {
                StatusCode::NOT_FOUND
            } else {
                StatusCode::FORBIDDEN
            };
            assert_eq!(got.0, refused, "{m} {hidden}: {}", got.1);
            compared += 1;
        }
        if m == Method::GET && scope.is_some() {
            let s = status_only(&app, &hidden, &w.admin).await;
            admin_found += usize::from(s == StatusCode::OK);
        }
    }
    assert!(compared > 150, "only {compared} routes compared");
    assert!(admin_found > 40, "the admin found only {admin_found}");

    // Writes without a record in the path: each is decided (see `trusted_tests`).
    for (m, p) in protected_routes() {
        if m == Method::GET || staff_scope(&m, &p) != Some(Scope::Own) {
            continue;
        }
        assert!(
            OWN_WRITES.contains(&(m.as_str(), p.as_str())),
            "{m} {p}: a staff write without a record in the path; make core treat admin only \
             projects it could reach as missing, then list it in `trusted_tests`"
        );
        // A missing id: "log in as customer" would change what the session below is.
        let (_, body) = status(
            &app,
            &m,
            &format!("/api{}", concrete(&p, MISSING)),
            Some(&w.staff),
        )
        .await;
        assert_eq!(h.leaks(&body), Vec::<String>::new(), "{m} {p}: {body}");
    }

    // Ids in the query.
    for query in [
        "/api/actions?subscription_id=",
        "/api/attention?project=",
        "/api/attention?subscription=",
        "/api/mailboxes?subscription=",
    ] {
        let got = status(
            &app,
            &Method::GET,
            &format!("{query}{}", h.ids.subscription),
            Some(&w.staff),
        )
        .await;
        let want = status(
            &app,
            &Method::GET,
            &format!("{query}{MISSING}"),
            Some(&w.staff),
        )
        .await;
        assert_eq!(h.leaks(&got.1), Vec::<String>::new(), "{query}: {}", got.1);
        assert_eq!(got, want, "{query}");
    }

    // Ids in the body: a backup of it, into it, and of it into another project.
    let own = w.f.own.subscription;
    let bodies = |ids: &Ids| {
        [
            (
                "/api/backups",
                format!(r#"{{"subscription_id":{}}}"#, ids.subscription),
            ),
            (
                "/api/backups/restore",
                format!(
                    r#"{{"id":{},"subscription_id":{},"confirm":"x"}}"#,
                    w.f.own.backup, ids.subscription
                ),
            ),
            (
                "/api/backups/restore",
                format!(
                    r#"{{"id":{},"subscription_id":{own},"confirm":"x"}}"#,
                    ids.backup
                ),
            ),
        ]
    };
    for ((uri, hidden), (_, absent)) in bodies(&h.ids).into_iter().zip(bodies(&missing())) {
        let got = call_json(&app, Method::POST, uri, &w.staff, &hidden).await;
        let want = call_json(&app, Method::POST, uri, &w.staff, &absent).await;
        assert_eq!(got, want, "{uri} {hidden}");
        assert_eq!(got.0, StatusCode::NOT_FOUND, "{uri} {hidden}: {}", got.1);
    }

    // Taking its domain is refused without naming it.
    let customer: i64 = sqlx::query_scalar("SELECT customer_id FROM subscriptions WHERE id = $1")
        .bind(own)
        .fetch_one(&w.f.core.db)
        .await
        .unwrap();
    for (uri, body) in [
        (
            "/api/projects".to_string(),
            format!(
                r#"{{"domain":"{}","plan_id":{},"customer_id":{customer}}}"#,
                h.domain, w.plan
            ),
        ),
        (
            format!("/api/projects/{own}/domains"),
            format!(r#"{{"name":"{}"}}"#, h.domain),
        ),
    ] {
        let (s, v) = call_json(&app, Method::POST, &uri, &w.staff, &body).await;
        assert_eq!(s, StatusCode::CONFLICT, "{uri}: {v}");
        let said = v.to_string().to_lowercase().replace(&h.domain, "");
        assert_eq!(h.leaks(&said), Vec::<String>::new(), "{uri}: {v}");
    }
    drop(app);
    w.f.core.db.close().await;
    scratch.remove().await;
}

#[tokio::test]
async fn only_admins_switch_it_and_it_outlives_the_project() {
    let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
        return;
    };
    let scratch = Scratch::new(&url).await;
    let w = world(&scratch.url).await;
    let core = &w.f.core;
    let db = &core.db;
    let staff = Actor::Staff {
        id: w.staff_id,
        email: "s@matrix.test".into(),
    };
    let admin = Actor::Cli;
    let code = |e: crate::core::CoreError| e.code().code.to_string();

    // A customer's project cannot be admin only, by hand either.
    let theirs = w.f.own.subscription;
    let refused = projects::set_admin_only(core, &admin, theirs, true, true)
        .await
        .unwrap_err();
    assert_eq!(code(refused), "admin_only_platform_only");
    assert!(
        sqlx::query("UPDATE subscriptions SET admin_only = true WHERE id = $1")
            .bind(theirs)
            .execute(db)
            .await
            .is_err()
    );

    let ids = ids(core, None, w.plan, &format!("zq{}", w.f.tag)).await;
    let id = ids.subscription;
    assert!(access::view_subscription(core, &staff, id).await.is_ok());
    for enabled in [true, false] {
        assert!(
            projects::set_admin_only(core, &staff, id, enabled, true)
                .await
                .is_err()
        );
    }
    assert!(
        projects::admin_only_leftovers(core, &staff, id)
            .await
            .is_err()
    );

    let refusal = projects::set_admin_only(core, &admin, id, true, false)
        .await
        .unwrap_err();
    assert!(refusal.to_string().contains("@daily true"), "{refusal}");
    assert_eq!(code(refusal), "admin_only_confirm_required");
    assert!(access::view_subscription(core, &staff, id).await.is_ok());

    let change = projects::set_admin_only(core, &admin, id, true, true)
        .await
        .unwrap();
    assert!(change.subscription.admin_only);
    assert!(!change.remaining.is_empty());
    let missing = access::view_subscription(core, &staff, MISSING).await;
    assert_eq!(access::view_subscription(core, &staff, id).await, missing);
    assert!(terminal::open(core, &staff, id).await.is_err());
    assert!(access::view_subscription(core, &admin, id).await.is_ok());
    let customer: i64 = sqlx::query_scalar("SELECT id FROM customers ORDER BY id LIMIT 1")
        .fetch_one(db)
        .await
        .unwrap();
    let refused = projects::update(
        core,
        &admin,
        id,
        projects::ProjectChanges {
            customer_id: Some(Some(customer)),
            ..Default::default()
        },
    )
    .await
    .unwrap_err();
    assert_eq!(code(refused), "admin_only_customer");

    // A backup made meanwhile stays the admin's after the flag is cleared.
    let made: i64 = sqlx::query_scalar(
        "INSERT INTO backups (subscription_id, domain, status, manifest)
         SELECT subscription_id, domain, status,
                jsonb_set(manifest, '{subscription}', '{\"admin_only\":true}')
         FROM backups WHERE id = $1 RETURNING id",
    )
    .bind(ids.backup)
    .fetch_one(db)
    .await
    .unwrap();
    projects::set_admin_only(core, &admin, id, false, false)
        .await
        .unwrap();
    assert!(access::view_subscription(core, &staff, id).await.is_ok());
    let hidden_backup = async |actor: &Actor| {
        let listed = scoped::backups(core, actor, None).await.unwrap();
        (
            listed.iter().any(|b| b.id == made),
            access::view(core, actor, access::Target::Backup(made))
                .await
                .is_ok(),
        )
    };
    assert_eq!(hidden_backup(&staff).await, (false, false));
    assert_eq!(hidden_backup(&admin).await, (true, true));

    // Deleted while admin only: its log and backups stay hidden.
    projects::set_admin_only(core, &admin, id, true, true)
        .await
        .unwrap();
    let domain = format!("zq{}.matrix.test", w.f.tag);
    // This server runs no MariaDB or mail server to remove them from.
    for sql in [
        "DELETE FROM databases WHERE subscription_id = $1",
        "DELETE FROM mailboxes WHERE domain_id IN (SELECT id FROM domains WHERE subscription_id = $1)",
        "DELETE FROM mail_aliases WHERE domain_id IN (SELECT id FROM domains WHERE subscription_id = $1)",
        "DELETE FROM mail_domains WHERE domain_id IN (SELECT id FROM domains WHERE subscription_id = $1)",
    ] {
        sqlx::query(sql).bind(id).execute(db).await.unwrap();
    }
    projects::remove(
        core,
        &admin,
        projects::RemoveProject {
            id,
            confirm: domain.clone(),
        },
    )
    .await
    .unwrap();
    let filter = || crate::core::actions::ActionFilter::default();
    let logged = scoped::actions(core, &staff, &filter()).await.unwrap();
    let logged = serde_json::to_string(&logged).unwrap();
    assert!(!logged.contains(&format!("zq{}", w.f.tag)), "{logged}");
    let by_admin = scoped::actions(core, &admin, &filter()).await.unwrap();
    assert!(serde_json::to_string(&by_admin).unwrap().contains(&domain));
    let listed = scoped::backups(core, &staff, None).await.unwrap();
    assert!(listed.iter().all(|b| b.domain != domain), "{listed:?}");

    w.f.core.db.close().await;
    scratch.remove().await;
}

#[tokio::test]
async fn creating_an_admin_only_project_is_hidden_at_insert_and_on_failure() {
    let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
        return;
    };
    let scratch = Scratch::new(&url).await;
    let w = world(&scratch.url).await;
    let core = &w.f.core;
    let app = app(core.clone(), None);
    let reads = ["/api/projects", "/api/actions", "/api/notifications"];
    let before = read_all(&app, &reads.map(str::to_owned), &w.staff).await;
    let create = async |cookie: &str, body: &str| {
        call_json(&app, Method::POST, "/api/projects", cookie, body).await
    };

    for flag in ["true", "false"] {
        let body = format!(r#"{{"name":"Hidden draft","admin_only":{flag}}}"#);
        assert_eq!(create(&w.staff, &body).await.0, StatusCode::FORBIDDEN);
    }

    let customer: i64 = sqlx::query_scalar("SELECT customer_id FROM subscriptions WHERE id = $1")
        .bind(w.f.own.subscription)
        .fetch_one(&core.db)
        .await
        .unwrap();
    let customer_project = format!(
        r#"{{"domain":"draft.matrix.test","admin_only":true,"customer_id":{customer},"plan_id":{}}}"#,
        w.plan
    );
    assert_eq!(
        create(&w.admin, &customer_project).await.0,
        StatusCode::BAD_REQUEST
    );

    // Refuse any insert that was going to be made private by a later update.
    sqlx::raw_sql(
        "CREATE FUNCTION require_hidden() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
           IF NOT NEW.admin_only OR NEW.name = 'Fail the draft' THEN
             RAISE EXCEPTION 'provisioning failure for %', NEW.name;
           END IF;
           RETURN NEW;
         END $$;
         CREATE TRIGGER require_hidden BEFORE INSERT ON subscriptions
           FOR EACH ROW EXECUTE FUNCTION require_hidden();",
    )
    .execute(&core.db)
    .await
    .unwrap();
    let (code, body) = create(
        &w.admin,
        r#"{"name":"Hidden draft","admin_only":true,"php_enabled":false}"#,
    )
    .await;
    assert!(code.is_success(), "{code}: {body}");
    assert_eq!(body["admin_only"], true);

    assert_eq!(
        create(
            &w.admin,
            r#"{"name":"Fail the draft","admin_only":true,"php_enabled":false}"#,
        )
        .await
        .0,
        StatusCode::INTERNAL_SERVER_ERROR
    );
    assert_eq!(
        read_all(&app, &reads.map(str::to_owned), &w.staff).await,
        before
    );
    drop(app);
    core.db.close().await;
    scratch.remove().await;
}
