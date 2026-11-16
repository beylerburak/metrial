//! Mailboxes: create (within the plan's `max_mailboxes` and disk), password, quota and
//! auto-reply, remove with the stored mail.

use argon2::{Argon2, password_hash::PasswordHasher};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;

use super::{Mailbox, Target, apply, get_mailbox, lock_target, remove_data};
use crate::core::{Actor, Core, CoreError, CoreResult, access, actions::Entry, some};
use crate::hosting::mail::{
    Layout,
    validate::{valid_body, valid_local_part, valid_subject},
};

/// Quota of a new mailbox unless given (or less when the plan's disk is nearly allocated).
pub const DEFAULT_QUOTA_MB: i32 = 1024;
/// Largest quota: 1 TiB.
pub const MAX_QUOTA_MB: i32 = 1_048_576;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewMailbox {
    #[serde(default)]
    pub domain_id: i64,
    /// The part before `@`.
    pub local_part: String,
    /// Omitted: a password is generated and returned once.
    #[serde(default)]
    pub password: Option<String>,
    /// MB; default 1024 (or what is left of the plan's disk). 0 = unlimited (plans without a
    /// disk limit only).
    #[serde(default)]
    pub quota_mb: Option<i32>,
    /// `metrial` (default) or `plesk` (admins; see [`MailboxChanges::client_layout`]).
    #[serde(default)]
    pub client_layout: Option<String>,
}

/// A mailbox with the password generated for it, shown once and never stored in clear.
#[derive(Debug, Serialize)]
pub struct MailboxCredentials {
    #[serde(flatten)]
    pub mailbox: Mailbox,
    /// Only when the panel generated it.
    pub password: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutoReplyInput {
    pub enabled: Option<bool>,
    pub subject: Option<String>,
    pub body: Option<String>,
    /// Last day it is sent; `null` = no end.
    #[serde(default, deserialize_with = "some")]
    pub until: Option<Option<NaiveDate>>,
}

/// Forwarding of a mailbox; fields left out stay as they are.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ForwardInput {
    /// Addresses (local or external) that get a copy of every incoming message; replaces the
    /// stored list, `[]` turns forwarding off (and a copy is kept again).
    pub to: Option<Vec<String>>,
    /// Also deliver to the mailbox itself (default on). Needs forward targets to be turned off.
    pub keep_copy: Option<bool>,
}

