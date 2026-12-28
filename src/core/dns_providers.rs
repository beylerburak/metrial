//! DNS providers: admin-managed credentials that let the panel publish the TXT records of
//! ACME DNS-01 (wildcard certificates). A domain picks one; without one the TXT record is
//! shown and the user verifies it (`manual`). Credentials are stored encrypted
//! (`core::crypto`) and never returned, logged or put in error messages.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{Actor, Core, CoreError, CoreResult, access, actions::Entry, as_id, crypto};
use crate::hosting::tls::dnsprov::{Challtestsrv, Cloudflare, DnsProvider};

const KINDS: &[&str] = &["cloudflare", "manual", "challtestsrv"];

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct DnsProviderView {
    pub id: i64,
    pub name: String,
    /// `cloudflare`, `manual` or `challtestsrv` (development only).
    pub kind: String,
    /// Credentials are stored (never returned).
    pub has_credentials: bool,
    /// Domains that use this provider for wildcard certificates.
    pub domains: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

macro_rules! select {
    ($tail:literal) => {
        concat!(
            "SELECT p.id, p.name, p.kind, p.config <> '' AS has_credentials,
        (SELECT count(*) FROM domains d WHERE d.dns_provider_id = p.id) AS domains,
        p.created_at, p.updated_at FROM dns_providers p ",
            $tail
        )
    };
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewDnsProvider {
    pub name: String,
    pub kind: String,
    /// Cloudflare API token (Zone:DNS:Edit). Never logged.
    #[serde(default)]
    pub token: Option<String>,
    /// pebble-challtestsrv management URL (kind `challtestsrv`).
    #[serde(default)]
    pub url: Option<String>,
}

impl std::fmt::Debug for NewDnsProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NewDnsProvider")
            .field("name", &self.name)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DnsProviderChanges {
    pub name: Option<String>,
    /// A new token replaces the stored credentials.
    pub token: Option<String>,
    pub url: Option<String>,
}

pub async fn list(core: &Core) -> CoreResult<Vec<DnsProviderView>> {
    Ok(sqlx::query_as(select!("ORDER BY p.name"))
        .fetch_all(&core.db)
        .await?)
}

/// A provider by id or exact name.
pub async fn find(core: &Core, key: &str) -> CoreResult<DnsProviderView> {
    let row = match as_id(key) {
        Some(id) => {
            sqlx::query_as(select!("WHERE p.id = $1"))
                .bind(id)
                .fetch_optional(&core.db)
                .await?
        }
        None => {
            sqlx::query_as(select!("WHERE p.name = $1"))
                .bind(key.trim())
                .fetch_optional(&core.db)
                .await?
        }
    };
    row.ok_or_else(|| CoreError::not_found("dns provider"))
}

fn valid_name(name: &str) -> CoreResult<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(CoreError::invalid("name is required"));
    }
    if name.chars().count() > 64 || name.chars().any(char::is_control) {
        return Err(CoreError::invalid("invalid dns provider name"));
    }
    Ok(name.to_string())
}

fn valid_token(token: &str) -> CoreResult<String> {
    let token = token.trim();
    if token.is_empty() || token.len() > 512 || !token.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(CoreError::invalid("invalid dns provider token"));
    }
    Ok(token.to_string())
}

fn valid_url(url: &str) -> CoreResult<String> {
    let url = url.trim().trim_end_matches('/');
    if !(url.starts_with("http://") || url.starts_with("https://"))
        || url.len() > 200
        || !url.bytes().all(|b| b.is_ascii_graphic())
    {
        return Err(CoreError::invalid("invalid dns provider url"));
    }
    Ok(url.to_string())
}

/// The encrypted `config` column for a kind.
fn seal(kind: &str, token: Option<&str>, url: Option<&str>) -> CoreResult<String> {
    match kind {
        "cloudflare" => {
            let token =
                token.ok_or_else(|| CoreError::invalid("a Cloudflare provider needs a token"))?;
            crypto::encrypt(&json!({ "token": valid_token(token)? }).to_string())
        }
        "challtestsrv" => {
            let url =
                url.ok_or_else(|| CoreError::invalid("a challtestsrv provider needs a url"))?;
            crypto::encrypt(&json!({ "url": valid_url(url)? }).to_string())
        }
        _ => Ok(String::new()),
    }
}

pub async fn create(
    core: &Core,
    actor: &Actor,
    input: NewDnsProvider,
) -> CoreResult<DnsProviderView> {
    access::require_admin(actor)?;
    let mut log = Entry::new("dns_provider.create");
    log.detail("kind", &input.kind);
    let result = async {
        let name = valid_name(&input.name)?;
        log.label(&name);
        if !KINDS.contains(&input.kind.as_str()) {
            return Err(CoreError::invalid("invalid dns provider kind"));
        }
        if input.kind == "challtestsrv" && core.hosting.system {
            return Err(CoreError::invalid("invalid dns provider kind"));
        }
        let config = seal(&input.kind, input.token.as_deref(), input.url.as_deref())?;
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO dns_providers (name, kind, config) VALUES ($1, $2, $3) RETURNING id",
        )
        .bind(&name)
        .bind(&input.kind)
        .bind(&config)
        .fetch_one(&core.db)
        .await?;
        log.set_target("dns_provider", id);
        find(core, &id.to_string()).await
    }
    .await;
    log.finish(core, actor, result).await
}

