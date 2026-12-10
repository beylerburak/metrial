//! First-run server setup: the wizard an admin sees after logging in until it is finished
//! (Tools & Settings › Server setup reopens it), `metrial setup ...` and the `setup_*` MCP tools.
//!
//! Steps: public address, panel address (host name + certificate), mail server name, Let's
//! Encrypt contact, plan defaults, optionally the first customer, then a summary (doctor). Each
//! step's value lives in the panel (settings, the helper-owned panel vhost state); environment
//! values only bootstrap. `install.sh` passes what it knows through `setup bootstrap`, so those
//! steps show as done.
//!
//! Status reads never call out to the internet: the IP echo service and the port 25 probe run
//! only on request ([`probe`]).

mod actions;
pub mod checklist;
pub mod checks;
pub mod db_ui;
pub mod probe;

use std::{collections::BTreeSet, net::IpAddr, time::Duration};

use serde::Serialize;

use super::{Core, CoreError, CoreResult, network, plans::NewPlan, settings};
use crate::hosting::net::InterfaceAddress;
use crate::privsep::{Fault, Kind, ops::panel::PanelState};

pub use actions::{
    Bootstrap, BootstrapReport, DbUiHostChange, DbUiHostResult, PanelHostChange, PanelHostResult,
    PublicIp, bootstrap, complete, create_default_plan, detect_public_ip, dismiss,
    renew_panel_certificate, reopen, set_acme_email, set_db_ui_host, set_mail_host, set_panel_host,
    set_public_ip, skip, smtp_check, sync_mail_name, unskip,
};
pub use checklist::{Checklist, checklist};
use checks::{AddressState, DnsState, PtrState};

/// The default IP echo service (both families, plain-text answer).
pub const DEFAULT_IP_ECHO_URL: &str = "https://api64.ipify.org";

/// The wizard's steps in order.
pub const STEPS: &[&str] = &[
    "public_address",
    "panel_address",
    "mail_host",
    "acme_email",
    "defaults",
    "customer",
];

const KEY_DISMISSED: &str = "setup.dismissed";
const KEY_COMPLETED: &str = "setup.completed_at";
const KEY_SKIPPED: &str = "setup.skipped";

