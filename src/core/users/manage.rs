//! Admin (and, for customer logins, staff) actions on a login (disable, password reset) and changing one's own password.

use serde::Serialize;

use super::{
    Invite, User, actor_user_id, check_password, find, invite, keep_an_admin, may_manage, self_id,
};
use crate::core::{Actor, Core, CoreError, CoreResult, access, actions::Entry};

/// Disables (ends all sessions, login refused) or enables a login.
pub async fn set_disabled(core: &Core, actor: &Actor, id: i64, disabled: bool) -> CoreResult<User> {
    access::require_operator(actor)?;
    let mut log = Entry::new(if disabled {
        "user.disable"
    } else {
        "user.enable"
    });
    log.set_target("user", id);
    let result = async {
        let user = find(core, &id.to_string()).await?;
        log.label(&user.email);
        may_manage(actor, &user)?;
        if disabled {
            if actor_user_id(actor) == Some(id) {
                return Err(CoreError::conflict("you cannot disable your own login"));
            }
            keep_an_admin(core, &user).await?;
        }
        let mut tx = core.db.begin().await?;
        sqlx::query(
            "UPDATE users SET disabled_at = CASE WHEN $2 THEN coalesce(disabled_at, now()) END
             WHERE id = $1",
        )
        .bind(id)
        .bind(disabled)
        .execute(&mut *tx)
        .await?;
        if disabled {
            sqlx::query("DELETE FROM sessions WHERE user_id = $1")
                .bind(id)
                .execute(&mut *tx)
                .await?;
            invite::revoke(&mut tx, id).await?;
        }
        tx.commit().await?;
        find(core, &id.to_string()).await
    }
    .await;
    log.finish(core, actor, result).await
}

/// `invite` is the reset link when no password was given.
#[derive(Serialize)]
pub struct PasswordReset {
    pub invite: Option<Invite>,
}

/// Sets a new password (ends all sessions of the user) or, without one, creates a reset link
/// (valid 24 hours; the old password keeps working until the link is used).
pub async fn reset_password(
    core: &Core,
    actor: &Actor,
    id: i64,
    password: Option<String>,
) -> CoreResult<PasswordReset> {
    access::require_operator(actor)?;
    let mut log = Entry::new("user.password_reset");
    log.set_target("user", id);
    log.detail("link", password.is_none());
    let result = async {
        let user = find(core, &id.to_string()).await?;
        log.label(&user.email);
        may_manage(actor, &user)?;
        // A link would do as well as a password: both refused. The root CLI is not a login.
        super::not_own_login(actor, id, "change your password")?;
        let mut tx = core.db.begin().await?;
        let invite = match password {
            Some(p) => {
                let hash = check_password(&p)?;
                sqlx::query("UPDATE users SET password_hash = $1 WHERE id = $2")
                    .bind(hash)
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
                sqlx::query("DELETE FROM sessions WHERE user_id = $1")
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
                invite::revoke(&mut tx, id).await?;
                None
            }
            None => Some(invite::create(&mut tx, id, invite::Purpose::Reset).await?),
        };
        tx.commit().await?;
        let mut invite = invite;
        if let Some(i) = invite.as_mut() {
            invite::email(core, i, invite::Purpose::Reset, &user.email, &user.name).await;
            log.detail("emailed", i.emailed);
        }
        Ok(PasswordReset { invite })
    }
    .await;
    log.finish(core, actor, result).await
}

/// Not `Deserialize`/`Debug` on purpose: carries plain passwords.
pub struct ChangePassword {
    pub current: String,
    pub password: String,
    /// The session making the change (its id); every other session of the user ends.
    pub keep_session: Option<String>,
}

/// Changes the actor's own password.
pub async fn change_password(core: &Core, actor: &Actor, input: ChangePassword) -> CoreResult<()> {
    let id = self_id(actor)?;
    let mut log = Entry::new("user.password_change");
    log.set_target("user", id);
    let result = async {
        let (stored, email): (String, String) =
            sqlx::query_as("SELECT password_hash, email FROM users WHERE id = $1")
                .bind(id)
                .fetch_optional(&core.db)
                .await?
                .ok_or_else(|| CoreError::not_found("user"))?;
        super::verify_current_password(&email, &input.current, &stored)?;
        let hash = check_password(&input.password)?;
        let mut tx = core.db.begin().await?;
        sqlx::query("UPDATE users SET password_hash = $1 WHERE id = $2")
            .bind(hash)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM sessions WHERE user_id = $1 AND id IS DISTINCT FROM $2")
            .bind(id)
            .bind(&input.keep_session)
            .execute(&mut *tx)
            .await?;
        invite::revoke(&mut tx, id).await?;
        tx.commit().await?;
        Ok(())
    }
    .await;
    log.finish(core, actor, result).await
}
