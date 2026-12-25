//! Panel logins: admins, staff (employees who work on every customer's subscriptions without
//! full admin power), and customer logins that see only their customer's subscriptions.

mod invite;
mod manage;
pub mod otp;
mod totp;

pub use invite::{Invite, InviteInfo, accept_invite, invite_info};
pub use manage::{ChangePassword, PasswordReset, change_password, reset_password, set_disabled};
pub use totp::{
    TotpEnabled, TotpEnrollment, totp_confirm, totp_disable, totp_enroll, totp_reset,
    verify_second_factor,
};

use chrono::{DateTime, Utc};
use serde::Serialize;

use super::{Actor, Core, CoreError, CoreResult, access, actions::Entry, as_id};
use crate::auth;

/// Verifies the signed-in user's current password behind the login limiter (see
/// `auth::limiter::check_current_password`).
fn verify_current_password(email: &str, password: &str, stored: &str) -> CoreResult<()> {
    let ok = auth::limiter::check_current_password(
        auth::limiter::global(),
        email,
        std::time::Instant::now(),
        || auth::verify_password(password, stored),
    )
    .map_err(|secs| {
        CoreError::invalid(format!("too many failed attempts, try again in {secs} s"))
    })?;
    if ok {
        Ok(())
    } else {
        Err(CoreError::invalid("the current password is wrong"))
    }
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct User {
    pub id: i64,
    pub email: String,
    pub name: String,
    pub created_at: DateTime<Utc>,
    /// `admin`, `staff` or `customer`.
    pub role: String,
    /// The customer a `customer` login belongs to.
    pub customer_id: Option<i64>,
    pub disabled: bool,
    pub totp_enabled: bool,
    /// False until an invited user sets a password.
    pub has_password: bool,
    pub last_login_at: Option<DateTime<Utc>>,
}

macro_rules! select {
    () => {
        "SELECT id, email, name, created_at, role, customer_id,
                disabled_at IS NOT NULL AS disabled, totp_enabled_at IS NOT NULL AS totp_enabled,
                password_hash <> '' AS has_password, last_login_at FROM users"
    };
}

/// The role of a panel (non-customer) login.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelRole {
    Admin,
    Staff,
}

impl PanelRole {
    pub fn as_str(self) -> &'static str {
        match self {
            PanelRole::Admin => "admin",
            PanelRole::Staff => "staff",
        }
    }

    pub fn parse(role: &str) -> CoreResult<Self> {
        match role.trim().to_lowercase().as_str() {
            "admin" => Ok(PanelRole::Admin),
            "staff" => Ok(PanelRole::Staff),
            _ => Err(CoreError::invalid("role must be admin or staff")),
        }
    }
}

/// Not `Deserialize`/`Debug` on purpose: carries a plain password.
pub struct NewUser {
    pub email: String,
    pub name: String,
    /// `None`: no password yet, the result carries an invite link instead.
    pub password: Option<String>,
    /// `Some`: a customer login of this customer (`role` must then be `None`).
    pub customer_id: Option<i64>,
    /// The role of a panel login (no customer): `None` is an admin.
    pub role: Option<PanelRole>,
}

/// A new login and, when it has no password yet, its invite link (shown once).
#[derive(Serialize)]
pub struct CreatedUser {
    pub user: User,
    pub invite: Option<Invite>,
}

pub const MIN_PASSWORD_CHARS: usize = 8;

pub(crate) fn check_password(password: &str) -> CoreResult<String> {
    if password.chars().count() < MIN_PASSWORD_CHARS {
        return Err(CoreError::invalid(format!(
            "password must be at least {MIN_PASSWORD_CHARS} characters"
        )));
    }
    auth::hash_password(password).map_err(CoreError::Internal)
}

pub async fn list(core: &Core) -> CoreResult<Vec<User>> {
    Ok(
        sqlx::query_as::<_, User>(concat!(select!(), " ORDER BY id"))
            .fetch_all(&core.db)
            .await?,
    )
}

/// The panel team: logins with role admin or staff (admin only).
pub async fn list_team(core: &Core, actor: &Actor) -> CoreResult<Vec<User>> {
    access::require_admin(actor)?;
    Ok(sqlx::query_as::<_, User>(concat!(
        select!(),
        " WHERE role IN ('admin', 'staff') ORDER BY id"
    ))
    .fetch_all(&core.db)
    .await?)
}

/// The logins of one customer (admins and staff).
pub async fn list_for_customer(
    core: &Core,
    actor: &Actor,
    customer_id: i64,
) -> CoreResult<Vec<User>> {
    access::require_operator(actor)?;
    Ok(
        sqlx::query_as::<_, User>(concat!(select!(), " WHERE customer_id = $1 ORDER BY id"))
            .bind(customer_id)
            .fetch_all(&core.db)
            .await?,
    )
}

/// One user by id or email.
pub async fn find(core: &Core, key: &str) -> CoreResult<User> {
    match as_id(key) {
        Some(id) => sqlx::query_as::<_, User>(concat!(select!(), " WHERE id = $1")).bind(id),
        None => sqlx::query_as::<_, User>(concat!(select!(), " WHERE email = $1"))
            .bind(key.trim().to_lowercase()),
    }
    .fetch_optional(&core.db)
    .await?
    .ok_or_else(|| CoreError::not_found("user"))
}

