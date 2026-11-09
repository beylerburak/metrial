//! Notification channels: where panel notifications go besides the header bell. Email (needs
//! the SMTP settings), a generic JSON webhook (optionally signed with HMAC-SHA256) and a
//! Telegram bot. Each notification is delivered to each enabled channel once: the pair is
//! claimed in `notification_deliveries` before sending, failures are retried a few times by
//! the ticker.

mod deliver;
mod send;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub(crate) use deliver::spawn_delivery;
pub use deliver::spawn_retry_ticker;

use super::{Actor, Core, CoreError, CoreResult, access, actions::Entry, crypto, settings};
use crate::hosting::smtp;

const KINDS: &[&str] = &["email", "webhook", "telegram"];

#[derive(Debug, Serialize)]
pub struct Channel {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub enabled: bool,
    pub created_at: DateTime<Utc>,
    /// Email recipient(s).
    pub to: Option<String>,
    /// Webhook URL.
    pub url: Option<String>,
    pub chat_id: Option<String>,
    /// A webhook secret or Telegram bot token is stored (never returned).
    pub has_secret: bool,
    pub last_delivered_at: Option<DateTime<Utc>>,
    /// The most recent failed delivery that was not followed by a success.
    pub last_error: Option<String>,
}

#[derive(Debug, sqlx::FromRow)]
struct Row {
    id: i64,
    name: String,
    kind: String,
    enabled: bool,
    config: Value,
    created_at: DateTime<Utc>,
    last_delivered_at: Option<DateTime<Utc>>,
    last_error: Option<String>,
}

macro_rules! select {
    () => {
        "SELECT c.id, c.name, c.kind, c.enabled, c.config, c.created_at,
    (SELECT max(delivered_at) FROM notification_deliveries d WHERE d.channel_id = c.id)
        AS last_delivered_at,
    (SELECT error FROM notification_deliveries d
      WHERE d.channel_id = c.id AND d.error IS NOT NULL AND d.delivered_at IS NULL
      ORDER BY d.notification_id DESC LIMIT 1) AS last_error
    FROM notification_channels c"
    };
}

impl From<Row> for Channel {
    fn from(r: Row) -> Self {
        let text = |k: &str| r.config.get(k).and_then(Value::as_str).map(String::from);
        let has_secret = r.config.get("secret").is_some() || r.config.get("token").is_some();
        Channel {
            id: r.id,
            name: r.name,
            kind: r.kind,
            enabled: r.enabled,
            created_at: r.created_at,
            to: text("to"),
            url: text("url"),
            chat_id: text("chat_id"),
            has_secret,
            last_delivered_at: r.last_delivered_at,
            last_error: r.last_error,
        }
    }
}

pub async fn list(core: &Core) -> CoreResult<Vec<Channel>> {
    let rows = sqlx::query_as::<_, Row>(concat!(select!(), " ORDER BY c.id"))
        .fetch_all(&core.db)
        .await?;
    Ok(rows.into_iter().map(Channel::from).collect())
}

