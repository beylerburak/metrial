//! The MCP side of `auth/admin_only_tests.rs`, generated from the tool list: every tool staff
//! may call answers for the records of an `admin_only` project as for ones that do not exist,
//! and every read answers as before the project was there.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use super::policy::{Arg, staff_allowed, staff_rule};
use super::trusted_tests::{NO_RECORD_WRITES, value};
use super::{Kind, Tool, all, call};
use crate::auth::admin_only_tests::{Hidden, Scratch, hide, missing, settled, world};
use crate::core::{Actor, Core};

/// Parameters that can name a record without being in the tool's rule.
const NAMING: &[&str] = &[
    "alias",
    "customer",
    "database",
    "domain",
    "id",
    "mailbox",
    "project",
    "project_id",
    "scope",
    "site",
    "stack",
    "subscription_id",
];

/// Every way to write a record argument: its id, and its names.
fn keys(arg: Arg, h: Option<&Hidden>) -> Vec<Value> {
    let ids = h.map_or_else(missing, |h| h.ids);
    let domain = h.map_or("missing.matrix.test", |h| h.domain.as_str());
    let mut keys = vec![value(arg, &ids, domain)];
    match arg {
        Arg::Project => {
            keys.push(json!(domain));
            keys.push(json!(h.map_or("Nothing here", |h| h.name.as_str())));
        }
        Arg::Domain => keys.push(json!(domain)),
        Arg::Database => keys.push(json!(h.map_or("mxmissing", |h| h.database.as_str()))),
        Arg::Mailbox => keys.push(json!(format!("info@{domain}"))),
        Arg::MailAlias => keys.push(json!(format!("sales@{domain}"))),
        _ => {}
    }
    keys
}

/// The answer, with what was asked for taken out of it.
async fn answer(core: &Core, tool: &Tool, args: Map<String, Value>) -> String {
    let staff = Actor::StaffToken {
        token: "ops".into(),
        user_id: 1,
    };
    let asked: Vec<String> = args
        .values()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect();
    let result = call(core, &staff, tool.name, Value::Object(args))
        .await
        .unwrap();
    let mut text = match result {
        Ok(v) => settled(v).to_string(),
        Err(e) => format!("{e:?}"),
    };
    for key in asked {
        text = text.replace(&key, "<asked>");
    }
    text
}

async fn reads(core: &Core) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for tool in all()
        .into_iter()
        // The live figures of this machine; checked for mentions below.
        .filter(|t| staff_allowed(t.name) && t.kind == Kind::Read && t.name != "server_status")
    {
        let mut args = Map::new();
        for (name, value) in [("query", "matrix.test"), ("q", "matrix.test")] {
            if tool.params.iter().any(|p| p.0 == name) {
                args.insert(name.into(), json!(value));
            }
        }
        out.insert(tool.name.to_string(), answer(core, &tool, args).await);
    }
    out
}

