//! Explicitly publish a private domain's address records through a stored DNS provider.

use serde::Deserialize;

use super::{domain_row, require_public, required_records, tailnet};
use crate::core::{
    Actor, Core, CoreError, CoreResult, access, actions::Entry, dns_providers, network,
};
pub use crate::hosting::tls::dnsprov::PublishResult;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrivateDnsInput {
    /// Defaults to the domain's stored provider.
    pub provider_id: Option<i64>,
    /// The confirmation from a conflict response, after reviewing the old and new records.
    pub confirm: Option<String>,
}

pub async fn publish_private_dns(
    core: &Core,
    actor: &Actor,
    id: i64,
    input: PrivateDnsInput,
) -> CoreResult<PublishResult> {
    access::require_admin(actor)?;
    let mut log = Entry::new("domain.private_dns").admin_only();
    log.set_target("domain", id);
    let result = publish(core, &mut log, id, input).await;
    let logged = match &result {
        Ok(PublishResult::Applied {
            created,
            unchanged,
            removed,
        }) => {
            log.detail("created", created);
            log.detail("unchanged", unchanged);
            log.detail("removed", removed);
            Ok(())
        }
        Ok(PublishResult::Incomplete {
            created,
            removed,
            failed,
            ..
        }) => {
            log.detail("created", created);
            log.detail("removed", removed);
            log.detail("unconfirmed", failed);
            Err(CoreError::conflict(
                "DNS provider did not confirm a record change",
            ))
        }
        Ok(PublishResult::Conflict { .. }) => Err(CoreError::conflict(
            "DNS record replacement requires confirmation",
        )),
        Err(e) => Err(e.clone()),
    };
    let _ = log.finish(core, actor, logged).await;
    result
}

async fn publish(
    core: &Core,
    log: &mut Entry,
    id: i64,
    input: PrivateDnsInput,
) -> CoreResult<PublishResult> {
    let live = crate::hosting::tailnet::live(&network::interfaces(core).await);
    let addrs = network::PublicAddresses {
        ipv4: live.ipv4,
        ipv6: live.ipv6,
        ipv4_source: network::Source::Interface,
        ipv6_source: network::Source::Interface,
    };
    let mut tx = core.db.begin().await?;
    // The domain's names and private flag stay put while the provider is being updated.
    let owner: i64 = sqlx::query_scalar("SELECT subscription_id FROM domains WHERE id = $1")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| CoreError::not_found("domain"))?;
    crate::core::projects::lock_row(&mut tx, owner).await?;
    sqlx::query("SELECT id FROM domains WHERE id = $1 FOR UPDATE")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let domain = domain_row(&mut tx, id).await?;
    log.set_subscription(domain.subscription_id);
    log.label(&domain.name);
    require_public(&domain)?;
    if !domain.tailnet_only {
        return Err(CoreError::conflict(
            "make the domain private before creating Tailscale DNS records",
        ));
    }
    let provider = input
        .provider_id
        .or(domain.dns_provider_id)
        .ok_or_else(|| {
            CoreError::invalid("choose a DNS provider that can create address records")
        })?;
    log.detail("provider_id", provider);
    let dns_providers::Loaded::Cloudflare(cloudflare) =
        dns_providers::load_from(&mut tx, provider).await?
    else {
        return Err(CoreError::invalid(
            "this DNS provider cannot create address records",
        ));
    };
    let mut desired = required_records(&domain.name, domain.www, &addrs);
    for host in &domain.hosts {
        desired.extend(required_records(host, false, &addrs));
    }
    if desired.is_empty() {
        return Err(tailnet::no_address());
    }
    let result = cloudflare
        .publish_addresses(id, provider, &desired, input.confirm.as_deref())
        .await
        .map_err(|error| CoreError::invalid(error.to_string()))?;
    // Reads and row locks only. DNS changes are reported even if this connection was lost.
    let _ = tx.rollback().await;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::admin_only_tests::{Scratch, world};

    #[tokio::test]
    async fn private_dns_refuses_public_domains_and_manual_providers() {
        let Some(url) = crate::test_env::server_url("METRIAL_TEST_DATABASE_URL") else {
            return;
        };
        let scratch = Scratch::new(&url).await;
        let w = world(&scratch.url).await;
        let core = &w.f.core;
        let domain = w.f.own.domain;
        let provider = dns_providers::create(
            core,
            &Actor::Cli,
            dns_providers::NewDnsProvider {
                name: "Manual provider".into(),
                kind: "manual".into(),
                token: None,
                url: None,
            },
        )
        .await
        .unwrap();
        let input = || PrivateDnsInput {
            provider_id: None,
            confirm: None,
        };
        let public = publish_private_dns(core, &Actor::Cli, domain, input())
            .await
            .unwrap_err();
        assert_eq!(public.code().code, "private_dns_requires_private");
        sqlx::query("UPDATE domains SET tailnet_only = true, dns_provider_id = $2 WHERE id = $1")
            .bind(domain)
            .bind(provider.id)
            .execute(&core.db)
            .await
            .unwrap();
        let unsupported = publish_private_dns(core, &Actor::Cli, domain, input())
            .await
            .unwrap_err();
        assert_eq!(unsupported.code().code, "private_dns_provider_unsupported");

        let filter = crate::core::actions::ActionFilter {
            action: Some("domain.private_dns".into()),
            ..Default::default()
        };
        let admin = crate::core::scoped::actions(core, &Actor::Cli, &filter)
            .await
            .unwrap();
        assert_eq!(admin.items.len(), 2);
        let staff = Actor::Staff {
            id: w.staff_id,
            email: "staff@example.test".into(),
        };
        let actions = crate::core::scoped::actions(core, &staff, &filter)
            .await
            .unwrap();
        assert!(actions.items.is_empty());
        let customer_id = crate::core::projects::find(core, w.f.own.subscription)
            .await
            .unwrap()
            .customer_id
            .unwrap();
        let customer = Actor::CustomerToken {
            token: "test".into(),
            customer_id,
        };
        let actions = crate::core::scoped::actions(core, &customer, &filter)
            .await
            .unwrap();
        assert!(actions.items.is_empty());
        core.db.close().await;
        scratch.remove().await;
    }
}
