//! The wizard's writes. Each is one action-log entry `setup.<verb>`; the plan step uses
//! `plan.create` like everywhere else.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{KEY_COMPLETED, KEY_DISMISSED, KEY_SKIPPED, STEPS, SetupStatus, helper, probe, status};
use crate::core::{
    Actor, Core, CoreError, CoreResult, access,
    actions::Entry,
    network::{self, normalize_hostname},
    plans::{self, NewPlan, Plan},
    settings,
};
use crate::hosting::{
    net::{Scope, scope},
    panel::valid_panel_host,
};
use crate::privsep::ops::panel::PanelState;

/// Internal flags (not settings an admin edits): written without the settings validator.
async fn put_flag(core: &Core, key: &str, value: Option<&str>) -> CoreResult<()> {
    match value {
        Some(v) => {
            sqlx::query(
                "INSERT INTO panel_settings (key, value) VALUES ($1, $2)
                 ON CONFLICT (key) DO UPDATE SET value = $2, updated_at = now()",
            )
            .bind(key)
            .bind(v)
            .execute(&core.db)
            .await?;
        }
        None => {
            sqlx::query("DELETE FROM panel_settings WHERE key = $1")
                .bind(key)
                .execute(&core.db)
                .await?;
        }
    }
    Ok(())
}

fn check_step(step: &str) -> CoreResult<&'static str> {
    STEPS.iter().find(|s| **s == step).copied().ok_or_else(|| {
        CoreError::invalid(format!(
            "unknown setup step {step}; one of {}",
            STEPS.join(", ")
        ))
    })
}

async fn set_skipped(core: &Core, step: &str, on: bool) -> CoreResult<()> {
    let mut list = super::skipped(core).await;
    if on {
        list.insert(step.to_string());
    } else {
        list.remove(step);
    }
    let joined = list.into_iter().collect::<Vec<_>>().join(",");
    put_flag(
        core,
        KEY_SKIPPED,
        (!joined.is_empty()).then_some(joined.as_str()),
    )
    .await
}

/// Leaves a step out (it no longer counts as open).
pub async fn skip(core: &Core, actor: &Actor, step: &str) -> CoreResult<SetupStatus> {
    access::require_admin(actor)?;
    let step = check_step(step)?;
    let mut log = Entry::new("setup.skip");
    log.set_target("setup", step);
    log.label(step);
    let result = set_skipped(core, step, true).await;
    log.finish(core, actor, result).await?;
    status(core).await
}

pub async fn unskip(core: &Core, actor: &Actor, step: &str) -> CoreResult<SetupStatus> {
    access::require_admin(actor)?;
    let step = check_step(step)?;
    let mut log = Entry::new("setup.unskip");
    log.set_target("setup", step);
    log.label(step);
    let result = set_skipped(core, step, false).await;
    log.finish(core, actor, result).await?;
    status(core).await
}

/// Hides the wizard after login (Tools & Settings › Server setup still opens it).
pub async fn dismiss(core: &Core, actor: &Actor) -> CoreResult<SetupStatus> {
    access::require_admin(actor)?;
    let mut log = Entry::new("setup.dismiss");
    log.set_target("setup", "wizard");
    let result = put_flag(core, KEY_DISMISSED, Some("1")).await;
    log.finish(core, actor, result).await?;
    status(core).await
}

/// Marks the setup finished.
pub async fn complete(core: &Core, actor: &Actor) -> CoreResult<SetupStatus> {
    access::require_admin(actor)?;
    let mut log = Entry::new("setup.complete");
    log.set_target("setup", "wizard");
    let now = chrono::Utc::now().to_rfc3339();
    let result = put_flag(core, KEY_COMPLETED, Some(&now)).await;
    log.finish(core, actor, result).await?;
    status(core).await
}

/// Shows the wizard after login again.
pub async fn reopen(core: &Core, actor: &Actor) -> CoreResult<SetupStatus> {
    access::require_admin(actor)?;
    let mut log = Entry::new("setup.reopen");
    log.set_target("setup", "wizard");
    let result = async {
        put_flag(core, KEY_DISMISSED, None).await?;
        put_flag(core, KEY_COMPLETED, None).await
    }
    .await;
    log.finish(core, actor, result).await?;
    status(core).await
}

