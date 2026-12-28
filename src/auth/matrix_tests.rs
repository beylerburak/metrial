//! Access matrix over every protected route, generated from the router source
//! ([`super::policy::tests::protected_routes`]), so new routes are covered by default.
//!
//! Without a database: every route that is not on the customer allowlist answers 403 for
//! each kind of customer actor. With `METRIAL_TEST_DATABASE_URL` (a throwaway database; it
//! is migrated and gets fixture rows): a real customer session gets 403 on admin routes and
//! 404 on every scoped route addressing another customer's records or the platform owner's
//! own (customerless) subscription, and scoped lists leak nothing of either.

use std::sync::Arc;

use axum::{
    Router,
    body::Body,
    extract::Request,
    http::{Method, StatusCode, header},
    middleware::{self, Next},
    response::Response,
};
use tower::ServiceExt;

use super::policy::{Scope, customer_scope, staff_scope, tests::protected_routes};
use crate::core::{Actor, Core};
use crate::state::AppState;

pub(crate) fn app(core: Core, inject: Option<Actor>) -> Router {
    let state = AppState::new(core.clone());
    let router = crate::api::router()
        .merge(super::account_router())
        .layer(middleware::from_fn_with_state(core, super::authorize));
    let router = match inject {
        Some(actor) => router.layer(middleware::from_fn(move |mut req: Request, next: Next| {
            let actor = actor.clone();
            async move {
                req.extensions_mut().insert(actor);
                Ok::<Response, std::convert::Infallible>(next.run(req).await)
            }
        })),
        None => router.layer(middleware::from_fn_with_state(
            state.db.clone(),
            super::require_auth,
        )),
    };
    Router::new().nest("/api", router).with_state(state)
}

pub(crate) fn concrete(path: &str, id: i64) -> String {
    let mut out = String::new();
    let mut rest = path;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let close = rest[open..].find('}').unwrap() + open;
        out.push_str(if &rest[open..=close] == "{id}" {
            Box::leak(id.to_string().into_boxed_str())
        } else {
            "x"
        });
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    out
}

/// The address, and for a project's the one it had before (see `names`).
fn both_names(uri: &str) -> Vec<String> {
    let mut uris = vec![uri.to_string()];
    if let Some(rest) = uri.strip_prefix("/api/projects") {
        uris.push(format!("/api/subscriptions{rest}"));
    }
    uris
}

pub(crate) async fn status(
    app: &Router,
    method: &Method,
    uri: &str,
    cookie: Option<&str>,
) -> (StatusCode, String) {
    let mut req = Request::builder().method(method.clone()).uri(uri);
    if let Some(c) = cookie {
        req = req.header(header::COOKIE, format!("metrial_session={c}"));
    }
    let req = req
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{}"))
        .unwrap();
    // As in `main`: old addresses are translated before routing.
    let req = crate::names::rewrite_path(req);
    let res = app.clone().oneshot(req).await.unwrap();
    let s = res.status();
    let bytes = axum::body::to_bytes(res.into_body(), 1 << 22)
        .await
        .unwrap_or_default();
    (s, String::from_utf8_lossy(&bytes).into_owned())
}

pub(crate) fn lazy_core() -> Core {
    let db = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy("postgres://nobody@127.0.0.1:1/none")
        .unwrap();
    Core::new(db, Arc::new(crate::hosting::HostingConfig::dev()))
}

fn customer_actors() -> Vec<Actor> {
    vec![
        Actor::Customer {
            id: 9,
            email: "c@x.test".into(),
            customer_id: 3,
            impersonator: None,
        },
        Actor::Customer {
            id: 1,
            email: "c@x.test".into(),
            customer_id: 3,
            impersonator: Some("admin@x.test".into()),
        },
        Actor::CustomerToken {
            token: "ci".into(),
            customer_id: 3,
        },
    ]
}

#[tokio::test]
async fn customers_get_403_on_every_unlisted_route() {
    let routes = protected_routes();
    let mut denied = 0;
    for actor in customer_actors() {
        let app = app(lazy_core(), Some(actor.clone()));
        for (m, p) in &routes {
            if customer_scope(m, p).is_some() {
                continue;
            }
            let (s, body) = status(&app, m, &format!("/api{}", concrete(p, 1)), None).await;
            assert_eq!(s, StatusCode::FORBIDDEN, "{actor:?} {m} {p}: {body}");
            assert!(body.contains("\"forbidden\""), "{m} {p}: {body}");
            denied += 1;
        }
    }
    assert!(denied > 3 * 20, "only {denied} denials checked");
}

fn staff_actors() -> Vec<Actor> {
    vec![
        Actor::Staff {
            id: 4,
            email: "s@x.test".into(),
        },
        Actor::StaffToken {
            token: "ops".into(),
            user_id: 4,
        },
    ]
}

/// Staff reach every customer route and the listed extras; everything else answers 403
/// before a handler (or the database) is touched.
#[tokio::test]
async fn staff_get_403_on_every_unlisted_route() {
    let routes = protected_routes();
    let mut denied = 0;
    for actor in staff_actors() {
        let app = app(lazy_core(), Some(actor.clone()));
        for (m, p) in &routes {
            if staff_scope(m, p).is_some() {
                continue;
            }
            let (s, body) = status(&app, m, &format!("/api{}", concrete(p, 1)), None).await;
            assert_eq!(s, StatusCode::FORBIDDEN, "{actor:?} {m} {p}: {body}");
            assert!(body.contains("\"forbidden\""), "{m} {p}: {body}");
            denied += 1;
        }
    }
    assert!(denied > 2 * 40, "only {denied} denials checked");
}

pub(crate) struct Fixture {
    pub(crate) core: Core,
    pub(crate) tag: String,
    pub(crate) cookie: String,
    pub(crate) own: Ids,
    pub(crate) other: Ids,
    /// The platform owner's own subscription (no customer).
    pub(crate) platform: Ids,
}

#[derive(Clone, Copy)]
pub(crate) struct Ids {
    pub(crate) subscription: i64,
    pub(crate) domain: i64,
    pub(crate) cron: i64,
    pub(crate) database: i64,
    pub(crate) deployment: i64,
    pub(crate) backup: i64,
    pub(crate) mailbox: i64,
    pub(crate) alias: i64,
    pub(crate) key: i64,
    pub(crate) stack: i64,
    pub(crate) destination: i64,
    pub(crate) monitor: i64,
}

