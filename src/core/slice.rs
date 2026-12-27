//! The subscription's systemd slice (`metrial-<user>.slice`): its CPU, memory and task
//! limits (its own, else its plan's) for everything the panel runs as the subscription user (cron jobs, app services).

use sqlx::PgConnection;

use super::{Core, CoreError, CoreResult, blocking};
use crate::hosting::{
    container::tier::Tier,
    systemd::{Limits, slice_name},
};

/// Plan values (0 = unlimited) as slice limits.
pub(crate) fn limits(cpu_percent: i32, memory_mb: i32, tasks_max: i32) -> Limits {
    let positive = |v: i32| (v > 0).then_some(v);
    Limits {
        cpu_percent: positive(cpu_percent).map(|v| v as u32),
        memory_mb: positive(memory_mb).map(|v| v as u64),
        tasks_max: positive(tasks_max).map(|v| v as u32),
    }
}

/// What units of a subscription need: its user, its home and the plan's limits.
#[derive(Debug, Clone, sqlx::FromRow)]
pub(crate) struct Owner {
    pub id: i64,
    pub domain: String,
    pub sys_user: String,
    pub status: String,
    pub cpu_percent: i32,
    pub memory_mb: i32,
    pub tasks_max: i32,
    /// The subscription's shared environment (stored form; app units merge it under theirs).
    pub shared_env: serde_json::Value,
    /// `None`: the platform owner's own subscription.
    pub customer_id: Option<i64>,
    /// The subscription's container tier, else the plan's (`standard`/`extended`/`trusted`).
    pub container_tier: String,
}

impl Owner {
    pub fn limits(&self) -> Limits {
        limits(self.cpu_percent, self.memory_mb, self.tasks_max)
    }

    pub fn active(&self) -> bool {
        self.status == "active"
    }

    /// The ceiling for the subscription's containers. `trusted` never applies to a customer's
    /// subscription (the database refuses it too).
    pub fn tier(&self) -> Tier {
        match Tier::parse(&self.container_tier).unwrap_or_default() {
            Tier::Trusted if self.customer_id.is_some() => Tier::Standard,
            t => t,
        }
    }
}

macro_rules! owners {
    () => {
        "SELECT s.id, s.domain, s.sys_user, s.status, p.cpu_percent, p.memory_mb, p.tasks_max,
                s.shared_env, s.customer_id,
                COALESCE(s.container_tier, p.container_tier) AS container_tier
         FROM subscriptions s JOIN effective_limits p ON p.subscription_id = s.id"
    };
}

/// Loads the subscription and locks its row for the rest of the transaction.
pub(crate) async fn lock(conn: &mut PgConnection, subscription_id: i64) -> CoreResult<Owner> {
    super::subscriptions::lock_row(conn, subscription_id).await?;
    sqlx::query_as::<_, Owner>(concat!(owners!(), " WHERE s.id = $1 FOR UPDATE OF s"))
        .bind(subscription_id)
        .fetch_optional(conn)
        .await?
        .ok_or_else(|| CoreError::not_found("subscription"))
}

/// Writes the slice with the plan's limits (systemd reloads when it changed).
pub(crate) async fn ensure(core: &Core, owner: &Owner) -> CoreResult<()> {
    let (host, user, limits) = (core.host(), owner.sys_user.clone(), owner.limits());
    blocking("writing the resource limits failed", move || {
        host.slice_ensure(&user, &limits)
    })
    .await
}

/// After a plan change (inside its transaction): rewrites the slices that exist for
/// subscriptions on the plan.
pub(crate) async fn refresh_plan_in(
    core: &Core,
    conn: &mut PgConnection,
    plan_id: i64,
) -> CoreResult<()> {
    let owners = sqlx::query_as::<_, Owner>(concat!(owners!(), " WHERE p.plan_id = $1"))
        .bind(plan_id)
        .fetch_all(conn)
        .await?;
    refresh(core, owners).await
}

/// After a subscription moved to another plan (inside its transaction).
pub(crate) async fn refresh_subscription_in(
    core: &Core,
    conn: &mut PgConnection,
    subscription_id: i64,
) -> CoreResult<()> {
    let owners = sqlx::query_as::<_, Owner>(concat!(owners!(), " WHERE s.id = $1"))
        .bind(subscription_id)
        .fetch_all(conn)
        .await?;
    refresh(core, owners).await
}

async fn refresh(core: &Core, owners: Vec<Owner>) -> CoreResult<()> {
    let (cfg, host) = (core.systemd.clone(), core.host());
    blocking("updating resource limits failed", move || {
        for o in owners {
            // A world-readable stat; the write goes through the helper.
            if cfg.unit_path(&slice_name(&o.sys_user)).exists() {
                host.slice_ensure(&o.sys_user, &o.limits())?;
            }
        }
        Ok(())
    })
    .await
}

/// Removes the slice once nothing of the user runs in it any more.
pub(crate) async fn remove(core: &Core, user: &str) -> CoreResult<()> {
    let (host, user) = (core.host(), user.to_string());
    blocking("removing the resource limits failed", move || {
        host.slice_remove(&user)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_is_unlimited() {
        let l = limits(150, 0, 64);
        assert_eq!(l.cpu_percent, Some(150));
        assert_eq!(l.memory_mb, None);
        assert_eq!(l.tasks_max, Some(64));
        assert_eq!(limits(0, 0, 0), Limits::default());
    }
}
