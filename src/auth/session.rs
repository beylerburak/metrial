use axum::http::{HeaderMap, HeaderValue, header};
use chrono::{DateTime, Duration, Utc};
use sha2::{Digest, Sha256};
use sqlx::PgPool;

use crate::core::Actor;
use crate::error::{ApiError, ApiResult};

/// The session cookie over plain HTTP (development, a panel without a certificate).
pub const COOKIE_NAME: &str = "metrial_session";
/// The session cookie over HTTPS. Browsers accept a `__Host-` cookie only from this exact host,
/// with `Secure`, `Path=/` and no `Domain`: a site on a sibling host name cannot plant one.
pub const SECURE_COOKIE_NAME: &str = "__Host-metrial_session";
const MAX_AGE_SECS: i64 = 30 * 24 * 3600;

/// The login behind a session, with what the actor and `/auth/me` need.
#[derive(sqlx::FromRow)]
pub struct UserRow {
    pub id: i64,
    pub email: String,
    pub name: String,
    pub role: String,
    pub customer_id: Option<i64>,
    pub customer_name: Option<String>,
    pub totp_enabled: bool,
    /// Set while an admin is logged in as this customer.
    pub as_customer_id: Option<i64>,
    pub as_customer_name: Option<String>,
    pub as_customer_email: Option<String>,
}

impl UserRow {
    /// Admin, staff, customer login, or admin/staff acting as a customer.
    pub fn actor(&self) -> Actor {
        match (self.role.as_str(), self.customer_id, self.as_customer_id) {
            ("customer", Some(customer_id), _) => Actor::Customer {
                id: self.id,
                email: self.email.clone(),
                customer_id,
                impersonator: None,
            },
            (_, _, Some(customer_id)) => Actor::Customer {
                id: self.id,
                email: self.as_customer_email.clone().unwrap_or_default(),
                customer_id,
                impersonator: Some(self.email.clone()),
            },
            ("staff", _, _) => Actor::Staff {
                id: self.id,
                email: self.email.clone(),
            },
            _ => Actor::User {
                id: self.id,
                email: self.email.clone(),
            },
        }
    }
}

/// Where a session was opened from (shown in the session list).
#[derive(Default)]
pub struct Origin {
    pub ip: Option<String>,
    pub user_agent: Option<String>,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The stored id of a session: SHA-256 of the cookie value.
pub fn token_id(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

/// Creates a session row and returns the raw token (only ever sent to the client).
pub async fn create(db: &PgPool, user_id: i64, origin: Origin) -> ApiResult<String> {
    let mut raw = [0u8; 32];
    getrandom::fill(&mut raw).map_err(|e| ApiError::Internal(e.to_string()))?;
    let token = hex(&raw);
    let expires_at: DateTime<Utc> = Utc::now() + Duration::seconds(MAX_AGE_SECS);
    let user_agent = origin
        .user_agent
        .map(|ua| ua.chars().take(300).collect::<String>());
    sqlx::query(
        "INSERT INTO sessions (id, user_id, expires_at, ip, user_agent, last_seen_at)
         VALUES ($1, $2, $3, $4, $5, now())",
    )
    .bind(token_id(&token))
    .bind(user_id)
    .bind(expires_at)
    .bind(origin.ip)
    .bind(user_agent)
    .execute(db)
    .await?;
    Ok(token)
}

pub async fn delete(db: &PgPool, token: &str) -> ApiResult<()> {
    sqlx::query("DELETE FROM sessions WHERE id = $1")
        .bind(token_id(token))
        .execute(db)
        .await?;
    Ok(())
}

/// The login of a live session; disabled logins have none. Refreshes `last_seen_at` at most
/// once a minute.
pub async fn lookup(db: &PgPool, token: &str) -> ApiResult<Option<UserRow>> {
    let id = token_id(token);
    let row = sqlx::query_as::<_, UserRow>(
        "SELECT u.id, u.email, u.name, u.role, u.customer_id, c.name AS customer_name,
                u.totp_enabled_at IS NOT NULL AS totp_enabled,
                s.as_customer_id, ac.name AS as_customer_name, ac.email AS as_customer_email
         FROM sessions s
         JOIN users u ON u.id = s.user_id
         LEFT JOIN customers c ON c.id = u.customer_id
         LEFT JOIN customers ac ON ac.id = s.as_customer_id AND u.role IN ('admin', 'staff')
         WHERE s.id = $1 AND s.expires_at > now() AND u.disabled_at IS NULL",
    )
    .bind(&id)
    .fetch_optional(db)
    .await?;
    if row.is_some() {
        sqlx::query(
            "UPDATE sessions SET last_seen_at = now()
             WHERE id = $1 AND (last_seen_at IS NULL OR last_seen_at < now() - interval '1 minute')",
        )
        .bind(&id)
        .execute(db)
        .await?;
    }
    Ok(row)
}

/// Whether the session behind `token` is still live (not ended or expired, its login enabled)
/// and still acts as `actor`. [`super::require_auth`] ran only when a long-lived stream opened,
/// so the stream rechecks with this; access to the record is checked separately.
pub async fn still_acts_as(db: &PgPool, token: &str, actor: &Actor) -> bool {
    matches!(lookup(db, token).await, Ok(Some(user)) if user.actor() == *actor)
}

/// The session token of a request. Over HTTPS only the `__Host-` cookie counts: the plain name
/// could have been set by another site of the same domain.
pub fn token_from_headers(headers: &HeaderMap) -> Option<String> {
    cookie_value(headers, cookie_name(secure(headers)))
}

/// The first non-empty cookie called `name`.
pub fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.to_string())
        .filter(|v| !v.is_empty())
}

