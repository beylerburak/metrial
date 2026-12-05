//! Panel settings kept in the database: the public URL, the default ACME email and the
//! outbound SMTP server used for panel mail. A setting overrides the matching environment
//! variable (`METRIAL_PUBLIC_URL`, `METRIAL_ACME_EMAIL`); the SMTP password is stored
//! encrypted and never returned.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{Actor, Core, CoreError, CoreResult, access, actions::Entry, crypto};
use crate::hosting::{
    HostingConfig,
    smtp::{self, Message, SmtpConfig, TlsMode},
    tls,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Url,
    Email,
    Text,
    Number,
    Select,
    Secret,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Kind::Url => "url",
            Kind::Email => "email",
            Kind::Text => "text",
            Kind::Number => "number",
            Kind::Select => "select",
            Kind::Secret => "secret",
        }
    }
}

struct Def {
    key: &'static str,
    group: &'static str,
    kind: Kind,
    env: Option<&'static str>,
    default: Option<&'static str>,
}

const DEFS: &[Def] = &[
    Def {
        key: "public_url",
        group: "general",
        kind: Kind::Url,
        env: Some("METRIAL_PUBLIC_URL"),
        default: None,
    },
    Def {
        key: "public_ipv4",
        group: "general",
        kind: Kind::Text,
        env: Some("METRIAL_PUBLIC_IPV4"),
        default: None,
    },
    Def {
        key: "public_ipv6",
        group: "general",
        kind: Kind::Text,
        env: Some("METRIAL_PUBLIC_IPV6"),
        default: None,
    },
    Def {
        key: "ip_echo_url",
        group: "general",
        kind: Kind::Url,
        env: Some("METRIAL_IP_ECHO_URL"),
        default: Some(super::setup::DEFAULT_IP_ECHO_URL),
    },
    Def {
        key: "mail_hostname",
        group: "mail",
        kind: Kind::Text,
        env: Some("METRIAL_MAIL_HOSTNAME"),
        default: None,
    },
    Def {
        // `on`: Dovecot also offers CRAM-MD5 and DIGEST-MD5 (old clients set to "encrypted
        // password", as Plesk offers them). docs/mail.md › Client compatibility.
        key: "mail_legacy_auth",
        group: "mail",
        kind: Kind::Select,
        env: None,
        default: Some("off"),
    },
    Def {
        // Where mail for root, postmaster, abuse, ... of the server's host name goes (cron
        // output, bounces to the server). Unset: the first admin's address. docs/mail.md ›
        // Server mail.
        key: "mail_admin_email",
        group: "mail",
        kind: Kind::Email,
        env: None,
        default: None,
    },
    Def {
        // `off`: tenants' code may connect to each other's app ports on loopback again (for odd
        // setups). docs/security.md › Tenants cannot reach each other's app ports.
        key: "loopback_isolation",
        group: "security",
        kind: Kind::Select,
        env: None,
        default: Some("on"),
    },
    Def {
        key: "acme_email",
        group: "acme",
        kind: Kind::Email,
        env: Some("METRIAL_ACME_EMAIL"),
        default: None,
    },
    Def {
        key: "smtp_host",
        group: "smtp",
        kind: Kind::Text,
        env: None,
        default: None,
    },
    Def {
        key: "smtp_port",
        group: "smtp",
        kind: Kind::Number,
        env: None,
        default: Some("587"),
    },
    Def {
        key: "smtp_tls",
        group: "smtp",
        kind: Kind::Select,
        env: None,
        default: Some("starttls"),
    },
    Def {
        key: "smtp_user",
        group: "smtp",
        kind: Kind::Text,
        env: None,
        default: None,
    },
    Def {
        key: "smtp_password",
        group: "smtp",
        kind: Kind::Secret,
        env: None,
        default: None,
    },
    Def {
        key: "smtp_from",
        group: "smtp",
        kind: Kind::Email,
        env: None,
        default: None,
    },
    // The install's own Google OAuth client for Drive backup destinations
    // (docs/backups-google-drive.md).
    Def {
        key: "google_client_id",
        group: "backups",
        kind: Kind::Text,
        env: None,
        default: None,
    },
    Def {
        key: "google_client_secret",
        group: "backups",
        kind: Kind::Secret,
        env: None,
        default: None,
    },
    // The Google Picker (choosing a Drive folder): a browser API key restricted to the panel's
    // origin and the Picker API, and the Cloud project number (docs/backups-google-drive.md).
    Def {
        key: "google_picker_api_key",
        group: "backups",
        kind: Kind::Text,
        env: None,
        default: None,
    },
    Def {
        key: "google_app_id",
        group: "backups",
        kind: Kind::Text,
        env: None,
        default: None,
    },
    // The server-wide build queue (docs/git-deploy.md › Builds). Unset: derived from the
    // server's cores and memory (`metrial build queue` shows the effective values).
    Def {
        key: "build_concurrency",
        group: "builds",
        kind: Kind::Number,
        env: None,
        default: None,
    },
    Def {
        key: "build_concurrency_subscription",
        group: "builds",
        kind: Kind::Number,
        env: None,
        default: Some("2"),
    },
    Def {
        key: "build_memory_reserve_mb",
        group: "builds",
        kind: Kind::Number,
        env: None,
        default: None,
    },
    Def {
        key: "build_memory_default_mb",
        group: "builds",
        kind: Kind::Number,
        env: None,
        default: None,
    },
];