#[derive(Debug, Clone, Serialize)]
pub struct Step {
    pub key: &'static str,
    /// `done`, `todo`, `skipped`, or `unavailable` (mail without the mail stack).
    pub status: &'static str,
    /// The customer step can be left out without skipping.
    pub optional: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct NameCheck {
    pub name: Option<String>,
    pub state: DnsState,
    pub resolves_to: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicStep {
    pub ipv4: Option<String>,
    pub ipv6: Option<String>,
    pub ipv4_source: network::Source,
    pub ipv6_source: network::Source,
    /// Saved in the panel (not only detected).
    pub saved: bool,
    pub state: AddressState,
    pub interfaces: Vec<InterfaceAddress>,
    /// Only private interface addresses (NAT): offer the IP echo service.
    pub only_private: bool,
    pub echo_url: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CertSummary {
    pub names: Vec<String>,
    pub expires_at: i64,
    pub issuer: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PanelStep {
    /// The vhost is rendered by the panel (`/etc/metrial/panel-host.env` exists).
    pub managed: bool,
    pub host: Option<String>,
    pub aliases: Vec<String>,
    pub https: bool,
    /// `none`, `certbot` or `store`.
    pub tls: String,
    pub certificate: Option<CertSummary>,
    pub public_url: Option<String>,
    pub dns: NameCheck,
    /// The system's fully qualified host name, as a suggestion.
    pub suggested: Option<String>,
    /// phpMyAdmin and pgweb: on the panel's origin, or on a host of their own.
    pub db_ui: DbUiStep,
}

#[derive(Debug, Clone, Serialize)]
pub struct DbUiStep {
    /// Their own host name; `None` while they are on the panel's origin.
    pub host: Option<String>,
    pub https: bool,
    pub certificate: Option<CertSummary>,
    pub dns: NameCheck,
}

#[derive(Debug, Clone, Serialize)]
pub struct PtrCheck {
    pub ip: Option<String>,
    pub state: PtrState,
    pub names: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MailStep {
    /// The mail stack is installed (`install.sh --mail`).
    pub installed: bool,
    pub hostname: Option<String>,
    pub source: network::Source,
    /// The suggested value: the panel host.
    pub suggested: Option<String>,
    pub dns: NameCheck,
    pub ptr: PtrCheck,
    /// The panel's certificate covers the mail name (SMTP/IMAP serve it).
    pub certificate_covers: bool,
    /// SPF and DKIM of the mail name, looked up now (mail sent as `<user>@<name>` or signed
    /// with its key: PHP mail() of sites without mail here, cron, bounces).
    pub records: Vec<super::mail::MailRecordCheck>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AcmeStep {
    pub email: Option<String>,
    pub source: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct DefaultsStep {
    pub plans: i64,
    /// The built-in defaults a new plan starts from.
    pub defaults: NewPlan,
}

#[derive(Debug, Clone, Serialize)]
pub struct CustomerStep {
    pub customers: i64,
    pub subscriptions: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SetupStatus {
    /// Show the wizard after login: neither dismissed nor completed.
    pub show: bool,
    pub dismissed: bool,
    pub completed_at: Option<String>,
    /// Steps the admin skipped (a skipped step that is done anyway shows as done).
    pub skipped: Vec<String>,
    pub steps: Vec<Step>,
    pub public_address: PublicStep,
    pub panel: PanelStep,
    pub mail: MailStep,
    pub acme: AcmeStep,
    pub defaults: DefaultsStep,
    pub customer: CustomerStep,
}

/// A helper answer as a core error: the helper's message reaches the admin (it explains what
/// to fix), only an unreachable helper is internal.
pub(crate) fn from_fault(f: Fault) -> CoreError {
    match f.kind {
        Kind::Unavailable => CoreError::Internal(f.message),
        _ => CoreError::invalid(f.message),
    }
}

pub(crate) async fn helper<T, F>(f: F) -> CoreResult<T>
where
    F: FnOnce() -> Result<T, Fault> + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| CoreError::Internal(e.to_string()))?
        .map_err(from_fault)
}

/// The panel's vhost as the helper has applied it.
pub async fn panel_state(core: &Core) -> CoreResult<PanelState> {
    let host = core.host();
    helper(move || host.panel_state()).await
}

pub(crate) async fn skipped(core: &Core) -> BTreeSet<String> {
    settings::stored_value(core, KEY_SKIPPED)
        .await
        .unwrap_or_default()
        .split(',')
        .filter(|s| STEPS.contains(s))
        .map(str::to_string)
        .collect()
}

async fn resolve(name: &str) -> Vec<IpAddr> {
    let query = tokio::net::lookup_host((name.to_string(), 443));
    match tokio::time::timeout(Duration::from_secs(5), query).await {
        Ok(Ok(addrs)) => {
            let mut v: Vec<IpAddr> = addrs.map(|a| a.ip()).collect();
            v.sort();
            v.dedup();
            v
        }
        _ => Vec::new(),
    }
}

async fn name_check(
    name: Option<&str>,
    public: &network::PublicAddresses,
    mine: &[IpAddr],
) -> NameCheck {
    let resolved = match name {
        Some(n) => resolve(n).await,
        None => Vec::new(),
    };
    NameCheck {
        name: name.map(str::to_string),
        state: checks::dns_state(&resolved, public, mine),
        resolves_to: resolved.iter().map(IpAddr::to_string).collect(),
    }
}

fn system_fqdn() -> Option<String> {
    let h = std::fs::read_to_string("/proc/sys/kernel/hostname").ok()?;
    let h = network::normalize_hostname(&h);
    crate::hosting::panel::valid_panel_host(&h).then_some(h)
}

async fn count(core: &Core, sql: &'static str) -> CoreResult<i64> {
    Ok(sqlx::query_scalar(sql).fetch_one(&core.db).await?)
}

/// Everything the wizard shows: each step with its live check.
pub async fn status(core: &Core) -> CoreResult<SetupStatus> {
    // The mail name is resolved below, together with the other lookups.
    let net = network::view_unresolved(core).await?;
    let view = settings::view(core).await?;
    let setting = |key: &str| view.settings.iter().find(|s| s.key == key);
    let mine: Vec<IpAddr> = net.interfaces.iter().map(|a| a.address).collect();
    let saved_ip = setting("public_ipv4").is_some_and(|s| s.source == "db")
        || setting("public_ipv6").is_some_and(|s| s.source == "db");

    let panel = panel_state(core)
        .await
        .unwrap_or_else(|_| PanelState::unmanaged());
    let public_url = settings::public_url(core).await;
    let panel_host = panel.host.clone().or_else(|| {
        public_url
            .as_deref()
            .and_then(|u| u.split_once("://"))
            .map(|(_, h)| h.split(':').next().unwrap_or_default().to_string())
            .filter(|h| !h.is_empty())
    });
    let https = panel.tls != "none";

    let mail_name = net.mail_hostname.value.clone();
    let ptr_ip = net
        .public
        .ipv4
        .map(IpAddr::V4)
        .or(net.public.ipv6.map(IpAddr::V6));
    let ptr_lookup = async {
        match (ptr_ip, &mail_name) {
            (Some(ip), Some(_))
                if crate::hosting::net::scope(ip) == crate::hosting::net::Scope::Public =>
            {
                super::mail::resolver::ptr(ip).await.unwrap_or_default()
            }
            _ => Vec::new(),
        }
    };
    // The DNS lookups are independent: a slow resolver costs one timeout, not three.
    let host_records = async {
        if core.mail.enabled && mail_name.is_some() {
            super::mail::system::check_host_dns(core)
                .await
                .unwrap_or_default()
        } else {
            Vec::new()
        }
    };
    let (panel_dns, db_ui_dns, mail_dns, ptr_names, records) = tokio::join!(
        name_check(panel_host.as_deref(), &net.public, &mine),
        name_check(panel.db_ui_host.as_deref(), &net.public, &mine),
        name_check(mail_name.as_deref(), &net.public, &mine),
        ptr_lookup,
        host_records,
    );
    let certificate_covers = match (&panel.certificate, &mail_name) {
        (Some(c), Some(n)) => crate::hosting::tls::name_covered(&c.names, n),
        _ => false,
    };
    let acme = setting("acme_email");
    let acme_step = AcmeStep {
        email: acme.and_then(|s| s.value.clone()),
        source: acme.map(|s| s.source).unwrap_or("unset"),
    };
    let echo_url = setting("ip_echo_url")
        .and_then(|s| s.value.clone())
        .unwrap_or_else(|| DEFAULT_IP_ECHO_URL.into());

    let plans = count(core, "SELECT count(*) FROM plans").await?;
    let customers = count(core, "SELECT count(*) FROM customers").await?;
    let subscriptions = count(core, "SELECT count(*) FROM subscriptions").await?;
    let mail_installed = core.mail.enabled;
    let skipped = skipped(core).await;

    let done = |key: &str| -> bool {
        match key {
            "public_address" => saved_ip,
            "panel_address" => panel.managed && https,
            "mail_host" => net.mail_hostname.source == network::Source::Setting,
            "acme_email" => acme_step.source == "db",
            "defaults" => plans > 0,
            "customer" => customers > 0,
            _ => false,
        }
    };
    let steps = STEPS
        .iter()
        .map(|key| Step {
            key,
            optional: *key == "customer",
            status: if *key == "mail_host" && !mail_installed && !done(key) {
                "unavailable"
            } else if done(key) {
                "done"
            } else if skipped.contains(*key) {
                "skipped"
            } else {
                "todo"
            },
        })
        .collect();

    let dismissed = settings::stored_value(core, KEY_DISMISSED).await.is_some();
    let completed_at = settings::stored_value(core, KEY_COMPLETED).await;
    Ok(SetupStatus {
        show: !dismissed && completed_at.is_none(),
        dismissed,
        completed_at,
        skipped: skipped.iter().cloned().collect(),
        steps,
        public_address: PublicStep {
            ipv4: net.public.ipv4.map(|ip| ip.to_string()),
            ipv6: net.public.ipv6.map(|ip| ip.to_string()),
            ipv4_source: net.public.ipv4_source,
            ipv6_source: net.public.ipv6_source,
            saved: saved_ip,
            state: checks::address_state(&net.public),
            interfaces: net.interfaces.clone(),
            only_private: net.only_private,
            echo_url,
        },
        panel: PanelStep {
            managed: panel.managed,
            host: panel_host.clone(),
            aliases: panel.aliases.clone(),
            https,
            tls: panel.tls.clone(),
            certificate: panel.certificate.as_ref().map(|c| CertSummary {
                names: c.names.clone(),
                expires_at: c.expires_at,
                issuer: c.issuer.clone(),
            }),
            public_url,
            dns: panel_dns,
            suggested: panel_host.clone().or_else(system_fqdn),
            db_ui: DbUiStep {
                host: panel.db_ui_host.clone(),
                https: panel.db_ui_tls != "none",
                certificate: panel.db_ui_certificate.as_ref().map(|c| CertSummary {
                    names: c.names.clone(),
                    expires_at: c.expires_at,
                    issuer: c.issuer.clone(),
                }),
                dns: db_ui_dns,
            },
        },
        mail: MailStep {
            installed: mail_installed,
            hostname: mail_name.clone(),
            source: net.mail_hostname.source,
            suggested: mail_name.or(panel_host),
            dns: mail_dns,
            ptr: PtrCheck {
                ip: ptr_ip.map(|ip| ip.to_string()),
                state: checks::ptr_state(ptr_ip, net.mail_hostname.value.as_deref(), &ptr_names),
                names: ptr_names,
            },
            certificate_covers,
            records,
        },
        acme: acme_step,
        defaults: DefaultsStep {
            plans,
            defaults: NewPlan::named("Default"),
        },
        customer: CustomerStep {
            customers,
            subscriptions,
        },
    })
}