/// A change of a mailbox; fields left out stay as they are.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MailboxChanges {
    #[serde(default)]
    pub id: i64,
    pub quota_mb: Option<i32>,
    pub autoreply: Option<AutoReplyInput>,
    pub forward: Option<ForwardInput>,
    /// `metrial` or `plesk`: the folder layout (`INBOX.` prefix, `Spam`) and POP3 ids the
    /// mailbox's clients see. Admins only: switching it under a client looks like renamed folders.
    #[serde(default)]
    pub client_layout: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetPassword {
    #[serde(default)]
    pub id: i64,
    /// Omitted: a new one is generated and returned once.
    #[serde(default)]
    pub password: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveMailbox {
    #[serde(default)]
    pub id: i64,
    /// Must equal the address.
    pub confirm: String,
}

fn check_password(p: &str) -> CoreResult<()> {
    let n = p.chars().count();
    if !(8..=128).contains(&n) || p.chars().any(char::is_control) {
        return Err(CoreError::invalid(
            "the password must be 8 to 128 characters without control characters",
        ));
    }
    Ok(())
}

/// 20 characters from an alphabet without look-alikes (about 115 bits).
fn generate_password() -> CoreResult<String> {
    const ALPHABET: &[u8] = b"abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut raw = [0u8; 20];
    getrandom::fill(&mut raw).map_err(|e| CoreError::Internal(e.to_string()))?;
    // 256 % 56 bias is negligible for a 20-character password.
    Ok(raw
        .iter()
        .map(|b| ALPHABET[*b as usize % ALPHABET.len()] as char)
        .collect())
}

/// Dovecot's `{ARGON2ID}` scheme: the PHC string Dovecot verifies with libsodium.
fn hash_password(p: &str) -> CoreResult<String> {
    let phc = Argon2::default()
        .hash_password(p.as_bytes())
        .map_err(|e| CoreError::Internal(e.to_string()))?;
    Ok(format!("{{ARGON2ID}}{phc}"))
}

/// The CRAM-MD5/DIGEST-MD5 hashes of a password, encrypted for the table (rendered only while
/// `mail_legacy_auth` is on; see `hosting::mail::legacy`).
fn legacy_hashes(address: &str, p: &str) -> CoreResult<String> {
    crate::core::crypto::encrypt(&crate::hosting::mail::legacy::hashes(address, p).encode())
}

/// A password taken over from another server (import): kept as it is, even when it is
/// shorter than the panel's own rule, so users keep logging in. 1 to 1024 bytes, no control
/// characters.
fn check_imported_password(p: &str) -> CoreResult<()> {
    if p.is_empty() || p.len() > 1024 || p.chars().any(char::is_control) {
        return Err(CoreError::invalid("the imported password cannot be used"));
    }
    Ok(())
}

/// How a given password is checked.
#[derive(Clone, Copy, PartialEq)]
enum Policy {
    Panel,
    Imported,
}

/// The password to set and whether it was generated.
fn password(given: Option<String>) -> CoreResult<(String, bool)> {
    password_with(given, Policy::Panel)
}

fn password_with(given: Option<String>, policy: Policy) -> CoreResult<(String, bool)> {
    match given {
        Some(p) => {
            match policy {
                Policy::Panel => check_password(&p)?,
                Policy::Imported => check_imported_password(&p)?,
            }
            Ok((p, false))
        }
        None if policy == Policy::Imported => Err(CoreError::invalid(
            "an imported mailbox needs the password it had on the source (none was read)",
        )),
        None => Ok((generate_password()?, true)),
    }
}

/// Checks `quota` (MB, `0` = unlimited within the subscription's disk). Allocations are not
/// summed: an explicit quota only has to fit the plan's disk (`disk_mb`, 0 = no disk limit); the
/// shared pool is bounded by [`effective_quota_mb`] and the creation gate.
pub(super) fn check_quota(disk_mb: i32, quota: i32) -> CoreResult<()> {
    if !(0..=MAX_QUOTA_MB).contains(&quota) {
        return Err(CoreError::invalid(format!(
            "the quota must be 0 to {MAX_QUOTA_MB} MB"
        )));
    }
    if disk_mb > 0 && quota > disk_mb {
        return Err(CoreError::invalid(format!(
            "the quota cannot exceed the plan's disk of {disk_mb} MB"
        )));
    }
    Ok(())
}

/// The default quota: [`DEFAULT_QUOTA_MB`], at most the plan's disk.
fn default_quota(disk_mb: i32) -> i32 {
    if disk_mb == 0 {
        DEFAULT_QUOTA_MB
    } else {
        DEFAULT_QUOTA_MB.min(disk_mb)
    }
}

/// The quota Dovecot enforces (MB, `0` = none): an unlimited mailbox (`0`) in a subscription
/// with a disk limit may use the whole subscription disk, never more.
pub(crate) fn effective_quota_mb(quota_mb: i32, disk_mb: i32) -> i32 {
    if quota_mb == 0 {
        disk_mb.max(0)
    } else {
        quota_mb
    }
}

/// Whole-subscription gate for a new mailbox: refused when mail plus the home's files already
/// use the plan's disk (`disk_mb`, 0 = no limit).
pub(super) fn check_disk_room(disk_mb: i32, used_bytes: u64) -> CoreResult<()> {
    if disk_mb > 0 && used_bytes >= (disk_mb as u64) * 1024 * 1024 {
        return Err(CoreError::conflict(
            "the subscription's disk is full, so no new mailbox can be added",
        ));
    }
    Ok(())
}

/// Mailbox and alias addresses share one namespace per domain.
pub(super) async fn address_free(
    conn: &mut PgConnection,
    domain_id: i64,
    local: &str,
) -> CoreResult<()> {
    let (mailbox, alias): (bool, bool) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM mailboxes WHERE domain_id = $1 AND local_part = $2),
                EXISTS (SELECT 1 FROM mail_aliases WHERE domain_id = $1 AND local_part = $2)",
    )
    .bind(domain_id)
    .bind(local)
    .fetch_one(conn)
    .await?;
    if mailbox {
        return Err(CoreError::conflict("a mailbox with this address exists"));
    }
    if alias {
        return Err(CoreError::conflict("an alias with this address exists"));
    }
    Ok(())
}