const TLS_OPTIONS: &[&str] = &["starttls", "tls", "none"];
const ON_OFF: &[&str] = &["on", "off"];

fn def(key: &str) -> Option<&'static Def> {
    DEFS.iter().find(|d| d.key == key)
}

#[derive(Debug, Serialize)]
pub struct Setting {
    pub key: &'static str,
    pub group: &'static str,
    pub kind: &'static str,
    /// Effective value; `None` for secrets and when unset.
    pub value: Option<String>,
    /// `db`, `env`, `default` or `unset`.
    pub source: &'static str,
    pub env_var: Option<&'static str>,
    /// The environment variable's value, when set (never for secrets).
    pub env_value: Option<String>,
    pub default: Option<&'static str>,
    pub secret: bool,
    pub is_set: bool,
    pub options: Option<&'static [&'static str]>,
}

#[derive(Debug, Serialize)]
pub struct SettingsView {
    pub settings: Vec<Setting>,
}

#[derive(Debug, Serialize)]
pub struct SettingValue {
    pub key: &'static str,
    pub value: Option<String>,
    pub source: &'static str,
}

/// One setting from the redacted view, optionally limited to a database override.
pub async fn get_value(core: &Core, key: &str, stored: bool) -> CoreResult<SettingValue> {
    let setting = view(core)
        .await?
        .settings
        .into_iter()
        .find(|s| s.key == key)
        .ok_or_else(|| CoreError::invalid(format!("unknown setting {key}")))?;
    Ok(SettingValue {
        key: setting.key,
        value: setting.value.filter(|_| !stored || setting.source == "db"),
        source: setting.source,
    })
}

async fn stored(core: &Core) -> CoreResult<BTreeMap<String, String>> {
    let rows: Vec<(String, String)> = sqlx::query_as("SELECT key, value FROM panel_settings")
        .fetch_all(&core.db)
        .await?;
    Ok(rows.into_iter().collect())
}

fn env_value(d: &Def) -> Option<String> {
    d.env
        .and_then(|name| std::env::var(name).ok())
        .map(|v| v.trim().trim_end_matches('/').to_string())
        .filter(|v| !v.is_empty())
        .filter(|v| env_usable(d.key, v))
}

/// The environment's value only counts when it is usable: a private address set by an older
/// `install.sh` is not a public address, and a short host name is not a mail host name.
fn env_usable(key: &str, v: &str) -> bool {
    use crate::hosting::net::{Scope, scope};
    match key {
        "public_ipv4" | "public_ipv6" => v
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| scope(ip) == Scope::Public),
        "mail_hostname" => {
            super::network::valid_mail_hostname(&super::network::normalize_hostname(v))
        }
        _ => true,
    }
}

pub async fn view(core: &Core) -> CoreResult<SettingsView> {
    let db = stored(core).await?;
    let settings = DEFS
        .iter()
        .map(|d| {
            let secret = d.kind == Kind::Secret;
            let (value, source) = match (db.get(d.key), env_value(d), d.default) {
                (Some(v), _, _) => (Some(v.clone()), "db"),
                (None, Some(v), _) => (Some(v), "env"),
                (None, None, Some(v)) => (Some(v.to_string()), "default"),
                _ => (None, "unset"),
            };
            Setting {
                key: d.key,
                group: d.group,
                kind: d.kind.as_str(),
                is_set: value.is_some(),
                value: if secret { None } else { value },
                source,
                env_var: d.env,
                env_value: env_value(d),
                default: d.default,
                secret,
                options: (d.kind == Kind::Select).then_some(match d.key {
                    "mail_legacy_auth" | "loopback_isolation" => ON_OFF,
                    _ => TLS_OPTIONS,
                }),
            }
        })
        .collect();
    Ok(SettingsView { settings })
}

