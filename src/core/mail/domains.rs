//! Mail on a domain: enable (with a DKIM key), disable, remove with all data, catch-all,
//! new DKIM key.

use serde::Deserialize;

use super::{MAIL_KINDS, MailDomain, Target, apply, get_domain, lock_target, remove_data};
use crate::core::{
    Actor, Core, CoreError, CoreResult, access,
    actions::Entry,
    blocking,
    domains::reservation::{ReservedNames, user_request},
};
use crate::hosting::mail::{self as host, validate::MAX_TARGETS};

/// Normalised, checked target addresses (deduplicated, order kept).
pub(super) fn targets(raw: &[String], own: Option<&str>) -> CoreResult<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for t in raw.iter().flat_map(|t| t.split([',', ' ', '\n'])) {
        let t = t.trim().to_lowercase();
        if t.is_empty() || out.contains(&t) {
            continue;
        }
        if !host::validate::valid_target(&t) {
            return Err(CoreError::invalid(format!("invalid target address: {t}")));
        }
        if own == Some(t.as_str()) {
            return Err(CoreError::invalid("an address cannot forward to itself"));
        }
        out.push(t);
    }
    if out.len() > MAX_TARGETS {
        return Err(CoreError::invalid(format!(
            "at most {MAX_TARGETS} target addresses"
        )));
    }
    Ok(out)
}

/// A new selector per key (`m` + UTC date and time), so the old DNS record can stay
/// published while mail signed with the old key is still in flight.
fn new_selector() -> String {
    chrono::Utc::now().format("m%Y%m%d%H%M").to_string()
}

async fn new_key(core: &Core, domain: &str) -> CoreResult<host::DkimKey> {
    let (priv_host, domain, selector) = (core.host(), domain.to_string(), new_selector());
    blocking("generating the DKIM key failed", move || {
        priv_host.mail_dkim_generate(&domain, &selector)
    })
    .await
}

fn start(action: &'static str, domain_id: i64) -> Entry {
    let mut log = Entry::new(action);
    log.set_target("domain", domain_id);
    log
}

fn label(log: &mut Entry, t: &Target) {
    log.label(&t.name);
    log.set_subscription(t.subscription_id);
}

/// Switches mail on for a domain; the first time also creates its DKIM key.
pub async fn enable(core: &Core, actor: &Actor, domain_id: i64) -> CoreResult<MailDomain> {
    enable_with_request(core, actor, domain_id, user_request(actor)).await
}

/// Replays mail enablement from Plesk before DNS moves, keeping the importer in the log.
pub(crate) async fn enable_for_import(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
) -> CoreResult<MailDomain> {
    enable_with_request(core, actor, domain_id, None).await
}

async fn enable_with_request(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
    requested_by: Option<&Actor>,
) -> CoreResult<MailDomain> {
    access::domain(core, actor, domain_id).await?;
    let mut log = start("mail.enable", domain_id);
    let result = async {
        if let Some(requester) = requested_by {
            // DNS can be slow. Check before taking the server-wide mail render lock.
            check_enable(core, &mut log, domain_id, requester).await?;
        }
        switch(core, &mut log, domain_id, true).await
    }
    .await;
    log.finish(core, actor, result).await?;
    // webmail.<domain> gets a certificate of its own when the domain's does not cover it.
    crate::core::domains::webmail_cert::ensure_later(core, domain_id);
    get_domain(core, domain_id).await
}

async fn check_enable(
    core: &Core,
    log: &mut Entry,
    domain_id: i64,
    actor: &Actor,
) -> CoreResult<()> {
    let (name, kind, subscription_id): (String, String, i64) =
        sqlx::query_as("SELECT name, kind, subscription_id FROM domains WHERE id = $1")
            .bind(domain_id)
            .fetch_optional(&core.db)
            .await?
            .ok_or_else(|| CoreError::not_found("domain"))?;
    log.label(&name);
    log.set_subscription(subscription_id);
    check_mail_kind(&kind)?;
    let mut names = vec![name.clone()];
    if core.hosting.webmail {
        names.push(crate::hosting::webmail_host(&name));
    }
    ReservedNames::load(core).await?.check(&names)?;
    if actor.customer_scope().is_some() {
        super::dns::require_mail_dns(core, &name).await?;
    }
    Ok(())
}