pub async fn update(
    core: &Core,
    actor: &Actor,
    id: i64,
    input: DnsProviderChanges,
) -> CoreResult<DnsProviderView> {
    access::require_admin(actor)?;
    let mut log = Entry::new("dns_provider.update");
    log.set_target("dns_provider", id);
    log.detail("token_changed", input.token.is_some());
    let result = async {
        let current = find(core, &id.to_string()).await?;
        log.label(&current.name);
        let name = match &input.name {
            Some(n) => valid_name(n)?,
            None => current.name.clone(),
        };
        if input.token.is_none() && input.url.is_none() && input.name.is_none() {
            return Err(CoreError::invalid("nothing to change"));
        }
        if (input.token.is_some() && current.kind != "cloudflare")
            || (input.url.is_some() && current.kind != "challtestsrv")
        {
            return Err(CoreError::invalid("this provider has no such credential"));
        }
        let config = if input.token.is_some() || input.url.is_some() {
            Some(seal(
                &current.kind,
                input.token.as_deref(),
                input.url.as_deref(),
            )?)
        } else {
            None
        };
        sqlx::query(
            "UPDATE dns_providers SET name = $2, config = COALESCE($3, config), updated_at = now()
             WHERE id = $1",
        )
        .bind(id)
        .bind(&name)
        .bind(config)
        .execute(&core.db)
        .await?;
        find(core, &id.to_string()).await
    }
    .await;
    log.finish(core, actor, result).await
}

/// Deletes a provider; refused while a domain uses it.
pub async fn remove(core: &Core, actor: &Actor, id: i64) -> CoreResult<DnsProviderView> {
    access::require_admin(actor)?;
    let mut log = Entry::new("dns_provider.remove");
    log.set_target("dns_provider", id);
    let result = async {
        let current = find(core, &id.to_string()).await?;
        log.label(&current.name);
        if current.domains > 0 {
            return Err(CoreError::conflict(format!(
                "the dns provider is used by {} domain(s); change them first",
                current.domains
            )));
        }
        sqlx::query("DELETE FROM dns_providers WHERE id = $1")
            .bind(id)
            .execute(&core.db)
            .await?;
        Ok(current)
    }
    .await;
    log.finish(core, actor, result).await
}

#[derive(Debug, Serialize)]
pub struct TestResult {
    pub ok: bool,
    pub message: String,
}

/// Checks the stored credentials (Cloudflare: the token is valid and active).
pub async fn test(core: &Core, actor: &Actor, id: i64) -> CoreResult<TestResult> {
    access::require_admin(actor)?;
    let mut log = Entry::new("dns_provider.test");
    log.set_target("dns_provider", id);
    let result = async {
        let current = find(core, &id.to_string()).await?;
        log.label(&current.name);
        let outcome = match current.kind.as_str() {
            "cloudflare" => match load(core, id).await? {
                Loaded::Cloudflare(cf) => cf.verify().await.map_err(|e| e.to_string()),
                _ => Err("not a Cloudflare provider".to_string()),
            },
            "manual" => Ok(()),
            _ => Ok(()),
        };
        Ok(match outcome {
            Ok(()) => TestResult {
                ok: true,
                message: "ok".into(),
            },
            Err(message) => TestResult { ok: false, message },
        })
    }
    .await;
    log.finish(core, actor, result).await
}

/// A provider ready to use.
pub(crate) enum Loaded {
    Manual,
    Cloudflare(Cloudflare),
    Challtestsrv(Challtestsrv),
}

impl Loaded {
    /// The automatic provider, `None` for manual.
    pub(crate) fn automatic(&self) -> Option<&dyn DnsProvider> {
        match self {
            Loaded::Manual => None,
            Loaded::Cloudflare(c) => Some(c),
            Loaded::Challtestsrv(c) => Some(c),
        }
    }
}

pub(crate) async fn load(core: &Core, id: i64) -> CoreResult<Loaded> {
    load_from(&mut *core.db.acquire().await?, id).await
}

pub(crate) async fn load_from(conn: &mut sqlx::PgConnection, id: i64) -> CoreResult<Loaded> {
    let (kind, config): (String, String) =
        sqlx::query_as("SELECT kind, config FROM dns_providers WHERE id = $1")
            .bind(id)
            .fetch_optional(conn)
            .await?
            .ok_or_else(|| CoreError::not_found("dns provider"))?;
    if kind == "manual" {
        return Ok(Loaded::Manual);
    }
    let plain = crypto::decrypt(&config)?;
    let value: serde_json::Value =
        serde_json::from_str(&plain).map_err(|_| CoreError::Internal("provider config".into()))?;
    match kind.as_str() {
        "cloudflare" => Ok(Loaded::Cloudflare(Cloudflare::new(
            value["token"].as_str().unwrap_or_default(),
        ))),
        "challtestsrv" => Ok(Loaded::Challtestsrv(Challtestsrv::new(
            value["url"].as_str().unwrap_or_default(),
        ))),
        _ => Err(CoreError::Internal("unknown provider kind".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_input() {
        assert!(valid_name("  ").is_err());
        assert_eq!(valid_name(" CF main ").unwrap(), "CF main");
        assert!(valid_token("abc def").is_err());
        assert!(valid_token("").is_err());
        assert_eq!(valid_token(" tok_123-x ").unwrap(), "tok_123-x");
        assert!(valid_url("ftp://x").is_err());
        assert_eq!(
            valid_url("http://127.0.0.1:8055/").unwrap(),
            "http://127.0.0.1:8055"
        );
    }

    #[test]
    fn debug_output_hides_the_token() {
        let p = NewDnsProvider {
            name: "x".into(),
            kind: "cloudflare".into(),
            token: Some("super-secret".into()),
            url: None,
        };
        assert!(!format!("{p:?}").contains("super-secret"));
    }
}
