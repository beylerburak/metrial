//! Staff and a `trusted` subscription (see [`crate::core::access`]), generated from the route
//! table so new routes are covered: every record route that is not a listed status read is
//! refused, and no status view or list shows a planted secret. Against a throwaway database
//! (`METRIAL_TEST_DATABASE_URL`). The MCP counterpart is in `mcp/tools/trusted_tests.rs`.

use std::collections::HashSet;

use axum::http::{Method, StatusCode};

use super::matrix_tests::{Fixture, app, call_json, concrete, fixture, id_for, login, status};
use super::policy::{STATUS_READS, Scope, staff_scope, tests::protected_routes};
use crate::core::{Actor, access, shell_access, terminal, tiers};
use crate::hosting::container::tier::Tier;

/// The staff writes without a record in the path. Each either cannot reach a platform-owned
/// subscription (own account, customers and their logins, a new subscription) or names one in
/// the body, which core checks (tested below). A new route fails the test until decided.
const OWN_WRITES: &[(&str, &str)] = &[
    ("DELETE", "/account/sessions/{id}"),
    ("POST", "/account/sessions/revoke-others"),
    ("POST", "/account/totp/enroll"),
    ("POST", "/account/totp/confirm"),
    ("POST", "/account/totp/disable"),
    ("POST", "/account/password"),
    ("POST", "/account/stop-impersonation"),
    ("POST", "/account/tokens"),
    ("PUT", "/account/tokens/{name}"),
    ("DELETE", "/account/tokens/{name}"),
    ("POST", "/customers"),
    ("PUT", "/customers/{id}"),
    ("POST", "/customers/{id}/users"),
    ("POST", "/customers/{id}/impersonate"),
    ("POST", "/users/{id}/disable"),
    ("POST", "/users/{id}/enable"),
    ("POST", "/users/{id}/password"),
    ("POST", "/users/{id}/totp/reset"),
    ("POST", "/subscriptions"),
    // Body ids, checked in core.
    ("POST", "/backups"),
    ("POST", "/backups/restore"),
];

/// Status reads that carry secrets: they must answer, or the leak check checks nothing.
const SECRET_READS: &[&str] = &[
    "/subscriptions/{id}/stacks",
    "/stacks/{id}",
    "/subscriptions/{id}/apps",
    "/domains/{id}/app",
    "/subscriptions/{id}/git",
    "/domains/{id}/git",
    "/subscriptions/{id}/cron",
    "/cron/{id}",
    "/deployments/{id}",
];

/// Marks the platform subscription trusted and puts a secret into everything of it. The secret
/// is returned: it is the fixture's own, as tests run side by side on one database.
pub(crate) async fn plant_and_trust(f: &Fixture) -> String {
    let secret = format!("secret-of-{}", f.tag);
    let db = &f.core.db;
    // Stored variables are opened with the panel's key.
    crate::core::crypto::init(db).await.ok();
    // The git views read the deploy key from the site's folder.
    let site = format!("p{}.matrix.test", f.tag);
    std::fs::create_dir_all(f.core.hosting.vhosts_root.join(&site)).unwrap();
    let logs = crate::hosting::observability::sitelogs::root(&f.core.hosting).join(&site);
    std::fs::create_dir_all(&logs).unwrap();
    // A log line with a secret in its URL, for the log search across sites.
    let now = chrono::Utc::now().format("%d/%b/%Y:%H:%M:%S +0000");
    std::fs::write(
        logs.join("access.log"),
        format!(
            "203.0.113.9 - - [{now}] \"GET /reset?token={secret} HTTP/1.1\" 200 1 \"-\" \"t\"\n"
        ),
    )
    .unwrap();
    let ids = &f.platform;
    let env = format!(r#"[{{"key":"K","value":"{secret}","secret":false}}]"#);
    let port = 20000 + (chrono::Utc::now().timestamp_micros() % 20000) as i32;
    let run = |sql: &'static str| sqlx::query(sql);
    // Trusted first: tests run side by side, and lists show other fixtures' subscriptions.
    run("UPDATE subscriptions SET container_tier = 'trusted' WHERE id = $1")
        .bind(ids.subscription)
        .execute(db)
        .await
        .unwrap();
    run("UPDATE compose_stacks SET yaml = $2, env = $3::jsonb WHERE id = $1")
        .bind(ids.stack)
        .bind(format!(
            "services:\n  a:\n    image: nginx\n    environment:\n      K: {secret}\n"
        ))
        .bind(&env)
        .execute(db)
        .await
        .unwrap();
    run(
        "INSERT INTO site_runtimes (domain_id, runtime, command, env, port)
         VALUES ($1, 'node', $2, $3::jsonb, $4)",
    )
    .bind(ids.domain)
    .bind(&secret)
    .bind(&env)
    .bind(port)
    .execute(db)
    .await
    .unwrap();
    run(
        "INSERT INTO site_processes (domain_id, name, command, workdir, env)
         VALUES ($1, 'worker', $2, 'httpdocs', $3::jsonb)",
    )
    .bind(ids.domain)
    .bind(&secret)
    .bind(&env)
    .execute(db)
    .await
    .unwrap();
    let source: i64 = sqlx::query_scalar(
        "INSERT INTO git_sources (subscription_id, url, webhook_token, key_name)
         VALUES ($1, 'https://git.example.com/a.git', $2, 'id_ed25519') RETURNING id",
    )
    .bind(ids.subscription)
    .bind(format!("hook-{secret}"))
    .fetch_one(db)
    .await
    .unwrap();
    run(
        "INSERT INTO site_git (domain_id, source_id, branch, build_command, build_env)
         VALUES ($1, $2, 'main', $3, $4::jsonb)",
    )
    .bind(ids.domain)
    .bind(source)
    .bind(&secret)
    .bind(&env)
    .execute(db)
    .await
    .unwrap();
    // What `git.build` leaves in the action log.
    run(
        "INSERT INTO action_log (actor_kind, actor_label, action, subscription_id, result, detail)
         VALUES ('cli', 'cli', 'git.build', $1, 'ok', jsonb_build_object('command', $2::text))",
    )
    .bind(ids.subscription)
    .bind(&secret)
    .execute(db)
    .await
    .unwrap();
    run("UPDATE cron_jobs SET command = $2 WHERE id = $1")
        .bind(ids.cron)
        .bind(&secret)
        .execute(db)
        .await
        .unwrap();
    run("UPDATE deployments SET log = $2 WHERE id = $1")
        .bind(ids.deployment)
        .bind(&secret)
        .execute(db)
        .await
        .unwrap();
    run("UPDATE subscriptions SET shared_env = $2::jsonb WHERE id = $1")
        .bind(ids.subscription)
        .bind(&env)
        .execute(db)
        .await
        .unwrap();
    run(
        "UPDATE backups SET manifest = manifest || jsonb_build_object(
             'cron', jsonb_build_array(jsonb_build_object('command', $2::text)),
             'shared_env', $3::jsonb) WHERE id = $1",
    )
    .bind(ids.backup)
    .bind(&secret)
    .bind(&env)
    .execute(db)
    .await
    .unwrap();
    secret
}

