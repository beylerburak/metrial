//! Hosting plans: limits and PHP version a subscription is opened with.
//!
//! Every numeric limit of a plan uses `0 = unlimited` (disk, traffic, domains, databases,
//! mailboxes, CPU, memory, processes, backup count and size). There is no "none allowed"
//! value: features are turned off elsewhere (mail per domain, `shell_access = none`).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::{Actor, Core, CoreError, CoreResult, actions::Entry, as_id, blocking};
use crate::core::{php::stored_settings, subscriptions::switch_php};
use crate::{
    hosting::{container::tier::Tier, php::installed_versions, valid_php_version},
    privsep::Host,
};

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Plan {
    pub id: i64,
    pub name: String,
    pub disk_mb: i32,
    pub traffic_mb: i32,
    pub max_domains: i32,
    pub max_databases: i32,
    pub max_mailboxes: i32,
    pub php_version: String,
    pub created_at: DateTime<Utc>,
    /// Slice limits of each subscription (cron jobs, apps); 0 = unlimited.
    pub cpu_percent: i32,
    pub memory_mb: i32,
    pub tasks_max: i32,
    #[serde(default = "default_shell")]
    pub shell_access: String,
    /// Max local backups of a subscription; 0 = unlimited.
    pub backup_max_count: i32,
    /// Max total size of local backups in MB; 0 = unlimited.
    pub backup_max_mb: i32,
    /// Container capability tier of the plan's subscriptions: `standard` or `extended`.
    pub container_tier: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewPlan {
    pub name: String,
    pub disk_mb: i32,
    pub traffic_mb: i32,
    pub max_domains: i32,
    pub max_databases: i32,
    pub max_mailboxes: i32,
    pub php_version: String,
    /// CPU share in percent of one core (default 100; 0 = unlimited).
    #[serde(default = "default_cpu")]
    pub cpu_percent: i32,
    /// Memory ceiling in MB (default 1024; 0 = unlimited).
    #[serde(default = "default_memory")]
    pub memory_mb: i32,
    /// Max processes/threads (default 512; 0 = unlimited).
    #[serde(default = "default_tasks")]
    pub tasks_max: i32,
    #[serde(default = "default_shell")]
    pub shell_access: String,
    /// Max local backups per subscription (0 = unlimited).
    #[serde(default)]
    pub backup_max_count: i32,
    /// Max total MB of local backups per subscription (0 = unlimited).
    #[serde(default)]
    pub backup_max_mb: i32,
    /// `standard` (default) or `extended` (devices, nested sandboxes; docs/container-tiers.md).
    #[serde(default = "default_tier")]
    pub container_tier: String,
}

fn default_tier() -> String {
    "standard".into()
}

fn default_shell() -> String {
    "sftp".into()
}

fn default_cpu() -> i32 {
    100
}

fn default_memory() -> i32 {
    1024
}

fn default_tasks() -> i32 {
    512
}

impl NewPlan {
    /// A plan with the defaults the CLI and MCP use for limits that are not given.
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            disk_mb: 10240,
            traffic_mb: 102400,
            max_domains: 10,
            max_databases: 10,
            max_mailboxes: 50,
            // Empty = the newest PHP installed on the server (see `resolve_php_version`).
            php_version: String::new(),
            cpu_percent: default_cpu(),
            memory_mb: default_memory(),
            tasks_max: default_tasks(),
            shell_access: default_shell(),
            backup_max_count: 0,
            backup_max_mb: 0,
            container_tier: default_tier(),
        }
    }

    /// The current values of `plan`, as the base for a partial change (CLI, MCP).
    pub fn from_plan(plan: &Plan) -> Self {
        Self {
            name: plan.name.clone(),
            disk_mb: plan.disk_mb,
            traffic_mb: plan.traffic_mb,
            max_domains: plan.max_domains,
            max_databases: plan.max_databases,
            max_mailboxes: plan.max_mailboxes,
            php_version: plan.php_version.clone(),
            cpu_percent: plan.cpu_percent,
            memory_mb: plan.memory_mb,
            tasks_max: plan.tasks_max,
            shell_access: plan.shell_access.clone(),
            backup_max_count: plan.backup_max_count,
            backup_max_mb: plan.backup_max_mb,
            container_tier: plan.container_tier.clone(),
        }
    }
}

