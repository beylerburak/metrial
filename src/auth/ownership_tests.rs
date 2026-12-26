//! The HTTP side of `mcp/tools/ownership_tests.rs`: customer B names customer A's ids in every
//! body and query field the customer API reads an id from. The access matrix covers ids in the
//! path; these are the ones it cannot see.

use axum::{
    Router,
    http::{Method, StatusCode},
};
use serde_json::{Value, json};

use super::matrix_tests::{Fixture, Ids, call_json, fixture, login};
use super::policy::{Scope, customer_scope, tests::protected_routes};

/// Records of one customer that the fixture's [`Ids`] do not hold.
pub(crate) struct Extra {
    pub(crate) customer: i64,
    pub(crate) block: i64,
    pub(crate) rewrite: i64,
}

pub(crate) async fn extra(f: &Fixture, ids: &Ids) -> Extra {
    let db = &f.core.db;
    let customer = sqlx::query_scalar("SELECT customer_id FROM subscriptions WHERE id = $1")
        .bind(ids.subscription)
        .fetch_one(db)
        .await
        .unwrap();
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
    Extra {
        customer,
        block,
        rewrite,
    }
}

/// Everything recorded for one customer, to show a refused call left it alone.
pub(crate) async fn snapshot(f: &Fixture, ids: &Ids, extra: &Extra) -> String {
    const OF_SUBSCRIPTION: &[&str] = &[
        "domains",
        "databases",
        "cron_jobs",
        "deployments",
        "backups",
        "compose_stacks",
        "subscription_ssh_keys",
        "monitors",
    ];
    const OF_DOMAIN: &[&str] = &[
        "mail_domains",
        "mailboxes",
        "mail_aliases",
        "domain_block_rules",
        "domain_rewrite_rules",
        "compose_routes",
        "site_processes",
        "site_runtimes",
    ];
    let mut queries = vec![
        "SELECT * FROM subscriptions WHERE id = $1".to_string(),
        "SELECT * FROM backup_schedules WHERE scope = $1".to_string(),
        "SELECT * FROM backup_destinations WHERE customer_id = $2".to_string(),
    ];
    for t in OF_SUBSCRIPTION {
        queries.push(format!("SELECT * FROM {t} WHERE subscription_id = $1"));
    }
    for t in OF_DOMAIN {
        queries.push(format!(
            "SELECT * FROM {t} WHERE domain_id IN (SELECT id FROM domains WHERE subscription_id = $1)"
        ));
    }
    let mut out = String::new();
    for q in queries {
        let id = if q.contains("$2") {
            extra.customer
        } else {
            ids.subscription
        };
        let q = q.replace("$2", "$1");
        // Table names from the lists above only.
        let rows: String = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT COALESCE(string_agg(t::text, E'\\n' ORDER BY t::text), '') FROM ({q}) t"
        )))
        .bind(id)
        .fetch_one(&f.core.db)
        .await
        .unwrap();
        out.push_str(&rows);
        out.push('\n');
    }
    out
}

/// Customer writes that name no record in their path and no id in their body either (own
/// account; the OAuth answer is bound to the login that started it). Any other such route needs
/// a case below, or the test fails.
const NO_IDS: &[&str] = &["/backup-destinations/oauth/complete"];

