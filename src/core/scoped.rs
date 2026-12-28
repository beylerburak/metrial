//! Cross-subscription reads scoped to the actor: an admin gets everything, a customer only
//! what belongs to their subscriptions. Adapters call these for list/search endpoints that a
//! customer may use; single-record reads are guarded with [`super::access::check`].

use super::{
    Actor, Core, CoreError, CoreResult, access,
    actions::{self, ActionFilter, ActionPage},
    backups::{self, Backup},
    conceal,
    databases::{self, Database},
    domains::{self, CertificateOverview},
    git::{self, Deployment},
    mail::{self, Mailbox},
    projects::{self, ProjectRow},
    server::{self, SearchHit, SearchQuery, attention},
};

/// The subscriptions `actor` sees, each with its attention counts from one aggregation;
/// `attention_only` keeps those with at least one item.
pub async fn subscriptions(
    core: &Core,
    actor: &Actor,
    attention_only: bool,
) -> CoreResult<Vec<ProjectRow>> {
    let rows = match actor.customer_scope() {
        None => projects::list(core).await?,
        Some(customer) => projects::list_for_customer(core, customer).await?,
    };
    let rows = access::retain(core, actor, rows, |s| Some(s.id)).await?;
    let scope = attention::scope_for(core, actor, None).await?;
    let mut counts = attention::counts_by_subscription(core, &scope).await?;
    let ids: Vec<i64> = rows.iter().map(|s| s.id).collect();
    let mut summaries = projects::summaries(core, &ids).await?;
    Ok(rows
        .into_iter()
        .map(|s| ProjectRow {
            summary: summaries.remove(&s.id).unwrap_or_default(),
            attention: counts.remove(&s.id).unwrap_or_default(),
            subscription: s,
        })
        .filter(|r| !attention_only || r.attention.total() > 0)
        .collect())
}

pub async fn databases(core: &Core, actor: &Actor) -> CoreResult<Vec<Database>> {
    if actor.customer_scope().is_none() {
        let all = databases::list(core, None).await?;
        return access::retain(core, actor, all, |d| Some(d.subscription_id)).await;
    }
    let mut all = Vec::new();
    for id in access::visible_subscriptions(core, actor)
        .await?
        .unwrap_or_default()
    {
        all.extend(databases::list(core, Some(id)).await?);
    }
    Ok(all)
}

/// Backups of one subscription (`NotFound` if it is not the customer's) or all visible ones.
pub async fn backups(core: &Core, actor: &Actor, sub: Option<i64>) -> CoreResult<Vec<Backup>> {
    if let Some(id) = sub {
        access::view_subscription(core, actor, id).await?;
    }
    let mut all = backups::list(core, sub).await?;
    // The panel's own snapshots are listed for admins only.
    all.retain(|b| access::panel_data(actor, b.subscription_id).is_ok());
    if actor.is_staff() {
        all.retain(|b| !b.made_admin_only());
    }
    let all = access::retain(core, actor, all, |b| Some(b.subscription_id)).await?;
    conceal::view(core, actor, all).await
}

/// Mailboxes of one subscription (`NotFound` if it is not the customer's) or all visible ones.
pub async fn mailboxes(core: &Core, actor: &Actor, sub: Option<i64>) -> CoreResult<Vec<Mailbox>> {
    if let Some(id) = sub {
        access::view_subscription(core, actor, id).await?;
    }
    let all = mail::list_mailboxes(core, sub).await?;
    access::retain(core, actor, all, |m| Some(m.subscription_id)).await
}

/// The latest deployments across every project `actor` sees; `own_only` leaves out projects
/// that belong to a customer.
pub async fn deployments(
    core: &Core,
    actor: &Actor,
    own_only: bool,
) -> CoreResult<Vec<Deployment>> {
    let visible = access::visible_subscriptions(core, actor).await?;
    git::list_recent(core, visible.as_deref(), own_only).await
}

pub async fn certificates(core: &Core, actor: &Actor) -> CoreResult<Vec<CertificateOverview>> {
    let all = domains::list_certificates(core).await?;
    access::retain(core, actor, all, |c| Some(c.subscription_id)).await
}

/// A customer sees the entries of their subscriptions only; asking for another
/// subscription is `NotFound`.
pub async fn actions(core: &Core, actor: &Actor, filter: &ActionFilter) -> CoreResult<ActionPage> {
    if let Some(id) = filter.subscription_id {
        access::view_subscription(core, actor, id).await?;
    }
    if let (Some(id), Some(own)) = (filter.customer_id, actor.customer_scope())
        && id != own
    {
        return Err(CoreError::not_found("customer"));
    }
    if actor.is_admin() {
        return actions::list(core, filter).await;
    }
    // Staff: every subscription, but nothing about the panel's own backups or the projects that
    // do not exist for them, and no commands logged for a trusted one.
    if actor.is_staff() {
        let absent = access::absent::load(core, actor).await?;
        let mut page = actions::list_for_staff(core, filter, &absent).await?;
        page.items = conceal::view(core, actor, page.items).await?;
        return Ok(page);
    }
    let ids = access::visible_subscriptions(core, actor)
        .await?
        .unwrap_or_default();
    actions::list_in(core, filter, Some(&ids)).await
}

/// Customers find their own subscriptions and domains, never customers.
pub async fn search(core: &Core, actor: &Actor, query: &SearchQuery) -> CoreResult<Vec<SearchHit>> {
    // Left out in the query itself, so that they take no place among the limited hits.
    let without: Vec<i64> = access::absent::projects(core, actor)
        .await?
        .into_iter()
        .collect();
    let hits = server::search_without(core, query, &without).await?;
    if actor.is_operator() {
        return Ok(hits);
    }
    let hits = hits.into_iter().filter(|h| h.kind != "customer").collect();
    access::retain(core, actor, hits, |h| h.subscription_id).await
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[tokio::test]
    async fn customer_cannot_read_another_customers_activity() {
        let actor = Actor::Customer {
            id: 5,
            email: "c@x.test".into(),
            customer_id: 3,
            impersonator: None,
        };
        let filter = ActionFilter {
            customer_id: Some(4),
            ..Default::default()
        };
        let err = actions(&lazy_core(), &actor, &filter).await.unwrap_err();
        assert!(matches!(err, CoreError::NotFound(_)));
    }

    #[tokio::test]
    async fn deployments_across_projects_against_a_database() {
        let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
            return;
        };
        let f = crate::auth::matrix_tests::fixture(&url).await;
        let customer_of = async |project: i64| -> Option<i64> {
            sqlx::query_scalar("SELECT customer_id FROM subscriptions WHERE id = $1")
                .bind(project)
                .fetch_one(&f.core.db)
                .await
                .unwrap()
        };
        let customer = Actor::Customer {
            id: 5,
            email: "c@x.test".into(),
            customer_id: customer_of(f.own.subscription).await.unwrap(),
            impersonator: None,
        };
        let ids = |list: Vec<Deployment>| list.iter().map(|d| d.id).collect::<Vec<_>>();
        let seen = deployments(&f.core, &customer, false).await.unwrap();
        assert_eq!(ids(seen), [f.own.deployment]);
        // A customer has no projects without a customer.
        assert!(
            deployments(&f.core, &customer, true)
                .await
                .unwrap()
                .is_empty()
        );
        let own = deployments(&f.core, &Actor::Cli, true).await.unwrap();
        assert!(!own.is_empty() && own.len() <= 30);
        for d in own {
            assert_eq!(customer_of(d.subscription_id).await, None);
        }
    }
}
