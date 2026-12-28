//! DNS preflight for customer certificate requests.

use std::net::IpAddr;

use super::{normalize, reservation::ReservedNames};
use crate::core::{Actor, Core, CoreError, CoreResult, cloudflare, mail::resolver, network};
use crate::hosting::cloudflare::Ranges;
use crate::hosting::tls::IssueRequest;

pub(super) async fn check_order(
    core: &Core,
    request: &IssueRequest,
    requested_by: Option<&Actor>,
) -> CoreResult<()> {
    if let Some(actor) = requested_by {
        let names = request.acme_names().map_err(super::ssl::tls_error)?;
        check_certificate(core, &names, actor).await?;
    }
    Ok(())
}

pub(super) async fn check_certificate(
    core: &Core,
    names: &[String],
    actor: &Actor,
) -> CoreResult<()> {
    ReservedNames::load(core).await?.check(names)?;
    if actor.customer_scope().is_none() {
        return Ok(());
    }
    let (mut ips, ranges) =
        tokio::join!(network::ownership_addresses(core), cloudflare::ranges(core));
    // A private domain's DNS points at the Tailscale address.
    let bases: Vec<&str> = names
        .iter()
        .map(|n| n.strip_prefix("*.").unwrap_or(n))
        .collect();
    let private: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM domains WHERE tailnet_only AND name = ANY($1))",
    )
    .bind(&bases)
    .fetch_one(&core.db)
    .await?;
    if private {
        let a = super::tailnet::addresses(core).await;
        ips.extend(a.ipv4.map(IpAddr::V4));
        ips.extend(a.ipv6.map(IpAddr::V6));
    }
    let matches = futures_util::future::join_all(
        names
            .iter()
            .map(|name| certificate_dns_matches(name, &ips, &ranges, resolver::addresses)),
    )
    .await;
    if let Some((name, _)) = names.iter().zip(matches).find(|(_, matches)| !matches) {
        let host = name.strip_prefix("*.").unwrap_or(name);
        return Err(CoreError::invalid(format!(
            "To request a certificate for {name}, point the A/AAAA record for {host} to this server's public IP or proxy the name through Cloudflare."
        )));
    }
    Ok(())
}

async fn certificate_dns_matches<F>(
    name: &str,
    ips: &[IpAddr],
    cloudflare: &Ranges,
    addresses: impl FnOnce(String) -> F,
) -> bool
where
    F: Future<Output = Vec<IpAddr>>,
{
    let name = normalize(name);
    let host = name.strip_prefix("*.").unwrap_or(&name);
    let resolved = addresses(host.into()).await;
    resolved.iter().any(|ip| ips.contains(ip))
        || (!resolved.is_empty() && resolved.iter().all(|ip| cloudflare.contains(*ip)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn certificates_need_a_local_address_or_cloudflare() {
        let v4 = "203.0.113.7".parse().unwrap();
        let v6 = "2001:db8::7".parse().unwrap();
        let other = "198.51.100.7".parse().unwrap();
        let cf4 = "104.21.5.6".parse().unwrap();
        let cf6 = "2606:4700::7".parse().unwrap();
        for (records, allowed) in [
            (vec![v4], true),
            (vec![v6], true),
            (vec![cf4, cf6], true),
            (vec![cf4, other], false),
            (vec![other], false),
            (vec![], false),
        ] {
            let lookup = |host| async move {
                assert_eq!(host, "a.test");
                records
            };
            assert_eq!(
                certificate_dns_matches("*.A.TEST.", &[v4, v6], &Ranges::shipped(), lookup).await,
                allowed
            );
        }
    }
}