fn check_mail_kind(kind: &str) -> CoreResult<()> {
    if !MAIL_KINDS.contains(&kind) {
        return Err(CoreError::invalid(
            "mail is available on main domains, additional domains and subdomains",
        ));
    }
    Ok(())
}

/// Stops accepting mail for a domain; mailboxes, aliases and stored mail stay.
pub async fn disable(core: &Core, actor: &Actor, domain_id: i64) -> CoreResult<MailDomain> {
    access::require_operator(actor)?;
    access::domain(core, actor, domain_id).await?;
    let mut log = start("mail.disable", domain_id);
    let result = switch(core, &mut log, domain_id, false).await;
    log.finish(core, actor, result).await?;
    get_domain(core, domain_id).await
}

async fn switch(core: &Core, log: &mut Entry, domain_id: i64, on: bool) -> CoreResult<()> {
    let mut tx = core.db.begin().await?;
    let t = lock_target(&mut tx, domain_id).await?;
    label(log, &t);
    if on {
        check_mail_kind(&t.kind)?;
        let private: bool = sqlx::query_scalar("SELECT tailnet_only FROM domains WHERE id = $1")
            .bind(domain_id)
            .fetch_one(&mut *tx)
            .await?;
        if private {
            return Err(CoreError::conflict(format!(
                "{} is private: mail cannot be on, its mail and webmail names are public",
                t.name
            )));
        }
    } else {
        t.require_mail()?;
    }
    if on && !t.has_mail {
        let key = new_key(core, &t.name).await?;
        log.detail("dkim_selector", &key.selector);
        sqlx::query(
            "INSERT INTO mail_domains (domain_id, dkim_selector, dkim_public) VALUES ($1, $2, $3)",
        )
        .bind(domain_id)
        .bind(&key.selector)
        .bind(&key.public)
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query(
            "UPDATE mail_domains SET enabled = $2, updated_at = now() WHERE domain_id = $1",
        )
        .bind(domain_id)
        .bind(on)
        .execute(&mut *tx)
        .await?;
    }
    // The vhost gains or loses its `webmail.<domain>` block.
    crate::core::domains::resync(core, &mut tx, t.subscription_id).await?;
    apply(core, &mut tx).await?;
    tx.commit().await?;
    // PHP mail() of the site takes the domain as envelope sender while its mail is here.
    crate::core::php::refresh_pool(core, t.subscription_id).await;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveMailDomain {
    #[serde(default)]
    pub domain_id: i64,
    /// Must equal the domain name.
    pub confirm: String,
}

/// Removes mail from a domain: every mailbox with its stored mail, every alias, the DKIM key.
pub async fn remove_domain(
    core: &Core,
    actor: &Actor,
    input: RemoveMailDomain,
) -> CoreResult<MailDomain> {
    access::require_admin(actor)?;
    let mut log = start("mail.remove", input.domain_id);
    let result = delete(core, &mut log, &input).await;
    log.finish(core, actor, result).await?;
    get_domain(core, input.domain_id).await
}

async fn delete(core: &Core, log: &mut Entry, input: &RemoveMailDomain) -> CoreResult<()> {
    let mut tx = core.db.begin().await?;
    let t = lock_target(&mut tx, input.domain_id).await?;
    label(log, &t);
    if input.confirm.trim() != t.name {
        return Err(CoreError::invalid("confirmation does not match the domain"));
    }
    t.require_mail()?;
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM mailboxes WHERE domain_id = $1")
        .bind(t.domain_id)
        .fetch_one(&mut *tx)
        .await?;
    log.detail("mailboxes", count);
    sqlx::query("DELETE FROM mail_domains WHERE domain_id = $1")
        .bind(t.domain_id)
        .execute(&mut *tx)
        .await?;
    crate::core::domains::resync(core, &mut tx, t.subscription_id).await?;
    apply(core, &mut tx).await?;
    remove_data(core, t.name.clone(), None).await?;
    tx.commit().await?;
    crate::core::php::refresh_pool(core, t.subscription_id).await;
    Ok(())
}

/// Sets the catch-all targets of a domain (empty = unknown addresses are rejected).
pub async fn set_catch_all(
    core: &Core,
    actor: &Actor,
    domain_id: i64,
    to: Vec<String>,
) -> CoreResult<MailDomain> {
    access::domain(core, actor, domain_id).await?;
    let mut log = start("mail.catch_all", domain_id);
    let result = async {
        let to = targets(&to, None)?;
        log.detail("targets", to.len());
        let mut tx = core.db.begin().await?;
        let t = lock_target(&mut tx, domain_id).await?;
        label(&mut log, &t);
        t.require_mail()?;
        sqlx::query(
            "UPDATE mail_domains SET catch_all = $2, updated_at = now() WHERE domain_id = $1",
        )
        .bind(domain_id)
        .bind(&to)
        .execute(&mut *tx)
        .await?;
        apply(core, &mut tx).await?;
        tx.commit().await?;
        Ok(())
    }
    .await;
    log.finish(core, actor, result).await?;
    get_domain(core, domain_id).await
}

/// Creates a new DKIM key under a new selector; publish the new TXT record. The old key file
/// is removed (mail already signed with it verifies as long as its record stays published).
pub async fn rotate_dkim(core: &Core, actor: &Actor, domain_id: i64) -> CoreResult<MailDomain> {
    access::require_admin(actor)?;
    let mut log = start("mail.dkim", domain_id);
    let result = async {
        let mut tx = core.db.begin().await?;
        let t = lock_target(&mut tx, domain_id).await?;
        label(&mut log, &t);
        t.require_mail()?;
        let old: Option<String> =
            sqlx::query_scalar("SELECT dkim_selector FROM mail_domains WHERE domain_id = $1")
                .bind(domain_id)
                .fetch_one(&mut *tx)
                .await?;
        let key = new_key(core, &t.name).await?;
        log.detail("dkim_selector", &key.selector);
        sqlx::query(
            "UPDATE mail_domains SET dkim_selector = $2, dkim_public = $3, updated_at = now()
             WHERE domain_id = $1",
        )
        .bind(domain_id)
        .bind(&key.selector)
        .bind(&key.public)
        .execute(&mut *tx)
        .await?;
        apply(core, &mut tx).await?;
        tx.commit().await?;
        if let Some(old) = old.filter(|o| *o != key.selector) {
            let (priv_host, name) = (core.host(), t.name.clone());
            let _ = blocking("removing the old DKIM key failed", move || {
                priv_host.mail_dkim_remove(&name, &old)
            })
            .await;
        }
        Ok(())
    }
    .await;
    log.finish(core, actor, result).await?;
    get_domain(core, domain_id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalises_targets() {
        let t = targets(
            &["Bob@Example.com, x@a.test".into(), "bob@example.com".into()],
            None,
        )
        .unwrap();
        assert_eq!(t, ["bob@example.com", "x@a.test"]);
        assert!(targets(&["not-an-address".into()], None).is_err());
        assert!(targets(&["a@b.test".into()], Some("a@b.test")).is_err());
        let many: Vec<String> = (0..51).map(|i| format!("u{i}@a.test")).collect();
        assert!(targets(&many, None).is_err());
        assert!(targets(&[], None).unwrap().is_empty());
    }

    #[test]
    fn selectors_are_valid_labels() {
        assert!(host::validate::valid_selector(&new_selector()));
    }
}
