//! Delivery of stored notifications to the enabled channels, once per (notification, channel).

use std::time::Duration;

use serde_json::Value;

use super::send::{self, Payload};
use crate::core::{Core, crypto, settings};

const MAX_ATTEMPTS: i32 = 5;
const RETRY_EVERY: Duration = Duration::from_secs(120);

#[derive(sqlx::FromRow)]
struct Target {
    kind: String,
    config: Value,
}

async fn load(core: &Core, id: i64) -> Result<Target, String> {
    sqlx::query_as::<_, Target>("SELECT kind, config FROM notification_channels WHERE id = $1")
        .bind(id)
        .fetch_optional(&core.db)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "channel not found".to_string())
}

/// Sends the payload through one channel. The error text never contains a secret.
pub(super) async fn send_to(core: &Core, channel: i64, p: &Payload) -> Result<(), String> {
    let t = load(core, channel).await?;
    let text = |k: &str| t.config.get(k).and_then(Value::as_str).map(String::from);
    let secret = |k: &str| {
        text(k).map(|s| crypto::decrypt(&s).map_err(|_| "cannot decrypt the stored secret"))
    };
    match t.kind.as_str() {
        "email" => {
            let cfg = settings::smtp_config(core)
                .await
                .ok_or("outbound mail is not configured (SMTP settings)")?;
            send::email(&cfg, &text("to").unwrap_or_default(), p).await
        }
        "webhook" => {
            let s = secret("secret").transpose()?;
            send::webhook(&text("url").unwrap_or_default(), s.as_deref(), p).await
        }
        "telegram" => {
            let token = secret("token").transpose()?.ok_or("no bot token")?;
            send::telegram(&token, &text("chat_id").unwrap_or_default(), p).await
        }
        other => Err(format!("unknown channel kind {other}")),
    }
}

#[derive(sqlx::FromRow)]
struct Stored {
    id: i64,
    kind: String,
    label: String,
    detail: Value,
    subscription_id: Option<i64>,
    created_at: chrono::DateTime<chrono::Utc>,
}

async fn payload(core: &Core, id: i64) -> Option<Payload> {
    let n = sqlx::query_as::<_, Stored>(
        "SELECT id, kind, label, detail, subscription_id, created_at
         FROM notifications WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&core.db)
    .await
    .ok()??;
    Some(Payload {
        title: Payload::title_for(&n.kind),
        kind: n.kind,
        id: Some(n.id),
        label: n.label,
        subscription_id: n.subscription_id,
        detail: n.detail,
        created_at: Some(n.created_at),
        panel_url: settings::public_url(core).await,
    })
}

/// Delivers a notification to every enabled channel that has not got it yet. Never fails the
/// caller: problems are recorded per channel and retried by the ticker.
pub async fn deliver(core: &Core, notification: i64) {
    let Ok(channels) = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM notification_channels WHERE enabled ORDER BY id",
    )
    .fetch_all(&core.db)
    .await
    else {
        return;
    };
    for channel in channels {
        // The claim makes a second delivery of the same pair impossible.
        let claimed = sqlx::query(
            "INSERT INTO notification_deliveries (notification_id, channel_id) VALUES ($1, $2)
             ON CONFLICT DO NOTHING",
        )
        .bind(notification)
        .bind(channel)
        .execute(&core.db)
        .await
        .is_ok_and(|r| r.rows_affected() == 1);
        if claimed {
            attempt(core, notification, channel).await;
        }
    }
}

async fn attempt(core: &Core, notification: i64, channel: i64) {
    let Some(p) = payload(core, notification).await else {
        return;
    };
    let result = send_to(core, channel, &p).await;
    let (ok, error) = match &result {
        Ok(()) => (true, None),
        Err(e) => (false, Some(e.chars().take(300).collect::<String>())),
    };
    let _ = sqlx::query(
        "UPDATE notification_deliveries
         SET attempts = attempts + 1, error = $3,
             delivered_at = CASE WHEN $4 THEN now() END
         WHERE notification_id = $1 AND channel_id = $2",
    )
    .bind(notification)
    .bind(channel)
    .bind(error)
    .bind(ok)
    .execute(&core.db)
    .await;
}

/// Retries failed deliveries of the last day (up to [`MAX_ATTEMPTS`] attempts each).
pub async fn retry_failed(core: &Core) {
    let pending: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT d.notification_id, d.channel_id
         FROM notification_deliveries d
         JOIN notification_channels c ON c.id = d.channel_id AND c.enabled
         JOIN notifications n ON n.id = d.notification_id
         WHERE d.delivered_at IS NULL AND d.attempts > 0 AND d.attempts < $1
           AND n.created_at > now() - interval '1 day'
         ORDER BY d.notification_id LIMIT 50",
    )
    .bind(MAX_ATTEMPTS)
    .fetch_all(&core.db)
    .await
    .unwrap_or_default();
    for (notification, channel) in pending {
        attempt(core, notification, channel).await;
    }
}

pub fn spawn_retry_ticker(core: &Core) {
    let job = core.clone();
    core.spawn(async move {
        let mut ticks = tokio::time::interval(RETRY_EVERY);
        loop {
            ticks.tick().await;
            retry_failed(&job).await;
        }
    });
}

/// Starts delivery of a freshly stored notification in the background.
pub(crate) fn spawn_delivery(core: &Core, id: i64) {
    let job = core.clone();
    core.spawn(async move { deliver(&job, id).await });
}
