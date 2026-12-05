//! The optional host name of phpMyAdmin and pgweb (origin isolation): where their one-time
//! sign-in links start, and what `metrial doctor` checks about it. The state itself (host name,
//! certificate) belongs to the panel's helper (`hosting::panel`); this module only reads it.

use std::net::IpAddr;

use super::{checks, panel_state, resolve};
use crate::core::{Core, network::PublicAddresses};
use crate::hosting::doctor::Check;
use crate::privsep::{Host, ops::panel::PanelState};

/// A certificate this close to its end is a warning.
const WARN_SECONDS: i64 = 14 * 24 * 60 * 60;

/// `https://<host>` (`http://` while it has no certificate) of the database UI host, `None`
/// while phpMyAdmin and pgweb are on the panel's own origin.
pub fn origin(state: &PanelState) -> Option<String> {
    let host = state.db_ui_host.as_deref()?;
    let scheme = if state.db_ui_tls == "none" {
        "http"
    } else {
        "https"
    };
    Some(format!("{scheme}://{host}"))
}

/// [`origin`] of the applied state; `None` when it cannot be read (the links then stay on the
/// panel's origin, where the tools answer when no separate host is set).
pub async fn link_origin(core: &Core) -> Option<String> {
    origin(&panel_state(core).await.ok()?)
}

/// The doctor checks of the database UI host: nothing while there is none; else its DNS and its
/// certificate.
pub(crate) async fn doctor(host: &Host, public: &PublicAddresses, mine: &[IpAddr]) -> Vec<Check> {
    let h = host.clone();
    let state = tokio::task::spawn_blocking(move || h.panel_state())
        .await
        .ok()
        .and_then(Result::ok);
    let Some(state) = state else {
        return Vec::new();
    };
    let Some(name) = state.db_ui_host.clone() else {
        return Vec::new();
    };
    let resolved = resolve(&name).await;
    let now = chrono::Utc::now().timestamp();
    vec![
        dns_check(&name, checks::dns_state(&resolved, public, mine)),
        cert_check(&state, &name, now),
    ]
}

fn dns_check(name: &str, state: checks::DnsState) -> Check {
    use checks::DnsState::*;
    match state {
        PointsHere => Check::pass("panel.db_ui_dns", format!("{name} points at this server"))
            .key("panel.db_ui_dns.ok")
            .param("host", name),
        Missing => Check::fail(
            "panel.db_ui_dns",
            format!(
                "{name} does not resolve: the sign-in links of phpMyAdmin and pgweb lead nowhere"
            ),
            format!("add an A/AAAA record for {name} that points at this server"),
        )
        .key("panel.db_ui_dns.missing")
        .param("host", name),
        Elsewhere => Check::warn(
            "panel.db_ui_dns",
            format!("{name} resolves to another address than this server's"),
            format!(
                "point {name} at this server (behind a proxy such as Cloudflare this is expected)"
            ),
        )
        .key("panel.db_ui_dns.elsewhere")
        .param("host", name),
        Unknown => Check::warn(
            "panel.db_ui_dns",
            format!("{name} resolves, but this server's public address is not known to compare"),
            "set the public IP (metrial setup public-ip <ip>)",
        )
        .key("panel.db_ui_dns.unknown")
        .param("host", name),
    }
}

