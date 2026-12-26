//! The server's own mail (docs/mail.md › Server mail): the host name is delivered locally with
//! the role addresses (root, postmaster, abuse, ...) going to the panel admin, locally submitted
//! mail (PHP `mail()`, cron) gets an envelope sender at the site's own domain and a DKIM
//! signature, and the host name has its own DKIM key for mail whose domain has none here.

use serde::{Deserialize, Serialize};
use sqlx::PgConnection;

use super::{
    MailRecord, blocking,
    dns::{self, MailRecordCheck},
};
use crate::core::{Core, CoreResult, network};
use crate::hosting::mail::{
    Dkim,
    sender::SenderOwners,
    system::{LocalSender, SystemMail, valid_user},
    validate::valid_target,
};

/// `panel_settings` key of the host name's DKIM key (`{name, selector, public}` as JSON).
const HOST_DKIM_KEY: &str = "mail_host_dkim";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HostDkim {
    /// The host name the key was made for (a new name gets a new key).
    pub name: String,
    pub selector: String,
    /// Base64 public key: the `p=` value of the TXT record.
    pub public: String,
}

pub(crate) async fn host_dkim(conn: &mut PgConnection) -> CoreResult<Option<HostDkim>> {
    let raw: Option<String> = sqlx::query_scalar("SELECT value FROM panel_settings WHERE key = $1")
        .bind(HOST_DKIM_KEY)
        .fetch_optional(&mut *conn)
        .await?;
    Ok(raw.and_then(|v| serde_json::from_str(&v).ok()))
}

/// Makes the host name's DKIM key when there is none for the current name (first render,
/// or the name changed). Callers hold the mail lock.
pub(crate) async fn ensure_host_dkim(
    core: &Core,
    conn: &mut PgConnection,
    hostname: &str,
) -> CoreResult<HostDkim> {
    if let Some(k) = host_dkim(conn).await?.filter(|k| k.name == hostname) {
        return Ok(k);
    }
    // `h` + date: never the same as a domain selector (`m...`), so both can coexist.
    let selector = chrono::Utc::now().format("h%Y%m%d%H%M").to_string();
    let (priv_host, name, sel) = (core.host(), hostname.to_string(), selector.clone());
    let key = blocking("generating the host DKIM key failed", move || {
        priv_host.mail_dkim_generate(&name, &sel)
    })
    .await?;
    let k = HostDkim {
        name: hostname.into(),
        selector,
        public: key.public,
    };
    let value =
        serde_json::to_string(&k).map_err(|e| crate::core::CoreError::Internal(e.to_string()))?;
    sqlx::query(
        "INSERT INTO panel_settings (key, value) VALUES ($1, $2)
         ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value",
    )
    .bind(HOST_DKIM_KEY)
    .bind(value)
    .execute(&mut *conn)
    .await?;
    Ok(k)
}

/// Where system mail goes: the `mail_admin_email` setting, else the first admin's address.
pub(crate) async fn admin_email(conn: &mut PgConnection) -> CoreResult<Option<String>> {
    let set: Option<String> =
        sqlx::query_scalar("SELECT value FROM panel_settings WHERE key = 'mail_admin_email'")
            .fetch_optional(&mut *conn)
            .await?;
    let first: Option<String> = match set.filter(|v| !v.trim().is_empty()) {
        Some(v) => Some(v),
        None => {
            sqlx::query_scalar("SELECT email FROM users WHERE role = 'admin' ORDER BY id LIMIT 1")
                .fetch_optional(&mut *conn)
                .await?
        }
    };
    Ok(first
        .map(|e| e.trim().to_lowercase())
        .filter(|e| valid_target(e)))
}

/// Every subscription's Linux user with its domains (envelope senders it may use).
async fn local_senders(conn: &mut PgConnection) -> CoreResult<Vec<LocalSender>> {
    let rows: Vec<(String, Vec<String>)> = sqlx::query_as(
        "SELECT s.sys_user, COALESCE(array_agg(lower(d.name) ORDER BY d.name)
                                      FILTER (WHERE d.name IS NOT NULL), '{}')
         FROM subscriptions s LEFT JOIN domains d ON d.subscription_id = s.id
         GROUP BY s.sys_user ORDER BY s.sys_user",
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter(|(u, _)| valid_user(u))
        .map(|(user, domains)| LocalSender {
            user,
            domains: domains
                .into_iter()
                .filter(|d| crate::hosting::valid_domain(d))
                .collect(),
        })
        .collect())
}

