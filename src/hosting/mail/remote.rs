//! Mail domains that still live on another server (the old panel) while `mail.<x>` names
//! already point here: logins are proxied, mail for them is relayed, submissions of their users
//! leave through that server. See `docs/mail.md` › Moving mail from another server.
//!
//! - IMAP/POP3: Dovecot `proxy` from a passwd-file keyed by domain (`proxy-<protocol>`), the
//!   client's password goes through to the source, which checks it.
//! - SMTP AUTH (Postfix asks Dovecot, protocol `smtp`): a `passdb imap` per source restricted to
//!   its domains (`username_filter`) checks the password with an IMAP login at the source.
//! - Inbound SMTP: the domains are `relay_domains`, `transport` sends them to the source's port 25.
//! - Submission: `sender_dependent_relayhost_maps` sends what their users submit through the source
//!   (trusted network or a relay login), so SPF/DKIM stay the source's.
//! - Final sync of a cutover: `hold` defers the domain's mail here (`retry:`) while the last copy
//!   runs; the queue is flushed when the domain becomes local.
//!
//! Everything is rendered from typed values that are validated again here.

use std::{fmt, net::IpAddr};

use serde::{Deserialize, Serialize};

use super::dovecot::Dovecot;
use super::{DomainState, MailState};
use crate::hosting::valid_domain;

/// Mail deferred while a domain's final sync runs (senders and the local queue retry).
pub const HOLD_REPLY: &str = "4.7.1 Mail for this domain is being moved, try again later";

/// TLS towards the source for IMAP/POP3 (proxy, password check, sync).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[allow(clippy::enum_variant_names)]
pub enum Tls {
    /// TLS from the first byte (993/995).
    Tls,
    /// STARTTLS (143/110).
    Starttls,
    /// Plain text (a private network only).
    None,
}

impl Tls {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "tls" => Some(Self::Tls),
            "starttls" => Some(Self::Starttls),
            "none" => Some(Self::None),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tls => "tls",
            Self::Starttls => "starttls",
            Self::None => "none",
        }
    }

    /// `imapc_ssl` (sync and `passdb imap`).
    fn imapc(self) -> &'static str {
        match self {
            Self::Tls => "imaps",
            Self::Starttls => "starttls",
            Self::None => "no",
        }
    }
}

/// TLS of the SMTP hop to the source (Postfix `smtp_tls_policy_maps` level).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RelayTls {
    /// STARTTLS required (needed for a relay login).
    Encrypt,
    /// STARTTLS when offered.
    May,
    /// Never.
    None,
}

impl RelayTls {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "encrypt" => Some(Self::Encrypt),
            "may" => Some(Self::May),
            "none" => Some(Self::None),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Encrypt => "encrypt",
            Self::May => "may",
            Self::None => "none",
        }
    }
}

/// A login the source accepts for relaying (Postfix `smtp_sasl_password_maps`).
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelayLogin {
    pub user: String,
    pub password: String,
}

impl fmt::Debug for RelayLogin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RelayLogin")
            .field("user", &self.user)
            .finish_non_exhaustive()
    }
}

/// The old mail server.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceState {
    pub id: i64,
    /// Address or host name the source is reached at (never a name that moves here).
    pub host: String,
    pub imap_port: u16,
    pub imap_tls: Tls,
    pub pop3_port: u16,
    pub pop3_tls: Tls,
    /// Where inbound mail for its domains is relayed (25).
    pub smtp_port: u16,
    /// Where its users' submissions are relayed (25 from a trusted network, or 587 with a login).
    pub relay_port: u16,
    pub relay_tls: RelayTls,
    pub relay_login: Option<RelayLogin>,
    /// Check the source's certificate (its name must then match `host`).
    pub verify_cert: bool,
}

/// A domain whose mail is on a source.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoteDomainState {
    pub name: String,
    pub source: i64,
    /// Final sync running: mail for the domain waits in the queue here.
    #[serde(default)]
    pub hold: bool,
}

/// A host for configs: a domain name or an IP address (never anything else).
pub fn valid_host(h: &str) -> bool {
    valid_domain(h) || h.parse::<IpAddr>().is_ok()
}

/// Relay login names: `[A-Za-z0-9._@+=-]`, 1-128.
pub fn valid_relay_user(u: &str) -> bool {
    (1..=128).contains(&u.len())
        && u.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._@+=-".contains(&b))
}

