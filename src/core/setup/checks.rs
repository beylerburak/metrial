//! The decision logic of the setup checks, free of I/O so it is tested on its own: is the public
//! address really public, does a name point here, does the reverse DNS of the server's address
//! name the mail host.

use std::net::IpAddr;

use serde::Serialize;

use crate::core::network::{PublicAddresses, normalize_hostname};
use crate::hosting::net::{Scope, scope};

/// What the server's public address is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AddressState {
    /// A public address is known (saved, from the environment or on an interface).
    Public,
    /// The saved address is private: the server is behind NAT and the admin said so.
    Private,
    /// No address is known: only private interfaces and nothing saved.
    Unknown,
}

pub fn address_state(public: &PublicAddresses) -> AddressState {
    let ips: Vec<IpAddr> = public
        .ipv4
        .map(IpAddr::V4)
        .into_iter()
        .chain(public.ipv6.map(IpAddr::V6))
        .collect();
    if ips.iter().any(|ip| scope(*ip) == Scope::Public) {
        AddressState::Public
    } else if ips.is_empty() {
        AddressState::Unknown
    } else {
        AddressState::Private
    }
}

/// Whether a host name points at this server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DnsState {
    /// One of its addresses is the server's public address or one of its interface addresses.
    PointsHere,
    /// It resolves, but only to other addresses.
    Elsewhere,
    /// It does not resolve.
    Missing,
    /// It resolves, but the server's public address is not known, so it cannot be compared.
    Unknown,
}

/// `resolved`: what the name resolves to; `mine`: the interface addresses.
pub fn dns_state(resolved: &[IpAddr], public: &PublicAddresses, mine: &[IpAddr]) -> DnsState {
    if resolved.is_empty() {
        return DnsState::Missing;
    }
    let publics: Vec<IpAddr> = public
        .ipv4
        .map(IpAddr::V4)
        .into_iter()
        .chain(public.ipv6.map(IpAddr::V6))
        .collect();
    if resolved
        .iter()
        .any(|ip| publics.contains(ip) || mine.contains(ip))
    {
        DnsState::PointsHere
    } else if publics.is_empty() {
        DnsState::Unknown
    } else {
        DnsState::Elsewhere
    }
}

/// Reverse DNS (PTR) of the server's public address compared with the mail host name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PtrState {
    /// The PTR names the mail host.
    Match,
    /// There is a PTR, for another name (often the provider's default like `ip-1-2-3-4.example.net`).
    Mismatch,
    /// The address has no PTR record.
    Missing,
    /// The address is private: its PTR is set where the public address lives (the router, the
    /// provider), not visible from here.
    PrivateIp,
    /// No public address to look up.
    NoAddress,
    /// No mail host name yet.
    NoName,
}

pub fn ptr_state(ip: Option<IpAddr>, name: Option<&str>, ptr_names: &[String]) -> PtrState {
    let Some(ip) = ip else {
        return PtrState::NoAddress;
    };
    let Some(name) = name else {
        return PtrState::NoName;
    };
    if scope(ip) != Scope::Public {
        return PtrState::PrivateIp;
    }
    if ptr_names.is_empty() {
        return PtrState::Missing;
    }
    let want = normalize_hostname(name);
    if ptr_names.iter().any(|p| normalize_hostname(p) == want) {
        PtrState::Match
    } else {
        PtrState::Mismatch
    }
}

/// A greeting from an SMTP server: `220 ...` on the first line.
pub fn smtp_greeting_ok(banner: &str) -> bool {
    banner.lines().next().is_some_and(|l| l.starts_with("220"))
}

/// The address an IP echo service answered (a bare address, optional whitespace), when it is
/// of the family asked for.
pub fn parse_echo(body: &str, v6: bool) -> Option<IpAddr> {
    let ip: IpAddr = body.trim().parse().ok()?;
    (ip.is_ipv6() == v6).then_some(ip)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::network::Source;

    fn public(v4: Option<&str>, v6: Option<&str>) -> PublicAddresses {
        PublicAddresses {
            ipv4: v4.map(|s| s.parse().unwrap()),
            ipv6: v6.map(|s| s.parse().unwrap()),
            ipv4_source: Source::Setting,
            ipv6_source: Source::Unset,
        }
    }

    fn ips(list: &[&str]) -> Vec<IpAddr> {
        list.iter().map(|s| s.parse().unwrap()).collect()
    }

    #[test]
    fn addresses() {
        assert_eq!(
            address_state(&public(Some("5.6.7.8"), None)),
            AddressState::Public
        );
        assert_eq!(
            address_state(&public(Some("10.0.0.7"), None)),
            AddressState::Private
        );
        assert_eq!(
            address_state(&public(Some("10.0.0.7"), Some("2a01:4f8::1"))),
            AddressState::Public
        );
        assert_eq!(address_state(&public(None, None)), AddressState::Unknown);
    }

    #[test]
    fn dns() {
        let p = public(Some("5.6.7.8"), None);
        let mine = ips(&["10.0.0.7", "100.64.0.10"]);
        assert_eq!(dns_state(&[], &p, &mine), DnsState::Missing);
        assert_eq!(
            dns_state(&ips(&["5.6.7.8"]), &p, &mine),
            DnsState::PointsHere
        );
        assert_eq!(
            dns_state(&ips(&["1.2.3.4", "5.6.7.8"]), &p, &mine),
            DnsState::PointsHere
        );
        assert_eq!(
            dns_state(&ips(&["1.2.3.4"]), &p, &mine),
            DnsState::Elsewhere
        );
        // Split DNS / tailnet name resolving to an interface address.
        assert_eq!(
            dns_state(&ips(&["100.64.0.10"]), &p, &mine),
            DnsState::PointsHere
        );
        let none = public(None, None);
        assert_eq!(
            dns_state(&ips(&["1.2.3.4"]), &none, &mine),
            DnsState::Unknown
        );
    }

    #[test]
    fn ptr() {
        let ip: Option<IpAddr> = Some("5.6.7.8".parse().unwrap());
        let name = Some("metrial.example.net");
        assert_eq!(
            ptr_state(ip, name, &["metrial.example.net".into()]),
            PtrState::Match
        );
        assert_eq!(
            ptr_state(ip, name, &["Metrial.Example.Net.".into()]),
            PtrState::Match
        );
        assert_eq!(
            ptr_state(ip, name, &["ip8.ip-5-6-7.eu".into()]),
            PtrState::Mismatch
        );
        assert_eq!(ptr_state(ip, name, &[]), PtrState::Missing);
        assert_eq!(ptr_state(None, name, &[]), PtrState::NoAddress);
        assert_eq!(ptr_state(ip, None, &[]), PtrState::NoName);
        assert_eq!(
            ptr_state(Some("10.0.0.7".parse().unwrap()), name, &[]),
            PtrState::PrivateIp
        );
    }

    #[test]
    fn greetings_and_echo() {
        assert!(smtp_greeting_ok("220 mx.google.com ESMTP\r\n"));
        assert!(!smtp_greeting_ok("554 no\r\n"));
        assert!(!smtp_greeting_ok(""));
        assert_eq!(parse_echo(" 5.6.7.8\n", false), "5.6.7.8".parse().ok());
        assert_eq!(parse_echo("5.6.7.8", true), None);
        assert_eq!(parse_echo("2a01:4f8::1", true), "2a01:4f8::1".parse().ok());
        assert_eq!(parse_echo("<html>", false), None);
    }
}
