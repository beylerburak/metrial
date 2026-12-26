//! Set-password links: an invite for a new login, or a reset an admin hands out. The link is
//! emailed when outbound SMTP is configured; the admin can always copy it instead. Only the
//! SHA-256 of the token is stored.

use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use sqlx::{Postgres, Transaction};

use super::{check_password, find};
use crate::core::{Core, CoreError, CoreResult, actions::Entry, secret};

const BYTES: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Purpose {
    Invite,
    Reset,
}

impl Purpose {
    fn as_str(self) -> &'static str {
        match self {
            Purpose::Invite => "invite",
            Purpose::Reset => "reset",
        }
    }

    fn lifetime(self) -> Duration {
        match self {
            Purpose::Invite => Duration::days(7),
            Purpose::Reset => Duration::hours(24),
        }
    }
}

/// A freshly created link; `token` is never retrievable again.
#[derive(Debug, Serialize)]
pub struct Invite {
    pub token: String,
    /// `/invite/<token>`: the panel page that sets the password.
    pub path: String,
    pub expires_at: DateTime<Utc>,
    /// The link was emailed to the user (SMTP configured and the mail was accepted).
    pub emailed: bool,
    /// Why the email was not sent, when SMTP is configured but sending failed.
    pub email_error: Option<String>,
}

/// What the set-password page shows before the password is chosen.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct InviteInfo {
    pub email: String,
    pub name: String,
    pub purpose: String,
}

/// Replaces any earlier link of the user.
pub(crate) async fn create(
    tx: &mut Transaction<'_, Postgres>,
    user_id: i64,
    purpose: Purpose,
) -> CoreResult<Invite> {
    let token = secret::random_hex(BYTES)?;
    let expires_at = Utc::now() + purpose.lifetime();
    revoke(tx, user_id).await?;
    sqlx::query(
        "INSERT INTO user_invites (token_hash, user_id, purpose, expires_at) VALUES ($1, $2, $3, $4)",
    )
    .bind(secret::sha256_hex(&token))
    .bind(user_id)
    .bind(purpose.as_str())
    .bind(expires_at)
    .execute(&mut **tx)
    .await?;
    Ok(Invite {
        path: format!("/invite/{token}"),
        token,
        expires_at,
        emailed: false,
        email_error: None,
    })
}

/// Drops the user's open link: a password set another way or a disabled login ends it.
pub(crate) async fn revoke(tx: &mut Transaction<'_, Postgres>, user_id: i64) -> CoreResult<()> {
    sqlx::query("DELETE FROM user_invites WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Emails the link when SMTP and the public URL are configured. Never fails the caller: the
/// outcome is recorded on the invite (`emailed`, `email_error`).
pub(crate) async fn email(
    core: &Core,
    invite: &mut Invite,
    purpose: Purpose,
    to: &str,
    name: &str,
) {
    if !crate::core::settings::smtp_configured(core).await {
        return;
    }
    let Some(base) = crate::core::settings::public_url(core).await else {
        invite.email_error = Some("the public URL is not set".into());
        return;
    };
    let (subject, intro_en, intro_tr) = match purpose {
        Purpose::Invite => (
            "Your Metrial account / Metrial hesabiniz",
            "An account was created for you. Set your password with this link:",
            "Sizin icin bir hesap olusturuldu. Sifrenizi bu baglantiyla belirleyin:",
        ),
        Purpose::Reset => (
            "Reset your Metrial password / Metrial sifre sifirlama",
            "Set a new password with this link:",
            "Yeni sifrenizi bu baglantiyla belirleyin:",
        ),
    };
    let url = format!("{base}{}", invite.path);
    let body = format!(
        "Hello {name},\n\n{intro_en}\n{url}\n\nThe link is valid until {}.\n\n---\n\nMerhaba {name},\n\n{intro_tr}\n{url}\n\nBaglanti {} tarihine kadar gecerlidir.\n",
        invite.expires_at.format("%Y-%m-%d %H:%M UTC"),
        invite.expires_at.format("%Y-%m-%d %H:%M UTC"),
    );
    match crate::core::settings::send_mail(core, to, subject, &body).await {
        Ok(()) => invite.emailed = true,
        Err(e) => invite.email_error = Some(e.to_string()),
    }
}

fn well_formed(token: &str) -> bool {
    secret::is_hex(token, BYTES)
}

/// The login a valid, unexpired link belongs to.
pub async fn invite_info(core: &Core, token: &str) -> CoreResult<InviteInfo> {
    if !well_formed(token) {
        return Err(CoreError::not_found("invite"));
    }
    sqlx::query_as::<_, InviteInfo>(
        "SELECT u.email, u.name, i.purpose FROM user_invites i JOIN users u ON u.id = i.user_id
         WHERE i.token_hash = $1 AND i.expires_at > now() AND u.disabled_at IS NULL",
    )
    .bind(secret::sha256_hex(token))
    .fetch_optional(&core.db)
    .await?
    .ok_or_else(|| CoreError::not_found("invite"))
}

/// Sets the password through a link; the link is used up and all sessions end. The action
/// log shows the user themselves as the actor.
pub async fn accept_invite(core: &Core, token: &str, password: &str) -> CoreResult<()> {
    if !well_formed(token) {
        return Err(CoreError::not_found("invite"));
    }
    // Unauthenticated: an unknown link must not cost a password hash.
    invite_info(core, token).await?;
    let chosen = password.to_string();
    let hash = tokio::task::spawn_blocking(move || check_password(&chosen))
        .await
        .map_err(|e| CoreError::Internal(e.to_string()))??;
    let mut tx = core.db.begin().await?;
    let user_id: Option<i64> = sqlx::query_scalar(
        "DELETE FROM user_invites i USING users u
         WHERE i.token_hash = $1 AND u.id = i.user_id AND i.expires_at > now()
           AND u.disabled_at IS NULL
         RETURNING i.user_id",
    )
    .bind(secret::sha256_hex(token))
    .fetch_optional(&mut *tx)
    .await?;
    let Some(user_id) = user_id else {
        return Err(CoreError::not_found("invite"));
    };
    sqlx::query("UPDATE users SET password_hash = $1 WHERE id = $2")
        .bind(hash)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    let user = find(core, &user_id.to_string()).await?;
    let actor = super::session_actor(&user);
    let mut log = Entry::new("user.invite_accept");
    log.set_target("user", user.id);
    log.label(&user.email);
    log.finish(core, &actor, Ok(())).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_shape_and_lifetimes() {
        assert!(well_formed(&"a".repeat(64)));
        assert!(!well_formed("../x"));
        assert!(!well_formed(&"a".repeat(63)));
        assert!(Purpose::Invite.lifetime() > Purpose::Reset.lifetime());
    }
}