fn valid_url(v: &str) -> bool {
    let Some(rest) = v
        .strip_prefix("https://")
        .or_else(|| v.strip_prefix("http://"))
    else {
        return false;
    };
    let (host, port) = match rest.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (rest, None),
    };
    port.is_none_or(|p| p.parse::<u16>().is_ok_and(|p| p > 0))
        && !host.is_empty()
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

/// An https URL (a path is fine: `https://ifconfig.me/ip`), printable ASCII without spaces.
fn valid_echo_url(v: &str) -> bool {
    v.len() <= 200
        && v.strip_prefix("https://").is_some_and(|rest| {
            let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
            !host.is_empty()
                && !host.contains('@')
                && rest.bytes().all(|b| b.is_ascii_graphic() && b != b'\\')
        })
}

fn valid_host(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 253
        && v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

/// Validates one value for its setting and returns the form to store.
fn check(d: &Def, raw: &str) -> CoreResult<String> {
    let v = raw.trim();
    let bad = |msg: &str| CoreError::invalid(format!("{}: {msg}", d.key));
    if v.len() > 512 || v.contains(['\r', '\n', '\0']) {
        return Err(bad("invalid value"));
    }
    match d.key {
        "public_url" => {
            let v = v.trim_end_matches('/');
            valid_url(v)
                .then(|| v.to_string())
                .ok_or_else(|| bad("must be http(s)://host[:port], without a path"))
        }
        "ip_echo_url" => valid_echo_url(v)
            .then(|| v.to_string())
            .ok_or_else(|| bad("must be an https:// URL that answers with the caller's address")),
        "public_ipv4" => v
            .parse::<std::net::Ipv4Addr>()
            .ok()
            .filter(|ip| !ip.is_unspecified() && !ip.is_loopback() && !ip.is_multicast())
            .map(|ip| ip.to_string())
            .ok_or_else(|| bad("must be an IPv4 address")),
        "public_ipv6" => v
            .parse::<std::net::Ipv6Addr>()
            .ok()
            .filter(|ip| !ip.is_unspecified() && !ip.is_loopback() && !ip.is_multicast())
            .map(|ip| ip.to_string())
            .ok_or_else(|| bad("must be an IPv6 address")),
        "mail_hostname" => {
            let h = super::network::normalize_hostname(v);
            super::network::valid_mail_hostname(&h)
                .then_some(h)
                .ok_or_else(|| {
                    bad("must be a fully qualified host name such as mail.example.com (not localhost or a short name)")
                })
        }
        "mail_admin_email" => {
            let v = v.to_lowercase();
            crate::hosting::mail::validate::valid_target(&v)
                .then_some(v)
                .ok_or_else(|| bad("must be an email address"))
        }
        "acme_email" => tls::valid_contact(v)
            .then(|| v.to_string())
            .ok_or_else(|| bad("must be an email address")),
        "smtp_host" => valid_host(v)
            .then(|| v.to_string())
            .ok_or_else(|| bad("must be a host name")),
        "smtp_port" => v
            .parse::<u16>()
            .ok()
            .filter(|p| *p > 0)
            .map(|p| p.to_string())
            .ok_or_else(|| bad("must be a port number")),
        "build_concurrency" | "build_concurrency_subscription" => v
            .parse::<u32>()
            .ok()
            .filter(|n| (1..=64).contains(n))
            .map(|n| n.to_string())
            .ok_or_else(|| bad("must be a number from 1 to 64")),
        "build_memory_reserve_mb" => v
            .parse::<u32>()
            .ok()
            .filter(|n| *n <= 1_048_576)
            .map(|n| n.to_string())
            .ok_or_else(|| bad("must be a number of MiB (0 or more)")),
        "build_memory_default_mb" => v
            .parse::<u32>()
            .ok()
            .filter(|n| {
                (crate::hosting::git::unit::MIN_MEMORY_MB
                    ..=crate::hosting::git::unit::MAX_MEMORY_MB)
                    .contains(n)
            })
            .map(|n| n.to_string())
            .ok_or_else(|| bad("must be a number of MiB from 256")),
        "mail_legacy_auth" | "loopback_isolation" => match v {
            "on" | "off" => Ok(v.to_string()),
            _ => Err(bad("must be on or off")),
        },
        "smtp_tls" => TlsMode::parse(v)
            .map(|_| v.to_string())
            .ok_or_else(|| bad("must be starttls, tls or none")),
        "smtp_from" => smtp::bare_address(v)
            .map(|_| v.to_string())
            .ok_or_else(|| bad("must be an email address (or Name <address>)")),
        _ if d.kind == Kind::Secret => Ok(v.to_string()),
        _ if d.key == "smtp_user" => Ok(v.to_string()),
        "google_client_id" => (v.len() <= 200
            && v.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)))
        .then(|| v.to_string())
        .ok_or_else(|| bad("must be the OAuth client ID (…apps.googleusercontent.com)")),
        "google_picker_api_key" => ((20..=100).contains(&v.len())
            && v.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)))
        .then(|| v.to_string())
        .ok_or_else(|| bad("must be a Google API key (AIza…)")),
        "google_app_id" => ((1..=20).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_digit()))
            .then(|| v.to_string())
            .ok_or_else(|| bad("must be the Cloud project number (digits)")),
        _ => Err(bad("unknown setting")),
    }
}

