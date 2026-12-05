//! Compares what DNS answers with the records a mail domain needs. Pure: every lookup the
//! verdict may need is resolved by the caller first ([`Lookups`]) and passed in, so the rules
//! are unit-testable without a resolver.

use std::{
    collections::{HashMap, HashSet},
    net::IpAddr,
};

use super::{dns::MailRecord, resolver::Answer};

/// What identifies this server in DNS.
#[derive(Debug, Default, Clone)]
pub struct Server {
    /// The configured extra mail host names (`metrial mail-host`), lowercase.
    pub aliases: Vec<String>,
    /// The server's own mail host name.
    pub host: Option<String>,
    /// The public addresses.
    pub ips: Vec<IpAddr>,
}

/// Lookups done for the verdict, keyed by lowercase name without the trailing dot.
#[derive(Debug, Default, Clone)]
pub struct Lookups {
    /// A/AAAA of the domain's MX targets and of the domain itself.
    pub addrs: HashMap<String, Vec<IpAddr>>,
    /// The domain's MX targets (for the SPF `mx` mechanism).
    pub mx_targets: Vec<String>,
    /// The `v=spf1` TXT records of `include:` names.
    pub spf: HashMap<String, Vec<String>>,
}

/// At most this many `include:` names are looked up.
pub const MAX_INCLUDES: usize = 3;
/// At most this many MX targets are resolved.
pub const MAX_MX_TARGETS: usize = 4;

#[derive(Debug, PartialEq)]
pub struct Verdict {
    pub found: Vec<String>,
    pub status: &'static str,
    pub detail: Option<String>,
}

pub fn norm(h: &str) -> String {
    h.trim_end_matches('.').to_lowercase()
}

fn squash(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && *c != '"')
        .collect::<String>()
        .to_lowercase()
}

/// The parent domain of a host name (`mail.a.test` -> `a.test`).
fn parent(h: &str) -> Option<&str> {
    h.split_once('.')
        .map(|(_, rest)| rest)
        .filter(|r| r.contains('.'))
}

impl Server {
    /// Domains the operator runs mail under: the parents of the host name and of the aliases.
    fn own_domains(&self) -> Vec<String> {
        self.host
            .iter()
            .chain(&self.aliases)
            .filter_map(|h| parent(h).map(str::to_string))
            .collect()
    }

    /// A name that is this server: the mail host, an alias, or one resolving to our address.
    fn is_ours(&self, host: &str, lk: &Lookups) -> bool {
        self.aliases.iter().any(|a| a == host)
            || self.host.as_deref() == Some(host)
            || lk
                .addrs
                .get(host)
                .is_some_and(|ips| ips.iter().any(|ip| self.ips.contains(ip)))
    }
}

/// Distinct MX targets in answer order, lowercase and without a trailing dot.
pub fn mx_targets(answers: &[Answer]) -> impl Iterator<Item = String> + '_ {
    let mut seen = HashSet::new();
    answers.iter().filter_map(move |a| match a {
        Answer::Mx(_, target) => {
            let target = norm(target);
            seen.insert(target.clone()).then_some(target)
        }
        _ => None,
    })
}

/// The `include:` names of an SPF record (at most [`MAX_INCLUDES`]).
pub fn spf_includes(spf: &str) -> Vec<String> {
    spf.split_whitespace()
        .filter_map(|w| w.to_lowercase().strip_prefix("include:").map(norm))
        .take(MAX_INCLUDES)
        .collect()
}

fn cidr_contains(spec: &str, ip: &IpAddr) -> bool {
    let (net, bits) = match spec.split_once('/') {
        Some((n, b)) => (n, b.parse::<u32>().ok()),
        None => (spec, None),
    };
    let Ok(net) = net.parse::<IpAddr>() else {
        return false;
    };
    match (net, ip) {
        (IpAddr::V4(n), IpAddr::V4(i)) => {
            let bits = bits.unwrap_or(32).min(32);
            let mask = if bits == 0 {
                0
            } else {
                u32::MAX << (32 - bits)
            };
            u32::from(n) & mask == u32::from(*i) & mask
        }
        (IpAddr::V6(n), IpAddr::V6(i)) => {
            let bits = bits.unwrap_or(128).min(128);
            let mask = if bits == 0 {
                0
            } else {
                u128::MAX << (128 - bits)
            };
            u128::from(n) & mask == u128::from(*i) & mask
        }
        _ => false,
    }
}

