//! ACME DNS-01 (wildcard certificates): `*.example.com` + `example.com`.
//!
//! The order is split in two so a manual provider can pause in the middle:
//! [`begin`] creates the order and returns the TXT records to publish; [`complete`] (any
//! time later, even after a restart) restores the order, tells the CA to validate and
//! downloads the certificate. [`issue`] runs both with a [`DnsProvider`]: publish, wait until
//! the authoritative name servers show the records, complete, and always remove the records.

#[cfg(test)]
use super::dnsprov::DnsProvider;
use super::{IssueRequest, StoredCertificate, TlsError, acme, dnsq, invalid, store};
use crate::hosting::HostingConfig;
use instant_acme::{
    AuthorizationStatus, ChallengeType, Identifier, NewOrder, OrderStatus, RetryPolicy,
};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// One TXT record the CA looks for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TxtRecord {
    /// Full host name, `_acme-challenge.example.com`.
    pub name: String,
    pub value: String,
}

/// A started order waiting for its TXT records.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PendingOrder {
    pub order_url: String,
    pub records: Vec<TxtRecord>,
}

/// How long [`issue`] waits for the records to show on the name servers
/// (`METRIAL_ACME_DNS_WAIT` seconds, default 180).
pub fn propagation_timeout() -> Duration {
    let secs = std::env::var("METRIAL_ACME_DNS_WAIT")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(180)
        .clamp(1, 3600);
    Duration::from_secs(secs)
}

fn identifiers(request: &IssueRequest) -> Result<Vec<Identifier>, TlsError> {
    Ok(request
        .acme_names()?
        .into_iter()
        .map(Identifier::Dns)
        .collect())
}

/// Creates the order and returns the TXT records that prove control of the names.
pub async fn begin(cfg: &HostingConfig, request: &IssueRequest) -> Result<PendingOrder, TlsError> {
    let identifiers = identifiers(request)?;
    let root = store::prepare(&cfg.tls_dir)?;
    let account = {
        let _lock = store::lock(&root)?;
        acme::account(cfg, &root, request.ca_root.as_deref()).await?
    };
    let mut order = account.new_order(&NewOrder::new(&identifiers)).await?;
    let mut records: Vec<TxtRecord> = Vec::new();
    let mut authorizations = order.authorizations();
    while let Some(auth) = authorizations.next().await {
        let mut auth = auth?;
        match auth.status {
            AuthorizationStatus::Valid => continue,
            AuthorizationStatus::Pending => {}
            _ => return Err(invalid("ACME authorization is not pending or valid")),
        }
        let challenge = auth
            .challenge(ChallengeType::Dns01)
            .ok_or_else(|| invalid("the CA offers no DNS-01 challenge"))?;
        let Identifier::Dns(host) = challenge.identifier().identifier.clone() else {
            return Err(invalid("not a DNS identifier"));
        };
        let record = TxtRecord {
            name: format!("_acme-challenge.{host}"),
            value: challenge.key_authorization().dns_value(),
        };
        if !records.contains(&record) {
            records.push(record);
        }
    }
    Ok(PendingOrder {
        order_url: order.url().to_string(),
        records,
    })
}

/// Validates a started order (the records must be published) and stores the certificate.
pub async fn complete(
    cfg: &HostingConfig,
    request: &IssueRequest,
    order_url: &str,
) -> Result<StoredCertificate, TlsError> {
    let names = request.acme_names()?;
    let root = store::prepare(&cfg.tls_dir)?;
    let account = {
        let _lock = store::lock(&root)?;
        acme::account(cfg, &root, request.ca_root.as_deref()).await?
    };
    let mut order = account.order(order_url.to_string()).await?;
    {
        let mut authorizations = order.authorizations();
        while let Some(auth) = authorizations.next().await {
            let mut auth = auth?;
            match auth.status {
                AuthorizationStatus::Valid => continue,
                AuthorizationStatus::Pending => {}
                _ => return Err(invalid("ACME authorization is not pending or valid")),
            }
            auth.challenge(ChallengeType::Dns01)
                .ok_or_else(|| invalid("the CA offers no DNS-01 challenge"))?
                .set_ready()
                .await?;
        }
    }
    let status = order.poll_ready(&RetryPolicy::default()).await?;
    if status != OrderStatus::Ready {
        return Err(invalid(&format!(
            "ACME order is not ready ({status:?}); the CA did not find the TXT records"
        )));
    }
    let key = order.finalize().await?;
    let chain = order.poll_certificate(&RetryPolicy::default()).await?;
    let _lock = store::lock(&root)?;
    store::save(
        &root,
        &request.domain,
        &names,
        &key,
        &chain,
        chrono::Utc::now().timestamp(),
    )
}

/// The whole wildcard order through `provider`; the records are removed again whatever
/// happens. (The panel runs these steps itself: the provider credentials stay out of the
/// privileged helper, which only does `begin` and `complete`.)
#[cfg(test)]
pub async fn issue(
    cfg: &HostingConfig,
    request: &IssueRequest,
    provider: &dyn DnsProvider,
) -> Result<StoredCertificate, TlsError> {
    let pending = begin(cfg, request).await?;
    let mut created: Vec<(&TxtRecord, String)> = Vec::new();
    let result = async {
        for record in &pending.records {
            let handle = provider.present(&record.name, &record.value).await?;
            created.push((record, handle));
        }
        wait_visible(&pending.records, propagation_timeout()).await?;
        complete(cfg, request, &pending.order_url).await
    }
    .await;
    for (record, handle) in created {
        if let Err(e) = provider.cleanup(&record.name, &record.value, &handle).await {
            eprintln!("tls: cannot remove {}: {e}", record.name);
        }
    }
    result
}

/// Waits until the authoritative name servers answer with every record (grouped by name).
pub async fn wait_visible(records: &[TxtRecord], timeout: Duration) -> Result<(), TlsError> {
    let names: std::collections::BTreeSet<&str> = records.iter().map(|r| r.name.as_str()).collect();
    for name in names {
        let values: Vec<String> = records
            .iter()
            .filter(|r| r.name == name)
            .map(|r| r.value.clone())
            .collect();
        dnsq::wait_for_txt(name, &values, timeout, Duration::from_secs(3))
            .await
            .map_err(TlsError::Dns)?;
    }
    Ok(())
}
