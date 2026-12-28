//! A subscription's own limits. Each one overrides its plan's value; without a plan (the
//! platform owner's own project) an unset limit is unlimited. Everything that enforces a limit
//! reads the database view `effective_limits` (docs/hosting-model.md, "Projects and limits").

use serde::{Deserialize, Serialize};
use sqlx::PgConnection;

use super::{ProjectDetail, get, lock_row};
use crate::core::{Actor, Core, CoreError, CoreResult, actions::Entry, some};

/// The stored values: `None` = the plan's, else unlimited; `0` = unlimited.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize, sqlx::FromRow)]
pub struct OwnLimits {
    pub disk_mb: Option<i32>,
    pub cpu_percent: Option<i32>,
    pub memory_mb: Option<i32>,
    pub tasks_max: Option<i32>,
}

/// Limits to change; absent fields stay, `null` drops the own value.
#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LimitChanges {
    #[serde(default, deserialize_with = "some")]
    pub disk_mb: Option<Option<i32>>,
    #[serde(default, deserialize_with = "some")]
    pub cpu_percent: Option<Option<i32>>,
    #[serde(default, deserialize_with = "some")]
    pub memory_mb: Option<Option<i32>>,
    #[serde(default, deserialize_with = "some")]
    pub tasks_max: Option<Option<i32>>,
}

impl From<OwnLimits> for LimitChanges {
    /// Every field, so the stored values become exactly `own`.
    fn from(own: OwnLimits) -> Self {
        Self {
            disk_mb: Some(own.disk_mb),
            cpu_percent: Some(own.cpu_percent),
            memory_mb: Some(own.memory_mb),
            tasks_max: Some(own.tasks_max),
        }
    }
}

impl LimitChanges {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// `current` with the changes applied; `Invalid` for a value below zero.
    fn apply(&self, current: OwnLimits) -> CoreResult<OwnLimits> {
        let next = OwnLimits {
            disk_mb: self.disk_mb.unwrap_or(current.disk_mb),
            cpu_percent: self.cpu_percent.unwrap_or(current.cpu_percent),
            memory_mb: self.memory_mb.unwrap_or(current.memory_mb),
            tasks_max: self.tasks_max.unwrap_or(current.tasks_max),
        };
        for (name, value) in [
            ("disk_mb", next.disk_mb),
            ("cpu_percent", next.cpu_percent),
            ("memory_mb", next.memory_mb),
            ("tasks_max", next.tasks_max),
        ] {
            if value.is_some_and(|v| v < 0) {
                return Err(CoreError::invalid(format!(
                    "{name} must be 0 (unlimited) or more"
                )));
            }
        }
        Ok(next)
    }
}

pub(super) async fn own(conn: &mut PgConnection, id: i64) -> CoreResult<OwnLimits> {
    Ok(sqlx::query_as(
        "SELECT disk_mb, cpu_percent, memory_mb, tasks_max
         FROM subscription_limits WHERE subscription_id = $1",
    )
    .bind(id)
    .fetch_optional(conn)
    .await?
    .unwrap_or_default())
}

/// The PHP version of a subscription without a plan (`subscription_php` still overrides it).
pub(super) async fn set_base_php(
    conn: &mut PgConnection,
    id: i64,
    version: &str,
) -> CoreResult<()> {
    sqlx::query(
        "INSERT INTO subscription_limits (subscription_id, php_version) VALUES ($1, $2)
         ON CONFLICT (subscription_id) DO UPDATE SET php_version = $2, updated_at = now()",
    )
    .bind(id)
    .bind(version)
    .execute(conn)
    .await?;
    Ok(())
}

/// Changes a subscription's own limits and applies them to what runs. Admins and staff (who can
/// move it to another plan too). Logged as `subscription.limits`.
pub async fn set_limits(
    core: &Core,
    actor: &Actor,
    id: i64,
    changes: LimitChanges,
) -> CoreResult<ProjectDetail> {
    crate::core::access::require_operator(actor)?;
    crate::core::access::subscription(core, actor, id).await?;
    let mut log = Entry::new("subscription.limits").subscription(id);
    let result = apply(core, &mut log, id, changes).await;
    log.finish(core, actor, result).await
}

