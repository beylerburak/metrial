//! API tokens for the HTTP MCP endpoint (`Authorization: Bearer <token>`). Only the SHA-256 of
//! a token is stored; the token itself is shown once, at creation. A token is an admin token,
//! scoped to one customer (it then reaches only that customer's subscriptions), or owned by an
//! admin or staff login (it then acts with that login's role for as long as the login is
//! enabled).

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
    /// The admin or staff login that owns the token; it acts with that login's role.
    pub user_id: Option<i64>,
    /// The owner's email.
    pub user_email: Option<String>,
    /// Last 4 characters of the token, for display only. `None` for tokens made before it existed.
    pub hint: Option<String>,
    /// After this moment the token is rejected. `None`: never expires.
    pub expires_at: Option<DateTime<Utc>>,
    /// A disabled token is rejected until it is enabled again.
    pub enabled: bool,
}

macro_rules! columns {
    () => {
        "id, name, created_at, last_used_at, customer_id, user_id,
         (SELECT u.email FROM users u WHERE u.id = api_tokens.user_id) AS user_email,
         hint, expires_at, enabled"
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

/// The login behind a web session of an admin or staff: the only actors with tokens of
/// their own.
fn own_user(actor: &Actor) -> CoreResult<i64> {
    match actor {
        Actor::User { id, .. } | Actor::Staff { id, .. } => Ok(*id),
        _ => Err(CoreError::forbidden()),
    }
}

/// The tokens the actor's own login owns (admin and staff web sessions).
pub async fn list_own(core: &Core, actor: &Actor) -> CoreResult<Vec<ApiToken>> {
    let user = own_user(actor)?;
    Ok(sqlx::query_as::<_, ApiToken>(concat!(
        "SELECT ",
        columns!(),
        " FROM api_tokens WHERE user_id = $1 ORDER BY id"
    ))
    .bind(user)
    .fetch_all(&core.db)
    .await?)
}

/// Who a new token belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Owner {
    /// An admin token.
    Admin,
    /// Scoped to one customer.
    Customer(i64),
    /// An admin or staff login: the token acts with its role.
    User(i64),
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
    let owner = customer_id.map_or(Owner::Admin, Owner::Customer);
    create_for(core, actor, name, owner, expires_at).await
}

/// A token owned by the admin or staff login `user_id` (admins only). The token acts with that
/// login's role and ends when the login is disabled or deleted.
pub async fn create_for_user(
    core: &Core,
    actor: &Actor,
    name: &str,
    user_id: i64,
    expires_at: Option<DateTime<Utc>>,
) -> CoreResult<CreatedToken> {
    crate::core::access::require_admin(actor)?;
    create_for(core, actor, name, Owner::User(user_id), expires_at).await
}

/// A token owned by the acting admin or staff login.
pub async fn create_own(
    core: &Core,
    actor: &Actor,
    name: &str,
    expires_at: Option<DateTime<Utc>>,
) -> CoreResult<CreatedToken> {
    let user = own_user(actor)?;
    create_for(core, actor, name, Owner::User(user), expires_at).await
}

async fn create_for(
    core: &Core,
    actor: &Actor,
    name: &str,
    owner: Owner,
    expires_at: Option<DateTime<Utc>>,
) -> CoreResult<CreatedToken> {
    let name = name.trim().to_lowercase();
    let mut log = Entry::new("token.create");
    log.label(&name);
    match owner {
        Owner::Admin => {}
        Owner::Customer(c) => log.detail("customer_id", c),
        Owner::User(u) => log.detail("user_id", u),
    }
    if let Some(at) = expires_at {
        log.detail("expires_at", at.to_rfc3339());
    }
    let result = insert(core, &name, owner, expires_at).await;
    if let Ok(created) = &result {
        log.set_target("token", created.info.id);
    }
    log.finish(core, actor, result).await
}

async fn insert(
    core: &Core,
    name: &str,
    owner: Owner,
    expires_at: Option<DateTime<Utc>>,
) -> CoreResult<CreatedToken> {
    let (customer_id, user_id) = match owner {
        Owner::Admin => (None, None),
        Owner::Customer(c) => (Some(c), None),
        Owner::User(u) => (None, Some(u)),
    };
    if !valid_name(name) {
        return Err(CoreError::invalid(
            "token name must be 1-40 characters of a-z, 0-9, '.', '_' or '-'",
        ));
    }
    if expires_at.is_some_and(|at| at <= Utc::now()) {
        return Err(CoreError::invalid("the expiry date is in the past"));
    }
    if let Some(user_id) = user_id {
        let role: Option<String> = sqlx::query_scalar("SELECT role FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_optional(&core.db)
            .await?;
        match role.as_deref() {
            None => return Err(CoreError::not_found("user")),
            Some("admin" | "staff") => {}
            Some(_) => {
                return Err(CoreError::invalid(
                    "tokens belong to admin and staff logins; a customer token is scoped with a customer",
                ));
            }
        }
    }
    let token = format!("{PREFIX}{}", secret::random_hex(BYTES)?);
    let info = sqlx::query_as::<_, ApiToken>(concat!(
        "INSERT INTO api_tokens (name, token_hash, customer_id, user_id, hint, expires_at)
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING ",
        columns!()
    ))
    .bind(name)
    .bind(secret::sha256_hex(&token))
    .bind(customer_id)
    .bind(user_id)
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
    revoke_by(core, actor, name, None).await
}

/// Revokes one of the acting login's own tokens; another login's is `NotFound`.
pub async fn revoke_own(core: &Core, actor: &Actor, name: &str) -> CoreResult<ApiToken> {
    let user = own_user(actor)?;
    revoke_by(core, actor, name, Some(user)).await
}

async fn revoke_by(
    core: &Core,
    actor: &Actor,
    name: &str,
    owner: Option<i64>,
) -> CoreResult<ApiToken> {
    let name = name.trim().to_lowercase();
    let mut log = Entry::new("token.revoke");
    log.label(&name);
    let result = sqlx::query_as::<_, ApiToken>(concat!(
        "DELETE FROM api_tokens WHERE name = $1 AND ($2::bigint IS NULL OR user_id = $2) RETURNING ",
        columns!()
    ))
    .bind(&name)
    .bind(owner)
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
    set_enabled_by(core, actor, name, enabled, None).await
}

/// Disables or enables one of the acting login's own tokens; another login's is `NotFound`.
pub async fn set_enabled_own(
    core: &Core,
    actor: &Actor,
    name: &str,
    enabled: bool,
) -> CoreResult<ApiToken> {
    let user = own_user(actor)?;
    set_enabled_by(core, actor, name, enabled, Some(user)).await
}

async fn set_enabled_by(
    core: &Core,
    actor: &Actor,
    name: &str,
    enabled: bool,
    owner: Option<i64>,
) -> CoreResult<ApiToken> {
    let name = name.trim().to_lowercase();
    let mut log = Entry::new(if enabled {
        "token.enable"
    } else {
        "token.disable"
    });
    log.label(&name);
    let result = sqlx::query_as::<_, ApiToken>(concat!(
        "UPDATE api_tokens SET enabled = $2
         WHERE name = $1 AND ($3::bigint IS NULL OR user_id = $3) RETURNING ",
        columns!()
    ))
    .bind(&name)
    .bind(enabled)
    .bind(owner)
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
    let owner = match row.user_id {
        Some(id) => sqlx::query_as::<_, (String, bool)>(
            "SELECT role, disabled_at IS NOT NULL FROM users WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&core.db)
        .await?
        .map(|(role, disabled)| LoginState { role, disabled }),
        None => None,
    };
    let Some(actor) = actor_of(&row, owner) else {
        return Ok(None);
    };
    sqlx::query("UPDATE api_tokens SET last_used_at = now() WHERE id = $1")
        .bind(row.id)
        .execute(&core.db)
        .await?;
    Ok(Some(actor))
}

/// The login a token belongs to, as far as authentication needs it.
struct LoginState {
    role: String,
    disabled: bool,
}

/// What a token acts as. A token owned by a login acts with that login's role and is refused
/// when the login is gone, disabled or a customer; a customer-scoped token is confined to
/// its customer; any other token is an admin token.
fn actor_of(row: &ApiToken, owner: Option<LoginState>) -> Option<Actor> {
    if let Some(user_id) = row.user_id {
        let owner = owner.filter(|o| !o.disabled)?;
        return match owner.role.as_str() {
            "admin" => Some(Actor::Mcp {
                token: row.name.clone(),
            }),
            "staff" => Some(Actor::StaffToken {
                token: row.name.clone(),
                user_id,
            }),
            _ => None,
        };
    }
    Some(match row.customer_id {
        Some(customer_id) => Actor::CustomerToken {
            token: row.name.clone(),
            customer_id,
        },
        None => Actor::Mcp {
            token: row.name.clone(),
        },
    })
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

    fn token(customer_id: Option<i64>, user_id: Option<i64>) -> ApiToken {
        ApiToken {
            id: 1,
            name: "ops".into(),
            created_at: at(2026, 1, 1),
            last_used_at: None,
            customer_id,
            user_id,
            user_email: None,
            hint: None,
            expires_at: None,
            enabled: true,
        }
    }

    fn owner(role: &str, disabled: bool) -> Option<LoginState> {
        Some(LoginState {
            role: role.into(),
            disabled,
        })
    }

    #[test]
    fn a_token_acts_as_its_owners_role() {
        // Without an owner: today's behaviour.
        assert_eq!(
            actor_of(&token(None, None), None),
            Some(Actor::Mcp {
                token: "ops".into()
            })
        );
        assert_eq!(
            actor_of(&token(Some(7), None), None),
            Some(Actor::CustomerToken {
                token: "ops".into(),
                customer_id: 7
            })
        );
        // An admin login's token is an admin token, a staff login's a staff token.
        assert_eq!(
            actor_of(&token(None, Some(2)), owner("admin", false)),
            Some(Actor::Mcp {
                token: "ops".into()
            })
        );
        let staff = actor_of(&token(None, Some(4)), owner("staff", false)).unwrap();
        assert_eq!(
            staff,
            Actor::StaffToken {
                token: "ops".into(),
                user_id: 4
            }
        );
        assert!(staff.is_staff() && !staff.is_admin() && staff.customer_scope().is_none());
    }

    #[test]
    fn a_token_of_a_disabled_missing_or_customer_login_is_refused() {
        assert_eq!(actor_of(&token(None, Some(4)), owner("staff", true)), None);
        assert_eq!(actor_of(&token(None, Some(2)), owner("admin", true)), None);
        assert_eq!(actor_of(&token(None, Some(4)), None), None);
        assert_eq!(
            actor_of(&token(None, Some(9)), owner("customer", false)),
            None
        );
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
