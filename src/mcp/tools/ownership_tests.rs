//! Customer B naming customer A's records in every argument of every tool a customer may call,
//! generated from the tool list. A new tool or argument fails the test until it is classified
//! here as naming a record or not.

use serde_json::{Map, Value, json};

use super::policy::customer_rule;
use super::{Kind, Tool, all, call};
use crate::auth::matrix_tests::{Fixture, Ids, fixture};
use crate::core::{Actor, CoreError, CoreResult};

/// Arguments that name no record of the panel: values, names inside the record another argument
/// names, and paths inside its home.
const PLAIN: &[&str] = &[
    "access_log_query",
    "action",
    "actor",
    "allow",
    "apply",
    "archive",
    "asset_cache",
    "attention",
    "auto_deploy",
    "auto_renew",
    "autoreply_body",
    "autoreply_enabled",
    "autoreply_subject",
    "autoreply_until",
    "before",
    "branch",
    "build",
    "certificate",
    "challenge",
    "client_layout",
    "clone_domain",
    "command",
    "container",
    "content",
    "credentials",
    "cursor",
    "customer_access",
    "days",
    "deny",
    "directives",
    "docroot",
    "enabled",
    "engine",
    "env",
    "excludes",
    "expected_status",
    "extension",
    "file",
    "filter",
    "folder",
    "force",
    "force_https",
    "forward_keep_copy",
    "forward_to",
    "from",
    "headers",
    "hosts",
    "hsts",
    "http3",
    "https",
    "junk_score",
    "keep_query",
    "keep_releases",
    "keys",
    "kind",
    "limit",
    "lines",
    "match",
    "memory_mb",
    "mode",
    "name",
    "password",
    "passwords",
    "path",
    "paths",
    "pattern",
    "port",
    "position",
    "private_key",
    "process",
    "publish_dir",
    "q",
    "quota_mb",
    "redeploy_on_deploy",
    "redirect_code",
    "redirect_keep_path",
    "redirect_url",
    "reject",
    "reject_score",
    "restart_on_deploy",
    "routes",
    "runtime",
    "s3",
    "safety_snapshot",
    "schedule",
    "service",
    "shared_paths",
    "sql",
    "start",
    "static_fallback",
    "status",
    "strip_prefix",
    "subdir",
    "target",
    "targets",
    "timeout_ms",
    "timeout_secs",
    "url",
    "url_mode",
    "version",
    "watch_paths",
    "wildcard",
    "workdir",
    "www",
    "yaml",
];

/// Records of one customer that the fixture's [`Ids`] do not hold.
struct Extra {
    customer: i64,
    block: i64,
    rewrite: i64,
}

