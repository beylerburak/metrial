//! What the old server (Plesk, read over the import source's SSH connection) tells about its
//! mail: its outbound relay rules (Postfix `transport_maps`, `relayhost`, the SASL logins), which
//! login protocols and mechanisms a domain's users actually use (the mail log, counts only, no
//! addresses leave the server), its mailboxes' sizes and its DKIM selectors. Read-only on the
//! source. Every value that comes back is untrusted and validated here.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::core::import::ssh::quote;
use crate::hosting::{
    mail::{
        relay::RelayTls,
        remote::{valid_host, valid_relay_password, valid_relay_user},
        validate::valid_selector,
    },
    valid_domain,
};

/// The relay settings script: `@@relayhost`, `@@transport` (map lines), `@@sasl` (login lines,
/// secrets: parsed in memory, never logged), `@@tls` (`smtp_tls_security_level`).
pub fn relay_script() -> &'static str {
    r#"set -u
export LC_ALL=C
maps() { for m in $(postconf -h "$1" 2>/dev/null | tr ', ' '\n\n'); do
  case "$m" in hash:*|lmdb:*|btree:*|texthash:*) f=${m#*:}; [ -f "$f" ] && grep -vE '^[[:space:]]*(#|$)' "$f";; esac
done; }
echo "@@relayhost"; postconf -h relayhost 2>/dev/null
echo "@@tls"; postconf -h smtp_tls_security_level 2>/dev/null
echo "@@transport"; maps transport_maps
echo "@@sasl"; maps smtp_sasl_password_maps
echo "@@end"
"#
}

/// One relay found on the source: its next hop, login and what it is used for.
#[derive(Clone, PartialEq, Eq)]
pub struct FoundRelay {
    pub host: String,
    pub port: u16,
    pub tls: RelayTls,
    pub login: Option<(String, String)>,
    pub recipients: Vec<String>,
    pub default: bool,
}

impl std::fmt::Debug for FoundRelay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FoundRelay")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("recipients", &self.recipients)
            .field("default", &self.default)
            .finish_non_exhaustive()
    }
}

/// `[host]:port`, `host:port` or `host` (Postfix next hops; the port defaults to 25).
fn parse_hop(s: &str) -> Option<(String, u16)> {
    let (host, port) = if let Some(rest) = s.strip_prefix('[') {
        let (h, tail) = rest.split_once(']')?;
        let port = match tail.strip_prefix(':') {
            Some(p) => p.parse().ok()?,
            None if tail.is_empty() => 25,
            None => return None,
        };
        (h.strip_prefix("ipv6:").unwrap_or(h).to_string(), port)
    } else {
        match s.rsplit_once(':') {
            Some((h, p)) => (h.to_string(), p.parse().ok()?),
            None => (s.to_string(), 25),
        }
    };
    let host = host.to_lowercase();
    (valid_host(&host) && port > 0).then_some((host, port))
}

/// The relays in the script's output, with what was left out (lines that are not plain
/// `smtp:`/`relay:` next hops, e.g. Plesk's own delivery transports).
pub fn parse_relays(out: &str) -> (Vec<FoundRelay>, Vec<String>) {
    let mut section = "";
    let mut tls_level = String::new();
    let mut default = None;
    let mut by_hop: BTreeMap<(String, u16), Vec<String>> = BTreeMap::new();
    let mut logins: BTreeMap<(String, u16), (String, String)> = BTreeMap::new();
    let mut skipped = Vec::new();
    for line in out.lines() {
        let line = line.trim();
        if let Some(s) = line.strip_prefix("@@") {
            section = match s {
                "relayhost" | "tls" | "transport" | "sasl" => s,
                _ => "",
            };
            continue;
        }
        if line.is_empty() || line.chars().any(char::is_control) {
            continue;
        }
        match section {
            "relayhost" => default = parse_hop(line),
            "tls" => tls_level = line.to_string(),
            "transport" => {
                let mut f = line.split_whitespace();
                let (Some(key), Some(value)) = (f.next(), f.next()) else {
                    continue;
                };
                let domain = key.trim_end_matches('.').to_lowercase();
                let hop = value
                    .strip_prefix("smtp:")
                    .or_else(|| value.strip_prefix("relay:"))
                    .filter(|h| !h.is_empty())
                    .and_then(parse_hop);
                match hop {
                    Some(hop) if valid_domain(&domain) => {
                        by_hop.entry(hop).or_default().push(domain)
                    }
                    _ => skipped.push(format!("transport {key}")),
                }
            }
            "sasl" => {
                let mut f = line.splitn(2, char::is_whitespace);
                let (Some(key), Some(cred)) = (f.next(), f.next()) else {
                    continue;
                };
                let Some(hop) = parse_hop(key) else { continue };
                let Some((user, pass)) = cred.trim().split_once(':') else {
                    continue;
                };
                if valid_relay_user(user) && valid_relay_password(pass) {
                    logins.insert(hop, (user.to_string(), pass.to_string()));
                } else {
                    skipped.push(format!("login for {key} (unusable characters)"));
                }
            }
            _ => {}
        }
    }
    if let Some(hop) = &default {
        by_hop.entry(hop.clone()).or_default();
    }
    let relays = by_hop
        .into_iter()
        .map(|((host, port), mut recipients)| {
            recipients.sort();
            recipients.dedup();
            let login = logins.get(&(host.clone(), port)).cloned();
            // A login is only sent over TLS here: 465 speaks TLS at once, others STARTTLS.
            let tls = if port == 465 {
                RelayTls::Tls
            } else if login.is_some() || tls_level == "encrypt" {
                RelayTls::Encrypt
            } else {
                RelayTls::May
            };
            FoundRelay {
                default: default.as_ref() == Some(&(host.clone(), port)),
                host,
                port,
                tls,
                login,
                recipients,
            }
        })
        .collect();
    (relays, skipped)
}

