//! Changing a subscription: plan, owner (a customer or the platform) and term (renew / extend).

use chrono::NaiveDate;
use serde::Deserialize;

use super::{
    Project, find,
    lifecycle::{expire, switch_php},
    term,
};
use crate::core::{Actor, Core, CoreError, CoreResult, actions::Entry, blocking, php, some, today};
use crate::hosting::{SiteSpec, private_name};

/// Fields to change; absent fields stay as they are.
#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectChanges {
    /// `null` takes it off its plan (only without a customer); its PHP version stays, limits it
    /// does not set itself become unlimited.
    #[serde(default, deserialize_with = "some")]
    pub plan_id: Option<Option<i64>>,
    /// `null` moves the subscription to the platform owner (no customer).
    #[serde(default, deserialize_with = "some")]
    pub customer_id: Option<Option<i64>>,
    pub starts_at: Option<NaiveDate>,
    /// `null` removes the end date.
    #[serde(default, deserialize_with = "some")]
    pub ends_at: Option<Option<NaiveDate>>,
    /// What the platform owner's own project goes by; `null`: its domain (when it has one of
    /// its own).
    #[serde(default, deserialize_with = "some")]
    pub name: Option<Option<String>>,
}

impl ProjectChanges {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(sqlx::FromRow)]
struct Current {
    name: Option<String>,
    domain: String,
    /// The domain row its main site has now.
    main: String,
    sys_user: String,
    php_enabled: bool,
    status: String,
    suspend_reason: Option<String>,
    plan_id: Option<i64>,
    customer_id: Option<i64>,
    starts_at: NaiveDate,
    ends_at: Option<NaiveDate>,
    /// The plan's version (without a plan: the subscription's base version).
    php_version: String,
    /// A version chosen for this subscription (overrides the plan's).
    php_override: Option<String>,
    php_settings: Option<serde_json::Value>,
    /// The subscription's own container tier.
    container_tier: Option<String>,
    admin_only: bool,
}

/// Changes plan, customer and/or term. A live site moves to the new plan's PHP version right
/// away (unless the subscription has its own PHP version). Extending the term of a subscription suspended because it expired serves it again;
/// moving the end date into the past expires it at once.
pub async fn update(
    core: &Core,
    actor: &Actor,
    id: i64,
    changes: ProjectChanges,
) -> CoreResult<Project> {
    crate::core::access::require_operator(actor)?;
    crate::core::access::subscription(core, actor, id).await?;
    let mut log = Entry::new("subscription.update").subscription(id);
    let result = apply(core, &mut log, id, changes).await;
    let expired_now = match &result {
        Ok(s) => s.status == "active" && term::is_expired(s.ends_at, today()),
        Err(_) => false,
    };
    let result = log.finish(core, actor, result).await;
    if expired_now {
        return expire(core, actor, id).await;
    }
    result
}