pub(crate) async fn ids(core: &Core, customer: Option<i64>, plan: i64, tag: &str) -> Ids {
    let db = &core.db;
    let domain = format!("{tag}.matrix.test");
    let subscription: i64 = sqlx::query_scalar(
        // `m<id>` like a real subscription: the privileged helper refuses any other user name.
        "WITH n AS (SELECT nextval(pg_get_serial_sequence('subscriptions', 'id')) AS id)
         INSERT INTO subscriptions (id, customer_id, plan_id, domain, sys_user)
         SELECT id, $1, $2, $3, 'm' || id FROM n RETURNING id",
    )
    .bind(customer)
    .bind(plan)
    .bind(&domain)
    .fetch_one(db)
    .await
    .unwrap();
    let domain: i64 = sqlx::query_scalar(
        "INSERT INTO domains (subscription_id, name, kind, docroot) VALUES ($1, $2, 'main', 'httpdocs') RETURNING id",
    )
    .bind(subscription)
    .bind(&domain)
    .fetch_one(db)
    .await
    .unwrap();
    let cron: i64 = sqlx::query_scalar(
        "INSERT INTO cron_jobs (subscription_id, schedule, command) VALUES ($1, '@daily', 'true') RETURNING id",
    )
    .bind(subscription)
    .fetch_one(db)
    .await
    .unwrap();
    let database: i64 = sqlx::query_scalar(
        "INSERT INTO databases (subscription_id, engine, name, db_user) VALUES ($1, 'mysql', $2, $2) RETURNING id",
    )
    .bind(subscription)
    .bind(format!("mx{tag}"))
    .fetch_one(db)
    .await
    .unwrap();
    let deployment: i64 = sqlx::query_scalar(
        "INSERT INTO deployments (subscription_id, domain_id, trigger, status) VALUES ($1, $2, 'manual', 'failed') RETURNING id",
    )
    .bind(subscription)
    .bind(domain)
    .fetch_one(db)
    .await
    .unwrap();
    let backup: i64 = sqlx::query_scalar(
        "INSERT INTO backups (subscription_id, domain, status, manifest) VALUES ($1, $2, 'succeeded', '{\"format_version\":1,\"subscription\":{},\"domains\":[],\"php\":[],\"cron\":[],\"databases\":[],\"git\":[],\"runtimes\":[],\"certificates\":[]}') RETURNING id",
    )
    .bind(subscription)
    .bind(format!("{tag}.matrix.test"))
    .fetch_one(db)
    .await
    .unwrap();
    sqlx::query("INSERT INTO mail_domains (domain_id) VALUES ($1)")
        .bind(domain)
        .execute(db)
        .await
        .unwrap();
    let mailbox: i64 = sqlx::query_scalar(
        "INSERT INTO mailboxes (domain_id, local_part, password_hash, quota_mb) VALUES ($1, 'info', 'x', 1) RETURNING id",
    )
    .bind(domain)
    .fetch_one(db)
    .await
    .unwrap();
    let alias: i64 = sqlx::query_scalar(
        "INSERT INTO mail_aliases (domain_id, local_part, targets) VALUES ($1, 'sales', '{x@y.test}') RETURNING id",
    )
    .bind(domain)
    .fetch_one(db)
    .await
    .unwrap();
    let key: i64 = sqlx::query_scalar(
        "INSERT INTO subscription_ssh_keys (subscription_id, public_key) VALUES ($1, $2) RETURNING id",
    )
    .bind(subscription)
    .bind(format!("ssh-ed25519 AAAA{tag}"))
    .fetch_one(db)
    .await
    .unwrap();
    let stack: i64 = sqlx::query_scalar(
        "INSERT INTO compose_stacks (subscription_id, name, source, yaml) VALUES ($1, 'mx', 'raw', 'services: {}') RETURNING id",
    )
    .bind(subscription)
    .fetch_one(db)
    .await
    .unwrap();
    // A customer's own destination; the platform owner's is an admin destination.
    let destination: i64 = sqlx::query_scalar(
        "INSERT INTO backup_destinations (name, kind, customer_id) VALUES ($1, 's3', $2) RETURNING id",
    )
    .bind(format!("{tag} dest"))
    .bind(customer)
    .fetch_one(db)
    .await
    .unwrap();
    let monitor: i64 = sqlx::query_scalar(
        "INSERT INTO monitors (subscription_id, metric, threshold, duration_minutes)
         VALUES ($1, 'cpu_percent', 90, 5) RETURNING id",
    )
    .bind(subscription)
    .fetch_one(db)
    .await
    .unwrap();
    Ids {
        monitor,
        stack,
        destination,
        subscription,
        domain,
        cron,
        database,
        deployment,
        backup,
        mailbox,
        alias,
        key,
    }
}

pub(crate) async fn fixture(url: &str) -> Fixture {
    let db = sqlx::postgres::PgPoolOptions::new()
        .max_connections(4)
        .connect(url)
        .await
        .unwrap();
    sqlx::migrate!().run(&db).await.unwrap();
    let core = Core::new(db, Arc::new(crate::hosting::HostingConfig::dev()));
    let tag = format!("{:x}", chrono::Utc::now().timestamp_micros());
    let plan: i64 = sqlx::query_scalar(
        "INSERT INTO plans (name, disk_mb, traffic_mb, max_domains, max_databases, max_mailboxes, php_version)
         VALUES ($1, 1, 1, 5, 5, 0, '8.3') RETURNING id",
    )
    .bind(format!("matrix-{tag}"))
    .fetch_one(&core.db)
    .await
    .unwrap();
    let mut customers = Vec::new();
    for who in ["a", "b"] {
        let id: i64 =
            sqlx::query_scalar("INSERT INTO customers (name, email) VALUES ($1, $2) RETURNING id")
                .bind(format!("Matrix {who}"))
                .bind(format!("{who}-{tag}@matrix.test"))
                .fetch_one(&core.db)
                .await
                .unwrap();
        customers.push(id);
    }
    let own = ids(&core, Some(customers[0]), plan, &format!("a{tag}")).await;
    let other = ids(&core, Some(customers[1]), plan, &format!("b{tag}")).await;
    let platform = ids(&core, None, plan, &format!("p{tag}")).await;
    let user: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, name, password_hash, role, customer_id)
         VALUES ($1, 'Matrix', '', 'customer', $2) RETURNING id",
    )
    .bind(format!("login-{tag}@matrix.test"))
    .bind(customers[0])
    .fetch_one(&core.db)
    .await
    .unwrap();
    let cookie = super::session::create(&core.db, user, Default::default())
        .await
        .ok()
        .unwrap();
    Fixture {
        core,
        tag,
        cookie,
        own,
        other,
        platform,
    }
}

pub(crate) fn id_for(scope: Scope, ids: &Ids) -> i64 {
    match scope {
        Scope::Own => 0,
        Scope::Project => ids.subscription,
        Scope::Domain => ids.domain,
        Scope::CronJob => ids.cron,
        Scope::Database => ids.database,
        Scope::Deployment => ids.deployment,
        Scope::Backup => ids.backup,
        Scope::Mailbox => ids.mailbox,
        Scope::MailAlias => ids.alias,
        Scope::Stack => ids.stack,
        Scope::BackupDestination => ids.destination,
        Scope::Monitor => ids.monitor,
        Scope::Deny => unreachable!("admin-only routes have no scope"),
    }
}