/// A partial change for adapters that take single fields (CLI flags, MCP arguments).
#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
pub struct PlanChanges {
    pub name: Option<String>,
    pub php_version: Option<String>,
    pub disk_mb: Option<i32>,
    pub traffic_mb: Option<i32>,
    pub max_domains: Option<i32>,
    pub max_databases: Option<i32>,
    pub max_mailboxes: Option<i32>,
    pub cpu_percent: Option<i32>,
    pub memory_mb: Option<i32>,
    pub tasks_max: Option<i32>,
    pub shell_access: Option<String>,
    pub backup_max_count: Option<i32>,
    pub backup_max_mb: Option<i32>,
    pub container_tier: Option<String>,
}

impl PlanChanges {
    /// `base` with every given field replaced.
    pub fn apply(self, base: NewPlan) -> NewPlan {
        NewPlan {
            name: self.name.unwrap_or(base.name),
            php_version: self.php_version.unwrap_or(base.php_version),
            disk_mb: self.disk_mb.unwrap_or(base.disk_mb),
            traffic_mb: self.traffic_mb.unwrap_or(base.traffic_mb),
            max_domains: self.max_domains.unwrap_or(base.max_domains),
            max_databases: self.max_databases.unwrap_or(base.max_databases),
            max_mailboxes: self.max_mailboxes.unwrap_or(base.max_mailboxes),
            cpu_percent: self.cpu_percent.unwrap_or(base.cpu_percent),
            memory_mb: self.memory_mb.unwrap_or(base.memory_mb),
            tasks_max: self.tasks_max.unwrap_or(base.tasks_max),
            shell_access: self.shell_access.unwrap_or(base.shell_access),
            backup_max_count: self.backup_max_count.unwrap_or(base.backup_max_count),
            backup_max_mb: self.backup_max_mb.unwrap_or(base.backup_max_mb),
            container_tier: self.container_tier.unwrap_or(base.container_tier),
        }
    }
}

/// Whether a plan limit (`0` = unlimited) leaves room for one more item when `used` exist.
pub(crate) fn has_room(limit: i32, used: i64) -> bool {
    limit <= 0 || used < i64::from(limit)
}

/// Whether a plan limit (`0` = unlimited) covers `needed` items.
pub(crate) fn covers(limit: i32, needed: usize) -> bool {
    limit <= 0 || needed <= limit as usize
}

/// The conflict for a full count limit: `the plan allows <limit> <what>`.
pub(crate) fn check_room(limit: i32, used: i64, what: &str) -> CoreResult<()> {
    if has_room(limit, used) {
        Ok(())
    } else {
        Err(CoreError::conflict(format!(
            "the plan allows {limit} {what}"
        )))
    }
}

pub async fn list(core: &Core) -> CoreResult<Vec<Plan>> {
    Ok(sqlx::query_as::<_, Plan>("SELECT * FROM plans ORDER BY id")
        .fetch_all(&core.db)
        .await?)
}

/// A plan by id or exact name.
pub async fn find(core: &Core, key: &str) -> CoreResult<Plan> {
    let row = match as_id(key) {
        Some(id) => sqlx::query_as::<_, Plan>("SELECT * FROM plans WHERE id = $1").bind(id),
        None => sqlx::query_as::<_, Plan>("SELECT * FROM plans WHERE name = $1").bind(key.trim()),
    }
    .fetch_optional(&core.db)
    .await?;
    row.ok_or_else(|| CoreError::not_found("plan"))
}

/// The plan with exactly this name ([`find`] reads a number as an id).
pub(crate) async fn find_by_name(core: &Core, name: &str) -> CoreResult<Option<Plan>> {
    Ok(sqlx::query_as("SELECT * FROM plans WHERE name = $1")
        .bind(name.trim())
        .fetch_optional(&core.db)
        .await?)
}

pub async fn create(core: &Core, actor: &Actor, input: NewPlan) -> CoreResult<Plan> {
    crate::core::access::require_admin(actor)?;
    let mut log = Entry::new("plan.create");
    log.label(input.name.trim());
    log.detail("php_version", input.php_version.trim());
    let result = insert(core, input).await;
    if let Ok(plan) = &result {
        log.set_target("plan", plan.id);
    }
    log.finish(core, actor, result).await
}

