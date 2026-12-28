//! The restore tests of every subscription at a glance (admins and staff): which sites'
//! backups are proven restorable, which failed, which were never tested. One row per active
//! subscription with a finished backup, worst first.
use super::super::plans::{self, Plan};
use super::status::{DrillStatus, Finding, drill_status, finding};
use super::{Actor, Core, CoreResult, access};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

/// What a subscription's restore tests say, worst first (the order of the list).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverviewState {
    /// The latest finished test failed.
    Failed,
    /// No test passed within [`super::status::STALE_AFTER_DAYS`] days, or none ever ran: the
    /// backups are not proven restorable.
    Untested,
    /// The latest finished test passed and is recent enough.
    Ok,
}

impl OverviewState {
    pub fn as_str(self) -> &'static str {
        match self {
            OverviewState::Failed => "failed",
            OverviewState::Untested => "untested",
            OverviewState::Ok => "ok",
        }
    }
}

/// The attention rule ([`finding`]) extended to the subscriptions it does not flag yet: one
/// that was never tested counts as untested in the overview from its first backup on (the
/// attention item waits for 14 days), so only a recent passed test reads as `ok`.
pub fn overview_state(s: &DrillStatus, now: DateTime<Utc>) -> OverviewState {
    match finding(s, now) {
        Some(Finding::Failed) => OverviewState::Failed,
        Some(Finding::Untested { .. }) => OverviewState::Untested,
        None if s.last_status.is_none() => OverviewState::Untested,
        None => OverviewState::Ok,
    }
}

/// A backup plan that covers a subscription.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanRef {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrillOverview {
    pub subscription_id: i64,
    pub domain: String,
    /// `failed` | `untested` | `ok` (see [`OverviewState`]).
    pub state: OverviewState,
    /// The last finished test (`ok` | `failed`); `None` when none finished yet.
    pub last_status: Option<String>,
    pub last_finished_at: Option<DateTime<Utc>>,
    /// What the last test checked: `{databases: [{name, engine, tables, rows}], files, ...}`
    /// (the shape of a restore test's `checked`); `None` without a finished test.
    pub checked: Option<Value>,
    /// Why the last test failed.
    pub error: Option<String>,
    /// A test is running now.
    pub running: bool,
    /// The enabled backup plans that back the subscription up.
    pub plans: Vec<PlanRef>,
    /// The subscription has an enabled schedule of its own.
    pub own_schedule: bool,
}

/// The restore tests of every active subscription that has a finished backup: failed first, then
/// untested, then passed, each by domain. Admin and staff.
pub async fn drill_overview(core: &Core, actor: &Actor) -> CoreResult<Vec<DrillOverview>> {
    access::require_operator(actor)?;
    let active: Vec<(i64, String)> = sqlx::query_as(
        "SELECT id, COALESCE(name, domain) FROM subscriptions WHERE status = 'active' ORDER BY id",
    )
    .fetch_all(&core.db)
    .await?;
    let active = access::retain(core, actor, active, |(id, _)| Some(*id)).await?;
    let ids: Vec<i64> = active.iter().map(|(id, _)| *id).collect();
    let statuses: HashMap<i64, DrillStatus> = drill_status(core, Some(&ids))
        .await?
        .into_iter()
        .filter(|s| s.has_backups)
        .map(|s| (s.subscription_id, s))
        .collect();
    // What each subscription's latest finished test checked (the same pick as `drill_status`).
    let checked: HashMap<i64, Value> = sqlx::query_as::<_, (i64, Value)>(
        "SELECT DISTINCT ON (subscription_id) subscription_id, checked FROM backup_drills
         WHERE subscription_id = ANY($1) AND status IN ('ok', 'failed')
         ORDER BY subscription_id, id DESC",
    )
    .bind(&ids)
    .fetch_all(&core.db)
    .await?
    .into_iter()
    .collect();
    let own: Vec<i64> =
        sqlx::query_scalar("SELECT scope FROM backup_schedules WHERE enabled AND scope = ANY($1)")
            .bind(&ids)
            .fetch_all(&core.db)
            .await?;
    let enabled: Vec<Plan> = plans::list(core)
        .await?
        .into_iter()
        .filter(|p| p.enabled)
        .collect();
    let tested: Vec<(i64, String)> = active
        .into_iter()
        .filter(|(id, _)| statuses.contains_key(id))
        .collect();
    // The same rule that decides what a plan backs up (`plans::targets`).
    let mut covering: HashMap<i64, Vec<PlanRef>> = HashMap::new();
    for plan in &enabled {
        for t in plans::targets(plan, &tested) {
            covering
                .entry(t.subscription_id)
                .or_default()
                .push(PlanRef {
                    id: plan.id,
                    name: plan.name.clone(),
                });
        }
    }
    let now = Utc::now();
    let mut out: Vec<DrillOverview> = tested
        .into_iter()
        .filter_map(|(id, domain)| {
            let s = statuses.get(&id)?;
            Some(DrillOverview {
                subscription_id: id,
                domain,
                state: overview_state(s, now),
                last_status: s.last_status.clone(),
                last_finished_at: s.last_finished_at,
                checked: s
                    .last_status
                    .is_some()
                    .then(|| checked.get(&id).cloned())
                    .flatten(),
                error: s.last_error.clone(),
                running: s.running,
                plans: covering.remove(&id).unwrap_or_default(),
                own_schedule: own.contains(&id),
            })
        })
        .collect();
    sort(&mut out);
    Ok(out)
}

