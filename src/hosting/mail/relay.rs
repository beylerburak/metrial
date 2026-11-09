//! Outbound relays (smarthosts): mail for chosen recipient domains, mail from chosen sending
//! domains, or everything else leaves through another SMTP server with a SASL login over TLS
//! (Plesk sends Microsoft recipients through Brevo this way). See `docs/mail.md` › Outbound relays.
//!
//! - Recipient domains: `transport` lines (`hotmail.com smtp:[smtp-relay.brevo.com]:587`), which
//!   win over everything else.
//! - Sending domains: `sender_dependent_default_transport_maps` (`relay_sender_transport`,
//!   `@a.test smtp:[…]:587`).
//! - Everything else: a catch-all regexp after it (`relay_default`, `/./ smtp:[…]:587`), bounces
//!   (`<>`) included, like Postfix `relayhost`.
//! - TLS per next hop in `relay_tls` (`encrypt`; `tls` = TLS from the first byte through the
//!   `relay-smtps` transport `mail-setup.sh` adds), logins in `relay_passwd` (root 0600).
//!
//! Domains still on a source keep leaving through it: their sender lines come first (the source
//! relays them), and a sender rule for such a domain is not rendered.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::remote::{RelayLogin, valid_host, valid_relay_password, valid_relay_user};
use crate::hosting::valid_domain;

/// The `master.cf` transport for relays that speak TLS from the first byte (465).
pub const SMTPS_TRANSPORT: &str = "relay-smtps";

/// TLS towards a relay.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RelayTls {
    /// STARTTLS required (587).
    Encrypt,
    /// TLS from the first byte (465).
    Tls,
    /// STARTTLS when offered (no login is sent without TLS).
    May,
    /// Plain text (a private network only; no login).
    None,
}

impl RelayTls {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "encrypt" => Some(Self::Encrypt),
            "tls" => Some(Self::Tls),
            "may" => Some(Self::May),
            "none" => Some(Self::None),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Encrypt => "encrypt",
            Self::Tls => "tls",
            Self::May => "may",
            Self::None => "none",
        }
    }

    /// The `smtp_tls_policy_maps` level.
    fn policy(self) -> &'static str {
        match self {
            Self::Encrypt | Self::Tls => "encrypt",
            Self::May => "may",
            Self::None => "none",
        }
    }

    /// A login is only ever sent over TLS.
    pub fn allows_login(self) -> bool {
        matches!(self, Self::Encrypt | Self::Tls)
    }
}

/// One relay with its rules.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelayState {
    pub id: i64,
    pub host: String,
    pub port: u16,
    pub tls: RelayTls,
    pub login: Option<RelayLogin>,
    /// Mail to these domains leaves through the relay.
    #[serde(default)]
    pub recipients: Vec<String>,
    /// Mail from these domains leaves through the relay.
    #[serde(default)]
    pub senders: Vec<String>,
    /// Everything not matched otherwise leaves through the relay.
    #[serde(default)]
    pub default: bool,
}

/// `[host]:port` (`[ipv6:…]` for IPv6), the Postfix next hop and the key of the TLS and login maps.
pub fn nexthop(host: &str, port: u16) -> String {
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V6(v6)) => format!("[ipv6:{v6}]:{port}"),
        _ => format!("[{host}]:{port}"),
    }
}

impl RelayState {
    /// The `transport:nexthop` mail is sent with.
    pub fn transport(&self) -> String {
        let t = if self.tls == RelayTls::Tls {
            SMTPS_TRANSPORT
        } else {
            "smtp"
        };
        format!("{t}:{}", nexthop(&self.host, self.port))
    }

    pub fn check(&self) -> Result<(), String> {
        if !valid_host(&self.host) || self.port == 0 {
            return Err(format!("invalid relay host {:?}", self.host));
        }
        if let Some(l) = &self.login {
            if !valid_relay_user(&l.user) || !valid_relay_password(&l.password) {
                return Err("invalid relay login".into());
            }
            if !self.tls.allows_login() {
                return Err("a relay login needs TLS (encrypt or tls)".into());
            }
        }
        for d in self.recipients.iter().chain(&self.senders) {
            if !valid_domain(d) {
                return Err(format!("invalid relay domain {d:?}"));
            }
        }
        Ok(())
    }
}

