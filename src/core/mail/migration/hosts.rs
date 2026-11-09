//! Mail host aliases: extra names Postfix and Dovecot answer with a valid certificate (SNI),
//! e.g. the old server's `mail.example.net` that every client of the moved domains uses. The
//! certificate must be ready before the name's DNS moves here, so it comes through ACME DNS-01
//! (a DNS provider with an API; renewed automatically), an uploaded PEM pair, or a copy of the
//! one the old server holds (an import source, over SSH).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::super::{apply, lock_mail};
use crate::core::{
    Actor, Core, CoreError, CoreResult, access,
    actions::Entry,
    as_id, dns_providers,
    domains::{
        ssl::{TLS, tls_blocking, tls_error},
        wildcard::issue_with_provider,
    },
};
use crate::hosting::{
    tls::{IssueRequest, StoredCertificate},
    valid_domain,
};

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct MailHostAlias {
    pub id: i64,
    pub name: String,
    /// `dns01`, `upload` or `import`; `null` while the name has no certificate (clients get
    /// the server's default certificate, which does not name it).
    pub cert_source: Option<String>,
    pub dns_provider_id: Option<i64>,
    pub dns_provider: Option<String>,
    pub issuer: Option<String>,
    pub expires_at: Option<DateTime<Utc>>,
    pub has_certificate: bool,
    /// Why the last issue/renewal failed.
    pub last_error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

macro_rules! select {
    ($tail:literal) => {
        concat!(
            "SELECT a.id, a.name, a.cert_source, a.dns_provider_id, p.name AS dns_provider,
                    a.issuer, a.expires_at, a.fullchain_path IS NOT NULL AS has_certificate,
                    a.last_error, a.created_at, a.updated_at
             FROM mail_host_aliases a LEFT JOIN dns_providers p ON p.id = a.dns_provider_id ",
            $tail
        )
    };
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewMailHost {
    pub name: String,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UploadCertificate {
    pub key_pem: String,
    pub chain_pem: String,
}

impl std::fmt::Debug for UploadCertificate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("UploadCertificate { .. }")
    }
}

pub async fn list_hosts(core: &Core) -> CoreResult<Vec<MailHostAlias>> {
    Ok(sqlx::query_as(select!("ORDER BY a.name"))
        .fetch_all(&core.db)
        .await?)
}

/// An alias by id or name.
pub async fn find_host(core: &Core, key: &str) -> CoreResult<MailHostAlias> {
    let row = match as_id(key) {
        Some(id) => {
            sqlx::query_as(select!("WHERE a.id = $1"))
                .bind(id)
                .fetch_optional(&core.db)
                .await?
        }
        None => {
            sqlx::query_as(select!("WHERE a.name = $1"))
                .bind(normalize(key))
                .fetch_optional(&core.db)
                .await?
        }
    };
    row.ok_or_else(|| CoreError::not_found("mail host alias"))
}

fn normalize(name: &str) -> String {
    name.trim().trim_end_matches('.').to_lowercase()
}

/// Names that already have another meaning here cannot be an alias: the server's mail host
/// name, the panel host and a hosted domain (their certificates are kept elsewhere; the TLS
/// store has one folder per name).
async fn check_name(core: &Core, name: &str) -> CoreResult<()> {
    if !valid_domain(name) {
        return Err(CoreError::invalid("invalid mail host name"));
    }
    if crate::core::network::mail_hostname(core).await.as_deref() == Some(name) {
        return Err(CoreError::conflict(
            "this is the server's mail host name already",
        ));
    }
    if let Ok(panel) = crate::core::setup::panel_state(core).await
        && (panel.host.as_deref() == Some(name) || panel.aliases.iter().any(|a| a == name))
    {
        return Err(CoreError::conflict("this name is the panel's host name"));
    }
    let hosted: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM domains WHERE name = $1)")
        .bind(name)
        .fetch_one(&core.db)
        .await?;
    if hosted {
        return Err(CoreError::conflict(
            "a domain with this name is hosted here; its own certificate serves mail.<domain>",
        ));
    }
    Ok(())
}

pub async fn create_host(
    core: &Core,
    actor: &Actor,
    input: NewMailHost,
) -> CoreResult<MailHostAlias> {
    access::require_admin(actor)?;
    let mut log = Entry::new("mail_host.create");
    let result = async {
        let name = normalize(&input.name);
        log.label(&name);
        check_name(core, &name).await?;
        let id: i64 =
            sqlx::query_scalar("INSERT INTO mail_host_aliases (name) VALUES ($1) RETURNING id")
                .bind(&name)
                .fetch_one(&core.db)
                .await?;
        log.set_target("mail_host", id);
        find_host(core, &id.to_string()).await
    }
    .await;
    log.finish(core, actor, result).await
}

