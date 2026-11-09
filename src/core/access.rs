//! Who may touch what. Admins (web admins, `cli`, admin API tokens, the panel itself) reach
//! everything; a customer actor ([`Actor::customer_scope`]) reaches only the subscriptions of
//! its customer and the records below them, never the platform owner's own subscriptions
//! (those without a customer).
//!
//! Every adapter checks before it calls a core read, and core writes check again, so a
//! missing adapter rule cannot open a hole. Records of other customers answer `NotFound`
//! (their existence is not revealed); admin-only operations answer `Forbidden`.

use super::{Actor, Core, CoreError, CoreResult};

/// A record a request addresses, by id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Subscription(i64),
    Domain(i64),
    CronJob(i64),
    Database(i64),
    Deployment(i64),
    Backup(i64),
    Mailbox(i64),
    MailAlias(i64),
    SshKey(i64),
    Stack(i64),
    BackupDestination(i64),
}

impl Target {
    fn what(self) -> &'static str {
        match self {
            Target::Subscription(_) => "subscription",
            Target::Domain(_) => "domain",
            Target::CronJob(_) => "cron job",
            Target::Database(_) => "database",
            Target::Deployment(_) => "deployment",
            Target::Backup(_) => "backup",
            Target::Mailbox(_) => "mailbox",
            Target::MailAlias(_) => "mail alias",
            Target::SshKey(_) => "SSH key",
            Target::Stack(_) => "stack",
            Target::BackupDestination(_) => "backup destination",
        }
    }

    /// The customer owning the record's subscription.
    fn owner_sql(self) -> &'static str {
        match self {
            Target::Subscription(_) => "SELECT customer_id FROM subscriptions WHERE id = $1",
            Target::Domain(_) => {
                "SELECT s.customer_id FROM domains t JOIN subscriptions s ON s.id = t.subscription_id WHERE t.id = $1"
            }
            Target::CronJob(_) => {
                "SELECT s.customer_id FROM cron_jobs t JOIN subscriptions s ON s.id = t.subscription_id WHERE t.id = $1"
            }
            Target::Database(_) => {
                "SELECT s.customer_id FROM databases t JOIN subscriptions s ON s.id = t.subscription_id WHERE t.id = $1"
            }
            Target::Deployment(_) => {
                "SELECT s.customer_id FROM deployments t JOIN subscriptions s ON s.id = t.subscription_id WHERE t.id = $1"
            }
            Target::Backup(_) => {
                "SELECT s.customer_id FROM backups t JOIN subscriptions s ON s.id = t.subscription_id WHERE t.id = $1"
            }
            Target::Mailbox(_) => {
                "SELECT s.customer_id FROM mailboxes t JOIN domains d ON d.id = t.domain_id JOIN subscriptions s ON s.id = d.subscription_id WHERE t.id = $1"
            }
            Target::MailAlias(_) => {
                "SELECT s.customer_id FROM mail_aliases t JOIN domains d ON d.id = t.domain_id JOIN subscriptions s ON s.id = d.subscription_id WHERE t.id = $1"
            }
            Target::SshKey(_) => {
                "SELECT s.customer_id FROM subscription_ssh_keys t JOIN subscriptions s ON s.id = t.subscription_id WHERE t.id = $1"
            }
            Target::Stack(_) => {
                "SELECT s.customer_id FROM compose_stacks t JOIN subscriptions s ON s.id = t.subscription_id WHERE t.id = $1"
            }
            // Admin destinations (no customer) are never a customer's to address by id.
            Target::BackupDestination(_) => {
                "SELECT customer_id FROM backup_destinations WHERE id = $1"
            }
        }
    }

    fn id(self) -> i64 {
        match self {
            Target::Subscription(id)
            | Target::Domain(id)
            | Target::CronJob(id)
            | Target::Database(id)
            | Target::Deployment(id)
            | Target::Backup(id)
            | Target::Mailbox(id)
            | Target::MailAlias(id)
            | Target::SshKey(id)
            | Target::Stack(id)
            | Target::BackupDestination(id) => id,
        }
    }
}

/// Admin-only operations (plans, customers, users, tokens, server, subscription lifecycle).
pub fn require_admin(actor: &Actor) -> CoreResult<()> {
    if actor.is_admin() {
        Ok(())
    } else {
        Err(CoreError::forbidden())
    }
}

/// Ok when `actor` may reach `target`. Admins pass without a query (the operation itself
/// reports a missing record); a customer gets `NotFound` for anything not theirs.
pub async fn check(core: &Core, actor: &Actor, target: Target) -> CoreResult<()> {
    let Some(customer_id) = actor.customer_scope() else {
        return Ok(());
    };
    // Outer `None`: no such record; inner `None`: the platform owner's own subscription.
    let owner: Option<Option<i64>> = sqlx::query_scalar(target.owner_sql())
        .bind(target.id())
        .fetch_optional(&core.db)
        .await?;
    if owns(owner.flatten(), customer_id) {
        Ok(())
    } else {
        Err(CoreError::not_found(target.what()))
    }
}

