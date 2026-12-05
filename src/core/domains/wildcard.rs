//! Wildcard certificates (`*.example.com` + `example.com`) through ACME DNS-01.
//!
//! The domain's DNS provider publishes the TXT records (Cloudflare) and the panel waits until
//! the authoritative name servers show them. Without a provider (manual), the order is
//! started, the TXT records are shown and `verify_wildcard` finishes it later. Renewal runs
//! through `ssl::obtain` like any other certificate; manual orders cannot renew by themselves.

use std::{collections::HashMap, time::Duration};

use serde::{Deserialize, Serialize};
use sqlx::PgConnection;

use super::ssl::{TLS, acme_contact, install, tls_blocking, tls_error, tls_run};
use super::{DomainView, get};
use crate::core::{
    Actor, Core, CoreError, CoreResult, access,
    actions::Entry,
    dns_providers::{self, Loaded},
};
use crate::hosting::tls::{
    IssueRequest, StoredCertificate, TlsError,
    dns01::{self, TxtRecord},
    dnsprov::DnsProvider,
};

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IssueWildcard {
    #[serde(default)]
    pub id: i64,
    /// DNS provider to use and remember for the domain; `0` = manual. Admin only.
    pub provider: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct WildcardResult {
    /// `issued`, or `pending` while the TXT records must be published and verified.
    pub status: &'static str,
    pub domain: DomainView,
    /// The TXT records to publish (pending).
    pub records: Vec<TxtRecord>,
}

/// Provider names and pending challenges of the given domains.
pub(super) async fn extras(
    conn: &mut PgConnection,
    ids: &[i64],
) -> CoreResult<HashMap<i64, (Option<String>, Vec<TxtRecord>)>> {
    let mut out: HashMap<i64, (Option<String>, Vec<TxtRecord>)> = HashMap::new();
    let providers: Vec<(i64, String)> = sqlx::query_as(
        "SELECT d.id, p.name FROM domains d JOIN dns_providers p ON p.id = d.dns_provider_id
         WHERE d.id = ANY($1)",
    )
    .bind(ids)
    .fetch_all(&mut *conn)
    .await?;
    for (id, name) in providers {
        out.entry(id).or_default().0 = Some(name);
    }
    let pending: Vec<(i64, serde_json::Value)> =
        sqlx::query_as("SELECT domain_id, records FROM dns_challenges WHERE domain_id = ANY($1)")
            .bind(ids)
            .fetch_all(&mut *conn)
            .await?;
    for (id, records) in pending {
        out.entry(id).or_default().1 = serde_json::from_value(records).unwrap_or_default();
    }
    Ok(out)
}

fn request(core: &Core, name: &str) -> IssueRequest {
    IssueRequest {
        domain: name.to_string(),
        include_www: true,
        ca_root: core.hosting.acme_ca_root.clone(),
        wildcard: true,
        include_webmail: false,
        extra_hosts: Vec::new(),
    }
}

/// The whole wildcard order through `provider`: the helper starts and finishes the order, the
/// panel publishes the TXT records (the provider's credentials never reach the helper), waits
/// until the name servers show them and always removes them again.
pub(crate) async fn issue_with_provider(
    core: &Core,
    request: &IssueRequest,
    provider: &dyn DnsProvider,
) -> Result<StoredCertificate, TlsError> {
    let contact = acme_contact(core).await;
    let pending = {
        let (host, req, contact) = (core.host(), request.clone(), contact.clone());
        tls_run(move || host.tls_dns01_begin(&req, contact.as_deref())).await?
    };
    let mut created: Vec<(&TxtRecord, String)> = Vec::new();
    let result = async {
        for record in &pending.records {
            let handle = provider.present(&record.name, &record.value).await?;
            created.push((record, handle));
        }
        dns01::wait_visible(&pending.records, dns01::propagation_timeout()).await?;
        let (host, req) = (core.host(), request.clone());
        let order_url = pending.order_url.clone();
        tls_run(move || host.tls_dns01_complete(&req, &order_url, contact.as_deref())).await
    }
    .await;
    for (record, handle) in created {
        if let Err(e) = provider.cleanup(&record.name, &record.value, &handle).await {
            eprintln!("tls: cannot remove {}: {e}", record.name);
        }
    }
    result
}

async fn provider_of(core: &Core, provider_id: Option<i64>) -> CoreResult<Loaded> {
    match provider_id {
        Some(id) => dns_providers::load(core, id).await,
        None => Ok(Loaded::Manual),
    }
}

/// Starts or performs a wildcard order for the domain: with an automatic provider the
/// certificate is issued and served; otherwise the TXT records are returned to publish.
pub async fn issue_wildcard(
    core: &Core,
    actor: &Actor,
    input: IssueWildcard,
) -> CoreResult<WildcardResult> {
    access::domain(core, actor, input.id).await?;
    // Choosing a provider spends the admin's credentials: admin only.
    if input.provider.is_some() {
        access::require_operator(actor)?;
    }
    let mut log = Entry::new("ssl.issue_wildcard");
    log.set_target("domain", input.id);
    let result = start(core, actor, &mut log, input).await;
    log.finish(core, actor, result).await
}

async fn start(
    core: &Core,
    actor: &Actor,
    log: &mut Entry,
    input: IssueWildcard,
) -> CoreResult<WildcardResult> {
    let _guard = TLS.lock().await;
    let d = get(core, input.id).await?.domain;
    log.label(&d.name);
    log.set_subscription(d.subscription_id);
    let req = request(core, &d.name);
    // The address preflight uses the base name. ACME still proves control with DNS-01.
    super::ownership::check_order(core, &req, super::reservation::user_request(actor)).await?;
    let mut provider_id = d.dns_provider_id;
    if let Some(wanted) = input.provider {
        provider_id = (wanted != 0).then_some(wanted);
        if let Some(id) = provider_id {
            dns_providers::find(core, &id.to_string()).await?;
        }
        sqlx::query("UPDATE domains SET dns_provider_id = $2 WHERE id = $1")
            .bind(input.id)
            .bind(provider_id)
            .execute(&core.db)
            .await?;
    }
    let loaded = provider_of(core, provider_id).await?;
    log.detail(
        "provider",
        if loaded.automatic().is_some() {
            "automatic"
        } else {
            "manual"
        },
    );
    match loaded.automatic() {
        Some(provider) => {
            let stored = issue_with_provider(core, &req, provider)
                .await
                .map_err(tls_error)?;
            finish(core, log, input.id, stored, false).await?;
            Ok(WildcardResult {
                status: "issued",
                domain: get(core, input.id).await?,
                records: Vec::new(),
            })
        }
        None => {
            let (host, contact) = (core.host(), acme_contact(core).await);
            let pending =
                tls_blocking(move || host.tls_dns01_begin(&req, contact.as_deref())).await?;
            sqlx::query(
                "INSERT INTO dns_challenges (domain_id, order_url, records) VALUES ($1, $2, $3)
                 ON CONFLICT (domain_id) DO UPDATE SET order_url = EXCLUDED.order_url,
                     records = EXCLUDED.records, created_at = now()",
            )
            .bind(input.id)
            .bind(&pending.order_url)
            .bind(serde_json::to_value(&pending.records).unwrap_or_default())
            .execute(&core.db)
            .await?;
            log.detail("records", pending.records.len());
            Ok(WildcardResult {
                status: "pending",
                domain: get(core, input.id).await?,
                records: pending.records,
            })
        }
    }
}

async fn finish(
    core: &Core,
    log: &mut Entry,
    id: i64,
    stored: StoredCertificate,
    renewal: bool,
) -> CoreResult<()> {
    let cert = install(core, id, stored, "letsencrypt", renewal, true).await?;
    sqlx::query("DELETE FROM dns_challenges WHERE domain_id = $1")
        .bind(id)
        .execute(&core.db)
        .await?;
    log.detail("issuer", &cert.issuer);
    log.detail("expires_at", cert.expires_at);
    Ok(())
}

/// Finishes a started manual order once the TXT records are published.
pub async fn verify_wildcard(core: &Core, actor: &Actor, id: i64) -> CoreResult<WildcardResult> {
    access::domain(core, actor, id).await?;
    let mut log = Entry::new("ssl.verify_wildcard");
    log.set_target("domain", id);
    let result = verify(core, actor, &mut log, id).await;
    log.finish(core, actor, result).await
}

async fn verify(
    core: &Core,
    actor: &Actor,
    log: &mut Entry,
    id: i64,
) -> CoreResult<WildcardResult> {
    let _guard = TLS.lock().await;
    let d = get(core, id).await?.domain;
    log.label(&d.name);
    log.set_subscription(d.subscription_id);
    let req = request(core, &d.name);
    super::ownership::check_order(core, &req, super::reservation::user_request(actor)).await?;
    let (order_url, records): (String, serde_json::Value) =
        sqlx::query_as("SELECT order_url, records FROM dns_challenges WHERE domain_id = $1")
            .bind(id)
            .fetch_optional(&core.db)
            .await?
            .ok_or_else(|| CoreError::not_found("dns challenge"))?;
    let records: Vec<TxtRecord> = serde_json::from_value(records)
        .map_err(|_| CoreError::Internal("stored challenge".into()))?;
    // A short wait only: the user presses the button again when DNS is slow.
    dns01::wait_visible(&records, Duration::from_secs(10))
        .await
        .map_err(tls_error)?;
    let (host, contact) = (core.host(), acme_contact(core).await);
    let stored =
        tls_blocking(move || host.tls_dns01_complete(&req, &order_url, contact.as_deref())).await?;
    finish(core, log, id, stored, false).await?;
    Ok(WildcardResult {
        status: "issued",
        domain: get(core, id).await?,
        records: Vec::new(),
    })
}

/// Renewal of a wildcard certificate; called by `ssl::obtain` with the TLS lock held.
pub(super) async fn renew(
    core: &Core,
    log: &mut Entry,
    d: &super::Domain,
    renewal: bool,
    requested_by: Option<&Actor>,
) -> CoreResult<DomainView> {
    let req = request(core, &d.name);
    super::ownership::check_order(core, &req, requested_by).await?;
    let loaded = provider_of(core, d.dns_provider_id).await?;
    let Some(provider) = loaded.automatic() else {
        return Err(CoreError::invalid(
            "DNS: a wildcard certificate renews automatically only with a DNS provider; \
             start it again with the wildcard issue command and verify the TXT records",
        ));
    };
    let stored = issue_with_provider(core, &req, provider)
        .await
        .map_err(tls_error)?;
    finish(core, log, d.id, stored, renewal).await?;
    get(core, d.id).await
}
