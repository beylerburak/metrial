//! Optional TOTP second factor for any login, with single-use recovery codes.

use serde::Serialize;

use super::{find, otp, self_id};
use crate::auth;
use crate::core::{Actor, Core, CoreError, CoreResult, access, actions::Entry, crypto, secret};

const RECOVERY_CODES: usize = 10;
const ISSUER: &str = "metrial";

/// Shown while enrolling: the secret for manual entry and the same as QR code.
#[derive(Debug, Serialize)]
pub struct TotpEnrollment {
    pub secret: String,
    pub otpauth_url: String,
    pub qr_svg: String,
}

/// Shown once after enabling.
#[derive(Debug, Serialize)]
pub struct TotpEnabled {
    pub recovery_codes: Vec<String>,
}

#[derive(sqlx::FromRow)]
struct TotpState {
    email: String,
    password_hash: String,
    totp_secret: Option<String>,
    enabled: bool,
    totp_last_step: Option<i64>,
}

async fn state(core: &Core, id: i64) -> CoreResult<TotpState> {
    sqlx::query_as::<_, TotpState>(
        "SELECT email, password_hash, totp_secret, totp_enabled_at IS NOT NULL AS enabled,
                totp_last_step FROM users WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&core.db)
    .await?
    .ok_or_else(|| CoreError::not_found("user"))
    .and_then(|mut st| {
        // Stored encrypted; rows written before encryption still hold plain base32.
        if let Some(stored) = st.totp_secret.as_deref()
            && crypto::is_encrypted(stored)
        {
            st.totp_secret = Some(crypto::decrypt(stored)?);
        }
        Ok(st)
    })
}

fn now_step() -> i64 {
    otp::step_of(chrono::Utc::now().timestamp())
}

/// Starts (or restarts) enrollment with a new secret; nothing changes at login until
/// [`totp_confirm`].
pub async fn totp_enroll(core: &Core, actor: &Actor) -> CoreResult<TotpEnrollment> {
    let id = self_id(actor)?;
    let st = state(core, id).await?;
    if st.enabled {
        return Err(CoreError::conflict(
            "two-factor authentication is already on",
        ));
    }
    let mut raw = [0u8; otp::SECRET_BYTES];
    getrandom::fill(&mut raw).map_err(|e| CoreError::Internal(e.to_string()))?;
    let secret = otp::base32_encode(&raw);
    sqlx::query("UPDATE users SET totp_secret = $1 WHERE id = $2 AND totp_enabled_at IS NULL")
        .bind(crypto::encrypt(&secret)?)
        .bind(id)
        .execute(&core.db)
        .await?;
    let otpauth_url = otp::otpauth_url(ISSUER, &st.email, &secret);
    let qr_svg = otp::qr_svg(&otpauth_url)
        .ok_or_else(|| CoreError::Internal("cannot render QR code".into()))?;
    Ok(TotpEnrollment {
        secret,
        otpauth_url,
        qr_svg,
    })
}

/// Turns 2FA on with a code from the app; returns fresh recovery codes.
pub async fn totp_confirm(core: &Core, actor: &Actor, code: &str) -> CoreResult<TotpEnabled> {
    let id = self_id(actor)?;
    let mut log = Entry::new("user.totp_enable");
    log.set_target("user", id);
    let result = async {
        let st = state(core, id).await?;
        log.label(&st.email);
        if st.enabled {
            return Err(CoreError::conflict(
                "two-factor authentication is already on",
            ));
        }
        let secret = st
            .totp_secret
            .as_deref()
            .and_then(otp::base32_decode)
            .ok_or_else(|| CoreError::conflict("start the two-factor setup first"))?;
        let step = otp::verify(&secret, code, now_step(), None)
            .ok_or_else(|| CoreError::invalid("invalid code"))?;
        let mut tx = core.db.begin().await?;
        sqlx::query("UPDATE users SET totp_enabled_at = now(), totp_last_step = $2 WHERE id = $1")
            .bind(id)
            .bind(step)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM user_recovery_codes WHERE user_id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        let mut codes = Vec::with_capacity(RECOVERY_CODES);
        for _ in 0..RECOVERY_CODES {
            let raw = secret::random_hex(5)?;
            let code = format!("{}-{}", &raw[..5], &raw[5..]);
            sqlx::query("INSERT INTO user_recovery_codes (user_id, code_hash) VALUES ($1, $2)")
                .bind(id)
                .bind(secret::sha256_hex(&normalize_recovery(&code)))
                .execute(&mut *tx)
                .await?;
            codes.push(code);
        }
        tx.commit().await?;
        Ok(TotpEnabled {
            recovery_codes: codes,
        })
    }
    .await;
    log.finish(core, actor, result).await
}