fn refused(s: StatusCode, body: &str) -> bool {
    s == StatusCode::FORBIDDEN && body.contains("\"trusted_admin_only\"")
}

#[tokio::test]
async fn staff_only_see_status_of_a_trusted_subscription() {
    let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
        return;
    };
    let f = fixture(&url).await;
    let secret = plant_and_trust(&f).await;
    let secret = secret.as_str();
    let (_, staff) = login(&f.core, &f.tag, "staff", None).await;
    let app = app(f.core.clone(), None);
    let mut answered = HashSet::new();
    let mut denied = 0;
    for (m, p) in protected_routes() {
        let Some(scope) = staff_scope(&m, &p) else {
            continue;
        };
        let uri = format!("/api{}", concrete(&p, id_for(scope, &f.platform)));
        if scope == Scope::Own {
            if m == Method::GET {
                let (_, body) = status(&app, &m, &uri, Some(&staff)).await;
                assert!(!body.contains(secret), "{m} {uri} shows a secret: {body}");
            } else {
                assert!(
                    OWN_WRITES.contains(&(m.as_str(), p.as_str())),
                    "{m} {p}: a staff write without a record in the path; make core refuse \
                     trusted subscriptions named in the body, then list it here"
                );
            }
            continue;
        }
        let (s, body) = status(&app, &m, &uri, Some(&staff)).await;
        assert!(!body.contains(secret), "{m} {uri} shows a secret: {body}");
        if m == Method::GET && STATUS_READS.contains(&p.as_str()) {
            assert!(!refused(s, &body), "{m} {uri}: {body}");
            if s == StatusCode::OK {
                answered.insert(p.clone());
            }
        } else {
            assert!(refused(s, &body), "{m} {uri}: {s} {body}");
            denied += 1;
        }
    }
    assert!(denied > 80, "only {denied} refusals checked");
    for p in SECRET_READS {
        assert!(answered.contains(*p), "GET {p} did not answer 200");
    }
    for p in STATUS_READS {
        let get = (Method::GET, p.to_string());
        assert!(protected_routes().contains(&get), "stale status read {p}");
    }

    // Ids in the body: a backup of it, into it, and out of it into another subscription.
    let (own, other) = (f.platform.subscription, f.other.subscription);
    for (uri, body) in [
        ("/api/backups", format!(r#"{{"subscription_id":{own}}}"#)),
        (
            "/api/backups/restore",
            format!(
                r#"{{"id":{},"subscription_id":{own},"confirm":"x"}}"#,
                f.other.backup
            ),
        ),
        (
            "/api/backups/restore",
            format!(
                r#"{{"id":{},"subscription_id":{other},"confirm":"x"}}"#,
                f.platform.backup
            ),
        ),
    ] {
        let (s, v) = call_json(&app, Method::POST, uri, &staff, &body).await;
        assert!(refused(s, &v.to_string()), "{uri} {body}: {s} {v}");
    }

    // An admin is not refused (and the log search has the line staff did not get);
    // staff are welcome back once it is no longer trusted.
    let (_, admin) = login(&f.core, &f.tag, "admin", None).await;
    let search = "/api/logs/search?range=24h";
    let (_, found) = call_json(&app, Method::GET, search, &admin, "").await;
    assert!(found.to_string().contains(secret), "{found}");
    let tags = format!("/api/subscriptions/{own}/tags");
    let (s, v) = call_json(&app, Method::PUT, &tags, &admin, r#"{"tags":[]}"#).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    sqlx::query("UPDATE subscriptions SET container_tier = NULL WHERE id = $1")
        .bind(own)
        .execute(&f.core.db)
        .await
        .unwrap();
    let (s, v) = call_json(&app, Method::PUT, &tags, &staff, r#"{"tags":[]}"#).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, v) = call_json(
        &app,
        Method::GET,
        &format!("/api/stacks/{}", f.platform.stack),
        &staff,
        "",
    )
    .await;
    assert!(s == StatusCode::OK && v.to_string().contains(secret), "{v}");
}

/// The reverse: what was prepared before is shown before the subscription becomes trusted, and
/// open staff access (the terminal's recheck) ends with the change.
#[tokio::test]
async fn marking_trusted_shows_what_stays_and_ends_staff_access() {
    let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
        return;
    };
    let f = fixture(&url).await;
    let core = &f.core;
    let id = f.platform.subscription;
    let (staff_id, _) = login(core, &f.tag, "staff", None).await;
    let staff = Actor::Staff {
        id: staff_id,
        email: "s@matrix.test".into(),
    };
    let admin = Actor::Cli;
    let key = format!("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAA{} eve@laptop", f.tag);
    sqlx::query("UPDATE subscription_ssh_keys SET public_key = $2 WHERE id = $1")
        .bind(f.platform.key)
        .bind(&key)
        .execute(&core.db)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO action_log (actor_kind, actor_label, action, subscription_id, result)
         VALUES ('user', 's@matrix.test', 'access.password', $1, 'ok')",
    )
    .bind(id)
    .execute(&core.db)
    .await
    .unwrap();
    // What the terminal (and the file and log streams) recheck.
    assert!(access::subscription(core, &staff, id).await.is_ok());

    // Staff can neither mark it nor see the list.
    assert!(
        tiers::set_subscription_tier(core, &staff, id, Some(Tier::Trusted), true)
            .await
            .is_err()
    );
    assert!(tiers::trusted_leftovers(core, &staff, id).await.is_err());

    let refusal = tiers::set_subscription_tier(core, &admin, id, Some(Tier::Trusted), false)
        .await
        .unwrap_err();
    assert_eq!(refusal.code().code, "trusted_confirm_required", "{refusal}");
    for part in [
        "eve@laptop",
        "cron",
        "@daily true",
        "by s@matrix.test",
        "mx",
    ] {
        assert!(refusal.to_string().contains(part), "{part}: {refusal}");
    }
    let listed = tiers::trusted_leftovers(core, &admin, id).await.unwrap();
    let kinds: Vec<_> = listed.iter().map(|l| l.kind).collect();
    for kind in ["ssh_keys", "ssh_password", "cron", "stacks", "databases"] {
        assert!(kinds.contains(&kind), "{kind}: {kinds:?}");
    }
    // Refused means unchanged.
    assert!(access::subscription(core, &staff, id).await.is_ok());

    let change = tiers::set_subscription_tier(core, &admin, id, Some(Tier::Trusted), true)
        .await
        .unwrap();
    assert_eq!(change.remaining, listed);
    let ended = access::subscription(core, &staff, id).await.unwrap_err();
    assert_eq!(ended.code().code, "trusted_admin_only");
    for denied in [
        terminal::open(core, &staff, id).await.map(drop),
        shell_access::change(
            core,
            &staff,
            id,
            shell_access::Change::RemoveKey {
                key_id: f.platform.key,
            },
        )
        .await
        .map(drop),
        tiers::set_subscription_tier(core, &staff, id, None, false)
            .await
            .map(drop),
    ] {
        assert!(denied.is_err(), "{denied:?}");
    }
    // Saving it as trusted again needs no second confirmation and lists nothing.
    let again = tiers::set_subscription_tier(core, &admin, id, Some(Tier::Trusted), false)
        .await
        .unwrap();
    assert!(again.remaining.is_empty());
}