/// One protocol/mechanism line of the log summary.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ProtocolCount {
    /// `imap`, `pop3` or `smtp`.
    pub protocol: String,
    /// `PLAIN`, `LOGIN`, `CRAM-MD5`, `DIGEST-MD5`, ...
    pub method: String,
    /// `tls`, `plaintext`, or `unknown` (SMTP: the log does not say).
    pub transport: String,
    /// Where the login came from: `client` or `local` (webmail on the server).
    pub origin: String,
    pub logins: u64,
    /// Distinct users (counted on the source; no address leaves it).
    pub users: u64,
}

/// Usage of one domain from the source: the log summary, mailbox count/bytes and DKIM selectors.
pub fn usage_script(domain: &str, days: u32) -> String {
    let d = quote(domain);
    format!(
        r#"set -u
export LC_ALL=C
D={d}
echo "@@logs"
find /var/log -maxdepth 1 \( -name 'maillog*' -o -name 'mail.log*' \) -mtime -{days} -type f 2>/dev/null | while read -r f; do zcat -f "$f" 2>/dev/null; done |
awk -v at="@$D>" -v sat="@$D" '
/(imap|pop3)-login: (Info: )?(Logged in|Login): / {{
  if (index($0, at) == 0) next
  p = ($0 ~ /imap-login/) ? "imap" : "pop3"
  m = $0; sub(/.*method=/, "", m); sub(/,.*/, "", m)
  t = ($0 ~ /, TLS/ || $0 ~ /, secured/) ? "tls" : "plaintext"
  o = ($0 ~ /rip=(127\.0\.0\.1|::1),/) ? "local" : "client"
  u = $0; sub(/.*user=</, "", u); sub(/>.*/, "", u)
  k = p " " m " " t " " o; c[k]++; if (!((k, u) in s)) {{ s[k, u] = 1; n[k]++ }}
  next
}}
/sasl_method=/ {{
  u = $0; sub(/.*sasl_username=/, "", u); sub(/[ ,].*/, "", u)
  if (length(u) <= length(sat) || substr(u, length(u) - length(sat) + 1) != sat) next
  m = $0; sub(/.*sasl_method=/, "", m); sub(/,.*/, "", m)
  k = "smtp " m " unknown client"; c[k]++; if (!((k, u) in s)) {{ s[k, u] = 1; n[k]++ }}
}}
END {{ for (k in c) print k, c[k], n[k] }}'
echo "@@mailboxes"
for b in /var/qmail/mailnames/"$D"/*/Maildir; do [ -d "$b" ] && du -sb "$b" 2>/dev/null | awk '{{print $1}}'; done
echo "@@dkim"
ls /etc/domainkeys/"$D" 2>/dev/null
echo "@@end"
"#
    )
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub protocols: Vec<ProtocolCount>,
    pub mailboxes: u64,
    pub bytes: u64,
    pub dkim_selectors: Vec<String>,
}

fn word(s: &str, max: usize) -> bool {
    !s.is_empty()
        && s.len() <= max
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}

pub fn parse_usage(out: &str) -> Usage {
    let mut u = Usage::default();
    let mut section = "";
    for line in out.lines() {
        let line = line.trim();
        if let Some(s) = line.strip_prefix("@@") {
            section = s;
            continue;
        }
        match section {
            "logs" => {
                let f: Vec<&str> = line.split_whitespace().collect();
                let [p, m, t, o, c, n] = f.as_slice() else {
                    continue;
                };
                let (Ok(logins), Ok(users)) = (c.parse(), n.parse()) else {
                    continue;
                };
                if !["imap", "pop3", "smtp"].contains(p)
                    || !word(m, 20)
                    || !["tls", "plaintext", "unknown"].contains(t)
                    || !["client", "local"].contains(o)
                {
                    continue;
                }
                u.protocols.push(ProtocolCount {
                    protocol: p.to_string(),
                    method: m.to_uppercase(),
                    transport: t.to_string(),
                    origin: o.to_string(),
                    logins,
                    users,
                });
            }
            "mailboxes" => {
                if let Ok(b) = line.parse::<u64>() {
                    u.mailboxes += 1;
                    u.bytes += b;
                }
            }
            "dkim" if valid_selector(line) => u.dkim_selectors.push(line.to_string()),
            _ => {}
        }
    }
    u.protocols.sort_by(|a, b| {
        (&a.protocol, std::cmp::Reverse(a.logins)).cmp(&(&b.protocol, std::cmp::Reverse(b.logins)))
    });
    u
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELAYS: &str = "@@relayhost\n\n@@tls\nmay\n@@transport\nhotmail.com        smtp:[smtp-relay.brevo.com]:587\noutlook.com.tr smtp:[smtp-relay.brevo.com]:587\nlocal.test plesk_virtual:\nlists.test mailman:\nx.test smtp:[bad host]:25\n@@sasl\n[smtp-relay.brevo.com]:587 9a1b2c@smtp-brevo.com:xsmtpsib-SECRET\n@@end\n";

    #[test]
    fn finds_plesk_relays_with_their_login() {
        let (relays, skipped) = parse_relays(RELAYS);
        assert_eq!(relays.len(), 1);
        let r = &relays[0];
        assert_eq!((r.host.as_str(), r.port), ("smtp-relay.brevo.com", 587));
        assert_eq!(r.recipients, ["hotmail.com", "outlook.com.tr"]);
        assert_eq!(r.tls, RelayTls::Encrypt);
        assert_eq!(
            r.login,
            Some(("9a1b2c@smtp-brevo.com".into(), "xsmtpsib-SECRET".into()))
        );
        assert!(!r.default);
        assert_eq!(
            skipped,
            [
                "transport local.test",
                "transport lists.test",
                "transport x.test"
            ]
        );
        // The password never shows in debug output.
        assert!(!format!("{r:?}").contains("SECRET"));
    }

    #[test]
    fn relayhost_and_hops() {
        let (relays, _) = parse_relays("@@relayhost\n[mx.relay.test]:465\n@@transport\n");
        assert_eq!(relays.len(), 1);
        assert!(relays[0].default);
        assert_eq!(relays[0].tls, RelayTls::Tls);
        assert_eq!(
            parse_hop("[ipv6:2001:db8::1]:587"),
            Some(("2001:db8::1".into(), 587))
        );
        assert_eq!(parse_hop("relay.test"), Some(("relay.test".into(), 25)));
        assert_eq!(parse_hop("[relay.test]x"), None);
    }

    #[test]
    fn usage_counts_only() {
        let u = parse_usage(
            "@@logs\nimap PLAIN tls client 120 7\nimap CRAM-MD5 tls client 30 2\npop3 DIGEST-MD5 tls client 5 1\nsmtp LOGIN unknown client 9 3\nimap PLAIN tls local 50 4\nevil $(rm) tls client 1 1\n@@mailboxes\n1000\n2500\n@@dkim\ndefault\n../x\n@@end\n",
        );
        assert_eq!(u.protocols.len(), 5);
        assert_eq!(u.protocols[0].protocol, "imap");
        assert_eq!(u.protocols[0].logins, 120);
        assert_eq!((u.mailboxes, u.bytes), (2, 3500));
        assert_eq!(u.dkim_selectors, ["default"]);
        assert!(usage_script("a.test", 14).contains("D='a.test'"));
    }
}
