//! Suspend, resume, expire and remove. Hosting changes run first; the DB transaction (holding
//! a row lock) is only committed once they succeeded.

use chrono::NaiveDate;
use serde::Deserialize;
use sqlx::{Postgres, Transaction};

use super::{Project, find, term};
use crate::core::{
    Actor, Core, CoreError, CoreResult,
    actions::Entry,
    apps, blocking, cron, databases, domains, git,
    notifications::{self, NewNotification},
    php, slice, today,
};
use crate::{
    hosting::{SiteSpec, php::PhpSettings},
    privsep::Host,
};

#[derive(sqlx::FromRow)]
struct Target {
    label: String,
    domain: String,
    sys_user: String,
    php_enabled: bool,
    status: String,
    php_version: String,
    php_settings: Option<serde_json::Value>,
    ends_at: Option<NaiveDate>,
}

impl Target {
    fn spec(&self) -> SiteSpec {
        SiteSpec {
            domain: self.domain.clone(),
            sys_user: self.sys_user.clone(),
            php_version: self.php_enabled.then(|| self.php_version.clone()),
        }
    }
}

/// Loads and locks the subscription row for the rest of the transaction.
async fn lock(tx: &mut Transaction<'_, Postgres>, id: i64) -> CoreResult<Target> {
    super::lock_row(tx, id).await?;
    sqlx::query_as::<_, Target>(
        "SELECT COALESCE(s.name, s.domain) AS label, s.domain, s.sys_user, s.php_enabled, s.status,
                COALESCE(sp.version, p.php_version) AS php_version, sp.settings AS php_settings,
                s.ends_at
         FROM subscriptions s JOIN effective_limits p ON p.subscription_id = s.id
         LEFT JOIN subscription_php sp ON sp.subscription_id = s.id
         WHERE s.id = $1 FOR UPDATE OF s",
    )
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| CoreError::not_found("subscription"))
}

/// What a status change does.
#[derive(Clone, Copy, PartialEq)]
enum Change {
    /// Suspend by hand.
    Suspend,
    /// Suspend because the term ended.
    Expire,
    Resume,
}

/// Serves the 503 "suspended" page instead of the site and stops its PHP pool. Files and the
/// system user stay. Idempotent.
pub async fn suspend(core: &Core, actor: &Actor, id: i64) -> CoreResult<Project> {
    crate::core::access::require_operator(actor)?;
    crate::core::access::subscription(core, actor, id).await?;
    let mut log = Entry::new("subscription.suspend").subscription(id);
    let result = change_status(core, &mut log, id, Change::Suspend).await;
    log.finish(core, actor, result).await
}

/// Serves the site again from the DB state. Idempotent. `Conflict` once the term has ended:
/// extend it first (updating the end date resumes an expired subscription by itself).
pub async fn resume(core: &Core, actor: &Actor, id: i64) -> CoreResult<Project> {
    crate::core::access::require_operator(actor)?;
    crate::core::access::subscription(core, actor, id).await?;
    let mut log = Entry::new("subscription.resume").subscription(id);
    let result = change_status(core, &mut log, id, Change::Resume).await;
    log.finish(core, actor, result).await
}

/// Suspends an active subscription whose term ended (reason `expired`). Used by the expiry
/// job; logged as `subscription.expire`.
pub(super) async fn expire(core: &Core, actor: &Actor, id: i64) -> CoreResult<Project> {
    let mut log = Entry::new("subscription.expire").subscription(id);
    let result = change_status(core, &mut log, id, Change::Expire).await;
    let result = log.finish(core, actor, result).await;
    if let Ok(s) = &result
        && s.suspend_reason.as_deref() == Some("expired")
    {
        let end = s.ends_at.map(|d| d.to_string()).unwrap_or_default();
        let n = NewNotification {
            kind: notifications::EXPIRED,
            subscription_id: Some(s.id),
            label: s.label().to_string(),
            detail: serde_json::json!({ "ends_at": end }),
            // Once per subscription and end date.
            dedupe_key: Some(format!("expired:{}:{end}", s.id)),
        };
        notifications::push(core, n).await;
    }
    result
}

/// Moves a subscription to the status of `change`. A subscription already there is left
/// alone (a manual suspension stays manual when the term ends later).
async fn change_status(
    core: &Core,
    log: &mut Entry,
    id: i64,
    change: Change,
) -> CoreResult<Project> {
    let (status, reason) = match change {
        Change::Suspend => ("suspended", Some("manual")),
        Change::Expire => ("suspended", Some("expired")),
        Change::Resume => ("active", None),
    };
    let mut tx = core.db.begin().await?;
    let target = lock(&mut tx, id).await?;
    log.label(&target.label);
    let changed = target.status != status;
    log.detail("changed", changed);
    let expired = term::is_expired(target.ends_at, today());
    if change == Change::Expire {
        if let Some(end) = target.ends_at {
            log.detail("ends_at", end);
        }
        if changed && !expired {
            return Err(CoreError::conflict("the project term has not ended"));
        }
    }
    if changed && change == Change::Resume && expired {
        return Err(CoreError::conflict(
            "the project term has ended; extend the end date first",
        ));
    }
    if changed {
        let spec = target.spec();
        let settings = php::effective_settings(
            &mut tx,
            id,
            php::stored_settings(target.php_settings.clone()),
        )
        .await?;
        let host = core.host();
        blocking("hosting change failed", move || match status {
            "suspended" => host.site_suspend(&spec),
            _ => host.site_resume(&spec, &settings),
        })
        .await?;
        sqlx::query("UPDATE subscriptions SET status = $2, suspend_reason = $3 WHERE id = $1")
            .bind(id)
            .bind(status)
            .bind(reason)
            .execute(&mut *tx)
            .await?;
        // Additional domains follow, and the main vhost gets its TLS settings back.
        domains::sync(core, &mut tx, id, status).await?;
        // Cron timers and app services stop while suspended and come back on resume.
        cron::sync(core, &mut tx, id, status).await?;
        apps::sync(core, &mut tx, id, status).await?;
        crate::core::shell_access::sync(core, &mut tx, id).await?;
        // Mail is deferred with a temporary failure while suspended; logins stop.
        crate::core::mail::sync(core, &mut tx, id).await?;
    }
    tx.commit().await?;
    find(core, id).await
}