async fn apply(
    core: &Core,
    log: &mut Entry,
    id: i64,
    changes: LimitChanges,
) -> CoreResult<ProjectDetail> {
    if changes.is_empty() {
        return Err(CoreError::invalid("nothing to change"));
    }
    let mut tx = core.db.begin().await?;
    log.label(lock_row(&mut tx, id).await?);
    let before = own(&mut tx, id).await?;
    let after = changes.apply(before)?;
    if after != before {
        log.detail("from", before);
        log.detail("to", after);
        sqlx::query(
            "INSERT INTO subscription_limits
                 (subscription_id, disk_mb, cpu_percent, memory_mb, tasks_max)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (subscription_id) DO UPDATE
             SET disk_mb = $2, cpu_percent = $3, memory_mb = $4, tasks_max = $5,
                 updated_at = now()",
        )
        .bind(id)
        .bind(after.disk_mb)
        .bind(after.cpu_percent)
        .bind(after.memory_mb)
        .bind(after.tasks_max)
        .execute(&mut *tx)
        .await?;
        crate::core::slice::refresh_subscription_in(core, &mut tx, id).await?;
        if after.disk_mb != before.disk_mb {
            // An unlimited mailbox's effective quota is the disk limit.
            crate::core::mail::sync(core, &mut tx, id).await?;
        }
    }
    tx.commit().await?;
    get(core, id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_tell_absent_from_null() {
        let c: LimitChanges =
            serde_json::from_str(r#"{"memory_mb": 512, "disk_mb": null}"#).unwrap();
        let own = c
            .apply(OwnLimits {
                disk_mb: Some(10),
                cpu_percent: Some(50),
                ..OwnLimits::default()
            })
            .unwrap();
        assert_eq!(own.memory_mb, Some(512));
        assert_eq!(own.disk_mb, None, "null follows the plan again");
        assert_eq!(own.cpu_percent, Some(50), "absent stays");
        assert!(serde_json::from_str::<LimitChanges>(r#"{"max_domains": 1}"#).is_err());
        assert!(LimitChanges::default().is_empty());
        assert!(!LimitChanges::from(OwnLimits::default()).is_empty());
        let negative: LimitChanges = serde_json::from_str(r#"{"cpu_percent": -1}"#).unwrap();
        assert!(negative.apply(OwnLimits::default()).is_err());
    }

    /// With a database (`METRIAL_TEST_DATABASE_URL`, a throwaway one): a project without a plan,
    /// own limits over a plan, moving on and off a plan, and the rule for customers.
    #[tokio::test]
    async fn projects_and_own_limits_against_a_database() {
        use crate::core::{customers, plans, projects};
        let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
            return;
        };
        let db = sqlx::PgPool::connect(&url).await.unwrap();
        sqlx::migrate!().run(&db).await.unwrap();
        let temp = tempfile::tempdir().unwrap();
        let mut cfg = crate::hosting::HostingConfig::dev();
        cfg.vhosts_root = temp.path().join("vhosts");
        cfg.nginx_sites = temp.path().join("nginx/sites");
        cfg.tls_dir = temp.path().join("tls");
        cfg.php_pool_dir = temp.path().join("php").display().to_string();
        let mut core = Core::new(db.clone(), std::sync::Arc::new(cfg));
        let mut systemd = crate::hosting::systemd::SystemdConfig::dev();
        systemd.unit_dir = temp.path().join("units");
        systemd.env_dir = temp.path().join("env");
        core.systemd = std::sync::Arc::new(systemd);
        let tag = format!("{:x}", chrono::Utc::now().timestamp_micros());
        let actor = Actor::Cli;
        let new = |domain: String, customer_id, plan_id| projects::NewProject {
            admin_only: None,
            customer_id,
            plan_id,
            name: None,
            domain,
            php_enabled: Some(false),
            starts_at: None,
            ends_at: None,
            features: None,
        };
        let customer = customers::create(
            &core,
            &actor,
            customers::NewCustomer {
                name: "Limits".into(),
                email: format!("limits-{tag}@example.test"),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let mut basic = plans::NewPlan::named(format!("Limits {tag}"));
        basic.php_version = "8.2".into();
        let plan = plans::create(&core, &actor, basic).await.unwrap();

        // A project needs no plan: unlimited, listed, with a fixed PHP version.
        let p = projects::create(&core, &actor, new(format!("p-{tag}.test"), None, None))
            .await
            .unwrap();
        assert_eq!((p.plan_id, p.plan_name.as_deref()), (None, None));
        let d = get(&core, p.id).await.unwrap();
        assert_eq!(
            (d.plan.disk_mb, d.plan.memory_mb, d.plan.max_domains),
            (0, 0, 0)
        );
        let php = d.php_version.clone();
        assert!(
            projects::list(&core)
                .await
                .unwrap()
                .iter()
                .any(|s| s.id == p.id)
        );

        // A customer's subscription does; neither create nor update gets around it.
        assert!(
            projects::create(
                &core,
                &actor,
                new(format!("c-{tag}.test"), Some(customer.id), None)
            )
            .await
            .is_err()
        );
        let change = |plan_id, customer_id| projects::ProjectChanges {
            plan_id,
            customer_id,
            ..Default::default()
        };
        assert!(
            projects::update(&core, &actor, p.id, change(None, Some(Some(customer.id))))
                .await
                .is_err()
        );

        // Own limits apply; the rest stays unlimited.
        let set = |json: &str| serde_json::from_str::<LimitChanges>(json).unwrap();
        let d = set_limits(&core, &actor, p.id, set(r#"{"memory_mb": 512}"#))
            .await
            .unwrap();
        assert_eq!((d.plan.memory_mb, d.plan.cpu_percent), (512, 0));

        // Never chosen: every feature shows. Chosen: those and the ones in use.
        use projects::features::set_features;
        let shown = |d: &projects::ProjectDetail| -> Vec<&'static str> {
            d.features
                .iter()
                .filter(|f| f.shown)
                .map(|f| f.key)
                .collect()
        };
        assert_eq!(shown(&d).len(), 6);
        let list = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let d = set_features(&core, &actor, p.id, list(&["mail"]))
            .await
            .unwrap();
        assert_eq!(shown(&d), ["mail"]);
        sqlx::query("INSERT INTO cron_jobs (subscription_id, schedule, command) VALUES ($1, '@daily', 'true')")
            .bind(p.id)
            .execute(&db)
            .await
            .unwrap();
        let d = set_features(&core, &actor, p.id, vec![]).await.unwrap();
        assert_eq!(shown(&d), ["cron"], "in use always shows");
        assert!(
            set_features(&core, &actor, p.id, list(&["ftp"]))
                .await
                .is_err()
        );

        // Given to a customer with a plan: the plan fills in, the own value stays.
        projects::update(
            &core,
            &actor,
            p.id,
            change(Some(Some(plan.id)), Some(Some(customer.id))),
        )
        .await
        .unwrap();
        let d = get(&core, p.id).await.unwrap();
        assert_eq!((d.plan.memory_mb, d.plan.cpu_percent), (512, 100));
        assert_eq!(d.php_version, "8.2", "follows the plan's PHP version");
        assert_eq!(shown(&d).len(), 6, "a customer's shows every feature");
        assert!(
            set_features(&core, &actor, p.id, vec![]).await.is_err(),
            "nothing to choose on a customer's"
        );
        let d = set_limits(&core, &actor, p.id, set(r#"{"memory_mb": null}"#))
            .await
            .unwrap();
        assert_eq!(d.plan.memory_mb, 1024, "null follows the plan again");
        assert!(
            projects::update(&core, &actor, p.id, change(Some(None), None))
                .await
                .is_err(),
            "a customer's stays on a plan"
        );

        // Back to the owner and off the plan: the PHP version the site runs does not move.
        projects::update(&core, &actor, p.id, change(Some(None), Some(None)))
            .await
            .unwrap();
        let d = get(&core, p.id).await.unwrap();
        assert_eq!((d.plan.memory_mb, d.plan.cpu_percent), (0, 0));
        assert_eq!(d.php_version, "8.2");
        assert_eq!(shown(&d), ["cron"], "the choice comes back");
        assert_ne!(php, "", "a project always has a PHP version");

        let customer_actor = Actor::CustomerToken {
            token: "t".into(),
            customer_id: customer.id,
        };
        assert!(
            set_limits(&core, &customer_actor, p.id, set(r#"{"memory_mb": 0}"#))
                .await
                .is_err(),
            "customers never change limits"
        );

        sqlx::query("DELETE FROM subscriptions WHERE id = $1")
            .bind(p.id)
            .execute(&db)
            .await
            .unwrap();
        customers::remove(&core, &actor, customer.id).await.unwrap();
        plans::remove(&core, &actor, plan.id).await.unwrap();
    }
}