#[tokio::test]
async fn staff_tools_know_nothing_of_an_admin_only_project() {
    let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
        return;
    };
    let scratch = Scratch::new(&url).await;
    let w = world(&scratch.url).await;
    let core = &w.f.core;
    let before = reads(core).await;
    let h = hide(&w).await;
    let after = reads(core).await;
    for (name, said) in &after {
        assert_eq!(h.leaks(said), Vec::<String>::new(), "{name}: {said}");
        assert_eq!(
            said, &before[name],
            "{name} changed with the hidden project"
        );
    }

    for (name, args) in [
        ("server_tailscale", json!({})),
        (
            "backup_plan_projects",
            json!({"project": h.ids.subscription}),
        ),
        (
            "backup_plan_project",
            json!({"project": h.ids.subscription, "id": 1, "included": false}),
        ),
        (
            "domain_private_dns",
            json!({"domain": h.ids.domain, "provider_id": 1}),
        ),
    ] {
        assert!(!staff_allowed(name));
        let tool = all().into_iter().find(|tool| tool.name == name).unwrap();
        assert!(
            answer(core, &tool, args.as_object().unwrap().clone())
                .await
                .starts_with("Forbidden"),
            "{name}"
        );
    }
    let (mut compared, mut unknown) = (0, 0);
    for tool in all().into_iter().filter(|t| staff_allowed(t.name)) {
        let rule = staff_rule(tool.name).unwrap();
        if rule.is_empty() && tool.kind != Kind::Read {
            assert!(
                NO_RECORD_WRITES.contains(&tool.name),
                "{}: a staff write naming no record; make core treat admin only projects it \
                 could reach as missing, then list it in `trusted_tests`",
                tool.name
            );
        }
        // Each record argument on its own, and all of them.
        let mut calls: Vec<Vec<(&str, Arg)>> = rule.iter().map(|a| vec![*a]).collect();
        if rule.len() > 1 {
            calls.push(rule.to_vec());
        }
        // ... and any other parameter that could name it.
        for (name, ..) in &tool.params {
            // A new project's domain names nothing: it is tried below.
            if NAMING.contains(name)
                && !rule.iter().any(|a| a.0 == *name)
                && tool.name != "project_create"
            {
                calls.push(vec![(*name, Arg::Project)]);
            }
        }
        for named in calls {
            let spellings = named.iter().map(|a| keys(a.1, None).len()).max().unwrap();
            // A parameter outside the rule that takes text is tried with names only.
            let text_only = named.iter().all(|(name, _)| {
                !rule.iter().any(|a| a.0 == *name)
                    && tool
                        .params
                        .iter()
                        .any(|p| p.0 == *name && p.1["type"] == "string")
            });
            for spelling in usize::from(text_only)..spellings {
                let args = |h: Option<&Hidden>| {
                    let mut args = Map::new();
                    for (name, arg) in &named {
                        let keys = keys(*arg, h);
                        args.insert(name.to_string(), keys[spelling.min(keys.len() - 1)].clone());
                    }
                    if tool.kind == Kind::Destructive {
                        args.insert("confirm".into(), json!(true));
                    }
                    args
                };
                let got = answer(core, &tool, args(Some(&h))).await;
                let want = answer(core, &tool, args(None)).await;
                assert_eq!(got, want, "{} {:?}", tool.name, args(Some(&h)));
                assert_eq!(h.leaks(&got), Vec::<String>::new(), "{}: {got}", tool.name);
                compared += 1;
                unknown += usize::from(got.starts_with("NotFound"));
            }
        }
    }
    assert!(compared > 200, "only {compared} calls compared");
    assert!(unknown > 150, "only {unknown} of them were unknown records");

    // Taking its domain is refused without naming it.
    let create = all()
        .into_iter()
        .find(|t| t.name == "project_create")
        .unwrap();
    let mut args = Map::new();
    args.insert("domain".into(), json!(h.domain));
    args.insert("plan".into(), json!(w.plan));
    for flag in [true, false] {
        let mut forbidden = args.clone();
        forbidden.insert("admin_only".into(), json!(flag));
        assert!(
            answer(core, &create, forbidden)
                .await
                .starts_with("Forbidden")
        );
    }
    let said = answer(core, &create, args).await;
    assert!(said.starts_with("Conflict"), "{said}");
    assert_eq!(h.leaks(&said), Vec::<String>::new(), "{said}");

    // Writes that name it inside an object.
    let schedule = |scope: i64| {
        let mut args = Map::new();
        args.insert(
            "settings".into(),
            json!({"scope": scope, "enabled": false, "frequency": "daily"}),
        );
        args
    };
    let tool = all()
        .into_iter()
        .find(|t| t.name == "backup_schedule_set")
        .unwrap();
    let got = answer(core, &tool, schedule(h.ids.subscription)).await;
    assert_eq!(
        got,
        answer(core, &tool, schedule(missing().subscription)).await
    );
    assert!(got.starts_with("NotFound"), "{got}");
    let server = all()
        .into_iter()
        .find(|t| t.name == "server_status")
        .unwrap();
    let live = answer(core, &server, Map::new()).await;
    assert_eq!(h.leaks(&live), Vec::<String>::new(), "{live}");

    w.f.core.db.close().await;
    scratch.remove().await;
}