/// Lines by file, like [`super::remote::Rendered`].
pub type Lines = Vec<(&'static str, String)>;

/// The relay files. `remote` are the domains still on a source (their mail keeps leaving there),
/// `local` the domains with mail here (a recipient rule never routes them away), `taken` the
/// next hops the sources already have a TLS/login line for.
pub fn render(
    relays: &[RelayState],
    remote: &BTreeSet<&str>,
    local: &BTreeSet<&str>,
    taken: &BTreeSet<String>,
) -> Result<Lines, String> {
    let mut out = Lines::new();
    let mut hops: BTreeMap<String, &RelayState> = BTreeMap::new();
    let (mut recipients, mut senders) = (BTreeSet::new(), BTreeSet::new());
    let mut default = None;
    for r in relays {
        r.check()?;
        let hop = nexthop(&r.host, r.port);
        if taken.contains(&hop) {
            return Err(format!("relay {hop} is also a mail source's relay"));
        }
        if let Some(other) = hops.insert(hop.clone(), r)
            && (other.tls != r.tls || other.login != r.login)
        {
            return Err(format!("two relays with different settings for {hop}"));
        }
        for d in &r.recipients {
            if !recipients.insert(d.as_str()) {
                return Err(format!("two recipient rules for {d}"));
            }
            if local.contains(d.as_str()) || remote.contains(d.as_str()) {
                continue;
            }
            out.push(("transport", format!("{d} {}", r.transport())));
        }
        for d in &r.senders {
            if !senders.insert(d.as_str()) {
                return Err(format!("two sender rules for {d}"));
            }
            if remote.contains(d.as_str()) {
                continue;
            }
            out.push(("relay_sender_transport", format!("@{d} {}", r.transport())));
        }
        if r.default {
            if default.is_some() {
                return Err("two default relays".into());
            }
            default = Some(r.transport());
        }
    }
    if let Some(t) = default {
        out.push(("relay_default", format!("/./ {t}")));
    }
    for (hop, r) in hops {
        out.push(("relay_tls", format!("{hop} {}", r.tls.policy())));
        if let Some(l) = &r.login {
            out.push(("relay_passwd", format!("{hop} {}:{}", l.user, l.password)));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brevo() -> RelayState {
        RelayState {
            id: 1,
            host: "smtp-relay.brevo.com".into(),
            port: 587,
            tls: RelayTls::Encrypt,
            login: Some(RelayLogin {
                user: "relay@x.test".into(),
                password: "xsmtpsib-abc".into(),
            }),
            recipients: vec![
                "hotmail.com".into(),
                "outlook.com.tr".into(),
                "a.test".into(),
            ],
            senders: vec![],
            default: false,
        }
    }

    fn files<'a>(l: &'a Lines, file: &str) -> Vec<&'a str> {
        l.iter()
            .filter(|(f, _)| *f == file)
            .map(|(_, l)| l.as_str())
            .collect()
    }

    #[test]
    fn recipient_rules_become_transport_lines() {
        let local: BTreeSet<&str> = ["a.test"].into();
        let l = render(&[brevo()], &BTreeSet::new(), &local, &BTreeSet::new()).unwrap();
        assert_eq!(
            files(&l, "transport"),
            [
                "hotmail.com smtp:[smtp-relay.brevo.com]:587",
                "outlook.com.tr smtp:[smtp-relay.brevo.com]:587"
            ]
        );
        assert_eq!(
            files(&l, "relay_tls"),
            ["[smtp-relay.brevo.com]:587 encrypt"]
        );
        assert_eq!(
            files(&l, "relay_passwd"),
            ["[smtp-relay.brevo.com]:587 relay@x.test:xsmtpsib-abc"]
        );
        assert!(files(&l, "relay_default").is_empty());
    }

    #[test]
    fn sender_and_default_rules() {
        let r = RelayState {
            id: 2,
            host: "2001:db8::25".into(),
            port: 465,
            tls: RelayTls::Tls,
            login: None,
            recipients: vec![],
            senders: vec!["b.test".into(), "old.test".into()],
            default: true,
        };
        let remote: BTreeSet<&str> = ["old.test"].into();
        let l = render(&[r], &remote, &BTreeSet::new(), &BTreeSet::new()).unwrap();
        assert_eq!(
            files(&l, "relay_sender_transport"),
            ["@b.test relay-smtps:[ipv6:2001:db8::25]:465"]
        );
        assert_eq!(
            files(&l, "relay_default"),
            ["/./ relay-smtps:[ipv6:2001:db8::25]:465"]
        );
        assert_eq!(files(&l, "relay_tls"), ["[ipv6:2001:db8::25]:465 encrypt"]);
    }

    #[test]
    fn refuses_conflicts_and_bad_values() {
        let none = BTreeSet::new();
        let no_hops = BTreeSet::new();
        let mut twice = brevo();
        twice.id = 2;
        twice.recipients = vec!["hotmail.com".into()];
        assert!(render(&[brevo(), twice], &none, &none, &no_hops).is_err());
        let mut plain = brevo();
        plain.tls = RelayTls::May;
        assert!(render(&[plain], &none, &none, &no_hops).is_err());
        let mut bad = brevo();
        bad.login = Some(RelayLogin {
            user: "u".into(),
            password: "with space".into(),
        });
        assert!(render(&[bad], &none, &none, &no_hops).is_err());
        let mut bad = brevo();
        bad.recipients = vec!["Hotmail.com\nx".into()];
        assert!(render(&[bad], &none, &none, &no_hops).is_err());
        let taken: BTreeSet<String> = ["[smtp-relay.brevo.com]:587".to_string()].into();
        assert!(render(&[brevo()], &none, &none, &taken).is_err());
        let (mut a, mut b) = (brevo(), brevo());
        a.recipients.clear();
        b.recipients.clear();
        a.default = true;
        b.default = true;
        b.host = "other.test".into();
        assert!(render(&[a, b], &none, &none, &no_hops).is_err());
    }
}