/// Who owns every hosted domain and subscription user (`0`: the platform), for the sender guard.
pub(crate) async fn sender_owners(
    core: &Core,
    conn: &mut PgConnection,
) -> CoreResult<SenderOwners> {
    let rows: Vec<(i64, String, Option<String>)> = sqlx::query_as(
        "SELECT COALESCE(s.customer_id, 0), s.sys_user, lower(d.name)
         FROM subscriptions s LEFT JOIN domains d ON d.subscription_id = s.id",
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut owners = SenderOwners {
        host: network::mail_hostname(core).await.unwrap_or_default(),
        ..Default::default()
    };
    for (customer, user, domain) in rows {
        if valid_user(&user) {
            owners.users.insert(user, customer);
        }
        if let Some(d) = domain.filter(|d| crate::hosting::valid_domain(d)) {
            owners.domains.insert(d, customer);
        }
    }
    Ok(owners)
}

/// The server mail part of the mail state (`None` without a fully qualified host name). Makes
/// the host DKIM key on first use. Callers hold the mail lock.
pub(crate) async fn load(core: &Core, conn: &mut PgConnection) -> CoreResult<Option<SystemMail>> {
    let Some(hostname) = network::mail_hostname(core).await else {
        return Ok(None);
    };
    let dkim = ensure_host_dkim(core, conn, &hostname).await?;
    Ok(Some(SystemMail {
        admin_email: admin_email(conn)
            .await?
            .filter(|a| !a.ends_with(&format!("@{hostname}"))),
        hostname,
        dkim: Some(Dkim {
            selector: dkim.selector,
        }),
        local_senders: local_senders(conn).await?,
    }))
}

/// The envelope sender PHP `mail()` of a subscription uses (`sendmail -f`): the configured one
/// when it is still at one of the subscription's domains, else `noreply@<main domain>` when
/// that domain's mail is here (its SPF and DKIM cover it), else `None`: the server's default
/// `<user>@<host name>`, signed with the host key.
pub(crate) async fn php_sender(
    conn: &mut PgConnection,
    subscription_id: i64,
    configured: Option<&str>,
) -> CoreResult<Option<String>> {
    if let Some(c) = configured
        .map(|c| c.trim().to_lowercase())
        .filter(|c| !c.is_empty())
        && let Some((_, domain)) = c.rsplit_once('@')
    {
        let own: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM domains WHERE subscription_id = $1 AND lower(name) = $2)",
        )
        .bind(subscription_id)
        .bind(domain)
        .fetch_one(&mut *conn)
        .await?;
        if own && valid_target(&c) {
            return Ok(Some(c));
        }
    }
    let main: Option<String> = sqlx::query_scalar(
        "SELECT d.name FROM subscriptions s
         JOIN domains d ON d.subscription_id = s.id AND lower(d.name) = lower(s.domain)
         JOIN mail_domains md ON md.domain_id = d.id AND md.enabled
         WHERE s.id = $1
           AND NOT EXISTS (SELECT 1 FROM mail_remote_domains r
                           WHERE r.name = d.name AND r.state <> 'local')",
    )
    .bind(subscription_id)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(main.map(|d| format!("noreply@{}", d.to_lowercase())))
}