async fn extra(f: &Fixture, ids: &Ids) -> Extra {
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

/// The value naming the record of `ids` for the argument `name` of `tool`; `None` when the
/// argument names no record.
fn record(tool: &str, name: &str, ids: &Ids, extra: &Extra, tag: &str) -> Option<Value> {
    let domain = format!("{tag}.matrix.test");
    Some(match (tool, name) {
        // Names inside the backup that `id` names, not records of the panel.
        ("backup_restore", "domain" | "database" | "mailbox") => return None,
        // A folder of the subscription's home, and the new path of a move or copy.
        ("files_unzip", "destination") | ("files_mv" | "files_cp", "to") => return None,
        // A path or a free-form object of the named record.
        ("protect_set", "settings") => return None,
        // A DNS provider of the admin's: choosing one is for operators.
        ("ssl_issue", "provider") => json!("1"),
        ("protect_block_remove", "id") => json!(extra.block),
        ("protect_rewrite_remove", "id") => json!(extra.rewrite),
        ("deployment_show", "id") => json!(ids.deployment),
        ("git_rollback", "to") => json!(ids.deployment),
        ("access_change", "change") => json!({ "operation": "remove_key", "key_id": ids.key }),
        ("backup_schedule_set", "settings") => schedule(ids.subscription, ids.destination),
        (_, "id") if tool.starts_with("cron_") => json!(ids.cron),
        (_, "id") if tool.starts_with("backup_destination_") => json!(ids.destination),
        (_, "id") if tool.starts_with("backup_") => json!(ids.backup),
        (_, "subscription" | "subscription_id" | "scope") => json!(ids.subscription),
        (_, "domain") => json!(ids.domain),
        (_, "database") => json!(ids.database),
        (_, "mailbox") => json!(ids.mailbox),
        (_, "alias") => json!(ids.alias),
        (_, "stack") => json!(ids.stack),
        (_, "destination_id") => json!(ids.destination),
        (_, "customer" | "customer_id") => json!(extra.customer),
        (_, "address") => json!(format!("new@{domain}")),
        _ => return None,
    })
}

fn schedule(scope: i64, destination: i64) -> Value {
    json!({
        "scope": scope, "enabled": false, "frequency": "daily", "hour": 1, "minute": 0,
        "weekday": 1, "day_of_month": 1, "destination_id": destination, "mode": "incremental",
        "content": { "files": true, "databases": true, "mail": true },
        "keep_last": 1, "keep_daily": 0, "keep_weekly": 0, "keep_monthly": 0, "excludes": [],
    })
}

/// A value the tool accepts for a required argument that names no record.
fn plain(tool: &str, name: &str) -> Value {
    match (tool, name) {
        ("protect_auth_set", "credentials") => {
            json!({ "username": "u", "password": "long enough password 1", "path": "/" })
        }
        ("protect_set", "settings") => json!({}),
        ("files_mv" | "files_cp", "to") => json!("b.txt"),
        ("protect_rewrite_add", "target") => json!("/b"),
        (_, "engine") => json!("mysql"),
        (_, "password") => json!("long enough password 1"),
        (_, "paths") => json!(["a.txt"]),
        (_, "archive") => json!("a.zip"),
        (_, "mode") => json!("755"),
        (_, "schedule") => json!("@daily"),
        (_, "match") => json!("exact"),
        (_, "status") => json!(403),
        (_, "action") => json!("rewrite"),
        (_, "pattern") => json!("/a"),
        (_, "port") => json!(80),
        (_, "enabled") => json!(false),
        (_, "hosts" | "targets" | "env" | "keys") => json!([]),
        (_, "settings") => json!({}),
        (_, "kind") => json!("local"),
        _ => json!("x1"),
    }
}

/// Everything recorded for one customer, to show a refused call left it alone.
async fn snapshot(f: &Fixture, ids: &Ids, extra: &Extra) -> String {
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

fn refused(result: &CoreResult<Value>) -> bool {
    matches!(
        result,
        Err(CoreError::NotFound(_) | CoreError::Forbidden(_))
    )
}

/// Whether the answer of `tool` to B may be what it is after B named A's record.
fn acceptable(tool: &Tool, result: &CoreResult<Value>, a: &str) -> bool {
    if refused(result) {
        return true;
    }
    match result {
        // A list filtered to nothing of A's is as good as a refusal.
        Ok(v) => tool.kind == Kind::Read && !v.to_string().contains(a),
        // Google Drive is not set up here; the owner check of `destination_id` comes after that
        // and is tested below.
        Err(CoreError::Invalid(m)) => {
            tool.name == "backup_destination_connect_google" && m.contains("not configured")
        }
        Err(_) => false,
    }
}

#[tokio::test]
async fn a_customer_naming_another_customers_records_is_refused_by_every_tool() {
    let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
        return;
    };
    let f = fixture(&url).await;
    let a_tag = format!("a{}", f.tag);
    let b_tag = format!("b{}", f.tag);
    let a = extra(&f, &f.own).await;
    let b = extra(&f, &f.other).await;
    let customer_b = Actor::CustomerToken {
        token: "b".into(),
        customer_id: b.customer,
    };
    let before = snapshot(&f, &f.own, &a).await;
    let mut calls = 0;
    let mut wrong = Vec::new();
    for tool in all() {
        if customer_rule(tool.name).is_none() {
            continue;
        }
        let named: Vec<&str> = tool
            .params
            .iter()
            .map(|(name, ..)| *name)
            .filter(|name| record(tool.name, name, &f.own, &a, &a_tag).is_some())
            .collect();
        for (name, ..) in &tool.params {
            assert!(
                named.contains(name) || PLAIN.contains(name) || *name == "confirm"
                    // Names inside a backup, and the two free-form cases of `record`.
                    || ["domain", "database", "mailbox", "destination", "to", "settings"]
                        .contains(name),
                "{}: is `{name}` a record? add it to `record` or `PLAIN`",
                tool.name
            );
        }
        // Each record argument of A's on its own (the others B's), then all of A's.
        let mut theirs: Vec<Vec<&str>> = named.iter().map(|n| vec![*n]).collect();
        if named.len() > 1 {
            theirs.push(named.clone());
        }
        for set in theirs {
            let mut args = Map::new();
            for (name, _, required) in &tool.params {
                let value = if set.contains(name) {
                    record(tool.name, name, &f.own, &a, &a_tag)
                } else if *required {
                    record(tool.name, name, &f.other, &b, &b_tag)
                        .or_else(|| Some(plain(tool.name, name)))
                } else {
                    None
                };
                if let Some(value) = value {
                    args.insert(name.to_string(), value);
                }
            }
            // A provider is only read for a DNS challenge.
            if tool.name == "ssl_issue" && set.contains(&"provider") {
                args.insert("challenge".into(), json!("dns-01"));
            }
            if tool.kind == Kind::Destructive {
                args.insert("confirm".into(), json!(true));
            }
            let result = call(&f.core, &customer_b, tool.name, Value::Object(args.clone()))
                .await
                .unwrap();
            calls += 1;
            if !acceptable(&tool, &result, &a_tag) {
                wrong.push(format!("{} {set:?}: {result:?}", tool.name));
            }
        }
    }
    assert!(wrong.is_empty(), "not refused:\n{}", wrong.join("\n"));
    assert!(calls > 150, "only {calls} calls");
    assert_eq!(
        snapshot(&f, &f.own, &a).await,
        before,
        "A's records changed"
    );
    // The one owner check the loop cannot reach (see `acceptable`).
    let r = crate::core::backups::destinations::check_drive_target(
        &f.core,
        &customer_b,
        f.own.destination,
    )
    .await;
    assert!(matches!(r, Err(CoreError::NotFound(_))));
}

/// Argument structs would also read a positional array, which names nothing the ownership check
/// looks at: only named arguments are accepted.
#[tokio::test]
async fn tool_arguments_as_an_array_are_refused() {
    let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
        return;
    };
    let f = fixture(&url).await;
    let a_tag = format!("a{}", f.tag);
    let a = extra(&f, &f.own).await;
    let b = extra(&f, &f.other).await;
    let customer_b = Actor::CustomerToken {
        token: "b".into(),
        customer_id: b.customer,
    };
    let before = snapshot(&f, &f.own, &a).await;
    let mut wrong = Vec::new();
    for tool in all() {
        if customer_rule(tool.name).is_none() || tool.params.is_empty() {
            continue;
        }
        // In declaration order, A's records; required values only, then every value up to the
        // last record.
        let values: Vec<(Value, bool)> = tool
            .params
            .iter()
            .map(|(name, _, required)| {
                let theirs = record(tool.name, name, &f.own, &a, &a_tag);
                let needed = *required || theirs.is_some();
                let value = match theirs {
                    Some(v) => v,
                    None if *required => plain(tool.name, name),
                    None if *name == "confirm" => json!(true),
                    None => Value::Null,
                };
                (value, needed)
            })
            .collect();
        let last = values.iter().rposition(|v| v.1).map_or(0, |i| i + 1);
        let mut positional: Vec<Value> = values[..last].iter().map(|v| v.0.clone()).collect();
        for args in [positional.clone(), {
            if tool.kind == Kind::Destructive {
                positional.push(json!(true));
            }
            positional
        }] {
            let result = call(&f.core, &customer_b, tool.name, Value::Array(args))
                .await
                .unwrap();
            if !matches!(&result, Err(CoreError::Invalid(m)) if m.contains("expected an object")) {
                wrong.push(format!("{}: {result:?}", tool.name));
            }
        }
    }
    assert!(wrong.is_empty(), "arrays accepted:\n{}", wrong.join("\n"));
    assert_eq!(
        snapshot(&f, &f.own, &a).await,
        before,
        "A's records changed"
    );
}