/// Passwords that end up in a Postfix map: printable ASCII without spaces, 1-256.
pub fn valid_relay_password(p: &str) -> bool {
    (1..=256).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_graphic())
}

/// Master user names for the sync (`imapc_master_user`): `[A-Za-z0-9._@+*-]`, 1-128.
pub fn valid_master_user(u: &str) -> bool {
    (1..=128).contains(&u.len())
        && u.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._@+*-".contains(&b))
}

/// Passwords written into a Dovecot config value (quoted, escaped): no control characters, 1-256.
pub fn valid_config_password(p: &str) -> bool {
    (1..=256).contains(&p.chars().count()) && !p.chars().any(char::is_control)
}

fn check_source(s: &SourceState) -> Result<(), String> {
    if !valid_host(&s.host) {
        return Err(format!("invalid source host {:?}", s.host));
    }
    for port in [s.imap_port, s.pop3_port, s.smtp_port, s.relay_port] {
        if port == 0 {
            return Err("invalid source port 0".into());
        }
    }
    if let Some(l) = &s.relay_login
        && (!valid_relay_user(&l.user) || !valid_relay_password(&l.password))
    {
        return Err("invalid relay login".into());
    }
    Ok(())
}

/// The source's address as a Postfix next hop: `[host]:port` (`[ipv6:…]` for IPv6).
fn nexthop(host: &str, port: u16) -> String {
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V6(v6)) => format!("[ipv6:{v6}]:{port}"),
        _ => format!("[{host}]:{port}"),
    }
}

/// The source's address as Dovecot writes it.
fn dovecot_host(host: &str) -> String {
    match host.parse::<IpAddr>() {
        Ok(ip) => ip.to_string(),
        Err(_) => host.to_string(),
    }
}

/// Proxy fields for one protocol (`proxy=y host=… port=… ssl=…`), the password goes through.
fn proxy_line(domain: &str, s: &SourceState, port: u16, tls: Tls) -> String {
    let check = if s.verify_cert { "yes" } else { "any-cert" };
    let tls = match tls {
        Tls::Tls => format!(" ssl={check}"),
        Tls::Starttls => format!(" starttls={check}"),
        Tls::None => String::new(),
    };
    format!(
        "{domain}:::::::proxy=y host={} port={port}{tls} nopassword=y",
        dovecot_host(&s.host)
    )
}