#[derive(Clone, Copy, Debug)]
enum Expect {
    /// 403 or 404.
    Refused,
    /// The id of the path wins over the one in the body: whatever B's own record answers.
    PathWins,
    /// A query: 404, or 200 with nothing of A's in it.
    Nothing,
    /// This status, with this in the message: a check that comes before, or instead of, "not
    /// found" (each one explained where it is used).
    Says(StatusCode, &'static str),
}

struct Case {
    method: Method,
    /// The route pattern, as in the route table.
    route: &'static str,
    uri: String,
    body: Value,
    expect: Expect,
}

fn case(method: Method, route: &'static str, uri: String, body: Value, expect: Expect) -> Case {
    Case {
        method,
        route,
        uri,
        body,
        expect,
    }
}

fn schedule(scope: i64, destination: Option<i64>) -> Value {
    json!({
        "scope": scope, "enabled": false, "frequency": "daily", "hour": 1, "minute": 0,
        "weekday": 1, "day_of_month": 1, "destination_id": destination, "mode": "incremental",
        "content": { "files": true, "databases": true, "mail": true },
        "keep_last": 1, "keep_daily": 0, "keep_weekly": 0, "keep_monthly": 0, "excludes": [],
    })
}

/// `a` is the customer whose ids are named, `b` the caller.
fn cases(a: &Ids, a_customer: i64, a_key: i64, b: &Ids, tag: &str) -> Vec<Case> {
    use Expect::*;
    use Method as M;
    let a_domain = format!("a{tag}.matrix.test");
    let (sub, dom, stack) = (b.subscription, b.domain, b.stack);
    let restore = |id: i64, subscription: i64| {
        json!({ "id": id, "subscription_id": subscription, "safety_snapshot": false,
                "confirm": format!("b{tag}.matrix.test"), "passwords": {} })
    };
    let subscription = |name: &str| format!("/api/subscriptions/{sub}{name}");
    let get = |route, uri| case(M::GET, route, uri, json!({}), Nothing);
    vec![
        // Writes whose record is only in the body.
        case(
            M::POST,
            "/backups",
            "/api/backups".into(),
            json!({ "subscription_id": a.subscription }),
            Refused,
        ),
        case(
            M::POST,
            "/backups",
            "/api/backups".into(),
            json!({ "subscription_id": sub, "destination_id": a.destination }),
            Refused,
        ),
        case(
            M::POST,
            "/backups/restore",
            "/api/backups/restore".into(),
            restore(a.backup, sub),
            Refused,
        ),
        case(
            M::POST,
            "/backups/restore",
            "/api/backups/restore".into(),
            restore(b.backup, a.subscription),
            Refused,
        ),
        case(
            M::POST,
            "/backup-destinations",
            "/api/backup-destinations".into(),
            json!({ "name": "x", "kind": "local", "customer_id": a_customer }),
            Refused,
        ),
        // Google is not set up here; the owner check of `destination_id` comes after that and is
        // tested in the MCP ownership test.
        case(
            M::POST,
            "/backup-destinations/google/connect",
            "/api/backup-destinations/google/connect".into(),
            json!({ "destination_id": a.destination }),
            Says(StatusCode::BAD_REQUEST, "not configured"),
        ),
        // The caller's own record in the path, a second record in the body.
        case(
            M::PUT,
            "/backup-schedules/{id}",
            format!("/api/backup-schedules/{sub}"),
            schedule(sub, Some(a.destination)),
            Refused,
        ),
        case(
            M::PUT,
            "/backup-schedules/{id}",
            format!("/api/backup-schedules/{sub}"),
            schedule(a.subscription, None),
            PathWins,
        ),
        case(
            M::POST,
            "/subscriptions/{id}/backup-prune",
            subscription("/backup-prune"),
            json!({ "destination_id": a.destination }),
            Refused,
        ),
        case(
            M::POST,
            "/subscriptions/{id}/access",
            subscription("/access"),
            json!({ "operation": "remove_key", "key_id": a_key }),
            Refused,
        ),
        // Containers are off on this server: refused before the domain is looked at. With them
        // on, core takes a domain of the stack's own subscription only (`stacks::manage`).
        case(
            M::POST,
            "/subscriptions/{id}/stacks",
            subscription("/stacks"),
            json!({ "subscription_id": a.subscription, "name": "n", "domain_id": a.domain }),
            Says(StatusCode::CONFLICT, "containers are not enabled"),
        ),
        case(
            M::POST,
            "/subscriptions/{id}/stacks/check",
            subscription("/stacks/check"),
            json!({ "domain_id": a.domain }),
            Refused,
        ),
        case(
            M::PUT,
            "/stacks/{id}",
            format!("/api/stacks/{stack}"),
            json!({ "id": a.stack, "domain_id": a.domain }),
            Refused,
        ),
        case(
            M::POST,
            "/stacks/{id}/routes",
            format!("/api/stacks/{stack}/routes"),
            json!({ "stack_id": a.stack, "domain_id": a.domain, "service": "web", "port": 80,
                    "strip_prefix": false }),
            Refused,
        ),
        // Choosing a DNS provider (an admin's record) is for operators.
        case(
            M::POST,
            "/domains/{id}/ssl/letsencrypt",
            format!("/api/domains/{dom}/ssl/letsencrypt"),
            json!({ "id": a.domain, "challenge": "dns-01", "provider": 1 }),
            Refused,
        ),
        case(
            M::POST,
            "/domains/{id}/ssl/wildcard",
            format!("/api/domains/{dom}/ssl/wildcard"),
            json!({ "id": a.domain, "provider": 1 }),
            Refused,
        ),
        // Another customer's name is not an id, but it is their record.
        case(
            M::POST,
            "/subscriptions/{id}/domains",
            subscription("/domains"),
            json!({ "subscription_id": a.subscription, "name": a_domain }),
            Says(StatusCode::CONFLICT, "already"),
        ),
        case(
            M::PATCH,
            "/domains/{id}",
            format!("/api/domains/{dom}"),
            json!({ "id": a.domain, "hosts": [a_domain] }),
            Says(StatusCode::CONFLICT, "already in use"),
        ),
        // The id of the path replaces the one in the body.
        case(
            M::POST,
            "/subscriptions/{id}/cron",
            subscription("/cron"),
            json!({ "subscription_id": a.subscription, "schedule": "@daily", "command": "true" }),
            PathWins,
        ),
        case(
            M::PATCH,
            "/cron/{id}",
            format!("/api/cron/{}", b.cron),
            json!({ "id": a.cron, "command": "false" }),
            PathWins,
        ),
        case(
            M::PATCH,
            "/mailboxes/{id}",
            format!("/api/mailboxes/{}", b.mailbox),
            json!({ "id": a.mailbox, "quota_mb": 2 }),
            PathWins,
        ),
        case(
            M::POST,
            "/mailboxes/{id}/password",
            format!("/api/mailboxes/{}/password", b.mailbox),
            json!({ "id": a.mailbox }),
            PathWins,
        ),
        case(
            M::POST,
            "/domains/{id}/mailboxes",
            format!("/api/domains/{dom}/mailboxes"),
            json!({ "domain_id": a.domain, "local_part": "planted" }),
            PathWins,
        ),
        case(
            M::POST,
            "/domains/{id}/mail-aliases",
            format!("/api/domains/{dom}/mail-aliases"),
            json!({ "domain_id": a.domain, "local_part": "planted", "targets": ["x@y.test"] }),
            PathWins,
        ),
        case(
            M::PUT,
            "/domains/{id}/app",
            format!("/api/domains/{dom}/app"),
            json!({ "domain_id": a.domain, "command": "planted" }),
            PathWins,
        ),
        case(
            M::PUT,
            "/domains/{id}/app/processes/{name}",
            format!("/api/domains/{dom}/app/processes/planted"),
            json!({ "domain_id": a.domain, "name": "planted", "command": "node w.js" }),
            PathWins,
        ),
        case(
            M::PATCH,
            "/domains/{id}/ssl",
            format!("/api/domains/{dom}/ssl"),
            json!({ "id": a.domain, "hsts": true }),
            PathWins,
        ),
        // Queries.
        get(
            "/actions",
            format!("/api/actions?subscription_id={}", a.subscription),
        ),
        get("/actions", format!("/api/actions?customer_id={a_customer}")),
        case(
            M::GET,
            "/backups",
            format!("/api/backups?subscription_id={}", a.subscription),
            json!({}),
            Nothing,
        ),
        get(
            "/mailboxes",
            format!("/api/mailboxes?subscription={}", a.subscription),
        ),
        case(
            M::GET,
            "/subscriptions/{id}/stats",
            subscription(&format!("/stats?domain={}", a.domain)),
            json!({}),
            Refused,
        ),
    ]
}

fn met(expect: Expect, status: StatusCode, body: &str) -> bool {
    match expect {
        Expect::Refused => matches!(status, StatusCode::FORBIDDEN | StatusCode::NOT_FOUND),
        // Not a body the handler could not read: that would prove nothing.
        Expect::PathWins => {
            status != StatusCode::UNPROCESSABLE_ENTITY && !body.contains("Failed to deserialize")
        }
        Expect::Nothing => matches!(status, StatusCode::OK | StatusCode::NOT_FOUND),
        Expect::Says(want, text) => status == want && body.contains(text),
    }
}

#[tokio::test]
async fn a_customer_naming_another_customers_ids_in_a_body_or_query_is_refused() {
    let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
        return;
    };
    let f: Fixture = fixture(&url).await;
    // Customer A is the fixture's `own`, the caller a login of customer B.
    let a = extra(&f, &f.own).await;
    let b = extra(&f, &f.other).await;
    let (_, cookie) = login(
        &f.core,
        &format!("b{}", f.tag),
        "customer",
        Some(b.customer),
    )
    .await;
    let app: Router = crate::auth::matrix_tests::app(f.core.clone(), None);
    let cases = cases(&f.own, a.customer, f.own.key, &f.other, &f.tag);