/// A customer owns a record only when its subscription names that customer; platform-owned
/// subscriptions (no customer) belong to no customer actor.
fn owns(owner: Option<i64>, customer_id: i64) -> bool {
    owner == Some(customer_id)
}

pub async fn subscription(core: &Core, actor: &Actor, id: i64) -> CoreResult<()> {
    check(core, actor, Target::Subscription(id)).await
}

pub async fn domain(core: &Core, actor: &Actor, id: i64) -> CoreResult<()> {
    check(core, actor, Target::Domain(id)).await
}

pub async fn cron_job(core: &Core, actor: &Actor, id: i64) -> CoreResult<()> {
    check(core, actor, Target::CronJob(id)).await
}

pub async fn database(core: &Core, actor: &Actor, id: i64) -> CoreResult<()> {
    check(core, actor, Target::Database(id)).await
}

pub async fn backup(core: &Core, actor: &Actor, id: i64) -> CoreResult<()> {
    check(core, actor, Target::Backup(id)).await
}

pub async fn mailbox(core: &Core, actor: &Actor, id: i64) -> CoreResult<()> {
    check(core, actor, Target::Mailbox(id)).await
}

pub async fn mail_alias(core: &Core, actor: &Actor, id: i64) -> CoreResult<()> {
    check(core, actor, Target::MailAlias(id)).await
}

pub async fn ssh_key(core: &Core, actor: &Actor, id: i64) -> CoreResult<()> {
    check(core, actor, Target::SshKey(id)).await
}

/// The subscription ids `actor` may see; `None` = all (admin).
pub async fn visible_subscriptions(core: &Core, actor: &Actor) -> CoreResult<Option<Vec<i64>>> {
    let Some(customer_id) = actor.customer_scope() else {
        return Ok(None);
    };
    Ok(Some(
        sqlx::query_scalar("SELECT id FROM subscriptions WHERE customer_id = $1 ORDER BY id")
            .bind(customer_id)
            .fetch_all(&core.db)
            .await?,
    ))
}

/// Keeps the items whose subscription `actor` may see.
pub async fn retain<T>(
    core: &Core,
    actor: &Actor,
    items: Vec<T>,
    subscription_of: impl Fn(&T) -> Option<i64>,
) -> CoreResult<Vec<T>> {
    match visible_subscriptions(core, actor).await? {
        None => Ok(items),
        Some(ids) => Ok(items
            .into_iter()
            .filter(|i| subscription_of(i).is_some_and(|s| ids.contains(&s)))
            .collect()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn customer() -> Actor {
        Actor::Customer {
            id: 5,
            email: "c@x.test".into(),
            customer_id: 3,
            impersonator: None,
        }
    }

    fn lazy_core() -> Core {
        let db = sqlx::postgres::PgPoolOptions::new()
            .acquire_timeout(std::time::Duration::from_millis(300))
            .connect_lazy("postgres://nobody@127.0.0.1:1/none")
            .unwrap();
        Core::new(
            db,
            std::sync::Arc::new(crate::hosting::HostingConfig::dev()),
        )
    }

    #[test]
    fn admin_only() {
        assert!(require_admin(&Actor::Cli).is_ok());
        assert!(require_admin(&Actor::System).is_ok());
        assert!(
            require_admin(&Actor::User {
                id: 1,
                email: "a@b.c".into()
            })
            .is_ok()
        );
        assert_eq!(require_admin(&customer()), Err(CoreError::forbidden()));
        let token = Actor::CustomerToken {
            token: "t".into(),
            customer_id: 3,
        };
        assert_eq!(require_admin(&token), Err(CoreError::forbidden()));
    }

    #[test]
    fn platform_subscriptions_belong_to_no_customer() {
        assert!(owns(Some(3), 3));
        assert!(!owns(Some(4), 3));
        assert!(
            !owns(None, 3),
            "a platform-owned record is not the customer's"
        );
    }

    #[tokio::test]
    async fn admins_pass_without_the_database() {
        // The pool points nowhere: an admin check must not query.
        let core = lazy_core();
        assert!(subscription(&core, &Actor::Cli, 1).await.is_ok());
        assert!(
            visible_subscriptions(&core, &Actor::Cli)
                .await
                .unwrap()
                .is_none()
        );
        // A customer check does query (and fails here, never passes).
        assert!(subscription(&core, &customer(), 1).await.is_err());
    }
}