fn cookie_name(secure: bool) -> &'static str {
    if secure {
        SECURE_COOKIE_NAME
    } else {
        COOKIE_NAME
    }
}

/// HTTPS: configured (`METRIAL_SECURE_COOKIE=1`) or reported by the proxy
/// (`X-Forwarded-Proto: https`). Setting and reading the cookie must agree, so only the request
/// itself counts; a client that forges the header only changes its own cookie name.
pub fn secure(headers: &HeaderMap) -> bool {
    std::env::var("METRIAL_SECURE_COOKIE").as_deref() == Ok("1")
        || headers
            .get("x-forwarded-proto")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|p| p.eq_ignore_ascii_case("https"))
}

fn cookie(value: &str, max_age: i64, secure: bool) -> HeaderValue {
    let name = cookie_name(secure);
    let secure = if secure { "; Secure" } else { "" };
    HeaderValue::from_str(&format!(
        "{name}={value}; HttpOnly; SameSite=Strict; Path=/; Max-Age={max_age}{secure}"
    ))
    .expect("valid cookie header")
}

pub fn set_cookie(token: &str, headers: &HeaderMap) -> HeaderValue {
    cookie(token, MAX_AGE_SECS, secure(headers))
}

pub fn clear_cookie(headers: &HeaderMap) -> HeaderValue {
    cookie("", 0, secure(headers))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The session cookie is host-only (no `Domain`) and not scoped to a path: another host name
    /// of the same server (the database UI host) never receives it.
    #[test]
    fn the_session_cookie_is_host_only() {
        for value in [
            set_cookie("token", &HeaderMap::new()),
            clear_cookie(&HeaderMap::new()),
        ] {
            let text = value.to_str().unwrap().to_ascii_lowercase();
            assert!(!text.contains("domain="), "{text}");
            assert!(text.contains("httponly") && text.contains("samesite=strict"));
        }
    }

    fn row(role: &str, customer: Option<i64>, as_customer: Option<i64>) -> UserRow {
        UserRow {
            id: 1,
            email: "a@x.test".into(),
            name: "A".into(),
            role: role.into(),
            customer_id: customer,
            customer_name: None,
            totp_enabled: false,
            as_customer_id: as_customer,
            as_customer_name: None,
            as_customer_email: Some("c@x.test".into()),
        }
    }

    #[test]
    fn actors() {
        assert!(matches!(
            row("admin", None, None).actor(),
            Actor::User { id: 1, .. }
        ));
        assert_eq!(
            row("customer", Some(4), None).actor().customer_scope(),
            Some(4)
        );
        let imp = row("admin", None, Some(9)).actor();
        assert_eq!(imp.customer_scope(), Some(9));
        assert_eq!(imp.label(), "a@x.test as c@x.test");
        // Staff: unscoped, not an admin; logged in as a customer they are confined like one.
        let staff = row("staff", None, None).actor();
        assert!(matches!(staff, Actor::Staff { id: 1, .. }));
        assert!(staff.is_staff() && !staff.is_admin() && staff.customer_scope().is_none());
        let imp = row("staff", None, Some(9)).actor();
        assert_eq!(imp.customer_scope(), Some(9));
        assert_eq!(imp.label(), "a@x.test as c@x.test");
    }

    #[test]
    fn cookie_flags() {
        let c = cookie("abc", 10, true);
        let c = c.to_str().unwrap();
        assert!(c.contains("HttpOnly") && c.contains("SameSite=Strict") && c.ends_with("Secure"));
        let c = cookie("abc", 10, false);
        assert!(!c.to_str().unwrap().contains("Secure"));
    }

    /// Over HTTPS a cookie another site of the domain planted (plain name) is ignored, also
    /// when the browser sends it first.
    #[test]
    fn a_planted_cookie_does_not_count_over_https() {
        let mut h = HeaderMap::new();
        h.insert("x-forwarded-proto", HeaderValue::from_static("https"));
        let set = set_cookie("mine", &h);
        let set = set.to_str().unwrap();
        assert!(set.starts_with("__Host-metrial_session=mine;"), "{set}");
        assert!(
            set.contains("; Path=/;") && set.ends_with("; Secure"),
            "{set}"
        );
        h.insert(
            header::COOKIE,
            HeaderValue::from_static("metrial_session=planted"),
        );
        assert_eq!(token_from_headers(&h), None);
        h.insert(
            header::COOKIE,
            HeaderValue::from_static("metrial_session=planted; __Host-metrial_session=mine"),
        );
        assert_eq!(token_from_headers(&h).as_deref(), Some("mine"));
    }

    #[test]
    fn reads_the_cookie() {
        let mut h = HeaderMap::new();
        h.insert(
            header::COOKIE,
            HeaderValue::from_static("a=1; metrial_session=tok"),
        );
        assert_eq!(token_from_headers(&h).as_deref(), Some("tok"));
        h.insert(header::COOKIE, HeaderValue::from_static("metrial_session="));
        assert_eq!(token_from_headers(&h), None);
    }
}