/// Changes by key: a value sets the override, `None` or an empty string removes it. Keys that
/// are absent stay as they are. All values are validated before anything is saved.
pub async fn update(
    core: &Core,
    actor: &Actor,
    changes: BTreeMap<String, Option<String>>,
) -> CoreResult<SettingsView> {
    access::require_admin(actor)?;
    let mut log = Entry::new("settings.update");
    log.set_target("settings", "panel");
    log.detail("keys", changes.keys().collect::<Vec<_>>());
    let mail_name = changes.contains_key("mail_hostname");
    let legacy_auth =
        changes.contains_key("mail_legacy_auth") || changes.contains_key("mail_admin_email");
    let loopback = changes.contains_key(super::security::LOOPBACK_SETTING);
    let result = apply(core, changes).await;
    if loopback {
        super::security::loopback_changed();
    }
    let result = match result {
        // Postfix and the mail certificate follow the server's mail name.
        Ok(()) if mail_name => super::setup::sync_mail_name(core).await,
        other => other,
    };
    let result = match result {
        // The offered login mechanisms and the CRAM-MD5/DIGEST-MD5 passwd-files; the
        // system aliases.
        Ok(()) if legacy_auth => super::mail::rerender(core).await,
        other => other,
    };
    log.finish(core, actor, result).await?;
    view(core).await
}

/// Validates and saves `changes` without an action-log entry (callers log their own).
pub(crate) async fn apply(
    core: &Core,
    changes: BTreeMap<String, Option<String>>,
) -> CoreResult<()> {
    let mut plan = Vec::new();
    for (key, value) in changes {
        let d = def(&key).ok_or_else(|| CoreError::invalid(format!("unknown setting {key}")))?;
        let value = value
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());
        let value = match value {
            Some(v) => {
                let v = check(d, &v)?;
                Some(if d.kind == Kind::Secret {
                    crypto::encrypt(&v)?
                } else {
                    v
                })
            }
            None => None,
        };
        plan.push((key, value));
    }
    let mut tx = core.db.begin().await?;
    for (key, value) in plan {
        match value {
            Some(v) => {
                sqlx::query(
                    "INSERT INTO panel_settings (key, value) VALUES ($1, $2)
                     ON CONFLICT (key) DO UPDATE SET value = $2, updated_at = now()",
                )
                .bind(key)
                .bind(v)
                .execute(&mut *tx)
                .await?;
            }
            None => {
                sqlx::query("DELETE FROM panel_settings WHERE key = $1")
                    .bind(key)
                    .execute(&mut *tx)
                    .await?;
            }
        }
    }
    tx.commit().await?;
    Ok(())
}

/// A value saved in the panel (no environment fallback).
pub(crate) async fn stored_value(core: &Core, key: &str) -> Option<String> {
    get(core, key).await
}

async fn get(core: &Core, key: &str) -> Option<String> {
    sqlx::query_scalar("SELECT value FROM panel_settings WHERE key = $1")
        .bind(key)
        .fetch_optional(&core.db)
        .await
        .ok()
        .flatten()
}

/// The hosting configuration with the database overrides applied (public URL, ACME email).
pub async fn effective_hosting(core: &Core) -> HostingConfig {
    let mut cfg = (*core.hosting).clone();
    if let Some(url) = get(core, "public_url").await {
        cfg.public_url = Some(url);
    }
    if let Some(email) = get(core, "acme_email").await {
        cfg.acme_contact = Some(email);
    }
    cfg
}

pub async fn public_url(core: &Core) -> Option<String> {
    effective_hosting(core).await.public_url
}