pub(super) fn local_part(raw: &str) -> CoreResult<String> {
    let l = raw.trim().to_lowercase();
    if !valid_local_part(&l) {
        return Err(CoreError::invalid(
            "invalid address: use a-z, 0-9, dot, - and _ before the @",
        ));
    }
    Ok(l)
}

fn label(log: &mut Entry, t: &Target, local: &str) {
    log.label(format!("{local}@{}", t.name));
    log.set_subscription(t.subscription_id);
}

/// Creates a mailbox. Returns it with the generated password (once), if one was generated.
pub async fn create_mailbox(
    core: &Core,
    actor: &Actor,
    input: NewMailbox,
) -> CoreResult<MailboxCredentials> {
    access::domain(core, actor, input.domain_id).await?;
    let mut log = Entry::new("mailbox.create");
    log.set_target("domain", input.domain_id);
    log.detail("generated_password", input.password.is_none());
    let result = match input.client_layout {
        // The layout is an admin decision (see `MailboxChanges::client_layout`).
        Some(_) if access::require_admin(actor).is_err() => Err(CoreError::forbidden()),
        _ => insert(core, &mut log, input, Policy::Panel).await,
    };
    match result {
        Ok((id, password)) => {
            log.finish(core, actor, Ok(())).await?;
            Ok(MailboxCredentials {
                mailbox: get_mailbox(core, id).await?,
                password,
            })
        }
        Err(e) => log.finish(core, actor, Err(e)).await,
    }
}

/// Import: creates a mailbox with the password it had on the source server (see
/// [`check_imported_password`]). Without that password it is refused: an import never makes one
/// up. Logged as `mailbox.create` with `imported: true`.
pub async fn create_imported_mailbox(
    core: &Core,
    actor: &Actor,
    input: NewMailbox,
) -> CoreResult<Mailbox> {
    access::domain(core, actor, input.domain_id).await?;
    let mut log = Entry::new("mailbox.create");
    log.set_target("domain", input.domain_id);
    log.detail("imported", true);
    let result = insert(core, &mut log, input, Policy::Imported).await;
    let (id, _) = log.finish(core, actor, result).await?;
    get_mailbox(core, id).await
}

/// Import: sets the password a mailbox had on the source server (a resumed import).
pub async fn set_imported_password(
    core: &Core,
    actor: &Actor,
    id: i64,
    password: String,
) -> CoreResult<()> {
    access::mailbox(core, actor, id).await?;
    let mut log = Entry::new("mailbox.password");
    log.set_target("mailbox", id);
    log.detail("imported", true);
    let result = async {
        check_imported_password(&password)?;
        let mut tx = core.db.begin().await?;
        let (t, row) = lock(&mut tx, id).await?;
        label(&mut log, &t, &row.local_part);
        sqlx::query(
            "UPDATE mailboxes SET password_hash = $2, legacy_hashes = $3, updated_at = now()
             WHERE id = $1",
        )
        .bind(id)
        .bind(hash_password(&password)?)
        .bind(legacy_hashes(
            &format!("{}@{}", row.local_part, t.name),
            &password,
        )?)
        .execute(&mut *tx)
        .await?;
        apply(core, &mut tx).await?;
        tx.commit().await?;
        Ok(())
    }
    .await;
    log.finish(core, actor, result).await
}