fn mx_verdict(domain: &str, answers: &[Answer], server: &Server, lk: &Lookups) -> (bool, String) {
    let mut mx: Vec<(u16, String)> = answers
        .iter()
        .filter_map(|a| match a {
            Answer::Mx(p, h) => Some((*p, norm(h))),
            _ => None,
        })
        .collect();
    mx.sort();
    let Some(lowest) = mx.first().map(|m| m.0) else {
        return (false, format!("No MX record for {domain}"));
    };
    let primary: Vec<&(u16, String)> = mx.iter().filter(|m| m.0 == lowest).collect();
    let others: Vec<String> = mx
        .iter()
        .filter(|m| m.0 != lowest)
        .map(|(p, h)| format!("{p} {h}"))
        .collect();
    let note = if others.is_empty() {
        String::new()
    } else {
        format!("; other MX: {}", others.join(", "))
    };
    if let Some((_, h)) = primary.iter().find(|m| server.is_ours(&m.1, lk)) {
        return (true, format!("MX {h} is this server{note}"));
    }
    let list = primary
        .iter()
        .map(|m| m.1.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    (
        false,
        format!("MX points to {list} (not this server){note}"),
    )
}

/// One SPF record against this server. `Some(why)` when it authorises the server.
fn spf_authorises(domain: &str, spf: &str, server: &Server, lk: &Lookups) -> Option<String> {
    let own = server.own_domains();
    let domain = norm(domain);
    for w in spf.split_whitespace().map(str::to_lowercase) {
        let w = w.trim_start_matches('+');
        if let Some(spec) = w.strip_prefix("ip4:").or_else(|| w.strip_prefix("ip6:"))
            && server.ips.iter().any(|ip| cidr_contains(spec, ip))
        {
            return Some(format!("SPF lists this server's address ({spec})"));
        }
        let names: Vec<String> = match w {
            "a" => vec![domain.clone()],
            "mx" => lk.mx_targets.clone(),
            _ => w
                .strip_prefix("a:")
                .map(|h| vec![norm(h)])
                .unwrap_or_default(),
        };
        if names.iter().any(|n| server.is_ours(n, lk)) {
            return Some(format!("SPF `{w}` resolves to this server"));
        }
    }
    for inc in spf_includes(spf) {
        let by_name = inc
            .strip_prefix("_spf.")
            .is_some_and(|d| own.iter().any(|o| o == d))
            || own.iter().any(|o| inc.ends_with(&format!(".{o}")));
        if by_name {
            return Some(format!("SPF includes {inc} (this server's SPF)"));
        }
        let covers = lk.spf.get(&inc).is_some_and(|records| {
            records.iter().any(|r| {
                let words = r.split_whitespace().map(str::to_lowercase);
                words.into_iter().any(|w| {
                    w.trim_start_matches('+')
                        .strip_prefix("ip4:")
                        .or_else(|| w.trim_start_matches('+').strip_prefix("ip6:"))
                        .is_some_and(|spec| server.ips.iter().any(|ip| cidr_contains(spec, ip)))
                })
            })
        });
        if covers {
            return Some(format!("SPF includes {inc}, which lists this server"));
        }
    }
    None
}

/// Compares what a name has with the record it needs.
pub fn judge(r: &MailRecord, answers: &[Answer], server: &Server, lk: &Lookups) -> Verdict {
    let found: Vec<String> = answers
        .iter()
        .filter_map(|a| match a {
            Answer::Ip(ip) => Some(ip.to_string()),
            Answer::Mx(pref, h) => Some(format!("{pref} {}", norm(h))),
            Answer::Srv { port, target } => Some(format!("{port} {}", norm(target))),
            Answer::Name(n) => Some(norm(n)),
            Answer::Txt(t) => match r.purpose {
                "spf" => t.to_lowercase().starts_with("v=spf1").then(|| t.clone()),
                "dmarc" => t.to_lowercase().starts_with("v=dmarc1").then(|| t.clone()),
                _ => Some(t.clone()),
            },
        })
        .collect();
    if found.is_empty() {
        let detail = match r.purpose {
            "spf" => "No SPF record (TXT starting v=spf1)".to_string(),
            "dmarc" => "No DMARC record (TXT starting v=DMARC1)".to_string(),
            _ => format!("No {} record at {}", r.kind, r.name),
        };
        return Verdict {
            found,
            status: "missing",
            detail: Some(detail),
        };
    }
    let (ok, detail): (bool, Option<String>) = match r.purpose {
        "mx" => {
            let (ok, d) = mx_verdict(&r.name, answers, server, lk);
            (ok, Some(d))
        }
        "host" | "webmail" => {
            let ok = found.iter().all(|f| *f == r.value);
            let d =
                (!ok).then(|| format!("{} is {}, expected {}", r.name, found.join(", "), r.value));
            (ok, d)
        }
        "spf" if found.len() != 1 => (
            false,
            Some(format!(
                "{} SPF records found; a domain must have exactly one",
                found.len()
            )),
        ),
        "spf" => match spf_authorises(&r.name, &found[0], server, lk) {
            Some(why) => (true, Some(why)),
            None => (
                false,
                Some(
                    "SPF does not authorise this server (no mx, a, ip4/ip6 or include for it)"
                        .into(),
                ),
            ),
        },
        "dkim" => {
            // The current selector's key must be published; other keys at the name do not
            // matter, and an old selector is a different name that is never looked at.
            let want = squash(&r.value);
            let key = want.split("p=").nth(1).unwrap_or_default().to_string();
            let ok = found
                .iter()
                .any(|f| squash(f).contains(&format!("p={key}")));
            let d = (!ok)
                .then(|| "Published key differs from this server's current DKIM key".to_string());
            (ok, d)
        }
        "dmarc" => {
            let ok = found.len() == 1;
            let d = (!ok).then(|| {
                format!(
                    "{} DMARC records found; there must be exactly one",
                    found.len()
                )
            });
            (ok, d)
        }
        "client" => {
            let mut w = r.value.split_whitespace().skip(2);
            let (port, target) = (w.next().unwrap_or_default(), w.next().unwrap_or_default());
            let ok = found.iter().any(|f| *f == format!("{port} {target}"));
            let d = (!ok).then(|| format!("SRV differs: expected {port} {target}"));
            (ok, d)
        }
        _ => (false, None),
    };
    Verdict {
        found,
        status: if ok { "ok" } else { "mismatch" },
        detail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(purpose: &'static str, name: &str, value: &str) -> MailRecord {
        MailRecord {
            name: name.into(),
            kind: if purpose == "mx" { "MX" } else { "TXT" },
            value: value.into(),
            purpose,
            optional: false,
            missing: None,
        }
    }

    fn server() -> Server {
        Server {
            aliases: vec!["mail.example.net".into()],
            host: Some("srv.example.net".into()),
            ips: vec!["203.0.113.7".parse().unwrap()],
        }
    }

    fn mx(p: u16, h: &str) -> Answer {
        Answer::Mx(p, h.into())
    }

    fn txt(s: &str) -> Answer {
        Answer::Txt(s.into())
    }

    fn mx_rec() -> MailRecord {
        rec("mx", "a.test", "10 srv.example.net")
    }

    #[test]
    fn mx_alias_is_ok() {
        let v = judge(
            &mx_rec(),
            &[mx(10, "Mail.Example.net.")],
            &server(),
            &Lookups::default(),
        );
        assert_eq!(v.status, "ok");
    }

    #[test]
    fn mx_host_resolving_to_our_ip_is_ok() {
        let mut lk = Lookups::default();
        lk.addrs
            .insert("mx.other.test".into(), vec!["203.0.113.7".parse().unwrap()]);
        let v = judge(&mx_rec(), &[mx(10, "mx.other.test")], &server(), &lk);
        assert_eq!(v.status, "ok");
    }

    #[test]
    fn mx_elsewhere_differs_with_reason() {
        let mut lk = Lookups::default();
        lk.addrs
            .insert("mx.other.com".into(), vec!["198.51.100.1".parse().unwrap()]);
        let v = judge(&mx_rec(), &[mx(10, "mx.other.com")], &server(), &lk);
        assert_eq!(v.status, "mismatch");
        assert_eq!(
            v.detail.as_deref(),
            Some("MX points to mx.other.com (not this server)")
        );
    }

    #[test]
    fn mx_lowest_preference_decides() {
        let a = [mx(20, "mx.other.com"), mx(10, "mail.example.net")];
        let v = judge(&mx_rec(), &a, &server(), &Lookups::default());
        assert_eq!(v.status, "ok");
        assert!(v.detail.unwrap().contains("other MX: 20 mx.other.com"));
        let a = [mx(10, "mx.other.com"), mx(20, "mail.example.net")];
        let v = judge(&mx_rec(), &a, &server(), &Lookups::default());
        assert_eq!(v.status, "mismatch");
    }

    #[test]
    fn spf_forms() {
        let r = rec("spf", "a.test", "v=spf1 mx ip4:203.0.113.7 ~all");
        let s = server();
        let lk = Lookups::default();
        let one = |t: &str| judge(&r, &[txt(t)], &s, &lk).status;
        // Include of the server domain's _spf (alias mail.example.net -> example.net).
        assert_eq!(one("v=spf1 include:_spf.example.net ~all"), "ok");
        assert_eq!(one("v=spf1 include:_spf.example.net -all"), "ok");
        assert_eq!(one("v=spf1 ip4:203.0.113.0/24 ~all"), "ok");
        assert_eq!(one("v=spf1 include:_spf.google.com ~all"), "mismatch");
        assert_eq!(one("v=spf1 ip4:198.51.100.1 ~all"), "mismatch");
        // An include whose resolved record holds our address.
        let mut lk2 = Lookups::default();
        lk2.spf.insert(
            "spf.relay.test".into(),
            vec!["v=spf1 ip4:203.0.113.7 -all".into()],
        );
        let v = judge(&r, &[txt("v=spf1 include:spf.relay.test ~all")], &s, &lk2);
        assert_eq!(v.status, "ok");
        // `a` and `mx` that resolve to us.
        let mut lk3 = Lookups::default();
        lk3.addrs
            .insert("a.test".into(), vec!["203.0.113.7".parse().unwrap()]);
        assert_eq!(judge(&r, &[txt("v=spf1 a ~all")], &s, &lk3).status, "ok");
        let lk4 = Lookups {
            mx_targets: vec!["mail.example.net".into()],
            ..Lookups::default()
        };
        assert_eq!(judge(&r, &[txt("v=spf1 mx ~all")], &s, &lk4).status, "ok");
        assert_eq!(
            judge(&r, &[txt("v=spf1 mx ~all")], &s, &lk).status,
            "mismatch"
        );
        let two = [txt("v=spf1 mx ~all"), txt("v=spf1 a ~all")];
        assert_eq!(judge(&r, &two, &s, &lk4).status, "mismatch");
    }

    #[test]
    fn spf_include_names_are_bounded() {
        let inc = spf_includes("v=spf1 include:a.t include:b.t include:c.t include:d.t ~all");
        assert_eq!(inc, ["a.t", "b.t", "c.t"]);
    }

    #[test]
    fn extra_old_dkim_key_is_fine() {
        let r = rec("dkim", "m2._domainkey.a.test", "v=DKIM1; k=rsa; p=NEWKEY");
        let both = [
            txt("v=DKIM1; k=rsa; p=OLDKEY"),
            txt("v=DKIM1; k=rsa; p=NEWKEY"),
        ];
        let v = judge(&r, &both, &server(), &Lookups::default());
        assert_eq!(v.status, "ok");
        let old = [txt("v=DKIM1; k=rsa; p=OLDKEY")];
        let v = judge(&r, &old, &server(), &Lookups::default());
        assert_eq!(v.status, "mismatch");
        assert!(v.detail.is_some());
    }
}