/// PHP version used when a plan is created without one and the server has none to offer.
const FALLBACK_PHP: &str = "8.3";

/// An empty version means "the server's newest installed PHP" (a plan must not point at a
/// version the server does not have: provisioning would fail on `php<version>-fpm`).
fn resolve_php_version(installed: &[String], requested: &str) -> String {
    let requested = requested.trim();
    if !requested.is_empty() {
        return requested.to_string();
    }
    installed
        .last()
        .cloned()
        .unwrap_or_else(|| FALLBACK_PHP.to_string())
}

/// The PHP version of a project opened without a plan: the newest installed one.
pub(crate) fn newest_php(core: &Core) -> CoreResult<String> {
    let version = resolve_php_version(&installed_versions(&core.hosting), "");
    valid_php_version(&version)
        .then_some(version)
        .ok_or_else(|| CoreError::invalid("no usable PHP version on this server"))
}

/// On a server with known PHP versions, a plan may only use an installed one. Without a list
/// (development) any valid version is accepted.
fn check_php_installed(installed: &[String], version: &str) -> CoreResult<()> {
    if installed.is_empty() || installed.iter().any(|v| v == version) {
        return Ok(());
    }
    Err(CoreError::invalid(format!(
        "PHP {version} is not installed on this server (installed: {})",
        installed.join(", ")
    )))
}

async fn insert(core: &Core, mut p: NewPlan) -> CoreResult<Plan> {
    let installed = installed_versions(&core.hosting);
    p.php_version = resolve_php_version(&installed, &p.php_version);
    check_php_installed(&installed, p.php_version.trim())?;
    let p = validate(p)?;
    Ok(sqlx::query_as::<_, Plan>(
        "INSERT INTO plans (name, disk_mb, traffic_mb, max_domains, max_databases, max_mailboxes,
                            php_version, cpu_percent, memory_mb, tasks_max, shell_access,
                            backup_max_count, backup_max_mb, container_tier)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14) RETURNING *",
    )
    .bind(&p.name)
    .bind(p.disk_mb)
    .bind(p.traffic_mb)
    .bind(p.max_domains)
    .bind(p.max_databases)
    .bind(p.max_mailboxes)
    .bind(&p.php_version)
    .bind(p.cpu_percent)
    .bind(p.memory_mb)
    .bind(p.tasks_max)
    .bind(&p.shell_access)
    .bind(p.backup_max_count)
    .bind(p.backup_max_mb)
    .bind(&p.container_tier)
    .fetch_one(&core.db)
    .await?)
}

/// Changes a plan. When the PHP version changes, every live subscription on the plan with
/// PHP on moves to the new version right away; if one fails, those already moved go back and
/// nothing is saved.
pub async fn update(core: &Core, actor: &Actor, id: i64, input: NewPlan) -> CoreResult<Plan> {
    crate::core::access::require_admin(actor)?;
    let mut log = Entry::new("plan.update");
    log.set_target("plan", id);
    log.label(input.name.trim());
    log.detail("php_version", input.php_version.trim());
    log.detail("cpu_percent", input.cpu_percent);
    log.detail("memory_mb", input.memory_mb);
    log.detail("tasks_max", input.tasks_max);
    log.detail("container_tier", input.container_tier.trim());
    let result = change(core, id, input).await;
    log.finish(core, actor, result).await
}

#[derive(sqlx::FromRow)]
struct LiveSite {
    id: i64,
    domain: String,
    sys_user: String,
    settings: Option<serde_json::Value>,
}