    for (m, p) in protected_routes() {
        if m == Method::GET
            || customer_scope(&m, &p) != Some(Scope::Own)
            || p.starts_with("/account/")
            || NO_IDS.contains(&p.as_str())
        {
            continue;
        }
        assert!(
            cases.iter().any(|c| c.method == m && c.route == p),
            "{m} {p}: a customer write that names its record in the body; add a case"
        );
    }
    let routes = protected_routes();
    let before = snapshot(&f, &f.own, &a).await;
    let a_tag = format!("a{}", f.tag);
    let mut wrong = Vec::new();
    for c in &cases {
        assert!(
            routes.contains(&(c.method.clone(), c.route.to_string())),
            "{} {}: no such route",
            c.method,
            c.route
        );
        let body = if c.method == Method::GET {
            String::new()
        } else {
            c.body.to_string()
        };
        let (status, answer) = call_json(&app, c.method.clone(), &c.uri, &cookie, &body).await;
        let answer = answer.to_string();
        // A conflict repeats the name the caller sent.
        let leaks = !matches!(c.expect, Expect::Says(..)) && answer.contains(&a_tag);
        if !met(c.expect, status, &answer) || leaks {
            let short: String = answer.chars().take(200).collect();
            wrong.push(format!(
                "{} {} {:?}: {status} {short}",
                c.method, c.uri, c.expect
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(
        snapshot(&f, &f.own, &a).await,
        before,
        "A's records changed"
    );
}
