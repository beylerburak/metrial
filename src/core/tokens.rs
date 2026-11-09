//! API tokens for the HTTP MCP endpoint (`Authorization: Bearer <token>`). Only the SHA-256 of
//! a token is stored; the token itself is shown once, at creation. A token is an admin token
//! or scoped to one customer (it then reaches only that customer's subscriptions).

use chrono::{DateTime, Days, Months, NaiveDate, Utc};
use serde::Serialize;

use super::{Actor, Core, CoreError, CoreResult, actions::Entry, secret};

const PREFIX: &str = "mt_";
const BYTES: usize = 32;

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ApiToken {
    pub id: i64,
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
    /// `None`: admin token; else the customer it is scoped to.
    pub customer_id: Option<i64>,
    /// Last 4 characters of the token, for display only. `None` for tokens made before it existed.
    pub hint: Option<String>,
    /// After this moment the token is rejected. `None`: never expires.
    pub expires_at: Option<DateTime<Utc>>,
    /// A disabled token is rejected until it is enabled again.
    pub enabled: bool,
}

macro_rules! columns {
    () => {
        "id, name, created_at, last_used_at, customer_id, hint, expires_at, enabled"
    };
}

/// A freshly created token; `token` is never retrievable again.
#[derive(Serialize)]
pub struct CreatedToken {
    #[serde(flatten)]
    pub info: ApiToken,
    pub token: String,
}

/// Token names end up in actor labels (`mcp:<name>`): short, lowercase, `[a-z0-9._-]`.
pub fn valid_name(name: &str) -> bool {
    (1..=40).contains(&name.len())
        && name
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-'))
}

fn well_formed(token: &str) -> bool {
    token
        .strip_prefix(PREFIX)
        .is_some_and(|hex| secret::is_hex(hex, BYTES))
}

/// The last 4 characters of a token, kept for display.
fn hint_of(token: &str) -> String {
    let start = token.len().saturating_sub(4);
    token[start..].to_string()
}

/// Whether a token may authenticate at `now`.
fn usable(enabled: bool, expires_at: Option<DateTime<Utc>>, now: DateTime<Utc>) -> bool {
    enabled && expires_at.is_none_or(|at| at > now)
}

/// Parses `never`, `30d`, `90d`, `1y` or an explicit date `YYYY-MM-DD` (the token then works
/// through that day, UTC) into an expiry moment; `None` means it never expires.
pub fn parse_expiry(input: &str, now: DateTime<Utc>) -> CoreResult<Option<DateTime<Utc>>> {
    let input = input.trim().to_lowercase();
    let at = match input.as_str() {
        "never" | "" => return Ok(None),
        "30d" => now.checked_add_days(Days::new(30)),
        "90d" => now.checked_add_days(Days::new(90)),
        "1y" => now.checked_add_months(Months::new(12)),
        date => NaiveDate::parse_from_str(date, "%Y-%m-%d")
            .ok()
            .and_then(|d| d.checked_add_days(Days::new(1)))
            .map(|d| d.and_time(chrono::NaiveTime::MIN).and_utc()),
    };
    let at = at.ok_or_else(|| {
        CoreError::invalid("expiry must be never, 30d, 90d, 1y or a date (YYYY-MM-DD)")
    })?;
    if at <= now {
        return Err(CoreError::invalid("the expiry date is in the past"));
    }
    Ok(Some(at))
}

pub async fn list(core: &Core) -> CoreResult<Vec<ApiToken>> {
    Ok(sqlx::query_as::<_, ApiToken>(concat!(
        "SELECT ",
        columns!(),
        " FROM api_tokens ORDER BY id"
    ))
    .fetch_all(&core.db)
    .await?)
}

/// A token for one customer (`Some`) or an admin token (`None`), optionally expiring at
/// `expires_at` (see [`parse_expiry`]).
pub async fn create_scoped(
    core: &Core,
    actor: &Actor,
    name: &str,
    customer_id: Option<i64>,
    expires_at: Option<DateTime<Utc>>,
) -> CoreResult<CreatedToken> {
    crate::core::access::require_admin(actor)?;
    let name = name.trim().to_lowercase();
    let mut log = Entry::new("token.create");
    log.label(&name);
    if let Some(c) = customer_id {
        log.detail("customer_id", c);
    }
    if let Some(at) = expires_at {
        log.detail("expires_at", at.to_rfc3339());
    }
    let result = insert(core, &name, customer_id, expires_at).await;
    if let Ok(created) = &result {
        log.set_target("token", created.info.id);
    }
    log.finish(core, actor, result).await
}

async fn insert(
    core: &Core,
    name: &str,
    customer_id: Option<i64>,
    expires_at: Option<DateTime<Utc>>,
) -> CoreResult<CreatedToken> {
    if !valid_name(name) {
        return Err(CoreError::invalid(
            "token name must be 1-40 characters of a-z, 0-9, '.', '_' or '-'",
        ));
    }
    if expires_at.is_some_and(|at| at <= Utc::now()) {
        return Err(CoreError::invalid("the expiry date is in the past"));
    }
    let token = format!("{PREFIX}{}", secret::random_hex(BYTES)?);
    let info = sqlx::query_as::<_, ApiToken>(concat!(
        "INSERT INTO api_tokens (name, token_hash, customer_id, hint, expires_at)
         VALUES ($1, $2, $3, $4, $5) RETURNING ",
        columns!()
    ))
    .bind(name)
    .bind(secret::sha256_hex(&token))
    .bind(customer_id)
    .bind(hint_of(&token))
    .bind(expires_at)
    .fetch_one(&core.db)
    .await
    .map_err(|e| match CoreError::from(e) {
        CoreError::Conflict(_) => CoreError::conflict("a token with this name already exists"),
        CoreError::Invalid(_) => CoreError::not_found("customer"),
        other => other,
    })?;
    Ok(CreatedToken { info, token })
}

