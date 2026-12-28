//! DNS records a domain needs and a live check of what it resolves to.
//!
//! The server's public addresses come from [`crate::core::network::public_addresses`] (panel
//! setting, environment, public interface address).
//! Resolution uses the system resolver (getaddrinfo), so no DNS library is needed.

use std::{
    collections::BTreeSet,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    time::Duration,
};

use serde::Serialize;

use super::get;
use crate::core::{
    Core, CoreResult, cloudflare,
    network::{self, PublicAddresses},
};
use crate::hosting::cloudflare::Ranges;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DnsRecord {
    /// Full host name, e.g. `www.example.com`.
    pub name: String,
    /// `A` or `AAAA`.
    #[serde(rename = "type")]
    pub kind: &'static str,
    /// The server address the record must point to.
    pub value: String,
}

#[derive(Debug, Serialize)]
pub struct RecordCheck {
    #[serde(flatten)]
    pub record: DnsRecord,
    /// Addresses of this family the name resolves to now.
    pub found: Vec<String>,
    /// `ok`, `mismatch` (resolves elsewhere or also elsewhere), `missing`, or `cloudflare`
    /// (resolves only to Cloudflare: proxied, the origin is hidden).
    pub status: &'static str,
}

#[derive(Debug, Serialize)]
pub struct NameLookup {
    pub name: String,
    pub addresses: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct DnsCheck {
    pub domain: String,
    /// `ok`, `partial`, `mismatch`, `missing`, `cloudflare` (every name resolves only to
    /// Cloudflare), or `unconfigured` when the panel does not know its public address (then
    /// only `lookups` are shown).
    pub status: &'static str,
    /// Every name resolves, and only to Cloudflare addresses.
    pub behind_cloudflare: bool,
    pub records: Vec<RecordCheck>,
    pub lookups: Vec<NameLookup>,
}

/// What the customer must set at their DNS provider (empty while the panel knows no public
/// address).
pub fn required_records(name: &str, www: bool, addrs: &PublicAddresses) -> Vec<DnsRecord> {
    records(name, www, addrs.ipv4, addrs.ipv6)
}

fn records(name: &str, www: bool, v4: Option<Ipv4Addr>, v6: Option<Ipv6Addr>) -> Vec<DnsRecord> {
    let mut names = vec![name.to_string()];
    if www {
        names.push(format!("www.{name}"));
    }
    let mut out = Vec::new();
    for n in names {
        if let Some(ip) = v4 {
            out.push(DnsRecord {
                name: n.clone(),
                kind: "A",
                value: ip.to_string(),
            });
        }
        if let Some(ip) = v6 {
            out.push(DnsRecord {
                name: n.clone(),
                kind: "AAAA",
                value: ip.to_string(),
            });
        }
    }
    out
}

async fn lookup(name: &str) -> BTreeSet<IpAddr> {
    let query = tokio::net::lookup_host((name.to_string(), 80));
    match tokio::time::timeout(Duration::from_secs(5), query).await {
        Ok(Ok(addrs)) => addrs.map(|a| a.ip()).collect(),
        _ => BTreeSet::new(),
    }
}

/// The name has at least one A/AAAA record now (system resolver, 5 s timeout).
pub(super) async fn resolves(name: &str) -> bool {
    !lookup(name).await.is_empty()
}

fn record_status(expected: &str, found: &[String], cf: &Ranges) -> &'static str {
    let cloudflare = |f: &String| f.parse().is_ok_and(|ip| cf.contains(ip));
    if found.is_empty() {
        "missing"
    } else if found.iter().all(|f| f == expected) {
        "ok"
    } else if found.iter().all(cloudflare) {
        "cloudflare"
    } else {
        "mismatch"
    }
}

/// Every looked-up name resolved, and only to Cloudflare addresses.
pub(super) fn behind_cloudflare<'a>(
    mut lookups: impl Iterator<Item = &'a BTreeSet<IpAddr>>,
    cf: &Ranges,
) -> bool {
    lookups.all(|a| !a.is_empty() && a.iter().all(|ip| cf.contains(*ip)))
}

fn overall(records: &[RecordCheck], behind_cloudflare: bool) -> &'static str {
    if behind_cloudflare {
        return "cloudflare";
    }
    let count = |s: &str| records.iter().filter(|r| r.status == s).count();
    // Some names through Cloudflare, the others straight here (a proxied apex with a direct
    // `www.`): every name reaches this server.
    if count("cloudflare") > 0 && count("mismatch") == 0 && count("missing") == 0 {
        return "cloudflare";
    }
    // A name on Cloudflare reaches this server through it.
    let reach = count("ok") + count("cloudflare");
    match (reach, count("mismatch"), count("missing")) {
        (_, 0, 0) => "ok",
        (_, m, _) if m > 0 => "mismatch",
        (0, 0, _) => "missing",
        _ => "partial",
    }
}