/// Failed, then untested, then passed; the same state by domain.
fn sort(rows: &mut [DrillOverview]) {
    rows.sort_by(|a, b| {
        a.state
            .cmp(&b.state)
            .then_with(|| a.domain.to_lowercase().cmp(&b.domain.to_lowercase()))
            .then(a.subscription_id.cmp(&b.subscription_id))
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Actor;
    use serde_json::json;

    fn at(s: &str) -> DateTime<Utc> {
        s.parse().unwrap()
    }

    fn status(last: Option<&str>, finished: Option<&str>) -> DrillStatus {
        DrillStatus {
            subscription_id: 1,
            has_backups: true,
            backups_since: Some(at("2026-10-01T00:00:00Z")),
            last_status: last.map(String::from),
            last_finished_at: finished.map(at),
            last_backup_id: None,
            last_error: None,
            running: false,
        }
    }

    fn row(id: i64, domain: &str, state: OverviewState) -> DrillOverview {
        DrillOverview {
            subscription_id: id,
            domain: domain.into(),
            state,
            last_status: None,
            last_finished_at: None,
            checked: None,
            error: None,
            running: false,
            plans: Vec::new(),
            own_schedule: false,
        }
    }

    #[test]
    fn a_state_follows_the_attention_rule_and_counts_never_tested_as_untested() {
        let now = at("2026-11-05T00:00:00Z");
        let failed = status(Some("failed"), Some("2026-11-04T00:00:00Z"));
        assert_eq!(overview_state(&failed, now), OverviewState::Failed);
        let fresh = status(Some("ok"), Some("2026-11-01T00:00:00Z"));
        assert_eq!(overview_state(&fresh, now), OverviewState::Ok);
        // 14 days without a pass: the attention rule's limit.
        assert_eq!(
            overview_state(&fresh, at("2026-11-15T00:00:00Z")),
            OverviewState::Untested
        );
        // Never tested: not proven, even before the attention item appears (day 14).
        let never = status(None, None);
        let before_limit = at("2026-10-05T00:00:00Z");
        assert_eq!(finding(&never, before_limit), None);
        assert_eq!(
            overview_state(&never, before_limit),
            OverviewState::Untested
        );
        assert_eq!(
            overview_state(&never, at("2026-11-20T00:00:00Z")),
            OverviewState::Untested
        );
    }

    #[test]
    fn rows_are_failed_first_then_untested_then_passed_each_by_domain() {
        let mut rows = vec![
            row(1, "z-ok.test", OverviewState::Ok),
            row(2, "B-untested.test", OverviewState::Untested),
            row(3, "b-failed.test", OverviewState::Failed),
            row(4, "a-ok.test", OverviewState::Ok),
            row(5, "a-untested.test", OverviewState::Untested),
            row(6, "a-failed.test", OverviewState::Failed),
        ];
        sort(&mut rows);
        let order: Vec<i64> = rows.iter().map(|r| r.subscription_id).collect();
        assert_eq!(order, vec![6, 3, 5, 2, 4, 1]);
    }

    #[test]
    fn states_serialize_as_their_names() {
        assert_eq!(
            serde_json::to_value(OverviewState::Failed).unwrap(),
            "failed"
        );
        assert_eq!(OverviewState::Untested.as_str(), "untested");
        assert_eq!(OverviewState::Ok.as_str(), "ok");
    }

    /// With a database (`METRIAL_TEST_DATABASE_URL`, a throwaway one): customers are refused,
    /// staff see one row per active subscription with a finished backup, worst first, with the
    /// plans that cover it.
    #[tokio::test]
    async fn customers_are_refused_and_staff_see_the_rows_against_a_database() {
        let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
            return;
        };
        let db = sqlx::postgres::PgPoolOptions::new()
            .max_connections(2)
            .connect(&url)
            .await
            .unwrap();
        sqlx::migrate!().run(&db).await.unwrap();
        let core = Core::new(
            db,
            std::sync::Arc::new(crate::hosting::HostingConfig::dev()),
        );
        let tag = format!("{:x}", Utc::now().timestamp_micros());
        let plan: i64 = sqlx::query_scalar(
            "INSERT INTO plans (name, disk_mb, traffic_mb, max_domains, max_databases, max_mailboxes, php_version)
             VALUES ($1, 10, 1, 5, 5, 0, '8.3') RETURNING id",
        )
        .bind(format!("ovw-{tag}"))
        .fetch_one(&core.db)
        .await
        .unwrap();
        // a: passed recently, in a backup plan; b: never tested, own schedule, a test running;
        // c: failed; d: no backup; e: suspended; f: passed three weeks ago.
        let mut subs = Vec::new();
        for (name, status) in [
            ("a", "active"),
            ("b", "active"),
            ("c", "active"),
            ("d", "active"),
            ("e", "suspended"),
            ("f", "active"),
        ] {
            subs.push(
                sqlx::query_scalar::<_, i64>(
                    "WITH n AS (SELECT nextval(pg_get_serial_sequence('subscriptions', 'id')) AS id)
                     INSERT INTO subscriptions (id, customer_id, plan_id, domain, sys_user, status)
                     SELECT id, NULL, $1, $2, 'm' || id, $3 FROM n RETURNING id",
                )
                .bind(plan)
                .bind(format!("{name}-{tag}.ovw.test"))
                .bind(status)
                .fetch_one(&core.db)
                .await
                .unwrap(),
            );
        }
        let [a, b, c, d, e, f] = subs[..] else {
            unreachable!()
        };
        for id in [a, b, c, e, f] {
            sqlx::query(
                "INSERT INTO backups (subscription_id, domain, status) VALUES ($1, 'x', 'succeeded')",
            )
            .bind(id)
            .execute(&core.db)
            .await
            .unwrap();
        }
        let checked = json!({"databases": [{"name": "m1_a", "engine": "mariadb", "tables": 5, "rows": 682}], "files": 40});
        for (id, status, age_days, error) in [
            (a, "ok", 2, None),
            (c, "failed", 1, Some("boom")),
            (f, "ok", 21, None),
        ] {
            sqlx::query(
                "INSERT INTO backup_drills (subscription_id, status, finished_at, checked, error)
                 VALUES ($1, $2, now() - make_interval(days => $3), $4, $5)",
            )
            .bind(id)
            .bind(status)
            .bind(age_days)
            .bind(&checked)
            .bind(error)
            .execute(&core.db)
            .await
            .unwrap();
        }
        sqlx::query("INSERT INTO backup_drills (subscription_id, status) VALUES ($1, 'running')")
            .bind(b)
            .execute(&core.db)
            .await
            .unwrap();
        sqlx::query("INSERT INTO backup_schedules (scope, enabled) VALUES ($1, true)")
            .bind(b)
            .execute(&core.db)
            .await
            .unwrap();
        let plan_id: i64 = sqlx::query_scalar(
            "INSERT INTO backup_plans (name, frequency, subscriptions)
             VALUES ($1, 'daily', 'only') RETURNING id",
        )
        .bind(format!("Nightly {tag}"))
        .fetch_one(&core.db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO backup_plan_subscriptions (plan_id, subscription_id, listed) VALUES ($1, $2, true)",
        )
        .bind(plan_id)
        .bind(a)
        .execute(&core.db)
        .await
        .unwrap();

        let customer = Actor::Customer {
            id: 1,
            email: "x@ovw.test".into(),
            customer_id: 1,
            impersonator: None,
        };
        assert!(matches!(
            drill_overview(&core, &customer).await,
            Err(crate::core::CoreError::Forbidden(_))
        ));
        let staff = Actor::Staff {
            id: 2,
            email: "s@ovw.test".into(),
        };
        let rows: Vec<DrillOverview> = drill_overview(&core, &staff)
            .await
            .unwrap()
            .into_iter()
            .filter(|r| subs.contains(&r.subscription_id))
            .collect();
        let order: Vec<i64> = rows.iter().map(|r| r.subscription_id).collect();
        // Failed first, then the untested ones by domain (b, f), then the passed one; the
        // subscription without a backup and the suspended one are left out.
        assert_eq!(order, vec![c, b, f, a]);
        assert!(!order.contains(&d) && !order.contains(&e));
        let states: Vec<OverviewState> = rows.iter().map(|r| r.state).collect();
        assert_eq!(
            states,
            [
                OverviewState::Failed,
                OverviewState::Untested,
                OverviewState::Untested,
                OverviewState::Ok
            ]
        );
        let (rc, rb, rf, ra) = (&rows[0], &rows[1], &rows[2], &rows[3]);
        assert_eq!(rc.error.as_deref(), Some("boom"));
        assert_eq!(rc.last_status.as_deref(), Some("failed"));
        assert!(rc.plans.is_empty() && !rc.own_schedule);
        // A running test does not count as a result.
        assert!(rb.running && rb.last_status.is_none() && rb.checked.is_none());
        assert!(rb.own_schedule && rb.plans.is_empty());
        assert_eq!(rf.last_status.as_deref(), Some("ok"));
        assert_eq!(ra.checked.as_ref().unwrap()["databases"][0]["rows"], 682);
        assert_eq!(
            ra.plans,
            vec![PlanRef {
                id: plan_id,
                name: format!("Nightly {tag}")
            }]
        );
        // A disabled plan covers nothing.
        sqlx::query("UPDATE backup_plans SET enabled = false WHERE id = $1")
            .bind(plan_id)
            .execute(&core.db)
            .await
            .unwrap();
        let again = drill_overview(&core, &staff).await.unwrap();
        let ra = again.iter().find(|r| r.subscription_id == a).unwrap();
        assert!(ra.plans.is_empty());

        sqlx::query("DELETE FROM backup_plans WHERE id = $1")
            .bind(plan_id)
            .execute(&core.db)
            .await
            .unwrap();
        sqlx::query("DELETE FROM backup_schedules WHERE scope = $1")
            .bind(b)
            .execute(&core.db)
            .await
            .unwrap();
        sqlx::query("DELETE FROM backups WHERE subscription_id = ANY($1)")
            .bind(&subs)
            .execute(&core.db)
            .await
            .unwrap();
        sqlx::query("DELETE FROM subscriptions WHERE id = ANY($1)")
            .bind(&subs)
            .execute(&core.db)
            .await
            .unwrap();
        sqlx::query("DELETE FROM plans WHERE id = $1")
            .bind(plan)
            .execute(&core.db)
            .await
            .unwrap();
    }
}