/// The public addresses: `None` keeps a value, an empty string removes the saved one. A private
/// address is accepted (behind NAT, the admin knows best); the wizard shows a note.
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicIp {
    #[serde(default)]
    pub ipv4: Option<String>,
    #[serde(default)]
    pub ipv6: Option<String>,
}

pub async fn set_public_ip(core: &Core, actor: &Actor, input: PublicIp) -> CoreResult<SetupStatus> {
    access::require_admin(actor)?;
    let mut log = Entry::new("setup.public_ip");
    log.set_target("settings", "public_ip");
    let mut changes = BTreeMap::new();
    if let Some(v) = input.ipv4 {
        log.detail("ipv4", &v);
        changes.insert("public_ipv4".to_string(), Some(v));
    }
    if let Some(v) = input.ipv6 {
        log.detail("ipv6", &v);
        changes.insert("public_ipv6".to_string(), Some(v));
    }
    let result = if changes.is_empty() {
        Err(CoreError::invalid("give ipv4 and/or ipv6"))
    } else {
        settings::apply(core, changes).await
    };
    log.finish(core, actor, result).await?;
    status(core).await
}

/// Asks the configured IP echo service for the server's public addresses. Nothing is saved:
/// the admin confirms with [`set_public_ip`].
pub async fn detect_public_ip(core: &Core, actor: &Actor) -> CoreResult<probe::Echo> {
    access::require_admin(actor)?;
    let endpoint = settings::view(core)
        .await?
        .settings
        .into_iter()
        .find(|s| s.key == "ip_echo_url")
        .and_then(|s| s.value)
        .unwrap_or_else(|| super::DEFAULT_IP_ECHO_URL.into());
    let mut log = Entry::new("setup.detect_ip");
    log.set_target("settings", "public_ip");
    log.label(&endpoint);
    let echo = probe::echo(&endpoint).await;
    log.detail("ipv4", echo.ipv4);
    log.detail("ipv6", echo.ipv6);
    let result = if echo.ipv4.is_none() && echo.ipv6.is_none() {
        Err(CoreError::invalid(format!(
            "{endpoint} gave no address: {}",
            echo.errors.join("; ")
        )))
    } else {
        Ok(echo)
    };
    log.finish(core, actor, result).await
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelHostChange {
    pub host: String,
    /// Order a Let's Encrypt certificate for it (default). Without one the panel answers on http.
    #[serde(default = "yes")]
    pub tls: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize)]
pub struct PanelHostResult {
    pub host: String,
    pub https: bool,
    /// Where the panel answers now; the browser goes there (a new sign-in: cookies are per host).
    pub url: String,
    pub state: PanelState,
}