/// Resolves the domain (and `www.`) now and compares with the server's addresses.
pub async fn check_dns(core: &Core, id: i64) -> CoreResult<DnsCheck> {
    let d = get(core, id).await?.domain;
    if d.is_private() {
        return Ok(DnsCheck {
            domain: d.name,
            status: "unconfigured",
            behind_cloudflare: false,
            records: Vec::new(),
            lookups: Vec::new(),
        });
    }
    let mut names = vec![d.name.clone()];
    if d.www {
        names.push(format!("www.{}", d.name));
    }
    names.extend(d.hosts.iter().cloned());
    let mut lookups = Vec::new();
    for n in &names {
        let addresses = lookup(n).await;
        lookups.push((n.clone(), addresses));
    }
    // A private domain must point at the Tailscale address, and Cloudflare cannot stand in.
    let (addrs, cf) = if d.tailnet_only {
        let none = Ranges {
            v4: Vec::new(),
            v6: Vec::new(),
        };
        (super::tailnet::dns_addresses(core).await, none)
    } else {
        (
            network::public_addresses(core).await,
            cloudflare::ranges(core).await,
        )
    };
    let behind = behind_cloudflare(lookups.iter().map(|(_, a)| a), &cf);
    if behind != d.behind_cloudflare {
        // Cached for the domain list and the certificate jobs.
        sqlx::query("UPDATE domains SET behind_cloudflare = $2 WHERE id = $1")
            .bind(id)
            .bind(behind)
            .execute(&core.db)
            .await?;
    }
    let mut required = required_records(&d.name, d.www, &addrs);
    for h in &d.hosts {
        required.extend(required_records(h, false, &addrs));
    }
    let records: Vec<RecordCheck> = required
        .into_iter()
        .map(|record| {
            let found: Vec<String> = lookups
                .iter()
                .filter(|(n, _)| *n == record.name)
                .flat_map(|(_, a)| a.iter())
                .filter(|ip| ip.is_ipv4() == (record.kind == "A"))
                .map(IpAddr::to_string)
                .collect();
            RecordCheck {
                status: record_status(&record.value, &found, &cf),
                found,
                record,
            }
        })
        .collect();
    let status = if records.is_empty() && !behind {
        "unconfigured"
    } else {
        overall(&records, behind)
    };
    // Stored for the "is it OK?" views, which never look anything up themselves.
    sqlx::query("UPDATE domains SET dns_state = $2, dns_checked_at = now() WHERE id = $1")
        .bind(id)
        .bind(status)
        .execute(&core.db)
        .await?;
    Ok(DnsCheck {
        domain: d.name,
        status,
        behind_cloudflare: behind,
        records,
        lookups: lookups
            .into_iter()
            .map(|(name, a)| NameLookup {
                name,
                addresses: a.iter().map(IpAddr::to_string).collect(),
            })
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_per_family_and_www() {
        let v4 = Some(Ipv4Addr::new(203, 0, 113, 7));
        let v6 = Some("2001:db8::7".parse().unwrap());
        let r = records("a.test", true, v4, v6);
        assert_eq!(r.len(), 4);
        assert_eq!(r[1].kind, "AAAA");
        assert_eq!(r[2].name, "www.a.test");
        assert!(records("a.test", false, None, None).is_empty());
        assert_eq!(records("a.test", false, v4, None).len(), 1);
    }

    #[test]
    fn statuses() {
        let ip = "203.0.113.7";
        let cf = Ranges::shipped();
        assert_eq!(record_status(ip, &[], &cf), "missing");
        assert_eq!(record_status(ip, &[ip.into()], &cf), "ok");
        assert_eq!(
            record_status(ip, &[ip.into(), "198.51.100.1".into()], &cf),
            "mismatch"
        );
        assert_eq!(
            record_status(ip, &["104.21.5.6".into(), "172.67.1.2".into()], &cf),
            "cloudflare"
        );
        assert_eq!(
            record_status(ip, &["104.21.5.6".into(), "198.51.100.1".into()], &cf),
            "mismatch"
        );
        let rc = |status| RecordCheck {
            record: DnsRecord {
                name: "a.test".into(),
                kind: "A",
                value: ip.into(),
            },
            found: vec![],
            status,
        };
        assert_eq!(overall(&[rc("ok"), rc("ok")], false), "ok");
        assert_eq!(overall(&[rc("ok"), rc("missing")], false), "partial");
        assert_eq!(overall(&[rc("missing")], false), "missing");
        assert_eq!(overall(&[rc("ok"), rc("mismatch")], false), "mismatch");
        assert_eq!(overall(&[rc("cloudflare")], true), "cloudflare");
        assert_eq!(overall(&[rc("cloudflare"), rc("ok")], false), "cloudflare");
        assert_eq!(
            overall(&[rc("cloudflare"), rc("mismatch")], false),
            "mismatch"
        );
        assert_eq!(
            overall(&[rc("cloudflare"), rc("missing")], false),
            "partial"
        );
    }

    #[test]
    fn cloudflare_detection_needs_every_name_on_cloudflare() {
        let cf = Ranges::shipped();
        let set = |a: &[&str]| {
            a.iter()
                .map(|s| s.parse().unwrap())
                .collect::<BTreeSet<IpAddr>>()
        };
        let proxied = set(&["104.21.5.6", "2606:4700:3030::6815:506"]);
        assert!(behind_cloudflare([&proxied, &proxied].into_iter(), &cf));
        let direct = set(&["203.0.113.7"]);
        assert!(!behind_cloudflare([&proxied, &direct].into_iter(), &cf));
        assert!(!behind_cloudflare([&proxied, &set(&[])].into_iter(), &cf));
        assert!(!behind_cloudflare(
            [&set(&["104.21.5.6", "203.0.113.7"])].into_iter(),
            &cf
        ));
    }
}
