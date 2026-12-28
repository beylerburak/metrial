//! The MCP side of `auth/trusted_tests.rs`, generated from the tool list: every tool staff may
//! call that names a record of a `trusted` subscription is refused unless it only shows status,
//! and no status tool shows a planted secret.

use serde_json::{Map, Value, json};

use super::policy::{Arg, STATUS_TOOLS, staff_allowed, staff_rule};
use super::{Kind, all, call};
use crate::auth::matrix_tests::{Ids, fixture};
use crate::auth::trusted_tests::plant_and_trust;
use crate::core::{Actor, CoreError, access};

/// Staff writes that name no record: they cannot reach a trusted subscription (customers, a new
/// subscription), skip trusted ones in core (`ssl_renew`), or name it inside an object that
/// core checks (`backup_schedule_set`, called below). A new tool fails the test until decided.
pub(crate) const NO_RECORD_WRITES: &[&str] = &[
    "backup_schedule_set",
    "customer_create",
    "customer_update",
    "ssl_renew",
    "project_create",
];

/// Status tools that carry secrets: they must answer, or the leak check checks nothing.
const SECRET_TOOLS: &[&str] = &[
    "app_list",
    "app_show",
    "backup_list",
    "cron_list",
    "cron_show",
    "deployment_show",
    "git_list",
    "git_show",
    "stack_list",
    "stack_show",
];

pub(super) fn value(arg: Arg, ids: &Ids, domain: &str) -> Value {
    match arg {
        Arg::Project => json!(ids.subscription),
        Arg::Domain => json!(ids.domain),
        Arg::Database => json!(ids.database),
        Arg::CronJob => json!(ids.cron),
        Arg::Deployment => json!(ids.deployment),
        Arg::Backup => json!(ids.backup),
        Arg::Mailbox => json!(ids.mailbox),
        Arg::MailAlias => json!(ids.alias),
        Arg::Stack => json!(ids.stack),
        Arg::BackupDestination => json!(ids.destination),
        Arg::Monitor => json!(ids.monitor),
        Arg::NewAddress => json!(format!("new@{domain}")),
    }
}

#[tokio::test]
async fn staff_tools_only_show_status_of_a_trusted_subscription() {
    let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
        return;
    };
    let f = fixture(&url).await;
    let secret = plant_and_trust(&f).await;
    let domain = format!("p{}.matrix.test", f.tag);
    let staff = Actor::StaffToken {
        token: "ops".into(),
        user_id: 1,
    };
    let refusal = || CoreError::Forbidden(access::TRUSTED_ADMIN_ONLY.into());
    let (mut denied, mut answered) = (0, Vec::new());
    for tool in all().into_iter().filter(|t| staff_allowed(t.name)) {
        let rule = staff_rule(tool.name).unwrap();
        if rule.is_empty() && tool.kind != Kind::Read {
            assert!(
                NO_RECORD_WRITES.contains(&tool.name),
                "{}: a staff write naming no record; make core refuse trusted projects it \
                 could reach, then list it here",
                tool.name
            );
            continue;
        }
        let status = STATUS_TOOLS.contains(&tool.name);
        // Each record argument on its own, then all of them: none lets the call through.
        let mut calls: Vec<Vec<(&str, Arg)>> = rule.iter().map(|a| vec![*a]).collect();
        calls.push(rule.to_vec());
        for named in calls {
            let mut args: Map<String, Value> = named
                .iter()
                .map(|(name, arg)| (name.to_string(), value(*arg, &f.platform, &domain)))
                .collect();
            if tool.kind == Kind::Destructive {
                args.insert("confirm".into(), json!(true));
            }
            let result = call(&f.core, &staff, tool.name, Value::Object(args))
                .await
                .unwrap();
            if let Ok(v) = &result {
                assert!(!v.to_string().contains(&secret), "{}: {v}", tool.name);
                answered.push(tool.name);
            }
            if status {
                assert_ne!(result.err(), Some(refusal()), "{}", tool.name);
            } else if !named.is_empty() {
                assert_eq!(result.err(), Some(refusal()), "{}", tool.name);
                denied += 1;
            } else {
                // Reads naming no record (dashboards, searches).
                assert_eq!(tool.kind, Kind::Read, "{}", tool.name);
            }
        }
    }
    assert!(denied > 80, "only {denied} refusals checked");
    for name in SECRET_TOOLS {
        assert!(answered.contains(name), "{name} did not answer");
    }
    let settings = json!({"settings": {"scope": f.platform.subscription, "enabled": false,
        "frequency": "daily"}});
    let result = call(&f.core, &staff, "backup_schedule_set", settings).await;
    assert_eq!(result.unwrap().err(), Some(refusal()));
}