#[tokio::test]
async fn customer_session_matrix_against_a_database() {
    let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
        return;
    };
    let f = fixture(&url).await;
    let app = app(f.core.clone(), None);
    let cookie = Some(f.cookie.as_str());
    let other = format!("b{}", f.tag);
    let platform = format!("p{}", f.tag);
    let mut checked = 0;
    for (m, p) in protected_routes() {
        match customer_scope(&m, &p) {
            None => {
                let uri = format!("/api{}", concrete(&p, f.other.subscription));
                for uri in both_names(&uri) {
                    let (s, body) = status(&app, &m, &uri, cookie).await;
                    assert_eq!(s, StatusCode::FORBIDDEN, "{m} {uri}: {body}");
                }
            }
            // No record the scope check covers: see the test of nested and own records below.
            Some(Scope::Own) => continue,
            Some(scope) => {
                for ids in [&f.other, &f.platform] {
                    let uri = format!("/api{}", concrete(&p, id_for(scope, ids)));
                    for uri in both_names(&uri) {
                        let (s, body) = status(&app, &m, &uri, cookie).await;
                        assert_eq!(s, StatusCode::NOT_FOUND, "{m} {uri}: {body}");
                    }
                }
            }
        }
        checked += 1;
    }
    assert!(checked > 60);
    // Scoped lists show only the customer's own records.
    let search = format!("/api/search?q={}", f.tag);
    for uri in [
        "/api/projects",
        "/api/databases",
        "/api/certificates",
        "/api/deployments",
        "/api/backups",
        "/api/mailboxes",
        "/api/actions",
        search.as_str(),
    ] {
        let (s, body) = status(&app, &Method::GET, uri, cookie).await;
        assert_eq!(s, StatusCode::OK, "{uri}: {body}");
        assert!(!body.contains(&other), "{uri} leaks: {body}");
        assert!(!body.contains(&platform), "{uri} leaks platform: {body}");
    }
    let (s, body) = status(&app, &Method::GET, "/api/projects", cookie).await;
    assert_eq!(s, StatusCode::OK);
    assert!(
        body.contains(&format!("\"id\":{}", f.own.subscription)),
        "{body}"
    );
    // The old address answers the same.
    let (s, old) = status(&app, &Method::GET, "/api/subscriptions", cookie).await;
    assert_eq!((s, old), (StatusCode::OK, body));
    // The own subscription is reachable.
    let (s, body) = status(
        &app,
        &Method::GET,
        &format!("/api/projects/{}", f.own.subscription),
        cookie,
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{body}");
    let (s, _) = status(
        &app,
        &Method::GET,
        &format!("/api/cron/{}", f.own.cron),
        cookie,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    // Own backups and mailboxes show up in the scoped lists.
    for uri in ["/api/backups", "/api/mailboxes"] {
        let (s, body) = status(&app, &Method::GET, uri, cookie).await;
        assert_eq!(s, StatusCode::OK, "{uri}: {body}");
        assert!(
            body.contains("\"id\":"),
            "{uri} should list own rows: {body}"
        );
    }
    // Admin endpoints answer 403, and without a session 401.
    let (s, _) = status(&app, &Method::GET, "/api/plans", cookie).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = status(&app, &Method::GET, "/api/plans", None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

/// Core functions refuse another customer's records and admin-only operations on their own,
/// whatever the adapter let through.
#[tokio::test]
async fn customer_core_scope_for_shell_backups_and_mail() {
    use crate::core::{
        CoreError, backups, mail, scoped, shell_access, shell_access::Change, terminal,
    };
    let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
        return;
    };
    let f = fixture(&url).await;
    let core = &f.core;
    let me = Actor::Customer {
        id: 1,
        email: "a@x.test".into(),
        customer_id: sqlx::query_scalar("SELECT customer_id FROM subscriptions WHERE id = $1")
            .bind(f.own.subscription)
            .fetch_one(&core.db)
            .await
            .unwrap(),
        impersonator: None,
    };
    let nf = |r: Result<(), CoreError>, what: &str| {
        assert!(matches!(r, Err(CoreError::NotFound(_))), "{what}: {r:?}");
    };
    let forbidden = |r: Result<(), CoreError>, what: &str| {
        assert_eq!(r, Err(CoreError::forbidden()), "{what}");
    };
    // Another customer's records and the platform owner's own are equally out of reach.
    for o in [f.other, f.platform] {
        // Shell access and terminal.
        nf(
            shell_access::change(
                core,
                &me,
                o.subscription,
                Change::Password { password: None },
            )
            .await
            .map(|_| ()),
            "password",
        );
        nf(
            shell_access::change(
                core,
                &me,
                o.subscription,
                Change::RemoveKey { key_id: o.key },
            )
            .await
            .map(|_| ()),
            "remove foreign key on foreign project",
        );
        nf(
            shell_access::change(
                core,
                &me,
                f.own.subscription,
                Change::RemoveKey { key_id: o.key },
            )
            .await
            .map(|_| ()),
            "remove foreign key on own project",
        );
        nf(
            terminal::open(core, &me, o.subscription).await.map(|_| ()),
            "terminal",
        );
        // A plan without shell access leaves keys and password to the admin.
        sqlx::query("UPDATE plans SET shell_access = 'none' WHERE id = (SELECT plan_id FROM subscriptions WHERE id = $1)")
            .bind(f.own.subscription)
            .execute(&core.db)
            .await
            .unwrap();
        forbidden(
            shell_access::change(
                core,
                &me,
                f.own.subscription,
                Change::AddKey {
                    public_key: "ssh-ed25519 AAAA".into(),
                },
            )
            .await
            .map(|_| ()),
            "key on a plan without shell access",
        );
        // Backups.
        nf(
            backups::download(core, &me, o.backup).await.map(|_| ()),
            "download",
        );
        nf(
            backups::remove(core, &me, o.backup, false)
                .await
                .map(|_| ()),
            "remove",
        );
        nf(
            backups::create(
                core,
                &me,
                backups::Create {
                    subscription_id: o.subscription,
                    ..Default::default()
                },
            )
            .await
            .map(|_| ()),
            "create",
        );
        let restore =
            |id: i64, sub: i64, mode: Option<&str>, clone: Option<&str>| backups::Restore {
                id,
                subscription_id: sub,
                path: None,
                safety_snapshot: false,
                confirm: "x".into(),
                mode: mode.map(str::to_string),
                database: None,
                clone_domain: clone.map(str::to_string),
                mailbox: None,
                passwords: Default::default(),
            };
        nf(
            backups::restore(core, &me, restore(o.backup, f.own.subscription, None, None))
                .await
                .map(|_| ()),
            "restore a foreign backup",
        );
        nf(
            backups::restore(core, &me, restore(f.own.backup, o.subscription, None, None))
                .await
                .map(|_| ()),
            "restore onto a foreign project",
        );
        forbidden(
            backups::restore(
                core,
                &me,
                restore(f.own.backup, f.own.subscription, Some("full"), None),
            )
            .await
            .map(|_| ()),
            "full restore",
        );
        forbidden(
            backups::restore(
                core,
                &me,
                restore(f.own.backup, f.own.subscription, None, Some("c.test")),
            )
            .await
            .map(|_| ()),
            "clone restore",
        );
        forbidden(
            backups::create(
                core,
                &me,
                backups::Create {
                    subscription_id: f.own.subscription,
                    target: Some("s3".into()),
                    ..Default::default()
                },
            )
            .await
            .map(|_| ()),
            "s3 backup",
        );
        let mut schedule = backups::schedule(core, f.own.subscription).await.unwrap();
        schedule.scope = 0;
        forbidden(
            backups::set_schedule(core, &me, schedule.clone())
                .await
                .map(|_| ()),
            "global schedule",
        );
        schedule.scope = o.subscription;
        nf(
            backups::set_schedule(core, &me, schedule.clone())
                .await
                .map(|_| ()),
            "foreign schedule",
        );
        schedule.scope = f.own.subscription;
        schedule.target = Some("s3".into());
        forbidden(
            backups::set_schedule(core, &me, schedule).await.map(|_| ()),
            "s3 schedule",
        );
        nf(
            scoped::backups(core, &me, Some(o.subscription))
                .await
                .map(|_| ()),
            "foreign backup list",
        );
        let all = scoped::backups(core, &me, None).await.unwrap();
        assert!(!all.is_empty() && all.iter().all(|b| b.subscription_id == f.own.subscription));
        // Mail.
        let boxes = scoped::mailboxes(core, &me, None).await.unwrap();
        assert!(
            !boxes.is_empty()
                && boxes
                    .iter()
                    .all(|m| m.subscription_id == f.own.subscription)
        );
        nf(
            scoped::mailboxes(core, &me, Some(o.subscription))
                .await
                .map(|_| ()),
            "foreign mailbox list",
        );
        nf(
            mail::set_password(
                core,
                &me,
                mail::SetPassword {
                    id: o.mailbox,
                    password: None,
                },
            )
            .await
            .map(|_| ()),
            "mailbox password",
        );
        nf(
            mail::update_mailbox(
                core,
                &me,
                mail::MailboxChanges {
                    id: o.mailbox,
                    quota_mb: Some(2),
                    autoreply: None,
                    forward: None,
                    client_layout: None,
                },
            )
            .await
            .map(|_| ()),
            "mailbox update",
        );
        nf(
            mail::remove_mailbox(
                core,
                &me,
                mail::RemoveMailbox {
                    id: o.mailbox,
                    confirm: String::new(),
                },
            )
            .await
            .map(|_| ()),
            "mailbox remove",
        );
        nf(
            mail::update_alias(core, &me, o.alias, vec!["a@y.test".into()])
                .await
                .map(|_| ()),
            "alias update",
        );
        nf(
            mail::remove_alias(core, &me, o.alias).await.map(|_| ()),
            "alias remove",
        );
        nf(
            mail::create_alias(
                core,
                &me,
                mail::NewAlias {
                    domain_id: o.domain,
                    local_part: "x".into(),
                    targets: vec!["a@y.test".into()],
                },
            )
            .await
            .map(|_| ()),
            "alias create",
        );
        nf(
            mail::create_mailbox(
                core,
                &me,
                mail::NewMailbox {
                    domain_id: o.domain,
                    local_part: "x".into(),
                    password: None,
                    quota_mb: None,
                    client_layout: None,
                },
            )
            .await
            .map(|_| ()),
            "mailbox create",
        );
        nf(
            mail::set_catch_all(core, &me, o.domain, vec![])
                .await
                .map(|_| ()),
            "catch-all",
        );
        nf(
            mail::enable(core, &me, o.domain).await.map(|_| ()),
            "enable",
        );
    }
    // Admin-only, even on the customer's own domain.
    forbidden(
        mail::disable(core, &me, f.own.domain).await.map(|_| ()),
        "disable",
    );
    forbidden(
        mail::rotate_dkim(core, &me, f.own.domain).await.map(|_| ()),
        "dkim",
    );
    forbidden(
        mail::remove_domain(
            core,
            &me,
            mail::RemoveMailDomain {
                domain_id: f.own.domain,
                confirm: String::new(),
            },
        )
        .await
        .map(|_| ()),
        "mail remove",
    );
}

/// `trusted` containers only on platform-owned subscriptions, set by an admin: refused in core
/// for a customer's subscription, by the database too, for customer actors, and a trusted
/// subscription cannot be given to a customer.
#[tokio::test]
async fn trusted_container_tier_is_refused_for_customer_subscriptions() {
    use crate::core::{CoreError, projects, tiers};
    use crate::hosting::container::tier::Tier;
    let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
        return;
    };
    let f = fixture(&url).await;
    let core = &f.core;
    let admin = Actor::Cli;
    // Core refuses trusted for a customer's subscription.
    let r =
        tiers::set_subscription_tier(core, &admin, f.own.subscription, Some(Tier::Trusted), true)
            .await;
    assert!(matches!(r, Err(CoreError::Invalid(_))), "{r:?}");
    // So does the database.
    let db = sqlx::query("UPDATE subscriptions SET container_tier = 'trusted' WHERE id = $1")
        .bind(f.own.subscription)
        .execute(&core.db)
        .await;
    assert!(db.is_err(), "the CHECK constraint must refuse it");
    // A customer cannot change tiers at all, not even on their own subscription.
    let customer_id: i64 =
        sqlx::query_scalar("SELECT customer_id FROM subscriptions WHERE id = $1")
            .bind(f.own.subscription)
            .fetch_one(&core.db)
            .await
            .unwrap();
    let me = Actor::Customer {
        id: 1,
        email: "a@x.test".into(),
        customer_id,
        impersonator: None,
    };
    let r = tiers::set_subscription_tier(core, &me, f.own.subscription, Some(Tier::Extended), true)
        .await;
    assert_eq!(r.err(), Some(CoreError::forbidden()));
    // Extended is fine for a customer's subscription (an admin sets it).
    let s =
        tiers::set_subscription_tier(core, &admin, f.own.subscription, Some(Tier::Extended), true)
            .await
            .unwrap();
    assert_eq!(s.subscription.container_tier_effective, "extended");
    // The platform's own subscription may be trusted ...
    let s = tiers::set_subscription_tier(
        core,
        &admin,
        f.platform.subscription,
        Some(Tier::Trusted),
        true,
    )
    .await
    .unwrap();
    assert_eq!(s.subscription.container_tier.as_deref(), Some("trusted"));
    // ... but then it cannot go to a customer.
    let r = projects::update(
        core,
        &admin,
        f.platform.subscription,
        projects::ProjectChanges {
            customer_id: Some(Some(customer_id)),
            ..Default::default()
        },
    )
    .await;
    assert!(matches!(r, Err(CoreError::Conflict(_))), "{r:?}");
    // Back to the plan's tier; both changes are in the action log.
    let s = tiers::set_subscription_tier(core, &admin, f.platform.subscription, None, false)
        .await
        .unwrap();
    assert_eq!(s.subscription.container_tier, None);
    let logged: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM action_log WHERE action = 'subscription.container_tier' AND subscription_id = $1",
    )
    .bind(f.platform.subscription)
    .fetch_one(&core.db)
    .await
    .unwrap();
    assert_eq!(logged, 2);
}