/// By id or name.
pub async fn find(core: &Core, key: &str) -> CoreResult<Channel> {
    let row = match super::as_id(key) {
        Some(id) => {
            sqlx::query_as::<_, Row>(concat!(select!(), " WHERE c.id = $1"))
                .bind(id)
                .fetch_optional(&core.db)
                .await?
        }
        None => {
            sqlx::query_as::<_, Row>(concat!(select!(), " WHERE c.name = $1"))
                .bind(key.trim().to_lowercase())
                .fetch_optional(&core.db)
                .await?
        }
    };
    row.map(Channel::from)
        .ok_or_else(|| CoreError::not_found("channel"))
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewChannel {
    pub name: String,
    pub kind: String,
    /// Email: recipient address(es), comma separated, at most 5.
    pub to: Option<String>,
    /// Webhook: `http(s)` URL that gets the JSON POST.
    pub url: Option<String>,
    /// Webhook: optional HMAC secret (`X-Metrial-Signature: sha256=<hex>`).
    pub secret: Option<String>,
    /// Telegram.
    pub chat_id: Option<String>,
    pub bot_token: Option<String>,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChannelChanges {
    pub name: Option<String>,
    pub enabled: Option<bool>,
    pub to: Option<String>,
    pub url: Option<String>,
    /// Empty string removes the webhook secret.
    pub secret: Option<String>,
    pub chat_id: Option<String>,
    pub bot_token: Option<String>,
}

fn valid_name(name: &str) -> bool {
    (1..=40).contains(&name.len())
        && name
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-'))
}

fn check_to(to: &str) -> CoreResult<String> {
    let list: Vec<String> = to
        .split(',')
        .map(|a| a.trim().to_string())
        .filter(|a| !a.is_empty())
        .collect();
    if list.is_empty() || list.len() > 5 || list.iter().any(|a| smtp::bare_address(a).is_none()) {
        return Err(CoreError::invalid(
            "to: one to five email addresses, separated by commas",
        ));
    }
    Ok(list.join(","))
}

fn check_url(url: &str) -> CoreResult<String> {
    let url = url.trim();
    let ok = (url.starts_with("https://") || url.starts_with("http://"))
        && url.len() <= 1024
        && !url.contains(|c: char| c.is_whitespace() || c.is_control())
        && url.split("://").nth(1).is_some_and(|r| !r.starts_with('/'));
    if ok {
        Ok(url.to_string())
    } else {
        Err(CoreError::invalid("url: must be an http(s) URL"))
    }
}

fn check_chat(id: &str) -> CoreResult<String> {
    let id = id.trim();
    let ok = !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-@_".contains(&b));
    if ok {
        Ok(id.to_string())
    } else {
        Err(CoreError::invalid("chat_id: a number or @channelname"))
    }
}

fn check_token(token: &str) -> CoreResult<String> {
    let t = token.trim();
    let ok = t.len() <= 128
        && t.split_once(':').is_some_and(|(id, secret)| {
            !id.is_empty()
                && id.bytes().all(|b| b.is_ascii_digit())
                && !secret.is_empty()
                && secret
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        });
    if ok {
        Ok(t.to_string())
    } else {
        Err(CoreError::invalid(
            "bot_token: the token from @BotFather (<number>:<letters>)",
        ))
    }
}

fn check_secret(s: &str) -> CoreResult<String> {
    if s.len() > 256 || s.contains(['\r', '\n']) {
        return Err(CoreError::invalid("secret: at most 256 characters"));
    }
    Ok(s.to_string())
}

/// Builds the stored config of a new channel from the input.
fn build_config(input: &NewChannel) -> CoreResult<Value> {
    let need = |v: &Option<String>, what: &str| {
        v.clone()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| CoreError::invalid(format!("{what} is required")))
    };
    Ok(match input.kind.as_str() {
        "email" => json!({ "to": check_to(&need(&input.to, "to")?)? }),
        "webhook" => {
            let mut c = json!({ "url": check_url(&need(&input.url, "url")?)? });
            if let Some(s) = input.secret.as_deref().filter(|s| !s.is_empty()) {
                c["secret"] = json!(crypto::encrypt(&check_secret(s)?)?);
            }
            c
        }
        "telegram" => json!({
            "chat_id": check_chat(&need(&input.chat_id, "chat_id")?)?,
            "token": crypto::encrypt(&check_token(&need(&input.bot_token, "bot_token")?)?)?,
        }),
        other => {
            return Err(CoreError::invalid(format!(
                "kind must be one of {}, not {other}",
                KINDS.join(", ")
            )));
        }
    })
}

pub async fn create(core: &Core, actor: &Actor, input: NewChannel) -> CoreResult<Channel> {
    access::require_admin(actor)?;
    let mut log = Entry::new("channel.add");
    let name = input.name.trim().to_lowercase();
    log.label(&name);
    log.detail("kind", &input.kind);
    let result = async {
        if !valid_name(&name) {
            return Err(CoreError::invalid(
                "name must be 1-40 characters of a-z, 0-9, '.', '_' or '-'",
            ));
        }
        let config = build_config(&input)?;
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO notification_channels (name, kind, enabled, config)
             VALUES ($1, $2, $3, $4) RETURNING id",
        )
        .bind(&name)
        .bind(&input.kind)
        .bind(input.enabled)
        .bind(config)
        .fetch_one(&core.db)
        .await
        .map_err(|e| match CoreError::from(e) {
            CoreError::Conflict(_) => CoreError::conflict("a channel with this name exists"),
            other => other,
        })?;
        find(core, &id.to_string()).await
    }
    .await;
    if let Ok(c) = &result {
        log.set_target("channel", c.id);
    }
    log.finish(core, actor, result).await
}

