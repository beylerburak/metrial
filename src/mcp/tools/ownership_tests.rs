//! Customer B naming customer A's records in every argument of every tool a customer may call,
//! generated from the tool list. A new tool or argument fails the test until it is classified
//! here as naming a record or not.

use serde_json::{Map, Value, json};

use super::policy::customer_rule;
use super::{Kind, Tool, all, call};
use crate::auth::matrix_tests::{Ids, fixture};
use crate::auth::ownership_tests::{Extra, extra, snapshot};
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
    "own",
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
    "tailnet_only",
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
        (_, "project" | "project_id" | "scope") => json!(ids.subscription),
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

/// A call as it was written before projects were called projects.
fn old_names(tool: &str, args: &Map<String, Value>) -> (String, Map<String, Value>) {
    let old = |name: &str| match name {
        "project" => "subscription".to_string(),
        "project_id" => "subscription_id".to_string(),
        name => name.to_string(),
    };
    (
        tool.strip_prefix("project_")
            .map_or(tool.to_string(), |rest| format!("subscription_{rest}")),
        args.iter().map(|(k, v)| (old(k), v.clone())).collect(),
    )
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
        // and is tested below. Customer tokens cannot start a connection at all (the same answer
        // for every destination, so it tells nothing about A's).
        Err(CoreError::Invalid(m)) => {
            tool.name == "backup_destination_connect_google"
                && (m.contains("not configured") || m.contains("has to come from the browser"))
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
    let mut old_calls = 0;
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
            // The names from before projects were called projects end at the same check.
            let (old_tool, old_args) = old_names(tool.name, &args);
            if old_tool == tool.name && old_args == args {
                continue;
            }
            let result = call(&f.core, &customer_b, &old_tool, Value::Object(old_args))
                .await
                .unwrap();
            old_calls += 1;
            if !acceptable(&tool, &result, &a_tag) {
                wrong.push(format!("{old_tool} (old names) {set:?}: {result:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "not refused:\n{}", wrong.join("\n"));
    assert!(calls > 150, "only {calls} calls");
    assert!(old_calls > 40, "only {old_calls} calls with old names");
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

/// The handler modules whose tools are compared with the HTTP route of the same core function:
/// each tool is open to the same roles (and, on a trusted subscription, to staff for the same
/// kind of access). A tool that is not listed with a route must be for admins only.
#[test]
fn tools_are_open_to_the_same_roles_as_their_routes() {
    use axum::http::Method as M;

    use super::policy::{STATUS_TOOLS, staff_allowed};
    use super::{
        admin, dns, files, mail_migration, monitors, rewrite, security, server, setup, sitemap,
    };
    use crate::auth::policy::{STATUS_READS, customer_scope, staff_scope};

    const FILES: &str = "/projects/{id}/files";
    const PROTECT: &str = "/domains/{id}/protection";
    let file = |p: &str| format!("{FILES}{p}");
    let protect = |p: &str| format!("{PROTECT}{p}");
    let routes: Vec<(&str, M, String)> = vec![
        ("files_ls", M::GET, file("")),
        ("files_cat", M::GET, file("/text")),
        ("files_put", M::PUT, file("/text")),
        ("files_rm", M::POST, file("/delete")),
        ("files_mv", M::POST, file("/move")),
        ("files_cp", M::POST, file("/copy")),
        ("files_mkdir", M::POST, file("/dir")),
        ("files_chmod", M::POST, file("/chmod")),
        ("files_zip", M::POST, file("/zip")),
        ("files_unzip", M::POST, file("/extract")),
        ("files_du", M::GET, file("/usage")),
        ("protect_auth_show", M::GET, protect("/auth")),
        ("protect_auth_set", M::PUT, protect("/auth")),
        ("protect_auth_remove", M::DELETE, protect("/auth")),
        ("protect_show", M::GET, protect("")),
        ("protect_set", M::PUT, protect("")),
        ("protect_block_list", M::GET, protect("/blocks")),
        ("protect_block_add", M::POST, protect("/blocks")),
        ("protect_block_remove", M::DELETE, protect("/blocks/{rule}")),
        ("protect_rewrite_list", M::GET, protect("/rewrites")),
        ("protect_rewrite_add", M::POST, protect("/rewrites")),
        (
            "protect_rewrite_remove",
            M::DELETE,
            protect("/rewrites/{rule}"),
        ),
        (
            "protect_rewrite_import",
            M::POST,
            protect("/rewrites/import"),
        ),
        ("project_map", M::GET, "/projects/{id}/map".into()),
        ("monitor_list", M::GET, "/projects/{id}/monitors".into()),
        ("monitor_create", M::POST, "/projects/{id}/monitors".into()),
        ("monitor_update", M::PATCH, "/monitors/{id}".into()),
        ("monitor_remove", M::DELETE, "/monitors/{id}".into()),
        ("attention_list", M::GET, "/attention".into()),
        ("server_overview", M::GET, "/server/overview".into()),
        ("server_status", M::GET, "/server/status".into()),
        ("search", M::GET, "/search".into()),
    ];
    let tools: Vec<Tool> = [
        files::tools(),
        security::all(),
        rewrite::all(),
        dns::all(),
        setup::all(),
        admin::all(),
        monitors::all(),
        server::tools(),
        sitemap::tools(),
        mail_migration::all(),
    ]
    .into_iter()
    .flatten()
    .collect();
    let existing = crate::auth::policy::tests::protected_routes();
    for tool in &tools {
        let customer = customer_rule(tool.name).is_some();
        let staff = staff_allowed(tool.name);
        let Some((_, m, p)) = routes.iter().find(|r| r.0 == tool.name) else {
            // The version has no route of its own; staff see it with the server pages.
            assert!(
                !customer && (!staff || tool.name == "system_version"),
                "{}: open to non-admins; name the route it matches",
                tool.name
            );
            continue;
        };
        assert!(existing.contains(&(m.clone(), p.clone())), "{m} {p}");
        assert_eq!(customer, customer_scope(m, p).is_some(), "{}", tool.name);
        assert_eq!(staff, staff_scope(m, p).is_some(), "{}", tool.name);
        if *m == M::GET && p.contains("{id}") {
            assert_eq!(
                STATUS_TOOLS.contains(&tool.name),
                STATUS_READS.contains(&p.as_str()),
                "{}: status read or not",
                tool.name
            );
        }
    }
    for (name, ..) in &routes {
        assert!(tools.iter().any(|t| t.name == *name), "no tool {name}");
    }
}