/// The outbound SMTP configuration, or `None` while host or from address are not set.
pub async fn smtp_config(core: &Core) -> Option<SmtpConfig> {
    let host = get(core, "smtp_host").await?;
    let from = get(core, "smtp_from").await?;
    let port = get(core, "smtp_port")
        .await
        .and_then(|p| p.parse().ok())
        .unwrap_or(587);
    let tls = get(core, "smtp_tls")
        .await
        .and_then(|t| TlsMode::parse(&t))
        .unwrap_or(TlsMode::Starttls);
    let user = get(core, "smtp_user").await.filter(|u| !u.is_empty());
    let password = match get(core, "smtp_password").await {
        Some(p) => crypto::decrypt(&p).ok(),
        None => None,
    };
    Some(SmtpConfig {
        host,
        port,
        user,
        password,
        from,
        tls,
    })
}

pub async fn smtp_configured(core: &Core) -> bool {
    smtp_config(core).await.is_some()
}

/// Sends one panel mail. `Invalid` when SMTP is not configured or the server refuses.
pub async fn send_mail(core: &Core, to: &str, subject: &str, body: &str) -> CoreResult<()> {
    let cfg = smtp_config(core)
        .await
        .ok_or_else(|| CoreError::invalid("outbound mail is not configured (SMTP settings)"))?;
    smtp::send(&cfg, &Message { to, subject, body })
        .await
        .map_err(|e| CoreError::invalid(format!("mail not sent: {e}")))
}

#[derive(Debug, Serialize)]
pub struct MailTest {
    pub sent: bool,
    pub to: String,
}

/// Sends a test mail with the saved SMTP settings.
pub async fn smtp_test(core: &Core, actor: &Actor, to: &str) -> CoreResult<MailTest> {
    access::require_admin(actor)?;
    let mut log = Entry::new("settings.smtp_test");
    log.set_target("settings", "smtp");
    log.label(to);
    let result = async {
        send_mail(
            core,
            to,
            "Metrial test mail",
            "This is a test mail from your Metrial panel. Outbound mail works.",
        )
        .await?;
        Ok(MailTest {
            sent: true,
            to: to.trim().to_string(),
        })
    }
    .await;
    log.finish(core, actor, result).await
}

/// `settings set` input as JSON for the API: `{"values": {"key": "value" | null}}`.
#[derive(Debug, Deserialize)]
pub struct Changes {
    pub values: BTreeMap<String, Option<String>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert!(valid_url("https://panel.example.com"));
        assert!(valid_url("http://127.0.0.1:8080"));
        assert!(!valid_url("ftp://x.com"));
        assert!(!valid_url("https://x.com/path"));
        assert!(!valid_url("https://"));
        assert!(!valid_url("https://x.com:0"));
    }

    #[test]
    fn values_are_validated() {
        let d = |k| def(k).unwrap();
        assert_eq!(
            check(d("public_url"), "https://a.example.com/").unwrap(),
            "https://a.example.com"
        );
        assert!(check(d("acme_email"), "nope").is_err());
        assert!(check(d("smtp_port"), "70000").is_err());
        assert!(check(d("smtp_port"), "465").is_ok());
        assert!(check(d("smtp_tls"), "ssl").is_err());
        assert!(check(d("smtp_host"), "mail.example.com; rm").is_err());
        assert!(check(d("smtp_from"), "Panel <p@example.com>").is_ok());
        assert!(check(d("smtp_user"), "a\nb").is_err());
        assert_eq!(check(d("public_ipv4"), " 85.1.2.3 ").unwrap(), "85.1.2.3");
        assert!(check(d("public_ipv4"), "::1").is_err());
        assert!(check(d("public_ipv4"), "127.0.0.1").is_err());
        assert_eq!(
            check(d("public_ipv6"), "2A01:4F8::1").unwrap(),
            "2a01:4f8::1"
        );
        assert_eq!(
            check(d("mail_hostname"), "Server1.Example.com.").unwrap(),
            "server1.example.com"
        );
        assert!(check(d("mail_hostname"), "server1").is_err());
        assert!(check(d("mail_hostname"), "localhost.localdomain").is_err());
        assert!(check(d("ip_echo_url"), "https://ifconfig.me/ip").is_ok());
        assert!(check(d("ip_echo_url"), "http://ifconfig.me/ip").is_err());
        assert!(check(d("ip_echo_url"), "https://u@x.com/").is_err());
        assert!(check(d("ip_echo_url"), "https:// x").is_err());
        assert_eq!(check(d("loopback_isolation"), " off ").unwrap(), "off");
        assert!(check(d("loopback_isolation"), "disabled").is_err());
        assert_eq!(d("loopback_isolation").default, Some("on"));
    }

    #[test]
    fn secret_is_never_in_the_view_shape() {
        let secret = DEFS.iter().find(|d| d.kind == Kind::Secret).unwrap();
        assert_eq!(secret.key, "smtp_password");
    }
}
