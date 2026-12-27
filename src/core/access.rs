//! Who may touch what. Admins (web admins, `cli`, admin API tokens, the panel itself) reach
//! everything; staff ([`Actor::is_staff`]) reach every subscription and record like an admin
//! but only the admin operations that opt in with [`require_operator`]; a customer actor ([`Actor::customer_scope`]) reaches only the subscriptions of
//! its customer and the records below them, never the platform owner's own subscriptions
//! (those without a customer).
//!
//! Every adapter checks before it calls a core read, and core writes check again, so a
//! missing adapter rule cannot open a hole. Records of other customers answer `NotFound`
//! (their existence is not revealed); admin-only operations answer `Forbidden`.
//!
//! One exception to "staff reach every record": the panel's own disaster-recovery snapshots
//! (backups of subscription [`PANEL_SUBSCRIPTION`]) hold the panel database and master key, so
//! only admins may reach them ([`panel_data`], applied here to every backup addressed by id).
//!
//! The other exception: a `trusted` subscription's containers may run as root
//! (docs/container-tiers.md), so whoever can change it, or read its secrets, is root on the
//! server. There only admins write. [`check`] therefore refuses staff, and it is what every
//! operation uses unless it is a status read, which uses [`view`] and strips what is secret
//! ([`crate::core::conceal`]). Deny by default: a new operation that calls [`check`] is closed.
//! Automatic work (webhooks, timers) acts as the panel and keeps running.

use std::collections::HashSet;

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
    Monitor(i64),
}

/// The refusal staff get on a trusted subscription.
pub const TRUSTED_ADMIN_ONLY: &str =
    "only an admin can do this on a trusted subscription: its containers may run as root";

/// Whether subscription `<sql>` is trusted, as a query with the record's id as `$1`.
macro_rules! trusted_sql {
    ($subscription:literal) => {
        concat!(
            "SELECT EXISTS (SELECT 1 FROM subscriptions s JOIN effective_limits p ON p.subscription_id = s.id
             WHERE COALESCE(s.container_tier, p.container_tier) = 'trusted' AND s.id = ",
            $subscription,
            ")"
        )
    };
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
            Target::Monitor(_) => "monitor",
        }
    }

    /// `None`: the record belongs to no subscription. A backup also counts as trusted when its
    /// subscription was trusted when it was made (it may be gone, its secrets are not).
    fn trusted_sql(self) -> Option<&'static str> {
        Some(match self {
            Target::Subscription(_) => trusted_sql!("$1"),
            Target::Domain(_) => {
                trusted_sql!("(SELECT subscription_id FROM domains WHERE id = $1)")
            }
            Target::CronJob(_) => {
                trusted_sql!("(SELECT subscription_id FROM cron_jobs WHERE id = $1)")
            }
            Target::Database(_) => {
                trusted_sql!("(SELECT subscription_id FROM databases WHERE id = $1)")
            }
            Target::Deployment(_) => {
                trusted_sql!("(SELECT subscription_id FROM deployments WHERE id = $1)")
            }
            Target::Backup(_) => concat!(
                trusted_sql!("(SELECT subscription_id FROM backups WHERE id = $1)"),
                " OR EXISTS (SELECT 1 FROM backups WHERE id = $1
                     AND manifest->'subscription'->>'container_tier' = 'trusted')"
            ),
            Target::Mailbox(_) => trusted_sql!(
                "(SELECT d.subscription_id FROM mailboxes t JOIN domains d ON d.id = t.domain_id WHERE t.id = $1)"
            ),
            Target::MailAlias(_) => trusted_sql!(
                "(SELECT d.subscription_id FROM mail_aliases t JOIN domains d ON d.id = t.domain_id WHERE t.id = $1)"
            ),
            Target::SshKey(_) => {
                trusted_sql!("(SELECT subscription_id FROM subscription_ssh_keys WHERE id = $1)")
            }
            Target::Stack(_) => {
                trusted_sql!("(SELECT subscription_id FROM compose_stacks WHERE id = $1)")
            }
            Target::Monitor(_) => {
                trusted_sql!("(SELECT subscription_id FROM monitors WHERE id = $1)")
            }
            Target::BackupDestination(_) => return None,
        })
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
            Target::Monitor(_) => {
                "SELECT s.customer_id FROM monitors t JOIN subscriptions s ON s.id = t.subscription_id WHERE t.id = $1"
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
            | Target::BackupDestination(id)
            | Target::Monitor(id) => id,
        }
    }
}

/// The `subscription_id` of the panel's own backups. No subscription has this id.
pub const PANEL_SUBSCRIPTION: i64 = 0;