/// Serves the panel on `host`: the helper rewrites its vhost (keeping the http aliases), gets a
/// certificate and reloads nginx, or puts everything back and explains why. Then the public URL
/// follows and the mail daemons get the new certificate when it covers the mail name.
pub async fn set_panel_host(
    core: &Core,
    actor: &Actor,
    input: PanelHostChange,
) -> CoreResult<PanelHostResult> {
    access::require_admin(actor)?;
    let host = normalize_hostname(&input.host);
    let mut log = Entry::new("setup.panel_host");
    log.set_target("settings", "panel_host");
    log.label(&host);
    log.detail("tls", input.tls);
    let result = async {
        if !valid_panel_host(&host) {
            return Err(CoreError::invalid(
                "host: must be a fully qualified name such as panel.example.com",
            ));
        }
        let taken: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM domains WHERE name = $1)")
                .bind(&host)
                .fetch_one(&core.db)
                .await?;
        if taken {
            return Err(CoreError::conflict(format!(
                "{host} is a customer's domain; pick a name of its own for the panel"
            )));
        }
        let contact = settings::effective_hosting(core).await.acme_contact;
        let priv_host = core.host();
        let (h, tls) = (host.clone(), input.tls);
        let state = helper(move || priv_host.panel_set_host(&h, tls, contact.as_deref())).await?;
        let https = state.tls != "none";
        let url = format!("{}://{host}", if https { "https" } else { "http" });
        settings::apply(
            core,
            BTreeMap::from([("public_url".to_string(), Some(url.clone()))]),
        )
        .await?;
        crate::core::mail::refresh_tls(core).await;
        Ok(PanelHostResult {
            host: host.clone(),
            https,
            url,
            state,
        })
    }
    .await;
    log.finish(core, actor, result).await
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DbUiHostChange {
    /// The name phpMyAdmin and pgweb are served on; absent or empty puts them back on the
    /// panel's own origin.
    #[serde(default)]
    pub host: Option<String>,
    /// Order a Let's Encrypt certificate for it (default). Without one it answers on http.
    #[serde(default = "yes")]
    pub tls: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DbUiHostResult {
    /// `None`: phpMyAdmin and pgweb are on the panel's origin.
    pub host: Option<String>,
    pub https: bool,
    /// The address their sign-in links start with (`None` on the panel's origin).
    pub url: Option<String>,
    pub state: PanelState,
}

/// Serves phpMyAdmin and pgweb on a host name of their own (so an XSS in either tool is not a
/// same-origin compromise of the panel), or back on the panel's origin: the helper writes the
/// server block, gets a certificate and reloads nginx, or puts everything back and explains why.
pub async fn set_db_ui_host(
    core: &Core,
    actor: &Actor,
    input: DbUiHostChange,
) -> CoreResult<DbUiHostResult> {
    access::require_admin(actor)?;
    let host = input
        .host
        .as_deref()
        .map(normalize_hostname)
        .filter(|h| !h.is_empty());
    let mut log = Entry::new("setup.db_ui_host");
    log.set_target("settings", "db_ui_host");
    log.label(host.clone().unwrap_or_else(|| "(panel origin)".into()));
    log.detail("tls", input.tls);
    let result = async {
        if let Some(h) = &host {
            if !valid_panel_host(h) {
                return Err(CoreError::invalid(
                    "host: must be a fully qualified name such as db.example.com",
                ));
            }
            let taken: bool =
                sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM domains WHERE name = $1)")
                    .bind(h)
                    .fetch_one(&core.db)
                    .await?;
            if taken {
                return Err(CoreError::conflict(format!(
                    "{h} is a customer's domain; pick a name of its own for phpMyAdmin and pgweb"
                )));
            }
        }
        let contact = settings::effective_hosting(core).await.acme_contact;
        let priv_host = core.host();
        let (h, tls) = (host.clone(), input.tls);
        let state =
            helper(move || priv_host.panel_set_db_ui_host(h.as_deref(), tls, contact.as_deref()))
                .await?;
        Ok(DbUiHostResult {
            host: state.db_ui_host.clone(),
            https: state.db_ui_tls != "none",
            url: super::db_ui::origin(&state),
            state,
        })
    }
    .await;
    log.finish(core, actor, result).await
}

/// The server's mail name: the `mail_hostname` setting, Postfix `myhostname` and
/// `/etc/mailname` (through the helper), and the mail certificates.
pub async fn set_mail_host(core: &Core, actor: &Actor, name: &str) -> CoreResult<SetupStatus> {
    access::require_admin(actor)?;
    let name = normalize_hostname(name);
    let mut log = Entry::new("setup.mail_host");
    log.set_target("settings", "mail_hostname");
    log.label(&name);
    let result = async {
        settings::apply(
            core,
            BTreeMap::from([("mail_hostname".to_string(), Some(name.clone()))]),
        )
        .await?;
        sync_mail_name(core).await
    }
    .await;
    log.finish(core, actor, result).await?;
    status(core).await
}

/// Postfix `myhostname`, `/etc/mailname` and the mail certificates for the effective mail
/// name (nothing while there is no fully qualified one).
pub async fn sync_mail_name(core: &Core) -> CoreResult<()> {
    let Some(name) = network::mail_hostname(core).await else {
        return Ok(());
    };
    let priv_host = core.host();
    crate::core::blocking("setting the mail host name failed", move || {
        priv_host.mail_set_hostname(&name)
    })
    .await?;
    crate::core::mail::refresh_tls(core).await;
    Ok(())
}

pub async fn set_acme_email(core: &Core, actor: &Actor, email: &str) -> CoreResult<SetupStatus> {
    access::require_admin(actor)?;
    let mut log = Entry::new("setup.acme_email");
    log.set_target("settings", "acme_email");
    log.label(email.trim());
    let result = settings::apply(
        core,
        BTreeMap::from([("acme_email".to_string(), Some(email.to_string()))]),
    )
    .await;
    log.finish(core, actor, result).await?;
    status(core).await
}