async fn change(core: &Core, id: i64, p: NewPlan) -> CoreResult<Plan> {
    let p = validate(p)?;
    let mut tx = core.db.begin().await?;
    let (old_version, old_tier, old_disk): (String, String, i32) = sqlx::query_as(
        "SELECT php_version, container_tier, disk_mb FROM plans WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| CoreError::not_found("plan"))?;
    if p.container_tier != old_tier {
        // Subscriptions without their own tier follow the plan: none may lose what it runs.
        let subs: Vec<i64> = sqlx::query_scalar(
            "SELECT id FROM subscriptions WHERE plan_id = $1 AND container_tier IS NULL ORDER BY id",
        )
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        let tier = Tier::parse(&p.container_tier).unwrap_or_default();
        for sub in subs {
            super::tiers::refuse_below(core, &mut tx, sub, tier).await?;
        }
    }
    if p.php_version != old_version {
        check_php_installed(&installed_versions(&core.hosting), &p.php_version)?;
    }
    let plan = sqlx::query_as::<_, Plan>(
        "UPDATE plans SET name = $2, disk_mb = $3, traffic_mb = $4, max_domains = $5,
                          max_databases = $6, max_mailboxes = $7, php_version = $8,
                          cpu_percent = $9, memory_mb = $10, tasks_max = $11, shell_access = $12,
                          backup_max_count = $13, backup_max_mb = $14, container_tier = $15
         WHERE id = $1 RETURNING *",
    )
    .bind(id)
    .bind(&p.name)
    .bind(p.disk_mb)
    .bind(p.traffic_mb)
    .bind(p.max_domains)
    .bind(p.max_databases)
    .bind(p.max_mailboxes)
    .bind(&p.php_version)
    .bind(p.cpu_percent)
    .bind(p.memory_mb)
    .bind(p.tasks_max)
    .bind(&p.shell_access)
    .bind(p.backup_max_count)
    .bind(p.backup_max_mb)
    .bind(&p.container_tier)
    .fetch_one(&mut *tx)
    .await?;
    if old_version != plan.php_version {
        // Lock the affected rows so no suspend/resume interleaves with the switch.
        // Subscriptions with their own PHP version keep it.
        let mut sites = sqlx::query_as::<_, LiveSite>(
            "SELECT s.id, s.domain, s.sys_user, sp.settings FROM subscriptions s
             LEFT JOIN subscription_php sp ON sp.subscription_id = s.id
             WHERE s.plan_id = $1 AND s.status = 'active' AND s.php_enabled
               AND sp.version IS NULL
             ORDER BY s.id FOR UPDATE OF s",
        )
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        // The pools are rendered with the resolved envelope sender of PHP mail().
        for s in &mut sites {
            let effective = crate::core::php::effective_settings(
                &mut tx,
                s.id,
                stored_settings(s.settings.clone()),
            )
            .await?;
            s.settings = serde_json::to_value(effective).ok();
        }
        let host = core.host();
        let new_version = plan.php_version.clone();
        let ids: Vec<i64> = sites.iter().map(|s| s.id).collect();
        blocking("php version change failed", move || {
            switch_all(&host, &sites, &old_version, &new_version)
        })
        .await?;
        // The switch repointed the main vhosts without TLS or runtimes: render them again.
        for sub in ids {
            super::domains::sync(core, &mut tx, sub, "active").await?;
        }
    }
    super::slice::refresh_plan_in(core, &mut tx, id).await?;
    let ids: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM subscriptions WHERE plan_id = $1 ORDER BY id")
            .bind(id)
            .fetch_all(&mut *tx)
            .await?;
    for sub in ids {
        super::shell_access::sync(core, &mut tx, sub).await?;
        if plan.disk_mb != old_disk {
            // An unlimited mailbox's effective Dovecot quota is the plan's disk.
            super::mail::sync(core, &mut tx, sub).await?;
        }
    }
    tx.commit().await?;
    Ok(plan)
}

/// Moves every site to `new`; on a failure the sites already moved go back to `old`.
fn switch_all(host: &Host, sites: &[LiveSite], old: &str, new: &str) -> std::io::Result<()> {
    let switch = |s: &LiveSite, from: &str, to: &str| {
        let settings = stored_settings(s.settings.clone());
        switch_php(host, &s.domain, &s.sys_user, from, to, &settings)
    };
    for (i, site) in sites.iter().enumerate() {
        if let Err(e) = switch(site, old, new) {
            for done in &sites[..i] {
                let _ = switch(done, new, old);
            }
            return Err(std::io::Error::new(
                e.kind(),
                format!("{}: {e}", site.domain),
            ));
        }
    }
    Ok(())
}

/// Deletes a plan. `Conflict` while subscriptions use it.
pub async fn remove(core: &Core, actor: &Actor, id: i64) -> CoreResult<Plan> {
    crate::core::access::require_admin(actor)?;
    let mut log = Entry::new("plan.remove");
    log.set_target("plan", id);
    let result = delete(core, id).await;
    if let Ok(plan) = &result {
        log.label(&plan.name);
    }
    log.finish(core, actor, result).await
}

async fn delete(core: &Core, id: i64) -> CoreResult<Plan> {
    let mut tx = core.db.begin().await?;
    let found = sqlx::query("SELECT 1 FROM plans WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
    if found.is_none() {
        return Err(CoreError::not_found("plan"));
    }
    let used: i64 = sqlx::query_scalar("SELECT count(*) FROM subscriptions WHERE plan_id = $1")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    if used > 0 {
        return Err(CoreError::conflict(in_use("plan", used)));
    }
    let plan = sqlx::query_as::<_, Plan>("DELETE FROM plans WHERE id = $1 RETURNING *")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(plan)
}

/// "the plan is used by 2 subscriptions; move or delete them first"
pub(crate) fn in_use(what: &str, count: i64) -> String {
    let noun = if count == 1 {
        "subscription"
    } else {
        "subscriptions"
    };
    format!("the {what} is used by {count} {noun}; move or delete them first")
}

/// Trims and checks a plan before it is stored.
fn validate(mut p: NewPlan) -> CoreResult<NewPlan> {
    if !matches!(p.shell_access.as_str(), "none" | "sftp" | "ssh") {
        return Err(CoreError::invalid("invalid shell access"));
    }
    p.name = p.name.trim().to_string();
    p.php_version = p.php_version.trim().to_string();
    p.container_tier = p.container_tier.trim().to_lowercase();
    match p.container_tier.as_str() {
        "standard" | "extended" => {}
        "trusted" => {
            return Err(CoreError::invalid(
                "a plan cannot be trusted: trusted is set per platform-owned subscription by an admin",
            ));
        }
        _ => {
            return Err(CoreError::invalid(
                "container tier must be standard or extended",
            ));
        }
    }
    if p.name.is_empty() {
        return Err(CoreError::invalid("name is required"));
    }
    if !valid_php_version(&p.php_version) {
        return Err(CoreError::invalid("invalid php version"));
    }
    let limits = [
        p.disk_mb,
        p.traffic_mb,
        p.max_domains,
        p.max_databases,
        p.max_mailboxes,
        p.backup_max_count,
        p.backup_max_mb,
    ];
    if limits.iter().any(|v| *v < 0) {
        return Err(CoreError::invalid("limits must not be negative"));
    }
    if !(0..=6400).contains(&p.cpu_percent) {
        return Err(CoreError::invalid(
            "CPU limit must be 0 (unlimited) to 6400 %",
        ));
    }
    if p.memory_mb != 0 && !(16..=1_048_576).contains(&p.memory_mb) {
        return Err(CoreError::invalid(
            "memory limit must be 0 (unlimited) or 16 to 1048576 MB",
        ));
    }
    if !(0..=1_000_000).contains(&p.tasks_max) {
        return Err(CoreError::invalid(
            "process limit must be 0 (unlimited) to 1000000",
        ));
    }
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A storable plan: `NewPlan::named` leaves the PHP version to the server.
    fn named(name: &str) -> NewPlan {
        NewPlan {
            php_version: "8.3".into(),
            ..NewPlan::named(name)
        }
    }

    fn versions(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn default_php_follows_the_server() {
        assert_eq!(resolve_php_version(&versions(&["8.2"]), ""), "8.2");
        assert_eq!(resolve_php_version(&versions(&["8.2", "8.4"]), " "), "8.4");
        assert_eq!(resolve_php_version(&[], ""), "8.3");
        assert_eq!(resolve_php_version(&versions(&["8.2"]), " 8.4"), "8.4");
    }

    #[test]
    fn plan_php_must_be_installed() {
        let installed = versions(&["8.2"]);
        assert!(check_php_installed(&installed, "8.2").is_ok());
        let err = check_php_installed(&installed, "8.3")
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("PHP 8.3 is not installed") && err.contains("8.2"),
            "{err}"
        );
        assert!(check_php_installed(&[], "8.3").is_ok());
    }

    /// Every limit: 0 = unlimited (allowed at any usage), N = enforced at N.
    #[test]
    fn zero_means_unlimited_for_every_limit() {
        let zero = NewPlan {
            disk_mb: 0,
            traffic_mb: 0,
            max_domains: 0,
            max_databases: 0,
            max_mailboxes: 0,
            cpu_percent: 0,
            memory_mb: 0,
            tasks_max: 0,
            backup_max_count: 0,
            backup_max_mb: 0,
            ..named("Unlimited")
        };
        assert!(validate(zero).is_ok(), "a plan with all limits 0 is valid");

        // Count limits (domains incl. the main one, databases, mailboxes).
        for what in [
            "domain(s) including the main domain",
            "database(s) for this subscription",
            "mailbox(es) for this subscription",
        ] {
            for used in [0, 1, 50, 100_000] {
                assert!(check_room(0, used, what).is_ok(), "{what}: 0 at {used}");
            }
            assert!(check_room(3, 2, what).is_ok(), "{what}: 3 at 2");
            let err = check_room(3, 3, what).unwrap_err();
            assert_eq!(
                err,
                CoreError::conflict(format!("the plan allows 3 {what}"))
            );
            assert!(check_room(3, 4, what).is_err(), "{what}: 3 at 4");
        }
        assert!(covers(0, 10_000) && covers(5, 5) && !covers(5, 6));

        // CPU, memory, processes: 0 sets no systemd limit.
        let none = crate::core::slice::limits(0, 0, 0);
        assert_eq!(
            (none.cpu_percent, none.memory_mb, none.tasks_max),
            (None, None, None)
        );
        let some = crate::core::slice::limits(150, 256, 100);
        assert_eq!(
            (some.cpu_percent, some.memory_mb, some.tasks_max),
            (Some(150), Some(256), Some(100))
        );

        // Backups: count and size.
        let quota = |max_count, max_mb, used_count, used_mb: i64| {
            crate::core::backups::Quota {
                subscription_id: 1,
                used_count,
                used_bytes: used_mb * 1024 * 1024,
                max_count,
                max_mb,
            }
            .exceeded()
        };
        assert_eq!(quota(0, 0, 10_000, 1_000_000), None);
        assert_eq!(quota(2, 0, 1, 0), None);
        assert!(quota(2, 0, 2, 0).is_some());
        assert_eq!(quota(0, 100, 0, 99), None);
        assert!(quota(0, 100, 0, 100).is_some());
    }

    #[test]
    fn validates_plans() {
        let ok = validate(NewPlan {
            name: "  Pro ".into(),
            php_version: " 8.4".into(),
            ..named("x")
        })
        .unwrap();
        assert_eq!((ok.name.as_str(), ok.php_version.as_str()), ("Pro", "8.4"));
        assert!(validate(named(" ")).is_err());
        // Plans offer standard or extended containers; trusted never comes from a plan.
        for (tier, ok) in [
            ("extended", true),
            (" Standard ", true),
            ("trusted", false),
            ("root", false),
        ] {
            let p = NewPlan {
                container_tier: tier.into(),
                ..named("x")
            };
            assert_eq!(validate(p).is_ok(), ok, "{tier}");
        }
        let bad_php = NewPlan {
            php_version: "8.3;rm".into(),
            ..named("x")
        };
        assert!(validate(bad_php).is_err());
        let negative = NewPlan {
            disk_mb: -1,
            ..named("x")
        };
        assert!(validate(negative).is_err());
        for (cpu, mem, tasks) in [(-1, 0, 0), (6401, 0, 0), (0, 8, 0), (0, 0, -1)] {
            let p = NewPlan {
                cpu_percent: cpu,
                memory_mb: mem,
                tasks_max: tasks,
                ..named("x")
            };
            assert!(validate(p).is_err(), "{cpu} {mem} {tasks}");
        }
        let unlimited = NewPlan {
            cpu_percent: 0,
            memory_mb: 0,
            tasks_max: 0,
            ..named("x")
        };
        assert!(validate(unlimited).is_ok());
    }

    #[test]
    fn in_use_message() {
        assert_eq!(
            in_use("plan", 1),
            "the plan is used by 1 subscription; move or delete them first"
        );
        assert!(in_use("customer", 3).contains("3 subscriptions"));
    }
}