pub async fn revoke(core: &Core, actor: &Actor, name: &str) -> CoreResult<ApiToken> {
    crate::core::access::require_admin(actor)?;
    let name = name.trim().to_lowercase();
    let mut log = Entry::new("token.revoke");
    log.label(&name);
    let result = sqlx::query_as::<_, ApiToken>(concat!(
        "DELETE FROM api_tokens WHERE name = $1 RETURNING ",
        columns!()
    ))
    .bind(&name)
    .fetch_optional(&core.db)
    .await
    .map_err(CoreError::from)
    .and_then(|t| t.ok_or_else(|| CoreError::not_found("token")));
    if let Ok(token) = &result {
        log.set_target("token", token.id);
    }
    log.finish(core, actor, result).await
}

/// Disables or re-enables a token without revoking it (admins only, customer tokens included).
pub async fn set_enabled(
    core: &Core,
    actor: &Actor,
    name: &str,
    enabled: bool,
) -> CoreResult<ApiToken> {
    crate::core::access::require_admin(actor)?;
    let name = name.trim().to_lowercase();
    let mut log = Entry::new(if enabled {
        "token.enable"
    } else {
        "token.disable"
    });
    log.label(&name);
    let result = sqlx::query_as::<_, ApiToken>(concat!(
        "UPDATE api_tokens SET enabled = $2 WHERE name = $1 RETURNING ",
        columns!()
    ))
    .bind(&name)
    .bind(enabled)
    .fetch_optional(&core.db)
    .await
    .map_err(CoreError::from)
    .and_then(|t| t.ok_or_else(|| CoreError::not_found("token")));
    if let Ok(token) = &result {
        log.set_target("token", token.id);
    }
    log.finish(core, actor, result).await
}

/// The actor for a presented bearer token, or `None` when it is unknown, disabled or expired
/// (the caller cannot tell which). Touches `last_used_at` of a usable token; not an action-log
/// write.
pub async fn authenticate(core: &Core, token: &str) -> CoreResult<Option<Actor>> {
    if !well_formed(token) {
        return Ok(None);
    }
    let row = sqlx::query_as::<_, ApiToken>(concat!(
        "SELECT ",
        columns!(),
        " FROM api_tokens WHERE token_hash = $1"
    ))
    .bind(secret::sha256_hex(token))
    .fetch_optional(&core.db)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    if !usable(row.enabled, row.expires_at, Utc::now()) {
        return Ok(None);
    }
    sqlx::query("UPDATE api_tokens SET last_used_at = now() WHERE id = $1")
        .bind(row.id)
        .execute(&core.db)
        .await?;
    Ok(Some(match row.customer_id {
        Some(customer_id) => Actor::CustomerToken {
            token: row.name,
            customer_id,
        },
        None => Actor::Mcp { token: row.name },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert!(valid_name("claude"));
        assert!(valid_name("ci-bot.1_x"));
        assert!(!valid_name(""));
        assert!(!valid_name("Claude"));
        assert!(!valid_name("a b"));
        assert!(!valid_name("a:b"));
        assert!(!valid_name(&"a".repeat(41)));
    }

    #[test]
    fn token_shape() {
        assert!(well_formed(&format!("mt_{}", "0".repeat(64))));
        assert!(!well_formed(&"0".repeat(64)));
        assert!(!well_formed(&format!("mt_{}", "0".repeat(63))));
        assert!(!well_formed(&format!("mt_{}", "G".repeat(64))));
    }

    #[test]
    fn hint_is_the_last_four_characters() {
        assert_eq!(hint_of(&format!("mt_{}abcd", "0".repeat(60))), "abcd");
        assert_eq!(hint_of("ab"), "ab");
    }

    fn at(y: i32, m: u32, d: u32) -> DateTime<Utc> {
        NaiveDate::from_ymd_opt(y, m, d)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap()
            .and_utc()
    }

    #[test]
    fn usable_checks_enabled_and_expiry() {
        let now = at(2026, 6, 1);
        assert!(usable(true, None, now));
        assert!(usable(true, Some(at(2026, 6, 2)), now));
        assert!(!usable(true, Some(at(2026, 5, 31)), now));
        assert!(!usable(true, Some(now), now));
        assert!(!usable(false, None, now));
        assert!(!usable(false, Some(at(2027, 1, 1)), now));
    }

    #[test]
    fn expiry_inputs() {
        let now = at(2026, 6, 1);
        assert_eq!(parse_expiry("never", now).unwrap(), None);
        assert_eq!(parse_expiry("30d", now).unwrap(), Some(at(2026, 7, 1)));
        assert_eq!(parse_expiry("90D", now).unwrap(), Some(at(2026, 8, 30)));
        assert_eq!(parse_expiry("1y", now).unwrap(), Some(at(2027, 6, 1)));
        // An explicit date works through that whole day.
        assert_eq!(
            parse_expiry("2026-06-10", now).unwrap(),
            Some(at(2026, 6, 11) - chrono::Duration::hours(12))
        );
        assert!(parse_expiry("2026-06-01", now).is_ok());
        assert!(parse_expiry("2026-05-31", now).is_err());
        assert!(parse_expiry("soon", now).is_err());
        assert!(parse_expiry("2026-13-01", now).is_err());
    }
}