/// Creates a login. Customer logins (admins and staff); admin and staff logins (admins only).
pub async fn add(core: &Core, actor: &Actor, input: NewUser) -> CoreResult<CreatedUser> {
    if input.customer_id.is_some() {
        access::require_operator(actor)?;
    } else {
        access::require_admin(actor)?;
    }
    let mut log = Entry::new("user.add");
    let email = input.email.trim().to_lowercase();
    log.label(&email);
    log.detail("role", role_of(&input));
    if let Some(customer) = input.customer_id {
        log.detail("customer_id", customer);
    }
    let result = insert(core, email, input).await;
    if let Ok(created) = &result {
        log.set_target("user", created.user.id);
        log.detail("invite", created.invite.is_some());
        log.detail(
            "emailed",
            created.invite.as_ref().is_some_and(|i| i.emailed),
        );
    }
    log.finish(core, actor, result).await
}

fn role_of(input: &NewUser) -> &'static str {
    match (input.customer_id, input.role) {
        (Some(_), _) => "customer",
        (None, Some(role)) => role.as_str(),
        (None, None) => "admin",
    }
}

async fn insert(core: &Core, email: String, input: NewUser) -> CoreResult<CreatedUser> {
    if input.customer_id.is_some() && input.role.is_some() {
        return Err(CoreError::invalid(
            "a customer login has no panel role: give a role or a customer, not both",
        ));
    }
    let name = input.name.trim();
    if email.is_empty() || !email.contains('@') {
        return Err(CoreError::invalid("invalid email"));
    }
    if name.is_empty() {
        return Err(CoreError::invalid("name must not be empty"));
    }
    let hash = match &input.password {
        Some(p) => check_password(p)?,
        None => String::new(),
    };
    let role = role_of(&input);
    let mut tx = core.db.begin().await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, name, password_hash, role, customer_id)
         VALUES ($1, $2, $3, $4, $5) RETURNING id",
    )
    .bind(&email)
    .bind(name)
    .bind(hash)
    .bind(role)
    .bind(input.customer_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| match CoreError::from(e) {
        CoreError::Conflict(_) => CoreError::conflict("a user with this email already exists"),
        CoreError::Invalid(_) => CoreError::not_found("customer"),
        other => other,
    })?;
    let invite = match input.password {
        Some(_) => None,
        None => Some(invite::create(&mut tx, id, invite::Purpose::Invite).await?),
    };
    tx.commit().await?;
    let user = find(core, &id.to_string()).await?;
    let mut invite = invite;
    if let Some(i) = invite.as_mut() {
        invite::email(core, i, invite::Purpose::Invite, &user.email, &user.name).await;
    }
    Ok(CreatedUser { user, invite })
}

/// Refuses to leave the panel without an enabled admin.
pub(crate) async fn keep_an_admin(core: &Core, user: &User) -> CoreResult<()> {
    if user.role != "admin" || user.disabled {
        return Ok(());
    }
    let others: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM users WHERE role = 'admin' AND disabled_at IS NULL AND id <> $1",
    )
    .bind(user.id)
    .fetch_one(&core.db)
    .await?;
    if others == 0 {
        return Err(CoreError::conflict(
            "the last admin cannot be removed or disabled",
        ));
    }
    Ok(())
}

/// Removes a user (by id or email) and their sessions. Returns the removed user.
pub async fn remove(core: &Core, actor: &Actor, key: &str) -> CoreResult<User> {
    access::require_admin(actor)?;
    let mut log = Entry::new("user.remove");
    log.label(key.trim());
    let result = async {
        let user = find(core, key).await?;
        keep_an_admin(core, &user).await?;
        sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(user.id)
            .execute(&core.db)
            .await?;
        Ok(user)
    }
    .await;
    if let Ok(user) = &result {
        log.set_target("user", user.id);
        log.label(&user.email);
    }
    log.finish(core, actor, result).await
}

/// The user id behind a session actor (an impersonating admin's or staff's own id).
pub fn actor_user_id(actor: &Actor) -> Option<i64> {
    match actor {
        Actor::User { id, .. } | Actor::Staff { id, .. } | Actor::Customer { id, .. } => Some(*id),
        _ => None,
    }
}

/// The actor a login's own session acts as (no impersonation).
pub(crate) fn session_actor(user: &User) -> Actor {
    match (user.role.as_str(), user.customer_id) {
        ("customer", Some(customer_id)) => Actor::Customer {
            id: user.id,
            email: user.email.clone(),
            customer_id,
            impersonator: None,
        },
        ("staff", _) => Actor::Staff {
            id: user.id,
            email: user.email.clone(),
        },
        _ => Actor::User {
            id: user.id,
            email: user.email.clone(),
        },
    }
}

/// May `actor` manage (disable, reset the password or 2FA of) this login? Customer logins:
/// admins and staff. Admin and staff logins: admins only.
pub(crate) fn may_manage(actor: &Actor, user: &User) -> CoreResult<()> {
    if user.role == "customer" {
        access::require_operator(actor)
    } else {
        access::require_admin(actor)
    }
}

/// Refuses a login (session or its API token) acting on itself where the administrative
/// operation asks for no current password; `instead` says where to do it with one.
pub(crate) fn not_own_login(actor: &Actor, id: i64, instead: &str) -> CoreResult<()> {
    let own = match actor {
        Actor::StaffToken { user_id, .. } => Some(*user_id),
        _ => actor_user_id(actor),
    };
    if own == Some(id) {
        return Err(CoreError::conflict(format!(
            "this is your own login: {instead} on your account page, with your current password"
        )));
    }
    Ok(())
}

/// The actor's own login for account changes (password, 2FA). An admin acting as a customer
/// cannot change accounts that way.
pub(crate) fn self_id(actor: &Actor) -> CoreResult<i64> {
    match actor {
        Actor::User { id, .. }
        | Actor::Staff { id, .. }
        | Actor::Customer {
            id,
            impersonator: None,
            ..
        } => Ok(*id),
        _ => Err(CoreError::forbidden()),
    }
}