fn cert_check(state: &PanelState, name: &str, now: i64) -> Check {
    let Some(cert) = &state.db_ui_certificate else {
        let (message, hint, key) = if state.db_ui_tls == "none" {
            (
                format!("{name} is served over http: database sign-in tokens travel unencrypted"),
                format!("metrial setup db-ui-host {name} (gets a Let's Encrypt certificate)"),
                "panel.db_ui_cert.none",
            )
        } else {
            (
                format!("the certificate of {name} cannot be read"),
                format!("metrial setup db-ui-host {name}"),
                "panel.db_ui_cert.unreadable",
            )
        };
        return Check::warn("panel.db_ui_cert", message, hint)
            .key(key)
            .param("host", name);
    };
    let left = cert.expires_at - now;
    let days = left.div_euclid(24 * 60 * 60);
    let covered = crate::hosting::tls::name_covered(&cert.names, name);
    if left <= 0 {
        Check::fail(
            "panel.db_ui_cert",
            format!("the certificate of {name} expired"),
            format!("metrial setup db-ui-host {name} orders a new one"),
        )
        .key("panel.db_ui_cert.expired")
        .param("host", name)
    } else if !covered {
        Check::fail(
            "panel.db_ui_cert",
            format!(
                "the certificate does not cover {name} ({})",
                cert.names.join(", ")
            ),
            format!("metrial setup db-ui-host {name} orders a new one"),
        )
        .key("panel.db_ui_cert.not_covered")
        .param("host", name)
        .param("names", cert.names.join(", "))
    } else if left < WARN_SECONDS {
        Check::warn(
            "panel.db_ui_cert",
            format!("the certificate of {name} ends in {days} day(s)"),
            "the panel renews it daily; see the action log (setup.panel_renew) for a failure",
        )
        .key("panel.db_ui_cert.ending")
        .param("host", name)
        .param("days", days.to_string())
    } else {
        Check::pass(
            "panel.db_ui_cert",
            format!("the certificate of {name} is valid for {days} more day(s)"),
        )
        .key("panel.db_ui_cert.ok")
        .param("host", name)
        .param("days", days.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hosting::{doctor::Status, panel::PanelCert};

    fn state(host: Option<&str>, tls: &str, cert_expires: Option<i64>) -> PanelState {
        PanelState {
            managed: true,
            db_ui_host: host.map(str::to_string),
            db_ui_tls: tls.into(),
            db_ui_certificate: cert_expires.map(|expires_at| PanelCert {
                names: vec!["db.example.com".into()],
                expires_at,
                issuer: "R3".into(),
                fullchain: "/x/fullchain.pem".into(),
                key: "/x/privkey.pem".into(),
            }),
            ..PanelState::unmanaged()
        }
    }

    #[test]
    fn origin_follows_the_certificate() {
        assert_eq!(origin(&state(None, "none", None)), None);
        assert_eq!(
            origin(&state(Some("db.example.com"), "none", None)).as_deref(),
            Some("http://db.example.com")
        );
        assert_eq!(
            origin(&state(Some("db.example.com"), "store", None)).as_deref(),
            Some("https://db.example.com")
        );
    }

    #[test]
    fn dns_states() {
        use checks::DnsState::*;
        let status = |s| dns_check("db.example.com", s).status;
        assert_eq!(status(PointsHere), Status::Pass);
        assert_eq!(status(Missing), Status::Fail);
        assert_eq!(status(Elsewhere), Status::Warn);
        assert_eq!(status(Unknown), Status::Warn);
    }

    #[test]
    fn certificate_states() {
        let now = 1_000_000_000;
        let day = 24 * 60 * 60;
        let check = |s: &PanelState| cert_check(s, "db.example.com", now);
        let plain = state(Some("db.example.com"), "none", None);
        assert_eq!(check(&plain).status, Status::Warn);
        let ok = state(Some("db.example.com"), "store", Some(now + 60 * day));
        assert_eq!(check(&ok).status, Status::Pass);
        let ending = state(Some("db.example.com"), "store", Some(now + 3 * day));
        assert_eq!(check(&ending).status, Status::Warn);
        let expired = state(Some("db.example.com"), "store", Some(now - day));
        assert_eq!(check(&expired).status, Status::Fail);
        let elsewhere = state(Some("other.example.com"), "store", Some(now + 60 * day));
        let c = cert_check(&elsewhere, "other.example.com", now);
        assert_eq!(c.status, Status::Fail);
        for c in [
            check(&plain),
            check(&ok),
            check(&ending),
            check(&expired),
            c,
        ] {
            assert!(c.key.is_some(), "{} has no key", c.id);
        }
    }
}