pub(crate) async fn call_json(
    app: &Router,
    method: Method,
    uri: &str,
    cookie: &str,
    body: &str,
) -> (StatusCode, serde_json::Value) {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::COOKIE, format!("metrial_session={cookie}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let s = res.status();
    let bytes = axum::body::to_bytes(res.into_body(), 1 << 22)
        .await
        .unwrap_or_default();
    let json = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (s, json)
}

pub(crate) async fn login(
    core: &Core,
    tag: &str,
    role: &str,
    customer: Option<i64>,
) -> (i64, String) {
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, name, password_hash, role, customer_id)
         VALUES ($1, 'Matrix', '', $2, $3) RETURNING id",
    )
    .bind(format!("{role}-{tag}@matrix.test"))
    .bind(role)
    .bind(customer)
    .fetch_one(&core.db)
    .await
    .unwrap();
    let cookie = super::session::create(&core.db, id, Default::default())
        .await
        .ok()
        .unwrap();
    (id, cookie)
}

/// A staff login over HTTP and core, against a real database: it reaches every subscription
/// (platform-owned ones too) and the allowed extras, and is refused the admin surfaces; tokens
/// of logins act with the login's role and stop when the login is disabled.
#[tokio::test]
async fn staff_session_and_tokens_against_a_database() {
    use crate::core::{CoreError, tiers, tokens, users};
    use crate::hosting::container::tier::Tier;
    let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
        return;
    };
    let f = fixture(&url).await;
    let core = f.core.clone();
    let tag = f.tag.clone();
    let customer_id: i64 =
        sqlx::query_scalar("SELECT customer_id FROM subscriptions WHERE id = $1")
            .bind(f.own.subscription)
            .fetch_one(&core.db)
            .await
            .unwrap();
    let (admin_id, admin) = login(&core, &tag, "admin", None).await;
    let (staff_id, staff) = login(&core, &tag, "staff", None).await;
    let app = app(core.clone(), None);
    let g = |uri: String, cookie: &str| {
        let (app, cookie) = (app.clone(), cookie.to_string());
        async move { call_json(&app, Method::GET, &uri, &cookie, "").await }
    };

    // The session of a staff login is a staff actor.
    let row = super::session::lookup(&core.db, &staff)
        .await
        .ok()
        .flatten()
        .unwrap();
    assert_eq!(row.role, "staff");
    assert!(matches!(row.actor(), Actor::Staff { id, .. } if id == staff_id));

    // Every subscription: customer-owned, another customer's and the platform's own.
    for id in [
        f.own.subscription,
        f.other.subscription,
        f.platform.subscription,
    ] {
        let (s, _) = g(format!("/api/projects/{id}"), &staff).await;
        assert_eq!(s, StatusCode::OK, "project {id}");
    }
    let (s, list) = g("/api/projects".into(), &staff).await;
    assert_eq!(s, StatusCode::OK);
    let ids: Vec<i64> = list
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|x| x["id"].as_i64())
        .collect();
    for id in [
        f.own.subscription,
        f.other.subscription,
        f.platform.subscription,
    ] {
        assert!(ids.contains(&id), "list misses {id}");
    }
    // The dashboard reads, customers and plans.
    for uri in ["/api/customers", "/api/plans", "/api/actions"] {
        let (s, _) = g(uri.into(), &staff).await;
        assert_eq!(s, StatusCode::OK, "{uri}");
    }
    // Admin surfaces and deletes are closed.
    for (m, uri) in [
        (Method::GET, "/api/settings".to_string()),
        (Method::GET, "/api/tokens".to_string()),
        (Method::GET, "/api/team".to_string()),
        (Method::POST, "/api/team".to_string()),
        (Method::GET, "/api/backup-destinations".to_string()),
        (
            Method::DELETE,
            format!("/api/projects/{}", f.own.subscription),
        ),
        (Method::POST, "/api/plans".to_string()),
        (Method::DELETE, format!("/api/customers/{customer_id}")),
        (Method::DELETE, format!("/api/users/{admin_id}")),
    ] {
        let (s, _) = call_json(&app, m.clone(), &uri, &staff, "{}").await;
        assert_eq!(s, StatusCode::FORBIDDEN, "{m} {uri}");
    }

    // Customer logins: staff create and manage them, never admin or staff logins.
    let (s, made) = call_json(
        &app,
        Method::POST,
        &format!("/api/customers/{customer_id}/users"),
        &staff,
        &format!(r#"{{"email":"c-{tag}@matrix.test","name":"C"}}"#),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{made}");
    assert_eq!(made["user"]["role"], "customer");
    assert!(made["invite"]["path"].is_string());
    let new_login = made["user"]["id"].as_i64().unwrap();
    let (s, u) = call_json(
        &app,
        Method::POST,
        &format!("/api/users/{new_login}/disable"),
        &staff,
        "",
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{u}");
    assert_eq!(u["disabled"], true);
    for id in [admin_id, staff_id] {
        let (s, _) = call_json(
            &app,
            Method::POST,
            &format!("/api/users/{id}/disable"),
            &staff,
            "",
        )
        .await;
        assert_eq!(s, StatusCode::FORBIDDEN, "user {id}");
        let (s, _) = call_json(
            &app,
            Method::POST,
            &format!("/api/users/{id}/password"),
            &staff,
            "{}",
        )
        .await;
        assert_eq!(s, StatusCode::FORBIDDEN, "user {id}");
    }

    // Container tier: standard and extended yes, trusted never (for staff).
    let platform = f.platform.subscription;
    let (s, v) = call_json(
        &app,
        Method::PUT,
        &format!("/api/projects/{platform}/container-tier"),
        &staff,
        r#"{"tier":"trusted"}"#,
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN, "{v}");
    let (s, v) = call_json(
        &app,
        Method::PUT,
        &format!("/api/projects/{platform}/container-tier"),
        &staff,
        r#"{"tier":"extended"}"#,
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let staff_actor = row.actor();
    let r = tiers::set_subscription_tier(&core, &staff_actor, platform, Some(Tier::Trusted), true)
        .await;
    assert_eq!(r.err(), Some(CoreError::forbidden()));
    tiers::set_subscription_tier(&core, &Actor::Cli, platform, None, false)
        .await
        .unwrap();

    // The team: only admins list and create it.
    let (s, v) = call_json(
        &app,
        Method::POST,
        "/api/team",
        &admin,
        &format!(r#"{{"email":"team-{tag}@matrix.test","name":"T","role":"staff"}}"#),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["user"]["role"], "staff");
    assert!(v["invite"]["path"].is_string());
    let (s, v) = call_json(
        &app,
        Method::POST,
        "/api/team",
        &admin,
        r#"{"email":"x@matrix.test","name":"T","role":"customer"}"#,
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
    let (s, team) = g("/api/team".into(), &admin).await;
    assert_eq!(s, StatusCode::OK);
    let roles: Vec<&str> = team
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|u| u["role"].as_str())
        .collect();
    assert!(roles.iter().all(|r| *r == "admin" || *r == "staff") && roles.contains(&"staff"));
    assert!(team[0]["totp_enabled"].is_boolean() && team[0]["disabled"].is_boolean());

    // Own tokens: created for the caller, visible only to the caller.
    let (s, mine) = call_json(
        &app,
        Method::POST,
        "/api/account/tokens",
        &staff,
        &format!(r#"{{"name":"s-{tag}","expires":"30d"}}"#),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{mine}");
    assert_eq!(mine["user_id"], staff_id);
    let staff_token = mine["token"].as_str().unwrap().to_string();
    let (s, theirs) = call_json(
        &app,
        Method::POST,
        "/api/account/tokens",
        &admin,
        &format!(r#"{{"name":"a-{tag}"}}"#),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{theirs}");
    let admin_token = theirs["token"].as_str().unwrap().to_string();
    let (s, own) = g("/api/account/tokens".into(), &staff).await;
    assert_eq!(s, StatusCode::OK);
    let names: Vec<&str> = own
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert_eq!(names, vec![format!("s-{tag}").as_str()]);
    let (s, _) = call_json(
        &app,
        Method::PUT,
        &format!("/api/account/tokens/a-{tag}"),
        &staff,
        r#"{"enabled":false}"#,
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = call_json(
        &app,
        Method::DELETE,
        &format!("/api/account/tokens/a-{tag}"),
        &staff,
        "",
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    // `/api/tokens` (admin) shows the owner.
    let (s, all) = g("/api/tokens".into(), &admin).await;
    assert_eq!(s, StatusCode::OK);
    let item = all
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == format!("s-{tag}"))
        .unwrap();
    assert_eq!(item["user_id"], staff_id);
    assert_eq!(item["user_email"], format!("staff-{tag}@matrix.test"));
    // A customer login has no tokens of its own.
    let (_, customer) = login(&core, &format!("c{tag}"), "customer", Some(customer_id)).await;
    let (s, _) = call_json(
        &app,
        Method::POST,
        "/api/account/tokens",
        &customer,
        r#"{"name":"nope"}"#,
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    // Authentication: the token acts with its owner's role.
    let a = tokens::authenticate(&core, &staff_token)
        .await
        .unwrap()
        .unwrap();
    assert!(
        matches!(&a, Actor::StaffToken { user_id, .. } if *user_id == staff_id),
        "{a:?}"
    );
    assert_eq!(a.label(), format!("mcp:s-{tag}"));
    let b = tokens::authenticate(&core, &admin_token)
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(&b, Actor::Mcp { .. }), "{b:?}");
    // tools/list for the staff token: customer tools and extras, no admin tools.
    let listed = crate::mcp::handle(
        &core,
        &a,
        serde_json::json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
    )
    .await
    .unwrap();
    let names: Vec<String> = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect();
    for want in ["project_list", "customer_create", "plan_list", "files_ls"] {
        assert!(names.iter().any(|n| n == want), "{want}");
    }
    for not in [
        "plan_create",
        "project_remove",
        "settings_show",
        "user_list",
        "backup_destination_list",
    ] {
        assert!(!names.iter().any(|n| n == not), "{not}");
    }
    // Disabling the login ends its tokens; enabling brings them back.
    users::set_disabled(&core, &Actor::Cli, staff_id, true)
        .await
        .unwrap();
    assert!(
        tokens::authenticate(&core, &staff_token)
            .await
            .unwrap()
            .is_none()
    );
    users::set_disabled(&core, &Actor::Cli, staff_id, false)
        .await
        .unwrap();
    assert!(
        tokens::authenticate(&core, &staff_token)
            .await
            .unwrap()
            .is_some()
    );
    // A token of a deleted login is gone with it.
    users::remove(&core, &Actor::Cli, &staff_id.to_string())
        .await
        .unwrap();
    assert!(
        tokens::authenticate(&core, &staff_token)
            .await
            .unwrap()
            .is_none()
    );
    // Tokens only for admin and staff logins.
    let r = tokens::create_for_user(&core, &Actor::Cli, "x", new_login, None).await;
    assert!(r.is_err());
    // The action log recorded the logins and the tokens.
    for action in ["user.add", "token.create", "user.disable"] {
        let n: i64 = sqlx::query_scalar("SELECT count(*) FROM action_log WHERE action = $1")
            .bind(action)
            .fetch_one(&core.db)
            .await
            .unwrap();
        assert!(n > 0, "{action}");
    }
}

/// Resetting a password or 2FA asks for no current password, so a login cannot use it on itself
/// (a stolen session would otherwise take the account over). The root CLI still can.
#[tokio::test]
async fn own_password_and_totp_cannot_be_reset_without_the_current_password() {
    let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
        return;
    };
    let f = fixture(&url).await;
    let app = app(f.core.clone(), None);
    for role in ["admin", "staff"] {
        let (id, cookie) = login(&f.core, &format!("self-{}", f.tag), role, None).await;
        sqlx::query("UPDATE users SET totp_secret = 'x', totp_enabled_at = now() WHERE id = $1")
            .bind(id)
            .execute(&f.core.db)
            .await
            .unwrap();
        for (path, body) in [
            ("totp/reset", "{}"),
            ("password", r#"{"password":"another long password"}"#),
            ("password", "{}"),
        ] {
            let uri = format!("/api/users/{id}/{path}");
            let (s, json) = call_json(&app, Method::POST, &uri, &cookie, body).await;
            // Staff manage customer logins only, so they are refused before the self check.
            let want = match role {
                "admin" => StatusCode::CONFLICT,
                _ => StatusCode::FORBIDDEN,
            };
            assert_eq!(s, want, "{role} {path}: {json}");
        }
        let untouched: bool = sqlx::query_scalar(
            "SELECT password_hash = '' AND totp_enabled_at IS NOT NULL FROM users WHERE id = $1",
        )
        .bind(id)
        .fetch_one(&f.core.db)
        .await
        .unwrap();
        assert!(untouched, "{role}");
        // Lockout recovery on the server.
        crate::core::users::totp_reset(&f.core, &Actor::Cli, id)
            .await
            .unwrap();
        crate::core::users::reset_password(&f.core, &Actor::Cli, id, Some("cli set it now".into()))
            .await
            .unwrap();
    }
}

/// Opens the web terminal over a real socket; returns it after the `101`.
async fn open_terminal(
    addr: std::net::SocketAddr,
    subscription: i64,
    cookie: &str,
) -> tokio::net::TcpStream {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut socket = tokio::net::TcpStream::connect(addr).await.unwrap();
    let request = format!(
        "GET /api/projects/{subscription}/terminal HTTP/1.1\r\nHost: {addr}\r\n\
         Origin: http://{addr}\r\nCookie: metrial_session={cookie}\r\nConnection: Upgrade\r\n\
         Upgrade: websocket\r\nSec-WebSocket-Version: 13\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
    );
    socket.write_all(request.as_bytes()).await.unwrap();
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        head.push(socket.read_u8().await.unwrap());
    }
    assert!(head.starts_with(b"HTTP/1.1 101"), "{head:?}");
    socket
}

/// Whether the server ends the connection within `seconds`.
async fn closes(socket: &mut tokio::net::TcpStream, seconds: u64) -> bool {
    use tokio::io::AsyncReadExt;
    tokio::time::timeout(std::time::Duration::from_secs(seconds), async {
        let mut buf = [0; 4096];
        while matches!(socket.read(&mut buf).await, Ok(n) if n > 0) {}
    })
    .await
    .is_ok()
}

/// The open terminal and the followed log outlive the request that was authorized: both end
/// when the session, the login or the access they were opened with is gone.
#[tokio::test]
async fn revoked_access_ends_open_streams() {
    use futures_util::StreamExt;
    let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
        return;
    };
    let f = fixture(&url).await;
    let vhosts = tempfile::tempdir().unwrap();
    std::fs::create_dir(vhosts.path().join(format!("a{}.matrix.test", f.tag))).unwrap();
    let mut config = crate::hosting::HostingConfig::dev();
    config.vhosts_root = vhosts.path().to_path_buf();
    let db = f.core.db.clone();
    let core = Core::new(db.clone(), Arc::new(config));
    sqlx::query(
        "UPDATE plans SET shell_access = 'ssh'
         WHERE id = (SELECT plan_id FROM subscriptions WHERE id = $1)",
    )
    .bind(f.own.subscription)
    .execute(&db)
    .await
    .unwrap();
    let customer: i64 = sqlx::query_scalar("SELECT customer_id FROM subscriptions WHERE id = $1")
        .bind(f.own.subscription)
        .fetch_one(&db)
        .await
        .unwrap();
    let state = AppState::new(core);
    let app: Router = Router::new()
        .nest("/api", super::api_routes(&state))
        .with_state(state);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let served = app.clone();
    tokio::spawn(async move { axum::serve(listener, served).await.unwrap() });

    for (n, revoke) in [
        // Signed out, or the session revoked from the account page.
        "DELETE FROM sessions WHERE user_id = $1",
        "UPDATE users SET disabled_at = now() WHERE id = $1",
        // The subscription moved to another customer.
        "UPDATE subscriptions SET customer_id = NULL WHERE $1 > 0 AND id = $2",
    ]
    .iter()
    .enumerate()
    {
        let (user, cookie) = login(
            &f.core,
            &format!("stream{n}-{}", f.tag),
            "customer",
            Some(customer),
        )
        .await;
        let mut terminal = open_terminal(addr, f.own.subscription, &cookie).await;
        assert!(!closes(&mut terminal, 3).await, "{revoke}: closed early");
        let req = Request::builder()
            .uri(format!("/api/domains/{}/logs/follow", f.own.domain))
            .header(header::COOKIE, format!("metrial_session={cookie}"))
            .body(Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let mut log = res.into_body().into_data_stream();
        assert!(log.next().await.is_some(), "{revoke}: no first event");

        let query = sqlx::query(*revoke).bind(user);
        let query = if revoke.contains("$2") {
            query.bind(f.own.subscription)
        } else {
            query
        };
        query.execute(&db).await.unwrap();

        assert!(
            closes(&mut terminal, 10).await,
            "{revoke}: terminal stays open"
        );
        let ended = tokio::time::timeout(std::time::Duration::from_secs(10), async {
            while log.next().await.is_some() {}
        })
        .await;
        assert!(ended.is_ok(), "{revoke}: the log is still followed");
    }
}

/// Guesses sent at once are counted before the password is looked at, not after: no more get
/// checked than would one by one.
#[tokio::test]
async fn parallel_login_guesses_do_not_outrun_the_limiter() {
    let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
        return;
    };
    let f = fixture(&url).await;
    let state = AppState::new(f.core.clone());
    let app: Router = Router::new()
        .nest("/api", super::api_routes(&state))
        .with_state(state);
    let body = format!(
        r#"{{"email":"guess-{}@matrix.test","password":"wrong"}}"#,
        f.tag
    );
    let guesses = (0..20).map(|_| call_json(&app, Method::POST, "/api/auth/login", "", &body));
    let checked = futures_util::future::join_all(guesses)
        .await
        .into_iter()
        .filter(|(status, _)| *status == StatusCode::UNAUTHORIZED)
        .count();
    assert_eq!(checked, 5, "guesses that got as far as the password");
}

/// Records of one customer that a path parameter names without the scope check covering it: a
/// second parameter under an owned record, or an `{id}` of a [`Scope::Own`] route.
struct Named {
    cookie: String,
    session: String,
    block: i64,
    rewrite: i64,
    upload: String,
    process: String,
    /// The domain a path of the customer's stack is routed on.
    routed_domain: i64,
}

async fn named(f: &Fixture, app: &Router, ids: &Ids, tag: &str) -> Named {
    let db = &f.core.db;
    let customer: i64 = sqlx::query_scalar("SELECT customer_id FROM subscriptions WHERE id = $1")
        .bind(ids.subscription)
        .fetch_one(db)
        .await
        .unwrap();
    let (user, cookie) = login(&f.core, tag, "customer", Some(customer)).await;
    // A second session to be the record, so ending it leaves the cookie working.
    let second = super::session::create(db, user, Default::default())
        .await
        .ok()
        .unwrap();
    let session = super::session::token_id(&second)[..16].to_string();
    let (s, list) = call_json(app, Method::GET, "/api/account/sessions", &cookie, "").await;
    assert!(
        s == StatusCode::OK && list.to_string().contains(&session),
        "{list}"
    );
    let block = sqlx::query_scalar(
        "INSERT INTO domain_block_rules (domain_id, path, match_kind, status)
         VALUES ($1, '/blocked', 'exact', 403) RETURNING id",
    )
    .bind(ids.domain)
    .fetch_one(db)
    .await
    .unwrap();
    let rewrite = sqlx::query_scalar(
        "INSERT INTO domain_rewrite_rules (domain_id, position, match_kind, pattern, action, target)
         VALUES ($1, 0, 'exact', '/old', 'rewrite', '/new') RETURNING id",
    )
    .bind(ids.domain)
    .fetch_one(db)
    .await
    .unwrap();
    let upload = format!(".metrial-files-{tag}");
    sqlx::query(
        "INSERT INTO file_uploads (id, subscription_id, path, size) VALUES ($1, $2, 'a.txt', 10)",
    )
    .bind(&upload)
    .bind(ids.subscription)
    .execute(db)
    .await
    .unwrap();
    let process = format!("w-{tag}");
    sqlx::query(
        "INSERT INTO site_processes (domain_id, name, command, workdir, running)
         VALUES ($1, $2, 'node w.js', 'httpdocs', false)",
    )
    .bind(ids.domain)
    .bind(&process)
    .execute(db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO compose_routes (domain_id, stack_id, service, container_port, port)
         VALUES ($1, $2, 'web', 80, 20999)",
    )
    .bind(ids.domain)
    .bind(ids.stack)
    .execute(db)
    .await
    .unwrap();
    Named {
        cookie,
        session,
        block,
        rewrite,
        upload,
        process,
        routed_domain: ids.domain,
    }
}

/// `route` addressed at `record`, under the record of `parent` its `{id}` names. `None` when the
/// route's extra parameter is no one's record. A route this does not know fails the test: add
/// the record to [`Named`].
fn address(route: &str, scope: Scope, parent: &Ids, record: &Named) -> Option<String> {
    // A name from the engine's catalog; the database itself is the `{id}`.
    if route == "/databases/{id}/extensions/{name}" {
        return None;
    }
    let mut path = route.to_string();
    if scope == Scope::Own {
        assert!(
            route == "/account/sessions/{id}",
            "{route}: an Own route with a parameter needs a record here"
        );
        path = path.replace("{id}", &record.session);
    } else {
        path = path.replace("{id}", &id_for(scope, parent).to_string());
    }
    if route.starts_with("/domains/{id}/protection/blocks/") {
        path = path.replace("{rule}", &record.block.to_string());
    }
    if route.starts_with("/domains/{id}/protection/rewrites/") {
        path = path.replace("{rule}", &record.rewrite.to_string());
    }
    if route.starts_with("/domains/{id}/app/processes/") {
        path = path.replace("{name}", &record.process);
    }
    if route.starts_with("/projects/{id}/files/uploads/") {
        path = path.replace("{upload}", &record.upload);
    }
    if route.starts_with("/stacks/{id}/routes/") {
        path = path.replace("{domain}", &record.routed_domain.to_string());
    }
    assert!(
        !path.contains('{'),
        "{route}: a path parameter needs a record here"
    );
    if route == "/projects/{id}/files/uploads/{upload}" {
        path.push_str("?offset=0");
    }
    Some(format!("/api{path}"))
}

/// The main matrix puts another customer's record in `{id}`. Here the caller's own record is in
/// `{id}` and the other customer's in the second parameter, or `{id}` names something the route
/// check does not look at.
#[tokio::test]
async fn customers_are_refused_other_customers_records_on_every_route_with_an_id() {
    let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
        return;
    };
    let f = fixture(&url).await;
    let app = app(f.core.clone(), None);
    let theirs = named(&f, &app, &f.other, &format!("b{}", f.tag)).await;
    // Processes are looked up on node sites only.
    for domain in [f.own.domain, f.other.domain] {
        sqlx::query("INSERT INTO site_runtimes (domain_id, runtime, port) VALUES ($1, 'node', 1024 + $1 % 60000)")
            .bind(domain)
            .execute(&f.core.db)
            .await
            .unwrap();
    }
    let routes: Vec<(Method, String, Scope)> = protected_routes()
        .into_iter()
        .filter_map(|(m, p)| customer_scope(&m, &p).map(|s| (m, p, s)))
        .filter(|(_, p, s)| p.contains('{') && (*s == Scope::Own || p.matches('{').count() > 1))
        .collect();
    assert!(routes.len() > 10, "only {} routes", routes.len());
    for (m, p, scope) in &routes {
        let Some(uri) = address(p, *scope, &f.own, &theirs) else {
            continue;
        };
        let (s, body) = status(&app, m, &uri, Some(&f.cookie)).await;
        // PUT names a process of the caller's own domain, a new one if need be: it may answer
        // anything, the other customer's process is checked below.
        if (m.as_str(), p.as_str()) != ("PUT", "/domains/{id}/app/processes/{name}") {
            assert_eq!(s, StatusCode::NOT_FOUND, "{m} {uri}: {body}");
        }
    }
    let untouched: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM domain_block_rules WHERE id = $1)
            AND EXISTS (SELECT 1 FROM domain_rewrite_rules WHERE id = $2)
            AND EXISTS (SELECT 1 FROM file_uploads WHERE id = $3 AND received = 0)
            AND EXISTS (SELECT 1 FROM site_processes
                        WHERE domain_id = $4 AND name = $5 AND command = 'node w.js' AND NOT running)
            AND EXISTS (SELECT 1 FROM compose_routes WHERE domain_id = $4)
            AND EXISTS (SELECT 1 FROM sessions WHERE starts_with(id, $6))",
    )
    .bind(theirs.block)
    .bind(theirs.rewrite)
    .bind(&theirs.upload)
    .bind(f.other.domain)
    .bind(&theirs.process)
    .bind(&theirs.session)
    .fetch_one(&f.core.db)
    .await
    .unwrap();
    assert!(
        untouched,
        "a refused request changed the other customer's records"
    );
    // Their owner gets past "not found" with the same addresses, so the refusals above were
    // about ownership.
    for (m, p, scope) in &routes {
        let Some(uri) = address(p, *scope, &f.other, &theirs) else {
            continue;
        };
        // Removing comes last: the other methods of the same record need it.
        if *m == Method::DELETE {
            continue;
        }
        let (s, body) = status(&app, m, &uri, Some(&theirs.cookie)).await;
        assert!(
            s != StatusCode::NOT_FOUND && s != StatusCode::FORBIDDEN,
            "{m} {uri}: {s} {body}"
        );
    }
    for (m, p, scope) in &routes {
        let Some(uri) = address(p, *scope, &f.other, &theirs) else {
            continue;
        };
        if *m != Method::DELETE {
            continue;
        }
        let (s, body) = status(&app, m, &uri, Some(&theirs.cookie)).await;
        assert!(
            s != StatusCode::NOT_FOUND && s != StatusCode::FORBIDDEN,
            "{m} {uri}: {s} {body}"
        );
    }
}
