//! Per-domain ACME challenge for regular (non-wildcard) Let's Encrypt certificates:
//! `http-01` (default) or `dns-01` through a DNS provider. The choice is stored on the
//! domain (`acme_challenge`, `dns_provider_id`) and issuance and renewal both follow it.

use serde::Deserialize;

use crate::core::{Actor, Core, CoreError, CoreResult, access, dns_providers};

pub const HTTP_01: &str = "http-01";
pub const DNS_01: &str = "dns-01";

/// Input of `ssl issue`: both fields empty = use what the domain has stored.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SslIssue {
    #[serde(default)]
    pub id: i64,
    /// `http-01` or `dns-01`; remembered for renewals. `dns-01` is operator only.
    pub challenge: Option<String>,
    /// DNS provider id for `dns-01`; remembered for the domain. Operator only.
    pub provider: Option<i64>,
}

/// The challenge a certificate order uses and the provider behind it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub challenge: &'static str,
    pub provider: Option<i64>,
}

/// Combines the stored settings with an explicit request. Pure, so it is easy to test.
pub fn resolve_choice(
    stored: &str,
    stored_provider: Option<i64>,
    wanted: Option<&str>,
    provider: Option<i64>,
) -> Result<Choice, String> {
    let wanted = match wanted.map(|w| w.trim().to_ascii_lowercase()) {
        None => None,
        Some(w) if w == HTTP_01 => Some(HTTP_01),
        Some(w) if w == DNS_01 => Some(DNS_01),
        Some(_) => return Err("challenge must be http-01 or dns-01".into()),
    };
    let challenge = match (wanted, stored) {
        (Some(w), _) => w,
        (None, DNS_01) => DNS_01,
        (None, _) if provider.is_some() => return Err("a provider needs --challenge dns-01".into()),
        (None, _) => HTTP_01,
    };
    if challenge == HTTP_01 {
        if provider.is_some() {
            return Err("a DNS provider applies to dns-01 only".into());
        }
        return Ok(Choice {
            challenge: HTTP_01,
            provider: stored_provider,
        });
    }
    match provider.or(stored_provider) {
        Some(id) => Ok(Choice {
            challenge: DNS_01,
            provider: Some(id),
        }),
        None => Err("dns-01 needs a DNS provider (--provider <id|name>)".into()),
    }
}

/// Checks the request against the domain and returns the effective choice plus whether the
/// request changes the stored settings. Choosing dns-01 or a provider spends the operator's
/// provider credentials: operators only.
pub(super) async fn effective(
    core: &Core,
    actor: Option<&Actor>,
    stored: &super::Domain,
    input: &SslIssue,
) -> CoreResult<(Choice, bool)> {
    let choice = resolve_choice(
        &stored.acme_challenge,
        stored.dns_provider_id,
        input.challenge.as_deref(),
        input.provider,
    )
    .map_err(CoreError::invalid)?;
    let explicit = input.challenge.is_some() || input.provider.is_some();
    if explicit
        && choice.challenge == DNS_01
        && let Some(actor) = actor
    {
        access::require_operator(actor)?;
    }
    if choice.challenge == DNS_01 {
        let id = choice.provider.unwrap_or_default();
        dns_providers::find(core, &id.to_string()).await?;
        if dns_providers::load(core, id).await?.automatic().is_none() {
            return Err(CoreError::invalid(
                "dns-01 for a site certificate needs an automatic DNS provider (not manual)",
            ));
        }
    }
    Ok((choice, explicit))
}

/// Remembers a successful choice for renewals.
pub(super) async fn persist(core: &Core, id: i64, choice: &Choice) -> CoreResult<()> {
    sqlx::query("UPDATE domains SET acme_challenge = $2, dns_provider_id = $3 WHERE id = $1")
        .bind(id)
        .bind(choice.challenge)
        .bind(choice.provider)
        .execute(&core.db)
        .await?;
    Ok(())
}

/// The provider of a dns-01 domain, loaded for an order.
pub(super) async fn load_provider(
    core: &Core,
    provider_id: Option<i64>,
) -> CoreResult<dns_providers::Loaded> {
    let Some(id) = provider_id else {
        return Err(CoreError::invalid(
            "DNS: this domain uses dns-01 but has no DNS provider; set one with `ssl issue --challenge dns-01 --provider <id|name>`",
        ));
    };
    dns_providers::load(core, id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(
        stored: &str,
        sp: Option<i64>,
        w: Option<&str>,
        p: Option<i64>,
    ) -> Result<Choice, String> {
        resolve_choice(stored, sp, w, p)
    }

    #[test]
    fn defaults_to_http01() {
        let c = pick(HTTP_01, None, None, None).unwrap();
        assert_eq!((c.challenge, c.provider), (HTTP_01, None));
    }

    #[test]
    fn stored_dns01_is_kept_for_renewals() {
        let c = pick(DNS_01, Some(4), None, None).unwrap();
        assert_eq!((c.challenge, c.provider), (DNS_01, Some(4)));
    }

    #[test]
    fn dns01_needs_a_provider() {
        assert!(pick(HTTP_01, None, Some("dns-01"), None).is_err());
        let c = pick(HTTP_01, None, Some("DNS-01"), Some(2)).unwrap();
        assert_eq!((c.challenge, c.provider), (DNS_01, Some(2)));
        // A provider already on the domain (from a wildcard) is reused.
        let c = pick(HTTP_01, Some(9), Some("dns-01"), None).unwrap();
        assert_eq!(c.provider, Some(9));
    }

    #[test]
    fn switching_back_keeps_the_provider_for_wildcards() {
        let c = pick(DNS_01, Some(4), Some("http-01"), None).unwrap();
        assert_eq!((c.challenge, c.provider), (HTTP_01, Some(4)));
    }

    #[test]
    fn rejects_mismatched_input() {
        assert!(pick(HTTP_01, None, Some("tls-alpn-01"), None).is_err());
        assert!(pick(HTTP_01, None, Some("http-01"), Some(1)).is_err());
        assert!(pick(HTTP_01, None, None, Some(1)).is_err());
        // A new provider on a dns-01 domain replaces the stored one.
        let c = pick(DNS_01, Some(4), None, Some(5)).unwrap();
        assert_eq!(c.provider, Some(5));
    }
}