/// Lines of the remote files, by file (sorted by the caller like the other maps), plus the
/// `transport` lines and the Dovecot `passdb imap` blocks (not sorted).
#[derive(Debug, Default, PartialEq)]
pub struct Rendered {
    pub lines: Vec<(&'static str, String)>,
    pub dovecot_conf: String,
}

/// Names of the remote domains (they are left out of the local files).
pub fn remote_names(state: &MailState) -> std::collections::BTreeSet<&str> {
    state.remote.iter().map(|r| r.name.as_str()).collect()
}

/// The files for the remote domains of `state`. `local` are the domains with mail here (their
/// mailboxes become sync targets while the domain is remote).
pub fn render(
    state: &MailState,
    local: &[DomainState],
    dovecot: Dovecot,
) -> Result<Rendered, String> {
    let mut out = Rendered::default();
    let mut push = |file: &'static str, line: String| out.lines.push((file, line));
    for s in &state.sources {
        check_source(s)?;
    }
    let mut by_source: std::collections::BTreeMap<i64, Vec<&str>> = Default::default();
    for r in &state.remote {
        if !valid_domain(&r.name) {
            return Err(format!("invalid remote domain {:?}", r.name));
        }
        let s = state
            .sources
            .iter()
            .find(|s| s.id == r.source)
            .ok_or_else(|| format!("no source for {}", r.name))?;
        let n = &r.name;
        push("relay_domains", format!("{n} OK"));
        push(
            "transport",
            if r.hold {
                format!("{n} retry:{HOLD_REPLY}")
            } else {
                format!("{n} smtp:{}", nexthop(&s.host, s.smtp_port))
            },
        );
        push(
            "relay_senders",
            format!("@{n} {}", nexthop(&s.host, s.relay_port)),
        );
        push(
            "senders_remote",
            format!("/^([^@]+)@{}$/ ${{1}}@{n}", n.replace('.', "\\.")),
        );
        push("proxy-imap", proxy_line(n, s, s.imap_port, s.imap_tls));
        push("proxy-pop3", proxy_line(n, s, s.pop3_port, s.pop3_tls));
        for d in local.iter().filter(|d| &d.name == n) {
            for m in &d.mailboxes {
                if super::validate::valid_local_part(&m.local) {
                    // The layout too: the final copy writes the folders where clients look.
                    let layout = m.layout.fields(dovecot);
                    push(
                        "staging",
                        format!("{}@{n}:::::::{}", m.local, layout.trim_end()),
                    );
                }
            }
        }
        by_source.entry(s.id).or_default().push(n);
    }
    for s in &state.sources {
        let hop = nexthop(&s.host, s.relay_port);
        push("relay_tls", format!("{hop} {}", s.relay_tls.as_str()));
        if let Some(l) = &s.relay_login {
            push("relay_passwd", format!("{hop} {}:{}", l.user, l.password));
        }
        let Some(domains) = by_source.get(&s.id) else {
            continue;
        };
        out.dovecot_conf.push_str(&passdb_imap(s, domains, dovecot));
    }
    Ok(out)
}

/// The `passdb imap` block that checks SMTP AUTH passwords of a source's domains there.
fn passdb_imap(s: &SourceState, domains: &[&str], dovecot: Dovecot) -> String {
    let filter: Vec<String> = domains.iter().map(|d| format!("*@{d}")).collect();
    let filter = filter.join(" ");
    let host = dovecot_host(&s.host);
    let (port, ssl) = (s.imap_port, s.imap_tls.imapc());
    match dovecot {
        Dovecot::V23 => {
            let verify = if s.verify_cert {
                ""
            } else {
                " allow_invalid_cert=yes"
            };
            let ssl = if s.imap_tls == Tls::None {
                String::new()
            } else {
                format!(" ssl={ssl}")
            };
            format!(
                "passdb {{\n  driver = imap\n  username_filter = {filter}\n  args = host={host} port={port}{ssl}{verify}\n}}\n"
            )
        }
        Dovecot::V24 => format!(
            "passdb remote-{} {{\n  driver = imap\n  username_filter = {filter}\n  imapc_host = {host}\n  imapc_port = {port}\n  imapc_ssl = {ssl}\n  ssl_client_require_valid_cert = {}\n}}\n",
            s.id,
            if s.verify_cert { "yes" } else { "no" }
        ),
    }
}

/// How the final sync logs in at the source.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImapSync {
    pub host: String,
    pub port: u16,
    pub tls: Tls,
    pub verify_cert: bool,
    /// Master user (`user*master` style login); `None` logs in as the mailbox itself.
    pub master_user: Option<String>,
    /// The master user's password, or the mailbox's own.
    pub password: String,
}

impl fmt::Debug for ImapSync {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImapSync")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("tls", &self.tls)
            .field("master_user", &self.master_user)
            .finish_non_exhaustive()
    }
}

impl ImapSync {
    pub fn check(&self) -> Result<(), String> {
        if !valid_host(&self.host) || self.port == 0 {
            return Err("invalid sync host".into());
        }
        if self
            .master_user
            .as_deref()
            .is_some_and(|u| !valid_master_user(u))
        {
            return Err("invalid master user".into());
        }
        if !valid_config_password(&self.password) {
            return Err("invalid sync password".into());
        }
        Ok(())
    }
}