async fn insert(
    core: &Core,
    log: &mut Entry,
    input: NewMailbox,
    policy: Policy,
) -> CoreResult<(i64, Option<String>)> {
    let local = local_part(&input.local_part)?;
    let (pw, generated) = password_with(input.password, policy)?;
    let mut tx = core.db.begin().await?;
    let t = lock_target(&mut tx, input.domain_id).await?;
    label(log, &t, &local);
    t.require_mail()?;
    let count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM mailboxes m JOIN domains d ON d.id = m.domain_id
         WHERE d.subscription_id = $1",
    )
    .bind(t.subscription_id)
    .fetch_one(&mut *tx)
    .await?;
    crate::core::plans::check_room(t.max_mailboxes, count, "mailbox(es) for this subscription")?;
    address_free(&mut tx, t.domain_id, &local).await?;
    let quota = input.quota_mb.unwrap_or_else(|| default_quota(t.disk_mb));
    check_quota(t.disk_mb, quota)?;
    if policy == Policy::Panel && t.disk_mb > 0 {
        let used = super::subscription_used_bytes(core, t.subscription_id).await;
        check_disk_room(t.disk_mb, used)?;
    }
    log.detail("quota_mb", quota);
    let hash = hash_password(&pw)?;
    let legacy = legacy_hashes(&format!("{local}@{}", t.name), &pw)?;
    let layout = match input.client_layout.as_deref() {
        None => "metrial",
        Some(l) => Layout::parse(l)
            .ok_or_else(|| CoreError::invalid("client_layout: metrial or plesk"))?
            .as_str(),
    };
    log.detail("client_layout", layout);
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO mailboxes (domain_id, local_part, password_hash, quota_mb, legacy_hashes,
                                client_layout)
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
    )
    .bind(t.domain_id)
    .bind(&local)
    .bind(&hash)
    .bind(quota)
    .bind(&legacy)
    .bind(layout)
    .fetch_one(&mut *tx)
    .await?;
    log.set_target("mailbox", id);
    apply(core, &mut tx).await?;
    tx.commit().await?;
    Ok((id, generated.then_some(pw)))
}

#[derive(sqlx::FromRow)]
struct Row {
    local_part: String,
    quota_mb: i32,
    autoreply_enabled: bool,
    autoreply_subject: String,
    autoreply_body: String,
    autoreply_until: Option<NaiveDate>,
    forward_to: Vec<String>,
    forward_keep_copy: bool,
}

/// Locks the mailbox's subscription and the mail state; returns the target and the row.
async fn lock(conn: &mut PgConnection, id: i64) -> CoreResult<(Target, Row)> {
    let domain_id: i64 = sqlx::query_scalar("SELECT domain_id FROM mailboxes WHERE id = $1")
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| CoreError::not_found("mailbox"))?;
    let t = lock_target(conn, domain_id).await?;
    let row = sqlx::query_as::<_, Row>(
        "SELECT local_part, quota_mb, autoreply_enabled, autoreply_subject,
                autoreply_body, autoreply_until, forward_to, forward_keep_copy
         FROM mailboxes WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| CoreError::not_found("mailbox"))?;
    Ok((t, row))
}

/// Sets a new password (given or generated). Returns the generated one once.
pub async fn set_password(
    core: &Core,
    actor: &Actor,
    input: SetPassword,
) -> CoreResult<MailboxCredentials> {
    access::mailbox(core, actor, input.id).await?;
    let mut log = Entry::new("mailbox.password");
    log.set_target("mailbox", input.id);
    log.detail("generated_password", input.password.is_none());
    let id = input.id;
    let result = async {
        let (pw, generated) = password(input.password)?;
        let mut tx = core.db.begin().await?;
        let (t, row) = lock(&mut tx, id).await?;
        label(&mut log, &t, &row.local_part);
        sqlx::query(
            "UPDATE mailboxes SET password_hash = $2, legacy_hashes = $3, updated_at = now()
             WHERE id = $1",
        )
        .bind(id)
        .bind(hash_password(&pw)?)
        .bind(legacy_hashes(
            &format!("{}@{}", row.local_part, t.name),
            &pw,
        )?)
        .execute(&mut *tx)
        .await?;
        apply(core, &mut tx).await?;
        tx.commit().await?;
        Ok(generated.then_some(pw))
    }
    .await;
    let password = log.finish(core, actor, result).await?;
    Ok(MailboxCredentials {
        mailbox: get_mailbox(core, id).await?,
        password,
    })
}

