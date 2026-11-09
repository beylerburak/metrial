//! Webmail (Roundcube) for mail domains: the address `webmail.<domain>`, the nginx server block
//! that serves it (rendered together with the domain's vhost) and the status of the install.
//! The server side is `scripts/webmail-setup.sh`; see `docs/mail.md`.

use serde::Serialize;
use sqlx::PgConnection;

use super::MAIL_KINDS;
use crate::core::{Core, CoreResult, blocking};
use crate::hosting::{
    domains::{DomainConf, Target},
    tls::name_covered,
    webmail_host,
};

/// Where a mail domain's webmail answers.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Webmail {
    /// `webmail.<domain>`.
    pub host: String,
    /// `https://<host>` when a certificate of the panel covers the name, else `http://<host>`.
    pub url: String,
    pub https: bool,
}

/// The webmail address of `domain`, or `None` when the server has no webmail. `certs` are the
/// name lists of the certificates the panel holds.
pub(super) fn address(
    core: &Core,
    certs: &[(Vec<String>, String, String)],
    domain: &str,
) -> Option<Webmail> {
    if !core.hosting.webmail {
        return None;
    }
    let host = webmail_host(domain);
    let https = certs.iter().any(|(names, _, _)| name_covered(names, &host));
    Some(Webmail {
        url: format!("{}://{host}", if https { "https" } else { "http" }),
        host,
        https,
    })
}

/// Marks the vhosts of mail-enabled domains that get a `webmail.<domain>` server block. A domain
/// whose `webmail.<domain>` is a domain of its own (the customer set it up as a subdomain) keeps
/// that one; redirects and app proxies have no webmail.
pub(crate) async fn patch_confs(
    core: &Core,
    conn: &mut PgConnection,
    confs: &mut [DomainConf],
) -> CoreResult<()> {
    if !core.hosting.webmail || confs.is_empty() {
        return Ok(());
    }
    let names: Vec<String> = confs.iter().map(|c| c.name.clone()).collect();
    let enabled: Vec<String> = sqlx::query_scalar(
        "SELECT d.name FROM mail_domains md JOIN domains d ON d.id = md.domain_id
         WHERE md.enabled AND d.kind = ANY($2) AND d.name = ANY($1)",
    )
    .bind(&names)
    .bind(MAIL_KINDS.map(String::from).to_vec())
    .fetch_all(&mut *conn)
    .await?;
    let hosts: Vec<String> = enabled.iter().map(|n| webmail_host(n)).collect();
    let taken: Vec<String> = sqlx::query_scalar("SELECT name FROM domains WHERE name = ANY($1)")
        .bind(&hosts)
        .fetch_all(&mut *conn)
        .await?;
    for c in confs.iter_mut() {
        c.webmail = enabled.contains(&c.name)
            && matches!(c.target, Target::Files { .. })
            && !taken.contains(&webmail_host(&c.name));
    }
    // The webmail certificate of its own (a caller putting a new one into service set it).
    let missing: Vec<String> = confs
        .iter()
        .filter(|c| c.webmail && c.webmail_cert.is_none())
        .map(|c| c.name.clone())
        .collect();
    let stored = crate::core::domains::webmail_cert::stored_by_name(conn, &missing).await?;
    for c in confs.iter_mut() {
        if !c.webmail {
            c.webmail_cert = None;
        } else if c.webmail_cert.is_none() {
            c.webmail_cert = stored.get(&c.name).cloned();
        }
    }
    Ok(())
}

/// Whether the domain's next certificate should name `webmail.<domain>`: the domain has mail on,
/// the server has webmail, and the name already resolves (an unresolvable name would fail the
/// whole Let's Encrypt order, www and the domain itself included).
pub async fn certificate_wants_webmail(core: &Core, domain_id: i64) -> bool {
    if !core.hosting.webmail {
        return false;
    }
    let name: Option<String> = sqlx::query_scalar(
        "SELECT d.name FROM mail_domains md JOIN domains d ON d.id = md.domain_id
         WHERE md.domain_id = $1 AND md.enabled AND d.kind = ANY($2)",
    )
    .bind(domain_id)
    .bind(MAIL_KINDS.map(String::from).to_vec())
    .fetch_optional(&core.db)
    .await
    .ok()
    .flatten();
    let Some(name) = name else { return false };
    let host = webmail_host(&name);
    let lookup = tokio::net::lookup_host((host, 80));
    match tokio::time::timeout(std::time::Duration::from_secs(5), lookup).await {
        Ok(Ok(mut addrs)) => addrs.next().is_some(),
        _ => false,
    }
}

/// State of the Roundcube install on this server (Tools & Settings → Mail server).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct WebmailStatus {
    /// `METRIAL_WEBMAIL=1`: the panel serves `webmail.<domain>` for mail domains.
    pub enabled: bool,
    /// Roundcube's files are on disk.
    pub installed: bool,
    /// Roundcube's PHP-FPM pool socket exists.
    pub running: bool,
    /// Roundcube release (`1.6.5`); `null` when unknown.
    pub version: Option<String>,
    /// The package version as the distribution names it (`1.6.5+dfsg-1+deb12u12`).
    pub package: Option<String>,
    /// Mail domains that have a webmail address.
    pub domains: i64,
}

/// `1.6.5+dfsg-1+deb12u12` -> `1.6.5`.
fn release(package: &str) -> Option<String> {
    let v: String = package
        .split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .next()?
        .trim_end_matches('.')
        .to_string();
    (v.contains('.') && !v.starts_with('.')).then_some(v)
}

fn package_version() -> Option<String> {
    let out = std::process::Command::new("dpkg-query")
        .args(["-W", "-f=${Version}", "roundcube-core"])
        .output()
        .ok()?;
    let v = String::from_utf8(out.stdout).ok()?;
    let v = v.trim().rsplit(':').next()?.to_string();
    (out.status.success() && !v.is_empty()).then_some(v)
}

/// Reads the install state (cheap: two `stat`s and one `dpkg-query`).
pub async fn status(core: &Core) -> CoreResult<WebmailStatus> {
    let domains: i64 = if core.hosting.webmail {
        sqlx::query_scalar(
            "SELECT count(*) FROM mail_domains md JOIN domains d ON d.id = md.domain_id
             WHERE md.enabled AND d.kind = ANY($1)",
        )
        .bind(MAIL_KINDS.map(String::from).to_vec())
        .fetch_one(&core.db)
        .await?
    } else {
        0
    };
    let (root, socket, enabled) = (
        core.hosting.webmail_root.clone(),
        core.hosting.webmail_socket.clone(),
        core.hosting.webmail,
    );
    blocking("reading the webmail state failed", move || {
        let package = package_version();
        Ok(WebmailStatus {
            enabled,
            installed: root.join("index.php").exists(),
            running: std::path::Path::new(&socket).exists(),
            version: package.as_deref().and_then(release),
            package,
            domains,
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_from_package_version() {
        assert_eq!(release("1.6.5+dfsg-1+deb12u12").as_deref(), Some("1.6.5"));
        assert_eq!(release("1.6.20+dfsg-0+deb13u1").as_deref(), Some("1.6.20"));
        assert_eq!(release("1.6.6+dfsg-2ubuntu0.1").as_deref(), Some("1.6.6"));
        assert_eq!(release("garbage"), None);
    }
}