/// A Dovecot config value in double quotes: `\\` and `"` escaped. `%` stays as it is: these
/// `imapc_*` login settings are not expanded (checked with 2.3 and 2.4 against a real login).
pub fn config_quote(v: &str) -> String {
    let mut out = String::with_capacity(v.len() + 2);
    out.push('"');
    for c in v.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The config `doveadm -c` reads for a sync: the server's own config plus the source's `imapc`
/// settings. `version` is the 2.4 `dovecot_config_version` of the main config (it must come
/// first in every 2.4 config file).
pub fn sync_config(
    s: &ImapSync,
    dovecot: Dovecot,
    main: &str,
    version: Option<&str>,
) -> Result<String, String> {
    s.check()?;
    let mut out = String::new();
    if dovecot == Dovecot::V24 {
        let v = version.unwrap_or("2.4.0");
        if !v.bytes().all(|b| b.is_ascii_digit() || b == b'.') || v.is_empty() {
            return Err("invalid dovecot_config_version".into());
        }
        out.push_str(&format!("dovecot_config_version = {v}\n"));
    }
    out.push_str(&format!("!include {main}\n"));
    out.push_str(&format!("imapc_host = {}\n", dovecot_host(&s.host)));
    out.push_str(&format!("imapc_port = {}\n", s.port));
    out.push_str(&format!("imapc_ssl = {}\n", s.tls.imapc()));
    let verify = if s.verify_cert { "yes" } else { "no" };
    match dovecot {
        Dovecot::V23 => out.push_str(&format!("imapc_ssl_verify = {verify}\n")),
        Dovecot::V24 => out.push_str(&format!("ssl_client_require_valid_cert = {verify}\n")),
    }
    if let Some(u) = &s.master_user {
        out.push_str(&format!("imapc_master_user = {}\n", config_quote(u)));
    }
    out.push_str(&format!("imapc_password = {}\n", config_quote(&s.password)));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hosting::mail::MailboxState;

    fn source() -> SourceState {
        SourceState {
            id: 7,
            host: "192.0.2.10".into(),
            imap_port: 993,
            imap_tls: Tls::Tls,
            pop3_port: 110,
            pop3_tls: Tls::Starttls,
            smtp_port: 25,
            relay_port: 587,
            relay_tls: RelayTls::Encrypt,
            relay_login: Some(RelayLogin {
                user: "relay@old.test".into(),
                password: "s3cret!".into(),
            }),
            verify_cert: false,
        }
    }

    fn state(hold: bool) -> MailState {
        MailState {
            spam: None,
            domains: vec![],
            sources: vec![source()],
            remote: vec![RemoteDomainState {
                name: "old.test".into(),
                source: 7,
                hold,
            }],
            ..Default::default()
        }
    }

    fn lines<'a>(r: &'a Rendered, file: &str) -> Vec<&'a str> {
        r.lines
            .iter()
            .filter(|(f, _)| *f == file)
            .map(|(_, l)| l.as_str())
            .collect()
    }

    #[test]
    fn renders_proxy_relay_and_auth() {
        let local = vec![DomainState {
            name: "old.test".into(),
            enabled: true,
            active: true,
            spam: None,
            catch_all: vec![],
            dkim: None,
            mailboxes: vec![MailboxState {
                local: "alice".into(),
                password_hash: "{ARGON2ID}$argon2id$x".into(),
                spam: None,
                quota_mb: 0,
                autoreply: None,
                forward_to: vec![],
                forward_keep_copy: true,
                layout: Default::default(),
                legacy_hashes: None,
            }],
            aliases: vec![],
        }];
        let r = render(&state(false), &local, Dovecot::V24).unwrap();
        assert_eq!(lines(&r, "relay_domains"), ["old.test OK"]);
        assert_eq!(lines(&r, "transport"), ["old.test smtp:[192.0.2.10]:25"]);
        assert_eq!(lines(&r, "relay_senders"), ["@old.test [192.0.2.10]:587"]);
        assert_eq!(lines(&r, "relay_tls"), ["[192.0.2.10]:587 encrypt"]);
        assert_eq!(
            lines(&r, "relay_passwd"),
            ["[192.0.2.10]:587 relay@old.test:s3cret!"]
        );
        assert_eq!(
            lines(&r, "senders_remote"),
            ["/^([^@]+)@old\\.test$/ ${1}@old.test"]
        );
        assert_eq!(
            lines(&r, "proxy-imap"),
            ["old.test:::::::proxy=y host=192.0.2.10 port=993 ssl=any-cert nopassword=y"]
        );
        assert_eq!(
            lines(&r, "proxy-pop3"),
            ["old.test:::::::proxy=y host=192.0.2.10 port=110 starttls=any-cert nopassword=y"]
        );
        assert_eq!(lines(&r, "staging"), ["alice@old.test:::::::"]);
        assert_eq!(
            r.dovecot_conf,
            "passdb remote-7 {\n  driver = imap\n  username_filter = *@old.test\n  imapc_host = 192.0.2.10\n  imapc_port = 993\n  imapc_ssl = imaps\n  ssl_client_require_valid_cert = no\n}\n"
        );
        let r23 = render(&state(false), &local, Dovecot::V23).unwrap();
        assert_eq!(
            r23.dovecot_conf,
            "passdb {\n  driver = imap\n  username_filter = *@old.test\n  args = host=192.0.2.10 port=993 ssl=imaps allow_invalid_cert=yes\n}\n"
        );
    }

    #[test]
    fn hold_defers_and_ipv6_hops() {
        let r = render(&state(true), &[], Dovecot::V24).unwrap();
        assert_eq!(
            lines(&r, "transport"),
            [format!("old.test retry:{HOLD_REPLY}")]
        );
        let mut st = state(false);
        st.sources[0].host = "2001:db8::1".into();
        st.sources[0].verify_cert = true;
        let r = render(&st, &[], Dovecot::V24).unwrap();
        assert_eq!(
            lines(&r, "transport"),
            ["old.test smtp:[ipv6:2001:db8::1]:25"]
        );
        assert!(lines(&r, "proxy-imap")[0].contains("host=2001:db8::1 port=993 ssl=yes "));
        assert!(
            r.dovecot_conf
                .contains("ssl_client_require_valid_cert = yes")
        );
    }

    #[test]
    fn sources_without_domains_render_no_passdb() {
        let mut st = state(false);
        st.remote.clear();
        let r = render(&st, &[], Dovecot::V24).unwrap();
        assert!(r.dovecot_conf.is_empty());
        assert!(lines(&r, "proxy-imap").is_empty());
        // The relay settings of a source stay (harmless without domains).
        assert_eq!(lines(&r, "relay_tls").len(), 1);
    }

    #[test]
    fn refuses_bad_values() {
        let mut st = state(false);
        st.sources[0].host = "evil host\nx".into();
        assert!(render(&st, &[], Dovecot::V24).is_err());
        let mut st = state(false);
        st.sources[0].relay_login = Some(RelayLogin {
            user: "a b".into(),
            password: "x".into(),
        });
        assert!(render(&st, &[], Dovecot::V24).is_err());
        let mut st = state(false);
        st.sources[0].relay_login = Some(RelayLogin {
            user: "a".into(),
            password: "with space".into(),
        });
        assert!(render(&st, &[], Dovecot::V24).is_err());
        let mut st = state(false);
        st.remote[0].name = "Old.test".into();
        assert!(render(&st, &[], Dovecot::V24).is_err());
        let mut st = state(false);
        st.remote[0].source = 99;
        assert!(render(&st, &[], Dovecot::V24).is_err());
        let mut st = state(false);
        st.sources[0].imap_port = 0;
        assert!(render(&st, &[], Dovecot::V24).is_err());
        assert!(valid_host("192.0.2.1") && valid_host("::1") && valid_host("a.test"));
        assert!(!valid_host("a") && !valid_host("a.test:25") && !valid_host("[::1]"));
    }

    #[test]
    fn sync_config_quotes_and_follows_generation() {
        let s = ImapSync {
            host: "192.0.2.10".into(),
            port: 993,
            tls: Tls::Tls,
            verify_cert: false,
            master_user: Some("migrate".into()),
            password: "p\"a%s\\s#w".into(),
        };
        let c = sync_config(&s, Dovecot::V24, "/etc/dovecot/dovecot.conf", Some("2.4.0")).unwrap();
        assert!(
            c.starts_with("dovecot_config_version = 2.4.0\n!include /etc/dovecot/dovecot.conf\n")
        );
        assert!(c.contains("imapc_ssl = imaps\n"));
        assert!(c.contains("ssl_client_require_valid_cert = no\n"));
        assert!(c.contains("imapc_master_user = \"migrate\"\n"));
        assert!(c.contains("imapc_password = \"p\\\"a%s\\\\s#w\"\n"));
        let c = sync_config(&s, Dovecot::V23, "/etc/dovecot/dovecot.conf", None).unwrap();
        assert!(c.contains("imapc_password = \"p\\\"a%s\\\\s#w\"\n"));
        assert!(c.starts_with("!include /etc/dovecot/dovecot.conf\n"));
        assert!(c.contains("imapc_ssl_verify = no\n"));
        assert!(
            sync_config(
                &s,
                Dovecot::V24,
                "/etc/dovecot/dovecot.conf",
                Some("2.4\nx")
            )
            .is_err()
        );
        let bad = ImapSync {
            password: "a\nb".into(),
            ..s.clone()
        };
        assert!(sync_config(&bad, Dovecot::V24, "/x", None).is_err());
        let bad = ImapSync {
            master_user: Some("a b".into()),
            ..s
        };
        assert!(sync_config(&bad, Dovecot::V24, "/x", None).is_err());
        assert!(!format!("{bad:?}").contains("p\\\"a"));
    }
}
