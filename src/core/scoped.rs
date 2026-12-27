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
    let visible = actor
        .customer_scope()
        .map(|_| rows.iter().map(|s| s.id).collect());
    let scope = attention::Scope::for_visible(visible, None);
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
    match access::visible_subscriptions(core, actor).await? {
        None => databases::list(core, None).await,
        Some(ids) => {
            let mut all = Vec::new();
            for id in ids {
                all.extend(databases::list(core, Some(id)).await?);
            }
            Ok(all)
        }
    }
}

/// Backups of one subscription (`NotFound` if it is not the customer's) or all visible ones.
pub async fn backups(core: &Core, actor: &Actor, sub: Option<i64>) -> CoreResult<Vec<Backup>> {
    if let Some(id) = sub {
        access::view_subscription(core, actor, id).await?;
    }
    let mut all = backups::list(core, sub).await?;
    // The panel's own snapshots are listed for admins only.
    all.retain(|b| access::panel_data(actor, b.subscription_id).is_ok());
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
    match access::visible_subscriptions(core, actor).await? {
        None if actor.is_admin() => actions::list(core, filter).await,
        // Staff: every subscription, but nothing about the panel's own backups, and no
        // commands logged for a trusted one.
        None => {
            let mut page = actions::list_without_panel(core, filter).await?;
            page.items = conceal::view(core, actor, page.items).await?;
            Ok(page)
        }
        Some(ids) => actions::list_in(core, filter, Some(&ids)).await,
    }
}

/// Customers find their own subscriptions and domains, never customers.
pub async fn search(core: &Core, actor: &Actor, query: &SearchQuery) -> CoreResult<Vec<SearchHit>> {
    let hits = server::search(core, query).await?;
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
}