/// The records the host name needs so mail sent with it as envelope sender (or signed with
/// its key) is accepted: SPF and DKIM. Empty without a host name or key.
pub async fn host_records(core: &Core) -> CoreResult<Vec<MailRecord>> {
    let Some(host) = network::mail_hostname(core).await else {
        return Ok(Vec::new());
    };
    let mut conn = core.db.acquire().await?;
    let key = host_dkim(&mut conn).await?.filter(|k| k.name == host);
    let public = network::public_addresses(core).await;
    let mut addrs: Vec<(&'static str, String)> = Vec::new();
    if let Some(v4) = public.ipv4 {
        addrs.push(("A", v4.to_string()));
    }
    if let Some(v6) = public.ipv6 {
        addrs.push(("AAAA", v6.to_string()));
    }
    Ok(dns::host_records(
        &host,
        key.as_ref()
            .map(|k| (k.selector.as_str(), k.public.as_str())),
        &addrs,
    ))
}

/// [`host_records`] looked up now.
pub async fn check_host_dns(core: &Core) -> CoreResult<Vec<MailRecordCheck>> {
    let wanted = host_records(core).await?;
    let Some(host) = network::mail_hostname(core).await else {
        return Ok(Vec::new());
    };
    dns::check_records(core, &host, wanted).await
}

/// The server's own mail, for Tools & Settings › Mail server, `metrial mail server`, MCP
/// `mail_server` and the setup wizard.
#[derive(Debug, Serialize)]
pub struct ServerMail {
    /// The mail host name (`None`: not set, nothing below applies yet).
    pub hostname: Option<String>,
    /// Where root, postmaster, abuse, ... of the host name go.
    pub admin_email: Option<String>,
    /// `setting` (`mail_admin_email`) or `first_admin`.
    pub admin_email_source: &'static str,
    /// The names that reach the admin.
    pub aliases: Vec<&'static str>,
    /// SPF and DKIM of the host name, looked up now.
    pub records: Vec<MailRecordCheck>,
}

pub async fn server_mail(core: &Core) -> CoreResult<ServerMail> {
    let hostname = network::mail_hostname(core).await;
    let mut conn = core.db.acquire().await?;
    let set: Option<String> =
        sqlx::query_scalar("SELECT value FROM panel_settings WHERE key = 'mail_admin_email'")
            .fetch_optional(&mut *conn)
            .await?;
    let admin_email = admin_email(&mut conn).await?;
    drop(conn);
    Ok(ServerMail {
        admin_email_source: if set.is_some_and(|v| !v.trim().is_empty()) {
            "setting"
        } else {
            "first_admin"
        },
        admin_email,
        aliases: crate::hosting::mail::system::SYSTEM_ALIASES.to_vec(),
        records: check_host_dns(core).await?,
        hostname,
    })
}

/// Doctor checks: the host name's SPF and DKIM records (mail that falls back to the host name
/// as envelope sender or is signed with its key is rejected by Gmail & co. without them).
pub async fn doctor(core: &Core) -> Vec<crate::hosting::doctor::Check> {
    use crate::hosting::doctor::Check;
    if !core.mail.enabled {
        return Vec::new();
    }
    let Some(host) = network::mail_hostname(core).await else {
        return Vec::new();
    };
    let records = match check_host_dns(core).await {
        Ok(r) => r,
        Err(e) => {
            return vec![
                Check::warn(
                    "mail.host_dns",
                    format!("cannot check the DNS records of {host}: {e}"),
                    "metrial mail server",
                )
                .key("mail.host_dns.error")
                .param("host", &host)
                .param("error", e),
            ];
        }
    };
    if records.iter().all(|r| r.record.purpose != "dkim") {
        // The key is made with the first mail render.
        return vec![
            Check::warn(
                "mail.host_dkim",
                format!("{host} has no DKIM key yet"),
                "it is made with the next mail change (or metrial setup mail-host <name>)",
            )
            .key("mail.host_dkim.no_key")
            .param("host", &host),
        ];
    }
    records
        .iter()
        .map(|r| {
            let (id, ok_key, bad_key): (&'static str, &'static str, &'static str) =
                if r.record.purpose == "spf" {
                    ("mail.host_spf", "mail.host_spf.ok", "mail.host_spf.missing")
                } else {
                    (
                        "mail.host_dkim",
                        "mail.host_dkim.ok",
                        "mail.host_dkim.missing",
                    )
                };
            if r.status == "ok" {
                Check::pass(
                    id,
                    format!(
                        "{} {} is published",
                        r.record.name,
                        r.record.purpose.to_uppercase()
                    ),
                )
                .key(ok_key)
                .param("name", &r.record.name)
            } else {
                Check::warn(
                    id,
                    format!(
                        "{} {} is {}: {}",
                        r.record.name,
                        r.record.purpose.to_uppercase(),
                        r.status,
                        r.detail.clone().unwrap_or_default()
                    ),
                    format!("publish TXT {} \"{}\"", r.record.name, r.record.value),
                )
                .key(bad_key)
                .param("name", &r.record.name)
                .param("value", &r.record.value)
                .param("status", r.status)
            }
        })
        .collect()
}