/// Disaster recovery (`metrial restore-panel`): puts a subscription's server side back from the
/// restored database alone: system user, folders, PHP pool, vhosts with their certificates,
/// cron timers, app services, shell access and mail. Content comes back from its snapshot.
pub(crate) async fn rehydrate(core: &Core, id: i64) -> CoreResult<()> {
    let mut tx = core.db.begin().await?;
    let target = lock(&mut tx, id).await?;
    let spec = target.spec();
    let settings = php::effective_settings(
        &mut tx,
        id,
        php::stored_settings(target.php_settings.clone()),
    )
    .await?;
    let suspended = target.status == "suspended";
    // A private main domain: its vhost must never be written public on the way.
    let private: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM domains
                        WHERE subscription_id = $1 AND kind = 'main' AND tailnet_only)",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    let host = core.host();
    blocking("provisioning failed", move || {
        if private {
            host.site_vhost_park(&spec.domain)?;
        }
        host.site_provision_with(&spec, &settings)?;
        host.access_password(&spec.sys_user, None)?;
        if suspended {
            host.site_suspend(&spec)?;
        }
        Ok(())
    })
    .await?;
    domains::sync(core, &mut tx, id, &target.status).await?;
    cron::sync(core, &mut tx, id, &target.status).await?;
    apps::sync(core, &mut tx, id, &target.status).await?;
    crate::core::shell_access::sync(core, &mut tx, id).await?;
    crate::core::mail::sync(core, &mut tx, id).await?;
    tx.commit().await?;
    Ok(())
}

/// Moves a live site with PHP on from version `from` to `to`, keeping its stored PHP settings
/// (no gap; the old pool stays when the switch fails).
pub(crate) fn switch_php(
    host: &Host,
    domain: &str,
    sys_user: &str,
    from: &str,
    to: &str,
    settings: &PhpSettings,
) -> std::io::Result<()> {
    host.site_change_php(domain, sys_user, Some(from), Some(to), settings)
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RemoveProject {
    pub id: i64,
    /// Must equal the project's name or domain.
    pub confirm: String,
}

/// Deletes the subscription and everything it owns on the server. Returns the removed row.
pub async fn remove(core: &Core, actor: &Actor, input: RemoveProject) -> CoreResult<Project> {
    crate::core::access::require_admin(actor)?;
    let mut log = Entry::new("subscription.remove").subscription(input.id);
    let result = delete(core, &mut log, input).await;
    crate::core::security::loopback_changed();
    log.finish(core, actor, result).await
}

async fn delete(core: &Core, log: &mut Entry, input: RemoveProject) -> CoreResult<Project> {
    let id = input.id;
    let removed = find(core, id).await?;
    let mut tx = core.db.begin().await?;
    let target = lock(&mut tx, id).await?;
    log.label(&target.label);
    if !removed.is_called(&input.confirm) {
        return Err(CoreError::invalid(
            "confirmation does not match the project's name or domain",
        ));
    }
    if git::has_active_deployment(&mut tx, id).await? {
        return Err(CoreError::conflict(
            "a deployment is running; wait for it to finish",
        ));
    }
    // Its names while its records still exist: they stay hidden after it is gone.
    let names = if removed.admin_only {
        Some(crate::core::access::absent::names_of(core, id).await?)
    } else {
        None
    };
    let dropped = databases::drop_all(core, id).await?;
    log.detail("databases", dropped);
    let mail = crate::core::mail::teardown(core, &mut tx, id).await?;
    log.detail("mail_domains", mail);
    domains::teardown(core, &mut tx, id).await?;
    // Cron jobs and apps run as the user: stop and remove them before it is deleted.
    cron::teardown(core, &mut tx, id, &target.sys_user).await?;
    apps::teardown(core, &mut tx, id).await?;
    slice::remove(core, &target.sys_user).await?;
    let host = core.host();
    blocking("hosting change failed", move || {
        host.access_remove(&target.sys_user)?;
        host.site_remove(&target.domain, &target.sys_user)
    })
    .await?;
    if let Some(names) = names {
        sqlx::query("INSERT INTO admin_only_removed (subscription_id, names) VALUES ($1, $2)")
            .bind(id)
            .bind(names)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("DELETE FROM subscriptions WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    crate::core::mail::refresh_senders(core).await;
    Ok(removed)
}