async fn apply(core: &Core, log: &mut Entry, id: i64, c: ProjectChanges) -> CoreResult<Project> {
    if c.is_empty() {
        return Err(CoreError::invalid("nothing to change"));
    }
    let mut tx = core.db.begin().await?;
    super::lock_row(&mut tx, id).await?;
    let cur = sqlx::query_as::<_, Current>(
        "SELECT s.name, s.domain, d.name AS main,
                s.sys_user, s.php_enabled, s.status, s.suspend_reason, s.plan_id,
                s.customer_id, s.starts_at, s.ends_at, p.php_version,
                sp.version AS php_override, sp.settings AS php_settings, s.container_tier,
                s.admin_only
         FROM subscriptions s JOIN effective_limits p ON p.subscription_id = s.id
         JOIN domains d ON d.subscription_id = s.id AND d.kind = 'main'
         LEFT JOIN subscription_php sp ON sp.subscription_id = s.id
         WHERE s.id = $1 FOR UPDATE OF s",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| CoreError::not_found("subscription"))?;
    log.label(cur.name.as_ref().unwrap_or(&cur.domain));

    let starts_at = c.starts_at.unwrap_or(cur.starts_at);
    let ends_at = c.ends_at.unwrap_or(cur.ends_at);
    term::validate(starts_at, ends_at)?;
    let plan_id = c.plan_id.unwrap_or(cur.plan_id);
    let customer_id = c.customer_id.unwrap_or(cur.customer_id);

    let name = match &c.name {
        None => cur.name.clone(),
        Some(_) if customer_id.is_some() => {
            return Err(CoreError::invalid(
                "a customer's project goes by its domain, not a name",
            ));
        }
        Some(new) => match new.as_deref().filter(|n| !n.trim().is_empty()) {
            Some(n) => {
                let n = super::naming::normalize(n)?;
                super::naming::check_free(&mut tx, &n, id).await?;
                Some(n)
            }
            None if private_name::is_private(&cur.domain) => {
                return Err(CoreError::invalid("this project needs a name"));
            }
            None => None,
        },
    };
    // Given to a customer, it goes by its domain from now on.
    let name = if customer_id.is_some() && cur.customer_id.is_none() {
        if private_name::is_private(&cur.main) {
            return Err(CoreError::conflict(
                "a customer's project needs a domain; add one first",
            ));
        }
        private_name::is_private(&cur.domain).then(|| cur.main.clone())
    } else {
        name
    };

    if customer_id.is_some() && plan_id.is_none() {
        return Err(CoreError::invalid("a customer's project needs a plan"));
    }
    // The new plan's PHP version and container tier; no plan: the version stays, tier standard.
    let (php_version, plan_tier) = match plan_id {
        Some(plan) if plan_id != cur.plan_id => sqlx::query_as::<_, (String, String)>(
            "SELECT php_version, container_tier FROM plans WHERE id = $1",
        )
        .bind(plan)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| CoreError::not_found("plan"))?,
        _ => (cur.php_version.clone(), "standard".to_string()),
    };
    if customer_id != cur.customer_id
        && let Some(c) = customer_id
    {
        if cur.container_tier.as_deref() == Some("trusted") {
            return Err(CoreError::conflict(
                "a trusted project cannot be given to a customer: set its container tier to standard or extended first",
            ));
        }
        if cur.admin_only {
            return Err(CoreError::conflict(
                "an admin only project cannot be given to a customer: switch admin only off first",
            ));
        }
        crate::core::customers::lock_existing(&mut tx, c).await?;
    }
    if plan_id != cur.plan_id && cur.container_tier.is_none() {
        // The new plan's tier becomes the ceiling: nothing running may need more.
        crate::core::tiers::refuse_below(
            core,
            &mut tx,
            id,
            crate::hosting::container::tier::Tier::parse(&plan_tier).unwrap_or_default(),
        )
        .await?;
    }

    for (key, from, to) in [
        ("name", cur.name.clone(), name.clone()),
        (
            "plan_id",
            cur.plan_id.map(|p| p.to_string()),
            plan_id.map(|p| p.to_string()),
        ),
        (
            "customer_id",
            cur.customer_id.map(|c| c.to_string()),
            customer_id.map(|c| c.to_string()),
        ),
        (
            "starts_at",
            Some(cur.starts_at.to_string()),
            Some(starts_at.to_string()),
        ),
        (
            "ends_at",
            cur.ends_at.map(|d| d.to_string()),
            ends_at.map(|d| d.to_string()),
        ),
    ] {
        if from != to {
            log.detail(key, serde_json::json!({ "from": from, "to": to }));
        }
    }
    if customer_id != cur.customer_id {
        // A move between customers or to/from the platform owner: name both sides in the log.
        let owner = |c: Option<i64>| c.map_or("platform".to_string(), |c| format!("customer {c}"));
        log.detail(
            "owner",
            serde_json::json!({ "from": owner(cur.customer_id), "to": owner(customer_id) }),
        );
    }

    // The version the site runs: its own choice, else the plan's.
    let old_version = cur.php_override.clone().unwrap_or(cur.php_version.clone());
    let new_version = cur.php_override.clone().unwrap_or(php_version);
    let settings =
        php::effective_settings(&mut tx, id, php::stored_settings(cur.php_settings.clone()))
            .await?;
    let renewed = cur.status == "suspended"
        && cur.suspend_reason.as_deref() == Some("expired")
        && !term::is_expired(ends_at, today());
    let php_switched = cur.status == "active" && cur.php_enabled && new_version != old_version;
    let host = core.host();
    let (domain, user) = (cur.domain.clone(), cur.sys_user.clone());
    if renewed {
        // The term was extended: serve the site again (with the new plan's PHP version).
        log.detail("resumed", true);
        let spec = SiteSpec {
            domain,
            sys_user: user,
            php_version: cur.php_enabled.then_some(new_version),
        };
        blocking("hosting change failed", move || {
            host.site_resume(&spec, &settings)
        })
        .await?;
    } else if php_switched {
        log.detail("php_version", &new_version);
        blocking("hosting change failed", move || {
            switch_php(&host, &domain, &user, &old_version, &new_version, &settings)
        })
        .await?;
    }

    if plan_id.is_none() && cur.plan_id.is_some() {
        super::limits::set_base_php(&mut tx, id, &cur.php_version).await?;
    }
    sqlx::query(
        "UPDATE subscriptions
         SET plan_id = $2, customer_id = $3, starts_at = $4, ends_at = $5, name = $7,
             status = CASE WHEN $6 THEN 'active' ELSE status END,
             suspend_reason = CASE WHEN $6 THEN NULL ELSE suspend_reason END
         WHERE id = $1",
    )
    .bind(id)
    .bind(plan_id)
    .bind(customer_id)
    .bind(starts_at)
    .bind(ends_at)
    .bind(renewed)
    .bind(&name)
    .execute(&mut *tx)
    .await?;
    if renewed || php_switched {
        // Additional domains follow; the main vhost gets its TLS settings back.
        crate::core::domains::sync(core, &mut tx, id, "active").await?;
    }
    if renewed {
        crate::core::cron::sync(core, &mut tx, id, "active").await?;
        crate::core::apps::sync(core, &mut tx, id, "active").await?;
    }
    if plan_id != cur.plan_id {
        crate::core::slice::refresh_subscription_in(core, &mut tx, id).await?;
    }
    if renewed || plan_id != cur.plan_id {
        // Renewed: the expiry deferred the mail and stopped logins; both come back.
        // New plan: the effective quota of unlimited mailboxes follows the plan's disk.
        crate::core::mail::sync(core, &mut tx, id).await?;
    }
    crate::core::shell_access::sync(core, &mut tx, id).await?;
    tx.commit().await?;
    if customer_id != cur.customer_id {
        crate::core::mail::refresh_senders(core).await;
    }
    find(core, id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_tell_absent_from_null() {
        let c: ProjectChanges = serde_json::from_str(r#"{"plan_id": 2}"#).unwrap();
        assert_eq!(c.plan_id, Some(Some(2)));
        let c: ProjectChanges = serde_json::from_str(r#"{"plan_id": null}"#).unwrap();
        assert_eq!(c.plan_id, Some(None), "null takes it off the plan");
        assert_eq!(c.ends_at, None, "absent keeps the end date");
        let c: ProjectChanges = serde_json::from_str(r#"{"ends_at": null}"#).unwrap();
        assert_eq!(c.ends_at, Some(None), "null clears it");
        let c: ProjectChanges = serde_json::from_str(r#"{"ends_at": "2027-01-31"}"#).unwrap();
        assert_eq!(c.ends_at, Some(Some("2027-01-31".parse().unwrap())));
        assert!(serde_json::from_str::<ProjectChanges>(r#"{"ends_at": "31.01.2027"}"#).is_err());
        assert!(serde_json::from_str::<ProjectChanges>(r#"{"domain": "x.test"}"#).is_err());
        assert!(ProjectChanges::default().is_empty());
        let c: ProjectChanges = serde_json::from_str(r#"{"customer_id": null}"#).unwrap();
        assert_eq!(
            c.customer_id,
            Some(None),
            "null moves it to the platform owner"
        );
        let c: ProjectChanges = serde_json::from_str(r#"{"customer_id": 4}"#).unwrap();
        assert_eq!(c.customer_id, Some(Some(4)));
        let c: ProjectChanges = serde_json::from_str(r#"{"plan_id": 1}"#).unwrap();
        assert_eq!(c.customer_id, None, "absent keeps the owner");
    }
}
