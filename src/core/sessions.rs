//! Web sessions of a login: the "Sessions" list in the user menu, revoking them, and "log in
//! as customer" (a flag on the admin's own session). Sessions are created and looked up by
//! `crate::auth`; `session` arguments here are the stored session id (SHA-256 of the cookie).

use chrono::{DateTime, Utc};
use serde::Serialize;

use super::{Actor, Core, CoreError, CoreResult, access, actions::Entry, users::actor_user_id};

/// Length of the public session id (a prefix of the stored hash).
const PUBLIC_ID_CHARS: usize = 16;

#[derive(Debug, Serialize)]
pub struct SessionInfo {
    pub id: String,
    pub created_at: DateTime<Utc>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    pub current: bool,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: String,
    created_at: DateTime<Utc>,
    last_seen_at: Option<DateTime<Utc>>,
    ip: Option<String>,
    user_agent: Option<String>,
}

fn public_id(stored: &str) -> String {
    stored.chars().take(PUBLIC_ID_CHARS).collect()
}

fn user_of(actor: &Actor) -> CoreResult<i64> {
    actor_user_id(actor).ok_or_else(CoreError::forbidden)
}

/// The actor's live sessions, newest first; `current` marks the one making the request.
pub async fn list(core: &Core, actor: &Actor, current: &str) -> CoreResult<Vec<SessionInfo>> {
    let user = user_of(actor)?;
    let rows = sqlx::query_as::<_, Row>(
        "SELECT id, created_at, last_seen_at, ip, user_agent FROM sessions
         WHERE user_id = $1 AND expires_at > now() ORDER BY created_at DESC",
    )
    .bind(user)
    .fetch_all(&core.db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| SessionInfo {
            current: r.id == current,
            id: public_id(&r.id),
            created_at: r.created_at,
            last_seen_at: r.last_seen_at,
            ip: r.ip,
            user_agent: r.user_agent,
        })
        .collect())
}

/// Ends one of the actor's own sessions by its public id.
pub async fn revoke(core: &Core, actor: &Actor, id: &str) -> CoreResult<()> {
    let user = user_of(actor)?;
    let mut log = Entry::new("session.revoke");
    log.set_target("user", user);
    log.label(actor.label());
    let result = async {
        if id.len() != PUBLIC_ID_CHARS || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(CoreError::not_found("session"));
        }
        let done = sqlx::query("DELETE FROM sessions WHERE user_id = $1 AND starts_with(id, $2)")
            .bind(user)
            .bind(id.to_lowercase())
            .execute(&core.db)
            .await?;
        if done.rows_affected() == 0 {
            return Err(CoreError::not_found("session"));
        }
        Ok(())
    }
    .await;
    log.finish(core, actor, result).await
}

#[derive(Debug, Serialize)]
pub struct Revoked {
    pub revoked: u64,
}

/// Ends every session of the actor except `current`.
pub async fn revoke_others(core: &Core, actor: &Actor, current: &str) -> CoreResult<Revoked> {
    let user = user_of(actor)?;
    let mut log = Entry::new("session.revoke");
    log.set_target("user", user);
    log.label(actor.label());
    log.detail("others", true);
    let result = sqlx::query("DELETE FROM sessions WHERE user_id = $1 AND id <> $2")
        .bind(user)
        .bind(current)
        .execute(&core.db)
        .await
        .map(|r| Revoked {
            revoked: r.rows_affected(),
        })
        .map_err(CoreError::from);
    log.finish(core, actor, result).await
}

/// "Log in as customer": the admin's session acts as `customer_id` until
/// [`stop_impersonation`]. Every action meanwhile is logged as `<admin> as <customer>`.
pub async fn impersonate(
    core: &Core,
    actor: &Actor,
    session: &str,
    customer_id: i64,
) -> CoreResult<()> {
    access::require_operator(actor)?;
    let mut log = Entry::new("auth.impersonate");
    log.set_target("customer", customer_id);
    let result = async {
        let (Actor::User { id, .. } | Actor::Staff { id, .. }) = actor else {
            return Err(CoreError::invalid(
                "only a web session can log in as a customer",
            ));
        };
        let email: String = sqlx::query_scalar("SELECT email FROM customers WHERE id = $1")
            .bind(customer_id)
            .fetch_optional(&core.db)
            .await?
            .ok_or_else(|| CoreError::not_found("customer"))?;
        log.label(email);
        sqlx::query("UPDATE sessions SET as_customer_id = $1 WHERE id = $2 AND user_id = $3")
            .bind(customer_id)
            .bind(session)
            .bind(id)
            .execute(&core.db)
            .await?;
        Ok(())
    }
    .await;
    log.finish(core, actor, result).await
}

/// Back to the admin's own view. Logged with the impersonating actor.
pub async fn stop_impersonation(core: &Core, actor: &Actor, session: &str) -> CoreResult<()> {
    let Actor::Customer {
        id,
        customer_id,
        email,
        impersonator: Some(_),
    } = actor
    else {
        return Err(CoreError::conflict("not logged in as a customer"));
    };
    let mut log = Entry::new("auth.impersonate_stop");
    log.set_target("customer", customer_id);
    log.label(email);
    let result =
        sqlx::query("UPDATE sessions SET as_customer_id = NULL WHERE id = $1 AND user_id = $2")
            .bind(session)
            .bind(id)
            .execute(&core.db)
            .await
            .map(|_| ())
            .map_err(CoreError::from);
    log.finish(core, actor, result).await
}