/// Deletes the alias and its certificate; the name is no longer served with it.
pub async fn remove_host(core: &Core, actor: &Actor, id: i64) -> CoreResult<MailHostAlias> {
    access::require_admin(actor)?;
    let mut log = Entry::new("mail_host.remove");
    log.set_target("mail_host", id);
    let result = async {
        let alias = find_host(core, &id.to_string()).await?;
        log.label(&alias.name);
        let _guard = TLS.lock().await;
        let mut tx = core.db.begin().await?;
        lock_mail(&mut tx).await?;
        sqlx::query("DELETE FROM mail_host_aliases WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        apply(core, &mut tx).await?;
        tx.commit().await?;
        if alias.has_certificate {
            let (host, name) = (core.host(), alias.name.clone());
            if let Err(e) = tls_blocking(move || host.tls_remove(&name)).await {
                eprintln!("mail: cannot remove the certificate of {}: {e}", alias.name);
            }
        }
        Ok(alias)
    }
    .await;
    log.finish(core, actor, result).await
}

/// Puts a stored certificate into service for the alias (mail TLS copies, SNI) and retires
/// older generations. Called with the TLS lock held.
async fn install(
    core: &Core,
    log: &mut Entry,
    alias: &MailHostAlias,
    stored: StoredCertificate,
    source: &'static str,
    provider: Option<i64>,
) -> CoreResult<()> {
    if !crate::hosting::tls::name_covered(&stored.info.domains, &alias.name) {
        return Err(CoreError::invalid(format!(
            "the certificate does not cover {}",
            alias.name
        )));
    }
    let expires = DateTime::from_timestamp(stored.info.expires_at, 0)
        .ok_or_else(|| CoreError::invalid("certificate expiry out of range"))?;
    let mut tx = core.db.begin().await?;
    lock_mail(&mut tx).await?;
    sqlx::query(
        "UPDATE mail_host_aliases SET cert_source = $2, dns_provider_id = $3, issuer = $4,
                expires_at = $5, private_key_path = $6, fullchain_path = $7, last_error = NULL,
                updated_at = now()
         WHERE id = $1",
    )
    .bind(alias.id)
    .bind(source)
    .bind(provider)
    .bind(&stored.info.issuer)
    .bind(expires)
    .bind(stored.private_key.display().to_string())
    .bind(stored.fullchain.display().to_string())
    .execute(&mut *tx)
    .await?;
    apply(core, &mut tx).await?;
    tx.commit().await?;
    log.detail("issuer", &stored.info.issuer);
    log.detail("expires_at", expires);
    let (host, name, keep) = (core.host(), alias.name.clone(), stored.fullchain.clone());
    if let Err(e) = tls_blocking(move || host.tls_retire(&name, &keep)).await {
        eprintln!(
            "mail: cannot retire old certificates of {}: {e}",
            alias.name
        );
    }
    Ok(())
}

/// Drops a stored generation that was not put into service (keeps the current one).
async fn discard(core: &Core, alias: &MailHostAlias) {
    let current: Option<String> =
        sqlx::query_scalar("SELECT fullchain_path FROM mail_host_aliases WHERE id = $1")
            .bind(alias.id)
            .fetch_optional(&core.db)
            .await
            .ok()
            .flatten();
    let (host, name) = (core.host(), alias.name.clone());
    let _ = tls_blocking(move || match current {
        Some(keep) => host.tls_retire(&name, std::path::Path::new(&keep)),
        None => host.tls_remove(&name),
    })
    .await;
}

async fn record_error(core: &Core, id: i64, error: &CoreError) {
    let _ = sqlx::query(
        "UPDATE mail_host_aliases SET last_error = $2, updated_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(error.to_string())
    .execute(&core.db)
    .await;
}

/// Issues the alias's certificate through ACME DNS-01 with a DNS provider that has an API
/// (`provider`, else the one used last). Works before the name points here.
pub async fn issue_host_certificate(
    core: &Core,
    actor: &Actor,
    id: i64,
    provider: Option<i64>,
) -> CoreResult<MailHostAlias> {
    access::require_admin(actor)?;
    let mut log = Entry::new("mail_host.issue");
    log.set_target("mail_host", id);
    let result = issue(core, &mut log, id, provider).await;
    log.finish(core, actor, result).await
}

async fn issue(
    core: &Core,
    log: &mut Entry,
    id: i64,
    provider: Option<i64>,
) -> CoreResult<MailHostAlias> {
    let alias = find_host(core, &id.to_string()).await?;
    log.label(&alias.name);
    let provider_id = provider.or(alias.dns_provider_id).ok_or_else(|| {
        CoreError::invalid("choose a DNS provider (Tools & Settings › DNS providers) for DNS-01")
    })?;
    let loaded = dns_providers::load(core, provider_id).await?;
    let Some(dns) = loaded.automatic() else {
        return Err(CoreError::invalid(
            "the DNS provider must publish records itself (Cloudflare); a manual provider cannot renew",
        ));
    };
    log.detail("provider", provider_id);
    let _guard = TLS.lock().await;
    let request = IssueRequest {
        domain: alias.name.clone(),
        include_www: false,
        ca_root: core.hosting.acme_ca_root.clone(),
        wildcard: false,
        include_webmail: false,
        extra_hosts: Vec::new(),
    };
    let result = async {
        let stored = issue_with_provider(core, &request, dns)
            .await
            .map_err(tls_error)?;
        if let Err(e) = install(core, log, &alias, stored, "dns01", Some(provider_id)).await {
            discard(core, &alias).await;
            return Err(e);
        }
        Ok(())
    }
    .await;
    if let Err(e) = &result {
        record_error(core, id, e).await;
    }
    result?;
    find_host(core, &id.to_string()).await
}

/// Installs an uploaded key and chain (PEM) that cover the alias.
pub async fn upload_host_certificate(
    core: &Core,
    actor: &Actor,
    id: i64,
    input: UploadCertificate,
) -> CoreResult<MailHostAlias> {
    access::require_admin(actor)?;
    let mut log = Entry::new("mail_host.upload");
    log.set_target("mail_host", id);
    let result = async {
        let alias = find_host(core, &id.to_string()).await?;
        log.label(&alias.name);
        store_pem(
            core,
            &mut log,
            &alias,
            input.key_pem,
            input.chain_pem,
            "upload",
        )
        .await?;
        find_host(core, &id.to_string()).await
    }
    .await;
    log.finish(core, actor, result).await
}

async fn store_pem(
    core: &Core,
    log: &mut Entry,
    alias: &MailHostAlias,
    key: String,
    chain: String,
    source: &'static str,
) -> CoreResult<()> {
    let _guard = TLS.lock().await;
    let (host, name) = (core.host(), alias.name.clone());
    let stored = tls_blocking(move || host.tls_upload(&name, false, &key, &chain)).await?;
    if let Err(e) = install(core, log, alias, stored, source, None).await {
        discard(core, alias).await;
        return Err(e);
    }
    Ok(())
}

/// Copies the certificate the old server holds for the alias (an import source, over SSH):
/// the newest unexpired one among Plesk's certificate store and its mail daemons' files that
/// covers the name. Nothing is changed on the source.
pub async fn import_host_certificate(
    core: &Core,
    actor: &Actor,
    id: i64,
    import_source: i64,
) -> CoreResult<MailHostAlias> {
    access::require_admin(actor)?;
    let mut log = Entry::new("mail_host.import");
    log.set_target("mail_host", id);
    log.detail("import_source", import_source);
    let result = async {
        let alias = find_host(core, &id.to_string()).await?;
        log.label(&alias.name);
        if !valid_domain(&alias.name) {
            return Err(CoreError::invalid("invalid mail host name"));
        }
        let creds = crate::core::import::credentials(core, import_source).await?;
        let session = creds.session()?;
        let out = session
            .run("LC_ALL=C bash -s", &fetch_script(&alias.name))
            .await?;
        let (key, chain) = pick_certificate(&out, &alias.name).ok_or_else(|| {
            CoreError::invalid(format!(
                "the source has no unexpired certificate with a key for {}",
                alias.name
            ))
        })?;
        store_pem(core, &mut log, &alias, key, chain, "import").await?;
        find_host(core, &id.to_string()).await
    }
    .await;
    log.finish(core, actor, result).await
}

/// Lists the certificate files on a Plesk server that cover `name` and are valid for at least a
/// day: Plesk's certificate store and the mail daemons' own files. Each file follows a
/// `@@cert <expiry unix time>` line. `name` is a validated host name.
fn fetch_script(name: &str) -> String {
    format!(
        r#"NAME={name}
for F in /usr/local/psa/var/certificates/* /etc/dovecot/private/ssl-cert-and-key.pem /etc/postfix/postfix_default.pem; do
  [ -f "$F" ] && [ ! -L "$F" ] || continue
  grep -q "PRIVATE KEY-----" "$F" 2>/dev/null || continue
  openssl x509 -in "$F" -noout -checkend 86400 >/dev/null 2>&1 || continue
  openssl x509 -in "$F" -noout -checkhost "$NAME" 2>/dev/null | grep -q "does match" || continue
  END=$(openssl x509 -in "$F" -noout -enddate 2>/dev/null | cut -d= -f2)
  echo "@@cert $(date -d "$END" +%s 2>/dev/null || echo 0)"
  cat "$F"
done
"#
    )
}

/// The newest certificate in the script's output that covers `name`: `(key, chain)` PEM.
fn pick_certificate(out: &str, name: &str) -> Option<(String, String)> {
    let mut best: Option<(i64, String, String)> = None;
    for part in out.split("@@cert ").skip(1) {
        let Some((expiry, body)) = part.split_once('\n') else {
            continue;
        };
        let expiry: i64 = expiry.trim().parse().unwrap_or(0);
        let (mut key, mut chain) = (String::new(), String::new());
        let mut current: Option<&mut String> = None;
        for line in body.lines() {
            if line.starts_with("-----BEGIN ") {
                current = Some(if line.contains("PRIVATE KEY") {
                    &mut key
                } else if line.contains("CERTIFICATE") {
                    &mut chain
                } else {
                    continue;
                });
            }
            if let Some(buf) = current.as_mut() {
                buf.push_str(line.trim_end());
                buf.push('\n');
            }
            if line.starts_with("-----END ") {
                current = None;
            }
        }
        if key.is_empty() || chain.is_empty() {
            continue;
        }
        if crate::core::import::cert::usable(&chain, name).is_err() {
            continue;
        }
        if best.as_ref().is_none_or(|(e, _, _)| expiry > *e) {
            best = Some((expiry, key, chain));
        }
    }
    best.map(|(_, k, c)| (k, c))
}

/// Renews DNS-01 alias certificates that expire within 30 days (the daily renewal ticker).
pub async fn renew_hosts(core: &Core) {
    let due: Vec<(i64, String)> = match sqlx::query_as(
        "SELECT id, name FROM mail_host_aliases
         WHERE cert_source = 'dns01' AND expires_at < now() + interval '30 days'",
    )
    .fetch_all(&core.db)
    .await
    {
        Ok(d) => d,
        Err(e) => {
            eprintln!("mail host renewal: {e}");
            return;
        }
    };
    for (id, name) in due {
        let mut log = Entry::new("mail_host.renew");
        log.set_target("mail_host", id);
        let attempt = issue(core, &mut log, id, None).await;
        if let Err(e) = log.finish(core, &Actor::System, attempt).await {
            eprintln!("mail host renewal of {name}: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn issued(names: &[&str]) -> (String, String) {
        let ca_key = rcgen::KeyPair::generate().unwrap();
        let mut ca_params = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
        ca_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
        ca_params
            .distinguished_name
            .push(rcgen::DnType::OrganizationName, "Test CA");
        let ca = ca_params.self_signed(&ca_key).unwrap();
        let issuer = rcgen::Issuer::new(ca_params, ca_key);
        let key = rcgen::KeyPair::generate().unwrap();
        let params =
            rcgen::CertificateParams::new(names.iter().map(|s| s.to_string()).collect::<Vec<_>>())
                .unwrap();
        let leaf = params.signed_by(&key, &issuer).unwrap();
        (key.serialize_pem(), format!("{}{}", leaf.pem(), ca.pem()))
    }

    #[test]
    fn picks_the_newest_covering_certificate_with_a_key() {
        let (k1, c1) = issued(&["mail.old.test"]);
        let (k2, c2) = issued(&["mail.old.test", "old.test"]);
        let (k3, c3) = issued(&["other.test"]);
        let out =
            format!("@@cert 100\n{k1}{c1}@@cert 300\n{c2}{k2}@@cert 400\n{k3}{c3}@@cert 500\n{c1}");
        let (key, chain) = pick_certificate(&out, "mail.old.test").unwrap();
        assert_eq!(key, k2);
        assert!(chain.starts_with("-----BEGIN CERTIFICATE-----"));
        assert_eq!(chain.matches("BEGIN CERTIFICATE").count(), 2);
        assert!(pick_certificate(&out, "nothing.test").is_none());
        assert!(pick_certificate("", "mail.old.test").is_none());
    }

    #[test]
    fn the_fetch_script_only_carries_the_name() {
        let s = fetch_script("mail.old.test");
        assert!(s.starts_with("NAME=mail.old.test\n"));
        assert!(s.contains("-checkhost \"$NAME\""));
    }
}