pub async fn update(
    core: &Core,
    actor: &Actor,
    key: &str,
    changes: ChannelChanges,
) -> CoreResult<Channel> {
    access::require_admin(actor)?;
    let mut log = Entry::new("channel.update");
    let result = async {
        let current = find(core, key).await?;
        log.set_target("channel", current.id);
        log.label(&current.name);
        let row: (Value,) = sqlx::query_as("SELECT config FROM notification_channels WHERE id=$1")
            .bind(current.id)
            .fetch_one(&core.db)
            .await?;
        let mut config = row.0;
        let kind = current.kind.as_str();
        let wrong =
            |field: &str| CoreError::invalid(format!("{field} does not apply to a {kind} channel"));
        if let Some(to) = &changes.to {
            if kind != "email" {
                return Err(wrong("to"));
            }
            config["to"] = json!(check_to(to)?);
        }
        if let Some(url) = &changes.url {
            if kind != "webhook" {
                return Err(wrong("url"));
            }
            config["url"] = json!(check_url(url)?);
        }
        if let Some(secret) = &changes.secret {
            if kind != "webhook" {
                return Err(wrong("secret"));
            }
            if secret.is_empty() {
                config.as_object_mut().map(|o| o.remove("secret"));
            } else {
                config["secret"] = json!(crypto::encrypt(&check_secret(secret)?)?);
            }
        }
        if let Some(chat) = &changes.chat_id {
            if kind != "telegram" {
                return Err(wrong("chat_id"));
            }
            config["chat_id"] = json!(check_chat(chat)?);
        }
        if let Some(token) = &changes.bot_token {
            if kind != "telegram" {
                return Err(wrong("bot_token"));
            }
            config["token"] = json!(crypto::encrypt(&check_token(token)?)?);
        }
        let name = match &changes.name {
            Some(n) => {
                let n = n.trim().to_lowercase();
                if !valid_name(&n) {
                    return Err(CoreError::invalid("invalid channel name"));
                }
                n
            }
            None => current.name.clone(),
        };
        let enabled = changes.enabled.unwrap_or(current.enabled);
        log.detail("enabled", enabled);
        sqlx::query("UPDATE notification_channels SET name=$2, enabled=$3, config=$4 WHERE id=$1")
            .bind(current.id)
            .bind(&name)
            .bind(enabled)
            .bind(config)
            .execute(&core.db)
            .await
            .map_err(|e| match CoreError::from(e) {
                CoreError::Conflict(_) => CoreError::conflict("a channel with this name exists"),
                other => other,
            })?;
        find(core, &current.id.to_string()).await
    }
    .await;
    log.finish(core, actor, result).await
}

pub async fn remove(core: &Core, actor: &Actor, key: &str) -> CoreResult<Channel> {
    access::require_admin(actor)?;
    let mut log = Entry::new("channel.remove");
    let result = async {
        let c = find(core, key).await?;
        log.set_target("channel", c.id);
        log.label(&c.name);
        sqlx::query("DELETE FROM notification_channels WHERE id=$1")
            .bind(c.id)
            .execute(&core.db)
            .await?;
        Ok(c)
    }
    .await;
    log.finish(core, actor, result).await
}

#[derive(Debug, Serialize)]
pub struct ChannelTest {
    pub sent: bool,
    pub channel: String,
}

/// Sends a test message through one channel (even when it is disabled).
pub async fn test(core: &Core, actor: &Actor, key: &str) -> CoreResult<ChannelTest> {
    access::require_admin(actor)?;
    let mut log = Entry::new("channel.test");
    let result = async {
        let c = find(core, key).await?;
        log.set_target("channel", c.id);
        log.label(&c.name);
        let payload = send::Payload::test(settings::public_url(core).await);
        deliver::send_to(core, c.id, &payload)
            .await
            .map_err(|e| CoreError::invalid(format!("not delivered: {e}")))?;
        Ok(ChannelTest {
            sent: true,
            channel: c.name,
        })
    }
    .await;
    log.finish(core, actor, result).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation() {
        assert!(check_to("a@b.co, c@d.ee").is_ok());
        assert!(check_to("a@b.co,,").is_ok());
        assert!(check_to("").is_err());
        assert!(check_to("a@b.co\r\nBcc: x@y.zz").is_err());
        assert!(check_to("a@b.co,b@b.co,c@b.co,d@b.co,e@b.co,f@b.co").is_err());
        assert!(check_url("https://hooks.example.com/x?y=1").is_ok());
        assert!(check_url("ftp://x").is_err());
        assert!(check_url("https:///x").is_err());
        assert!(check_chat("-1001234").is_ok());
        assert!(check_chat("@my_channel").is_ok());
        assert!(check_chat("a b").is_err());
        assert!(check_token("123456:ABC-def_1").is_ok());
        assert!(check_token("nocolon").is_err());
        assert!(valid_name("ops-team") && !valid_name("Ops Team"));
    }

    #[test]
    fn config_requires_fields_and_hides_nothing_plain() {
        let mut n = NewChannel {
            name: "x".into(),
            kind: "email".into(),
            ..Default::default()
        };
        assert!(build_config(&n).is_err());
        n.to = Some("a@b.co".into());
        assert_eq!(build_config(&n).unwrap()["to"], "a@b.co");
        n.kind = "sms".into();
        assert!(build_config(&n).is_err());
    }
}