/// Outbound port 25 to a well-known MX.
pub async fn smtp_check(core: &Core, actor: &Actor) -> CoreResult<probe::SmtpProbe> {
    access::require_admin(actor)?;
    let mut log = Entry::new("setup.smtp_check");
    log.set_target("settings", "smtp_outbound");
    let probe = probe::smtp().await;
    log.label(&probe.target);
    log.detail("reachable", probe.reachable);
    log.finish(core, actor, Ok(probe)).await
}

/// A first plan with the built-in defaults (`plan.create`).
pub async fn create_default_plan(
    core: &Core,
    actor: &Actor,
    name: Option<String>,
) -> CoreResult<Plan> {
    let name = name
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "Default".into());
    plans::create(core, actor, NewPlan::named(name)).await
}

/// What `install.sh` knows. Only values the panel does not have yet are saved; public addresses
/// only when they are public (a NAT address from the default route is not).
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bootstrap {
    pub public_ipv4: Option<String>,
    pub public_ipv6: Option<String>,
    pub acme_email: Option<String>,
    pub mail_hostname: Option<String>,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct BootstrapReport {
    pub saved: Vec<String>,
    pub kept: Vec<String>,
    pub ignored: Vec<String>,
}

/// Whether an installer value is good enough to save (see [`Bootstrap`]).
fn bootstrap_ok(key: &str, v: &str) -> bool {
    match key {
        "public_ipv4" | "public_ipv6" => v
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| scope(ip) == Scope::Public),
        "acme_email" => crate::hosting::tls::valid_contact(v),
        "mail_hostname" => network::valid_mail_hostname(&normalize_hostname(v)),
        _ => false,
    }
}

pub async fn bootstrap(
    core: &Core,
    actor: &Actor,
    input: Bootstrap,
) -> CoreResult<BootstrapReport> {
    access::require_admin(actor)?;
    let mut log = Entry::new("setup.bootstrap");
    log.set_target("setup", "install");
    let result = async {
        let mut report = BootstrapReport::default();
        let mut changes = BTreeMap::new();
        let items = [
            ("public_ipv4", input.public_ipv4),
            ("public_ipv6", input.public_ipv6),
            ("acme_email", input.acme_email),
            ("mail_hostname", input.mail_hostname),
        ];
        for (key, value) in items {
            let Some(value) = value
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
            else {
                continue;
            };
            if settings::stored_value(core, key).await.is_some() {
                report.kept.push(key.to_string());
            } else if bootstrap_ok(key, &value) {
                report.saved.push(key.to_string());
                changes.insert(key.to_string(), Some(value));
            } else {
                report.ignored.push(key.to_string());
            }
        }
        if !changes.is_empty() {
            settings::apply(core, changes).await?;
        }
        Ok(report)
    }
    .await;
    if let Ok(r) = &result {
        log.detail("saved", &r.saved);
    }
    log.finish(core, actor, result).await
}

/// Renews the panel's own certificate when it is due (daily, from the renewal ticker). Logs
/// `setup.panel_renew` only when it renewed or failed.
pub async fn renew_panel_certificate(core: &Core, actor: &Actor) -> CoreResult<bool> {
    access::require_admin(actor)?;
    let contact = settings::effective_hosting(core).await.acme_contact;
    let priv_host = core.host();
    let result = helper(move || priv_host.panel_renew(contact.as_deref(), false)).await;
    match result {
        Ok(r) if !r.renewed => Ok(false),
        other => {
            let mut log = Entry::new("setup.panel_renew");
            log.set_target("settings", "panel_host");
            if let Ok(r) = &other {
                log.label(r.state.host.clone().unwrap_or_default());
            }
            let renewed = other.map(|_| true);
            if renewed.is_ok() {
                crate::core::mail::refresh_tls(core).await;
            }
            log.finish(core, actor, renewed).await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installer_values_are_checked() {
        assert!(bootstrap_ok("public_ipv4", "5.6.7.8"));
        assert!(!bootstrap_ok("public_ipv4", "10.0.0.7"));
        assert!(!bootstrap_ok("public_ipv6", "fd7a:115c:a1e0::1"));
        assert!(bootstrap_ok("mail_hostname", "Mail.Example.com."));
        assert!(!bootstrap_ok("mail_hostname", "server1"));
        assert!(bootstrap_ok("acme_email", "a@b.example"));
        assert!(!bootstrap_ok("acme_email", "nope"));
        assert!(!bootstrap_ok("public_url", "https://x"));
    }
}