/// The auto-reply after applying `input` to the stored one; checked.
fn merge_autoreply(
    row: &Row,
    input: Option<AutoReplyInput>,
) -> CoreResult<(bool, String, String, Option<NaiveDate>)> {
    let i = input.unwrap_or_default();
    let enabled = i.enabled.unwrap_or(row.autoreply_enabled);
    let subject = i
        .subject
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| row.autoreply_subject.clone());
    let body = i.body.unwrap_or_else(|| row.autoreply_body.clone());
    let until = i.until.unwrap_or(row.autoreply_until);
    if !valid_subject(&subject) {
        return Err(CoreError::invalid(
            "the auto-reply subject must be one line of at most 200 characters",
        ));
    }
    if !valid_body(&body) {
        return Err(CoreError::invalid(
            "the auto-reply text must be at most 4000 characters",
        ));
    }
    if enabled && (subject.is_empty() || body.trim().is_empty()) {
        return Err(CoreError::invalid(
            "an auto-reply needs a subject and a text",
        ));
    }
    Ok((enabled, subject, body, until))
}

/// The forwarding after applying `input` to the stored one; checked. Without targets the
/// mailbox delivers to itself, so a copy is always kept then (and turning the copy off with no
/// targets is refused instead of ignored).
fn merge_forward(
    row: &Row,
    address: &str,
    input: Option<ForwardInput>,
) -> CoreResult<(Vec<String>, bool)> {
    let i = input.unwrap_or_default();
    let to = match i.to {
        Some(raw) => super::domains::targets(&raw, Some(address))?,
        None => row.forward_to.clone(),
    };
    let keep_copy = i.keep_copy.unwrap_or(row.forward_keep_copy);
    if to.is_empty() {
        if i.keep_copy == Some(false) {
            return Err(CoreError::invalid(
                "a mailbox without forward targets always keeps its mail",
            ));
        }
        return Ok((to, true));
    }
    Ok((to, keep_copy))
}

/// Changes quota, auto-reply and/or forwarding.
pub async fn update_mailbox(core: &Core, actor: &Actor, ch: MailboxChanges) -> CoreResult<Mailbox> {
    access::mailbox(core, actor, ch.id).await?;
    let mut log = Entry::new("mailbox.update");
    log.set_target("mailbox", ch.id);
    if let Some(q) = ch.quota_mb {
        log.detail("quota_mb", q);
    }
    if let Some(enabled) = ch.autoreply.as_ref().and_then(|a| a.enabled) {
        log.detail("autoreply", enabled);
    }
    if let Some(f) = &ch.forward {
        if let Some(to) = &f.to {
            log.detail("forward_targets", to.len());
        }
        if let Some(keep) = f.keep_copy {
            log.detail("forward_keep_copy", keep);
        }
    }
    if let Some(l) = &ch.client_layout {
        log.detail("client_layout", l);
    }
    let id = ch.id;
    let result = async {
        let layout = match ch.client_layout.as_deref() {
            None => None,
            Some(l) => {
                access::require_admin(actor)?;
                Some(
                    Layout::parse(l.trim())
                        .ok_or_else(|| CoreError::invalid("client_layout: metrial or plesk"))?
                        .as_str(),
                )
            }
        };
        let mut tx = core.db.begin().await?;
        let (t, row) = lock(&mut tx, id).await?;
        label(&mut log, &t, &row.local_part);
        let quota = ch.quota_mb.unwrap_or(row.quota_mb);
        if ch.quota_mb.is_some() {
            check_quota(t.disk_mb, quota)?;
        }
        let (enabled, subject, body, until) = merge_autoreply(&row, ch.autoreply)?;
        let address = format!("{}@{}", row.local_part, t.name);
        let (forward_to, keep_copy) = merge_forward(&row, &address, ch.forward)?;
        sqlx::query(
            "UPDATE mailboxes SET quota_mb = $2, autoreply_enabled = $3, autoreply_subject = $4,
                                  autoreply_body = $5, autoreply_until = $6,
                                  client_layout = COALESCE($7, client_layout),
                                  forward_to = $8, forward_keep_copy = $9, updated_at = now()
             WHERE id = $1",
        )
        .bind(id)
        .bind(quota)
        .bind(enabled)
        .bind(&subject)
        .bind(&body)
        .bind(until)
        .bind(layout)
        .bind(&forward_to)
        .bind(keep_copy)
        .execute(&mut *tx)
        .await?;
        apply(core, &mut tx).await?;
        tx.commit().await?;
        Ok(())
    }
    .await;
    log.finish(core, actor, result).await?;
    get_mailbox(core, id).await
}

