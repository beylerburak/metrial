//! Admin notifications (the header bell): expiring and expired subscriptions, failed
//! deployments and failed provisioning. Created by the core as a side effect of other
//! operations; reading them and marking them read are the only user operations.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Actor, Core, CoreError, CoreResult, actions::Entry};

pub const EXPIRING: &str = "subscription.expiring";
pub const EXPIRED: &str = "subscription.expired";
pub const DEPLOYMENT_FAILED: &str = "deployment.failed";
pub const PROVISION_FAILED: &str = "subscription.provision_failed";
pub const BACKUP_PLAN_FAILED: &str = "backup_plan.failed";

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Notification {
    pub id: i64,
    pub created_at: DateTime<Utc>,
    pub kind: String,
    pub subscription_id: Option<i64>,
    pub label: String,
    pub detail: Value,
    pub read_at: Option<DateTime<Utc>>,
}

/// Filters for [`list`].
#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
pub struct NotificationFilter {
    /// Only unread ones.
    #[serde(default)]
    pub unread: bool,
    /// Default 20, at most 100.
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct NotificationList {
    pub items: Vec<Notification>,
    /// Unread notifications in total (not only on this page).
    pub unread: i64,
}

/// A notification to create.
pub struct NewNotification {
    pub kind: &'static str,
    pub subscription_id: Option<i64>,
    pub label: String,
    pub detail: Value,
    /// Set for "only once" notifications; an existing key makes [`push`] a no-op.
    pub dedupe_key: Option<String>,
}

/// Newest first.
pub async fn list(core: &Core, filter: &NotificationFilter) -> CoreResult<NotificationList> {
    let limit = filter.limit.unwrap_or(20).clamp(1, 100);
    let items = sqlx::query_as::<_, Notification>(
        "SELECT id, created_at, kind, subscription_id, label, detail, read_at
         FROM notifications WHERE NOT $1 OR read_at IS NULL ORDER BY id DESC LIMIT $2",
    )
    .bind(filter.unread)
    .bind(limit)
    .fetch_all(&core.db)
    .await?;
    let unread = sqlx::query_scalar("SELECT count(*) FROM notifications WHERE read_at IS NULL")
        .fetch_one(&core.db)
        .await?;
    Ok(NotificationList { items, unread })
}

/// Creates a notification and hands it to the notification channels. Returns whether one was
/// created (false for a repeated dedupe key: nothing is delivered twice).
/// Failures are reported on stderr only: a notification must never fail the operation that
/// caused it.
pub async fn push(core: &Core, n: NewNotification) -> bool {
    let result = sqlx::query_scalar::<_, i64>(
        "INSERT INTO notifications (kind, subscription_id, label, detail, dedupe_key)
         VALUES ($1, $2, $3, $4, $5) ON CONFLICT (dedupe_key) DO NOTHING RETURNING id",
    )
    .bind(n.kind)
    .bind(n.subscription_id)
    .bind(crate::hosting::private_name::shown(&n.label))
    .bind(&n.detail)
    .bind(&n.dedupe_key)
    .fetch_optional(&core.db)
    .await;
    match result {
        Ok(Some(id)) => {
            // To the enabled channels (email, webhook, Telegram), in the background.
            super::channels::spawn_delivery(core, id);
            true
        }
        Ok(None) => false,
        Err(e) => {
            eprintln!("notification {}: cannot store: {e}", n.kind);
            false
        }
    }
}

/// Marks one notification read. Idempotent.
pub async fn mark_read(core: &Core, actor: &Actor, id: i64) -> CoreResult<Notification> {
    crate::core::access::require_admin(actor)?;
    let mut log = Entry::new("notification.read");
    log.set_target("notification", id);
    let result = sqlx::query_as::<_, Notification>(
        "UPDATE notifications SET read_at = coalesce(read_at, now()) WHERE id = $1
         RETURNING id, created_at, kind, subscription_id, label, detail, read_at",
    )
    .bind(id)
    .fetch_optional(&core.db)
    .await
    .map_err(CoreError::from)
    .and_then(|n| n.ok_or_else(|| CoreError::not_found("notification")));
    if let Ok(n) = &result {
        log.label(&n.label);
        if let Some(sub) = n.subscription_id {
            log.set_subscription(sub);
        }
    }
    log.finish(core, actor, result).await
}

#[derive(Debug, Serialize)]
pub struct MarkedRead {
    pub marked: u64,
}

/// Marks every unread notification read.
pub async fn mark_all_read(core: &Core, actor: &Actor) -> CoreResult<MarkedRead> {
    crate::core::access::require_admin(actor)?;
    let mut log = Entry::new("notification.read_all");
    let result = sqlx::query("UPDATE notifications SET read_at = now() WHERE read_at IS NULL")
        .execute(&core.db)
        .await
        .map(|done| MarkedRead {
            marked: done.rows_affected(),
        })
        .map_err(CoreError::from);
    if let Ok(m) = &result {
        log.detail("marked", m.marked);
    }
    log.finish(core, actor, result).await
}
