//! Aliases/forwarders: an address of a mail domain that delivers to one or more addresses
//! (local mailboxes or anywhere).

use serde::Deserialize;

use super::{
    MailAlias, apply,
    domains::targets,
    get_alias, lock_target,
    mailboxes::{address_free, local_part},
};
use crate::core::{Actor, Core, CoreError, CoreResult, access, actions::Entry};

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewAlias {
    #[serde(default)]
    pub domain_id: i64,
    pub local_part: String,
    /// Addresses (or comma/space separated lists of them).
    pub targets: Vec<String>,
}

fn nonempty(t: Vec<String>) -> CoreResult<Vec<String>> {
    if t.is_empty() {
        return Err(CoreError::invalid(
            "an alias needs at least one target address",
        ));
    }
    Ok(t)
}

/// Creates an alias.
pub async fn create_alias(core: &Core, actor: &Actor, input: NewAlias) -> CoreResult<MailAlias> {
    access::domain(core, actor, input.domain_id).await?;
    let mut log = Entry::new("mail_alias.create");
    log.set_target("domain", input.domain_id);
    let result = async {
        let local = local_part(&input.local_part)?;
        let mut tx = core.db.begin().await?;
        let t = lock_target(&mut tx, input.domain_id).await?;
        let address = format!("{local}@{}", t.name);
        log.label(&address);
        log.set_subscription(t.subscription_id);
        t.require_mail()?;
        let to = nonempty(targets(&input.targets, Some(&address))?)?;
        log.detail("targets", to.len());
        address_free(&mut tx, t.domain_id, &local).await?;
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO mail_aliases (domain_id, local_part, targets) VALUES ($1, $2, $3)
             RETURNING id",
        )
        .bind(t.domain_id)
        .bind(&local)
        .bind(&to)
        .fetch_one(&mut *tx)
        .await?;
        log.set_target("mail_alias", id);
        apply(core, &mut tx).await?;
        tx.commit().await?;
        Ok(id)
    }
    .await;
    let id = log.finish(core, actor, result).await?;
    get_alias(core, id).await
}

/// Replaces the targets of an alias.
pub async fn update_alias(
    core: &Core,
    actor: &Actor,
    id: i64,
    to: Vec<String>,
) -> CoreResult<MailAlias> {
    access::mail_alias(core, actor, id).await?;
    let mut log = Entry::new("mail_alias.update");
    log.set_target("mail_alias", id);
    let result = async {
        let alias = get_alias(core, id).await?;
        log.label(&alias.address);
        log.set_subscription(alias.subscription_id);
        let to = nonempty(targets(&to, Some(&alias.address))?)?;
        log.detail("targets", to.len());
        let mut tx = core.db.begin().await?;
        lock_target(&mut tx, alias.domain_id).await?;
        let n =
            sqlx::query("UPDATE mail_aliases SET targets = $2, updated_at = now() WHERE id = $1")
                .bind(id)
                .bind(&to)
                .execute(&mut *tx)
                .await?
                .rows_affected();
        if n == 0 {
            return Err(CoreError::not_found("mail alias"));
        }
        apply(core, &mut tx).await?;
        tx.commit().await?;
        Ok(())
    }
    .await;
    log.finish(core, actor, result).await?;
    get_alias(core, id).await
}

/// Deletes an alias. Returns the removed one.
pub async fn remove_alias(core: &Core, actor: &Actor, id: i64) -> CoreResult<MailAlias> {
    access::mail_alias(core, actor, id).await?;
    let mut log = Entry::new("mail_alias.remove");
    log.set_target("mail_alias", id);
    let result = async {
        let alias = get_alias(core, id).await?;
        log.label(&alias.address);
        log.set_subscription(alias.subscription_id);
        let mut tx = core.db.begin().await?;
        lock_target(&mut tx, alias.domain_id).await?;
        sqlx::query("DELETE FROM mail_aliases WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        apply(core, &mut tx).await?;
        tx.commit().await?;
        Ok(alias)
    }
    .await;
    log.finish(core, actor, result).await
}