/// Deletes a mailbox and all its stored mail. Returns the removed mailbox.
pub async fn remove_mailbox(
    core: &Core,
    actor: &Actor,
    input: RemoveMailbox,
) -> CoreResult<Mailbox> {
    access::mailbox(core, actor, input.id).await?;
    let mut log = Entry::new("mailbox.remove");
    log.set_target("mailbox", input.id);
    let result = async {
        let removed = get_mailbox(core, input.id).await?;
        let mut tx = core.db.begin().await?;
        let (t, row) = lock(&mut tx, input.id).await?;
        label(&mut log, &t, &row.local_part);
        if input.confirm.trim().to_lowercase() != removed.address {
            return Err(CoreError::invalid(
                "confirmation does not match the address",
            ));
        }
        sqlx::query("DELETE FROM mailboxes WHERE id = $1")
            .bind(input.id)
            .execute(&mut *tx)
            .await?;
        apply(core, &mut tx).await?;
        remove_data(core, t.name.clone(), Some(row.local_part.clone())).await?;
        tx.commit().await?;
        Ok(removed)
    }
    .await;
    log.finish(core, actor, result).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passwords() {
        let p = generate_password().unwrap();
        assert_eq!(p.len(), 20);
        assert_ne!(p, generate_password().unwrap());
        assert!(check_password("short").is_err());
        assert!(check_password("long enough").is_ok());
        assert!(check_password("bad\nline12").is_err());
        let h = hash_password("long enough").unwrap();
        assert!(h.starts_with("{ARGON2ID}$argon2id$v=19$"));
        assert!(crate::hosting::mail::validate::valid_password_hash(&h));
        assert!(matches!(password(None), Ok((_, true))));
        assert!(matches!(password(Some("x".repeat(8))), Ok((_, false))));
    }

    #[test]
    fn imported_mailboxes_never_get_a_made_up_password() {
        assert!(password_with(None, Policy::Imported).is_err());
        assert!(matches!(
            password_with(Some("short".into()), Policy::Imported),
            Ok((p, false)) if p == "short"
        ));
    }

    #[test]
    fn quotas_are_not_summed_and_zero_is_unlimited() {
        // No disk limit: anything in range, 0 = unlimited.
        assert!(check_quota(0, 0).is_ok());
        assert!(check_quota(0, 2000).is_ok());
        assert!(check_quota(0, -1).is_err());
        assert!(check_quota(0, MAX_QUOTA_MB + 1).is_err());
        // A disk limit: unlimited is fine (shared pool), an explicit quota only has to fit the disk.
        assert!(check_quota(1000, 0).is_ok());
        assert!(check_quota(1000, 1000).is_ok());
        assert!(matches!(
            check_quota(1000, 1001),
            Err(CoreError::Invalid(_))
        ));
        assert!(check_quota(1000, -5).is_err());
        assert_eq!(default_quota(0), DEFAULT_QUOTA_MB);
        assert_eq!(default_quota(5000), DEFAULT_QUOTA_MB);
        assert_eq!(default_quota(500), 500);
    }

    #[test]
    fn unlimited_mailboxes_get_the_subscription_disk() {
        assert_eq!(effective_quota_mb(0, 0), 0);
        assert_eq!(effective_quota_mb(0, 2048), 2048);
        assert_eq!(effective_quota_mb(300, 2048), 300);
        assert_eq!(effective_quota_mb(300, 0), 300);
    }

    #[test]
    fn a_full_subscription_takes_no_new_mailbox() {
        let mb = 1024 * 1024;
        assert!(check_disk_room(0, u64::MAX).is_ok());
        assert!(check_disk_room(100, 99 * mb).is_ok());
        assert!(matches!(
            check_disk_room(100, 100 * mb),
            Err(CoreError::Conflict(_))
        ));
        assert!(check_disk_room(100, 500 * mb).is_err());
    }

    #[test]
    fn forwarding_merges_and_validates() {
        let row = |to: &[&str], keep| Row {
            local_part: "info".into(),
            quota_mb: 10,
            autoreply_enabled: false,
            autoreply_subject: String::new(),
            autoreply_body: String::new(),
            autoreply_until: None,
            forward_to: to.iter().map(|s| s.to_string()).collect(),
            forward_keep_copy: keep,
        };
        let me = "info@a.test";
        let input = |to: Option<&[&str]>, keep| {
            Some(ForwardInput {
                to: to.map(|t| t.iter().map(|s| s.to_string()).collect()),
                keep_copy: keep,
            })
        };
        // Nothing given: unchanged.
        let (to, keep) = merge_forward(&row(&["x@b.test"], false), me, None).unwrap();
        assert_eq!((to, keep), (vec!["x@b.test".to_string()], false));
        // Targets are normalised; the copy switch defaults to the stored one.
        let (to, keep) = merge_forward(
            &row(&[], true),
            me,
            input(Some(&["X@B.test, y@c.test"]), None),
        )
        .unwrap();
        assert_eq!(
            (to, keep),
            (vec!["x@b.test".into(), "y@c.test".into()], true)
        );
        // Copy off with targets.
        let (_, keep) =
            merge_forward(&row(&[], true), me, input(Some(&["x@b.test"]), Some(false))).unwrap();
        assert!(!keep);
        // Only the switch changes: the stored targets stay.
        let (to, keep) =
            merge_forward(&row(&["x@b.test"], true), me, input(None, Some(false))).unwrap();
        assert_eq!((to.len(), keep), (1, false));
        // Clearing the targets brings the copy back.
        let (to, keep) =
            merge_forward(&row(&["x@b.test"], false), me, input(Some(&[]), None)).unwrap();
        assert!(to.is_empty() && keep);
        // Copy off without targets would drop mail: refused, also when it is the stored state.
        assert!(merge_forward(&row(&[], true), me, input(None, Some(false))).is_err());
        assert!(
            merge_forward(&row(&["x@b.test"], true), me, input(Some(&[]), Some(false))).is_err()
        );
        // Itself, bad addresses, too many.
        assert!(merge_forward(&row(&[], true), me, input(Some(&["info@a.test"]), None)).is_err());
        assert!(merge_forward(&row(&[], true), me, input(Some(&["nope"]), None)).is_err());
    }

    #[test]
    fn autoreplies_need_subject_and_text() {
        let row = Row {
            local_part: "info".into(),
            quota_mb: 10,
            autoreply_enabled: false,
            autoreply_subject: String::new(),
            autoreply_body: String::new(),
            autoreply_until: None,
            forward_to: vec![],
            forward_keep_copy: true,
        };
        let on = |subject: &str, body: &str| AutoReplyInput {
            enabled: Some(true),
            subject: Some(subject.into()),
            body: Some(body.into()),
            until: None,
        };
        assert!(merge_autoreply(&row, Some(on("Away", "Back Monday"))).is_ok());
        assert!(merge_autoreply(&row, Some(on("", "Back"))).is_err());
        assert!(merge_autoreply(&row, Some(on("a\nb", "Back"))).is_err());
        assert!(merge_autoreply(&row, None).is_ok());
        let (enabled, ..) = merge_autoreply(&row, None).unwrap();
        assert!(!enabled);
    }
}