/// What belongs to the panel itself (by its `subscription_id`) is the admin's alone; every real
/// subscription passes here (ownership is [`check`]'s job).
pub fn panel_data(actor: &Actor, subscription_id: i64) -> CoreResult<()> {
    if subscription_id == PANEL_SUBSCRIPTION {
        require_admin(actor)
    } else {
        Ok(())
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

/// Operations an employee may do too: admins and staff, never customers.
pub fn require_operator(actor: &Actor) -> CoreResult<()> {
    if actor.is_operator() {
        Ok(())
    } else {
        Err(CoreError::forbidden())
    }
}

/// For operations that customers may do on their own records and admins on all, but that staff
/// may not touch at all (backup destinations): everyone but staff.
pub fn deny_staff(actor: &Actor) -> CoreResult<()> {
    if actor.is_staff() {
        Err(CoreError::forbidden())
    } else {
        Ok(())
    }
}

/// Ok when `actor` may change `target` or read what is secret in it: [`view`], and on a
/// trusted subscription admins only (staff get [`TRUSTED_ADMIN_ONLY`]).
pub async fn check(core: &Core, actor: &Actor, target: Target) -> CoreResult<()> {
    view(core, actor, target).await?;
    if !actor.is_staff() {
        // Customers never own a trusted subscription (the database has the constraint).
        return Ok(());
    }
    let Some(sql) = target.trusted_sql() else {
        return Ok(());
    };
    let trusted: bool = sqlx::query_scalar(sql)
        .bind(target.id())
        .fetch_one(&core.db)
        .await?;
    if trusted {
        return Err(CoreError::Forbidden(TRUSTED_ADMIN_ONLY.into()));
    }
    Ok(())
}

/// The subscriptions whose secrets `actor` may not see: the trusted ones, for staff.
pub async fn hidden_subscriptions(core: &Core, actor: &Actor) -> CoreResult<HashSet<i64>> {
    if !actor.is_staff() {
        return Ok(HashSet::new());
    }
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT s.id FROM subscriptions s JOIN effective_limits p ON p.subscription_id = s.id
         WHERE COALESCE(s.container_tier, p.container_tier) = 'trusted'",
    )
    .fetch_all(&core.db)
    .await?;
    Ok(ids.into_iter().collect())
}

/// Ok when `actor` may see the status of `target`. Operators (admins and staff) pass without a
/// query (the operation itself reports a missing record), except that a backup is looked up for
/// staff, to keep the panel's own from them; a customer gets `NotFound` for anything not theirs.
pub async fn view(core: &Core, actor: &Actor, target: Target) -> CoreResult<()> {
    if let Target::Backup(id) = target
        && actor.is_staff()
    {
        let owner: Option<i64> =
            sqlx::query_scalar("SELECT subscription_id FROM backups WHERE id = $1")
                .bind(id)
                .fetch_optional(&core.db)
                .await?;
        if let Some(subscription_id) = owner {
            panel_data(actor, subscription_id)?;
        }
    }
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

/// A status read of one subscription (see [`view`]).
pub async fn view_subscription(core: &Core, actor: &Actor, id: i64) -> CoreResult<()> {
    view(core, actor, Target::Subscription(id)).await
}

/// A status read of one domain (see [`view`]).
pub async fn view_domain(core: &Core, actor: &Actor, id: i64) -> CoreResult<()> {
    view(core, actor, Target::Domain(id)).await
}

/// The subscription ids `actor` may see; `None` = all (admin, staff).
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
    fn operators_are_admins_and_staff() {
        let staff = Actor::Staff {
            id: 2,
            email: "s@x.test".into(),
        };
        let staff_token = Actor::StaffToken {
            token: "t".into(),
            user_id: 2,
        };
        for a in [&staff, &staff_token] {
            assert_eq!(require_admin(a), Err(CoreError::forbidden()));
            assert!(require_operator(a).is_ok());
        }
        assert!(require_operator(&Actor::Cli).is_ok());
        assert_eq!(deny_staff(&staff), Err(CoreError::forbidden()));
        assert!(deny_staff(&customer()).is_ok() && deny_staff(&Actor::Cli).is_ok());
        assert_eq!(require_operator(&customer()), Err(CoreError::forbidden()));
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
        // So do staff for status reads: they see every subscription.
        let staff = Actor::Staff {
            id: 2,
            email: "s@x.test".into(),
        };
        assert!(view_subscription(&core, &staff, 1).await.is_ok());
        // Anything else looks up whether it is trusted, so it fails closed without a database.
        assert!(subscription(&core, &staff, 1).await.is_err());
        assert!(
            visible_subscriptions(&core, &staff)
                .await
                .unwrap()
                .is_none()
        );
        // A backup is looked up for staff (it may be the panel's), so without a database
        // the check fails closed. Admins still need none.
        assert!(backup(&core, &staff, 1).await.is_err());
        assert!(backup(&core, &Actor::Cli, 1).await.is_ok());
        assert!(panel_data(&staff, 1).is_ok() && panel_data(&Actor::Cli, 0).is_ok());
        assert_eq!(panel_data(&staff, 0), Err(CoreError::forbidden()));
        // A customer check does query (and fails here, never passes).
        assert!(subscription(&core, &customer(), 1).await.is_err());
    }
}