/// Turns the actor's own 2FA off; needs the password.
pub async fn totp_disable(core: &Core, actor: &Actor, password: &str) -> CoreResult<()> {
    let id = self_id(actor)?;
    let mut log = Entry::new("user.totp_disable");
    log.set_target("user", id);
    let result = async {
        let st = state(core, id).await?;
        log.label(&st.email);
        if !auth::verify_password(password, &st.password_hash) {
            return Err(CoreError::invalid("the current password is wrong"));
        }
        clear(core, id).await
    }
    .await;
    log.finish(core, actor, result).await
}

/// Admin (staff: customer logins only): removes a user's 2FA (lost phone and recovery codes).
pub async fn totp_reset(core: &Core, actor: &Actor, id: i64) -> CoreResult<super::User> {
    access::require_operator(actor)?;
    let mut log = Entry::new("user.totp_reset");
    log.set_target("user", id);
    let result = async {
        let user = find(core, &id.to_string()).await?;
        log.label(&user.email);
        super::may_manage(actor, &user)?;
        clear(core, id).await?;
        find(core, &id.to_string()).await
    }
    .await;
    log.finish(core, actor, result).await
}

async fn clear(core: &Core, id: i64) -> CoreResult<()> {
    let mut tx = core.db.begin().await?;
    sqlx::query(
        "UPDATE users SET totp_secret = NULL, totp_enabled_at = NULL, totp_last_step = NULL
         WHERE id = $1",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM user_recovery_codes WHERE user_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

fn normalize_recovery(code: &str) -> String {
    code.trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

/// Login check of a 6-digit code or a recovery code (used up on success). Not an action-log
/// write: logins are not logged.
pub async fn verify_second_factor(core: &Core, user_id: i64, code: &str) -> CoreResult<bool> {
    let st = state(core, user_id).await?;
    let Some(secret) = st.totp_secret.as_deref().and_then(otp::base32_decode) else {
        return Ok(false);
    };
    if let Some(step) = otp::verify(&secret, code, now_step(), st.totp_last_step) {
        // Conditional update: two parallel logins cannot both use the same step.
        let done = sqlx::query(
            "UPDATE users SET totp_last_step = $2
             WHERE id = $1 AND (totp_last_step IS NULL OR totp_last_step < $2)",
        )
        .bind(user_id)
        .bind(step)
        .execute(&core.db)
        .await?;
        return Ok(done.rows_affected() == 1);
    }
    let normalized = normalize_recovery(code);
    if normalized.len() != 10 {
        return Ok(false);
    }
    let used = sqlx::query(
        "UPDATE user_recovery_codes SET used_at = now()
         WHERE user_id = $1 AND code_hash = $2 AND used_at IS NULL",
    )
    .bind(user_id)
    .bind(secret::sha256_hex(&normalized))
    .execute(&core.db)
    .await?;
    Ok(used.rows_affected() == 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_codes_normalize() {
        assert_eq!(normalize_recovery(" AB12c-3d4E5 "), "ab12c3d4e5");
    }
}
