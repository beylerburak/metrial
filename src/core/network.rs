//! Who this server is on the network: the public addresses DNS records point to and the mail
//! host name MX/SRV records and mail clients use.
//!
//! Public IPv4/IPv6: the panel setting (`public_ipv4`/`public_ipv6`), else the environment
//! (`METRIAL_PUBLIC_IPV4/6`) when it is a public address, else the first public address of an
//! interface. Nothing is probed over the network: a server behind NAT only knows private
//! addresses, and then the admin sets the public one (Tools & Settings > General).
//!
//! Mail host name: the setting `mail_hostname`, else `METRIAL_MAIL_HOSTNAME`, else the system
//! host name; only a fully qualified name counts (`server1` or `localhost.localdomain` never end up
//! in an MX record).

use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    time::Duration,
};

use serde::Serialize;

use super::{Core, CoreResult, settings};
use crate::hosting::net::{InterfaceAddress, Scope, scope};

/// Where an effective value comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Setting,
    Env,
    Interface,
    System,
    Unset,
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicAddresses {
    pub ipv4: Option<Ipv4Addr>,
    pub ipv6: Option<Ipv6Addr>,
    pub ipv4_source: Source,
    pub ipv6_source: Source,
}

impl PublicAddresses {
    pub fn known(&self) -> bool {
        self.ipv4.is_some() || self.ipv6.is_some()
    }
}

/// An address the admin can reach the server on, for the hosts-file test.
#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize)]
pub struct ReachableAddress {
    pub address: String,
    /// `public`, `tailscale` or `private`.
    pub scope: String,
    pub interface: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MailHostname {
    /// The effective, fully qualified name; `None` when none is known.
    pub value: Option<String>,
    pub source: Source,
    /// A configured name that is not usable (short or `localhost*`), shown with the warning.
    pub rejected: Option<String>,
    /// What the name resolves to now (empty: it does not resolve).
    pub resolves_to: Vec<String>,
    /// Whether one of the resolved addresses is this server's.
    pub points_here: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct NetworkView {
    pub public: PublicAddresses,
    pub interfaces: Vec<InterfaceAddress>,
    /// Only private (LAN/Tailscale) addresses are known: DNS suggestions need the public one.
    pub only_private: bool,
    pub mail_hostname: MailHostname,
}

/// A fully qualified host name usable as a mail host: lowercase, at least two labels, not
/// `localhost`/`*.localdomain`/`*.local`.
pub fn valid_mail_hostname(h: &str) -> bool {
    crate::hosting::valid_domain(h)
        && !h.starts_with("localhost")
        && !h.ends_with(".localdomain")
        && !h.ends_with(".local")
        && !h.ends_with(".localhost")
        && h.rsplit('.')
            .next()
            .is_some_and(|tld| tld.len() >= 2 && !tld.chars().all(|c| c.is_ascii_digit()))
}

pub fn normalize_hostname(h: &str) -> String {
    h.trim().trim_end_matches('.').to_lowercase()
}

/// The interface addresses (through the helper: reading them needs netlink). Empty when the
/// helper cannot be asked.
pub async fn interfaces(core: &Core) -> Vec<InterfaceAddress> {
    let host = core.host();
    tokio::task::spawn_blocking(move || host.addresses().unwrap_or_default())
        .await
        .unwrap_or_default()
}

fn env_ip<T: std::str::FromStr + Into<IpAddr> + Copy>(key: &str) -> Option<T> {
    std::env::var(key)
        .ok()
        .and_then(|v| v.trim().parse::<T>().ok())
        .filter(|ip| scope((*ip).into()) == Scope::Public)
}

fn pick<T>(set: Option<T>, env: Option<T>, iface: Option<T>) -> (Option<T>, Source) {
    match (set, env, iface) {
        (Some(v), _, _) => (Some(v), Source::Setting),
        (None, Some(v), _) => (Some(v), Source::Env),
        (None, None, Some(v)) => (Some(v), Source::Interface),
        _ => (None, Source::Unset),
    }
}

/// Pure choice of the public addresses (tested).
fn choose(
    set4: Option<Ipv4Addr>,
    set6: Option<Ipv6Addr>,
    env4: Option<Ipv4Addr>,
    env6: Option<Ipv6Addr>,
    ifaces: &[InterfaceAddress],
) -> PublicAddresses {
    let iface4 = ifaces.iter().find_map(|a| match a.address {
        IpAddr::V4(v) if a.scope == Scope::Public => Some(v),
        _ => None,
    });
    let iface6 = ifaces.iter().find_map(|a| match a.address {
        IpAddr::V6(v) if a.scope == Scope::Public => Some(v),
        _ => None,
    });
    let (ipv4, ipv4_source) = pick(set4, env4, iface4);
    let (ipv6, ipv6_source) = pick(set6, env6, iface6);
    PublicAddresses {
        ipv4,
        ipv6,
        ipv4_source,
        ipv6_source,
    }
}

async fn public_with(core: &Core, ifaces: &[InterfaceAddress]) -> PublicAddresses {
    public_from(
        settings::stored_value(core, "public_ipv4").await,
        settings::stored_value(core, "public_ipv6").await,
        ifaces,
    )
}

/// The public addresses from the saved settings (raw), the environment and the interfaces.
pub fn public_from(
    set4: Option<String>,
    set6: Option<String>,
    ifaces: &[InterfaceAddress],
) -> PublicAddresses {
    let set4 = set4.and_then(|v| v.parse().ok());
    let set6 = set6.and_then(|v| v.parse().ok());
    choose(
        set4,
        set6,
        env_ip("METRIAL_PUBLIC_IPV4"),
        env_ip("METRIAL_PUBLIC_IPV6"),
        ifaces,
    )
}

/// The addresses DNS records point to. Asks the helper for the interfaces only when neither
/// the setting nor the environment names one.
pub async fn public_addresses(core: &Core) -> PublicAddresses {
    let quick = public_with(core, &[]).await;
    if quick.ipv4.is_some() && quick.ipv6.is_some() {
        return quick;
    }
    public_with(core, &interfaces(core).await).await
}

/// Addresses that prove a DNS name points here, including any additional public interfaces.
pub(crate) async fn ownership_addresses(core: &Core) -> Vec<IpAddr> {
    let ifaces = interfaces(core).await;
    let public = public_with(core, &ifaces).await;
    ifaces
        .into_iter()
        .filter(|a| a.scope == Scope::Public)
        .map(|a| a.address)
        .chain(public.ipv4.map(IpAddr::V4))
        .chain(public.ipv6.map(IpAddr::V6))
        .collect()
}

/// Where the admin can reach the server before the DNS moves: the public address when known,
/// else every Tailscale and private address (Tailscale first: reachable from the admin's own
/// machines wherever they are).
pub fn reachable(public: &PublicAddresses, ifaces: &[InterfaceAddress]) -> Vec<ReachableAddress> {
    if let Some(v4) = public.ipv4 {
        return vec![ReachableAddress {
            address: v4.to_string(),
            scope: "public".into(),
            interface: None,
        }];
    }
    if let Some(v6) = public.ipv6 {
        return vec![ReachableAddress {
            address: v6.to_string(),
            scope: "public".into(),
            interface: None,
        }];
    }
    let mut out: Vec<(u8, ReachableAddress)> = ifaces
        .iter()
        .filter(|a| !virtual_bridge(&a.interface))
        .filter_map(|a| {
            let (rank, name) = match a.scope {
                Scope::Tailscale => (0, "tailscale"),
                Scope::Private => (1, "private"),
                _ => return None,
            };
            Some((
                rank + if a.address.is_ipv6() { 2 } else { 0 },
                ReachableAddress {
                    address: a.address.to_string(),
                    scope: name.into(),
                    interface: Some(a.interface.clone()),
                },
            ))
        })
        .collect();
    out.sort_by_key(|(r, _)| *r);
    out.into_iter().map(|(_, a)| a).collect()
}

/// Container and VM bridges: their addresses are only reachable from this host.
fn virtual_bridge(name: &str) -> bool {
    [
        "docker", "br-", "veth", "virbr", "lxc", "cni", "flannel", "podman",
    ]
    .iter()
    .any(|p| name.starts_with(p))
}

fn choose_mail(
    setting: Option<String>,
    env: Option<String>,
    system: Option<String>,
) -> (Option<String>, Source, Option<String>) {
    let mut rejected = None;
    for (v, src) in [
        (setting, Source::Setting),
        (env, Source::Env),
        (system, Source::System),
    ] {
        let Some(v) = v.map(|v| normalize_hostname(&v)).filter(|v| !v.is_empty()) else {
            continue;
        };
        if valid_mail_hostname(&v) {
            return (Some(v), src, rejected);
        }
        rejected.get_or_insert(v);
    }
    (None, Source::Unset, rejected)
}

pub(crate) fn system_hostname() -> Option<String> {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .ok()
        .map(|h| h.trim().to_string())
}

/// The effective mail host name and, when unusable, the configured value that was refused.
pub async fn mail_hostname_choice(core: &Core) -> (Option<String>, Source, Option<String>) {
    choose_mail(
        settings::stored_value(core, "mail_hostname").await,
        std::env::var("METRIAL_MAIL_HOSTNAME").ok(),
        system_hostname(),
    )
}

/// The server's mail host name, `None` when no fully qualified one is configured.
pub async fn mail_hostname(core: &Core) -> Option<String> {
    mail_hostname_choice(core).await.0
}

async fn resolve(name: &str) -> Vec<IpAddr> {
    let query = tokio::net::lookup_host((name.to_string(), 25));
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

/// Addresses, the mail host name and whether it resolves here (Tools & Settings).
pub async fn view(core: &Core) -> CoreResult<NetworkView> {
    view_with(core, true).await
}

/// [`view`] without resolving the mail host name (`resolves_to` empty): for callers that run
/// their own DNS checks concurrently (the setup wizard).
pub async fn view_unresolved(core: &Core) -> CoreResult<NetworkView> {
    view_with(core, false).await
}

async fn view_with(core: &Core, resolve_mail: bool) -> CoreResult<NetworkView> {
    let interfaces = interfaces(core).await;
    let public = public_with(core, &interfaces).await;
    let only_private = !public.known();
    let (value, source, rejected) = mail_hostname_choice(core).await;
    let resolved = match &value {
        Some(v) if resolve_mail => resolve(v).await,
        _ => Vec::new(),
    };
    let mine: Vec<IpAddr> = interfaces
        .iter()
        .map(|a| a.address)
        .chain(public.ipv4.map(IpAddr::V4))
        .chain(public.ipv6.map(IpAddr::V6))
        .collect();
    Ok(NetworkView {
        mail_hostname: MailHostname {
            points_here: resolved.iter().any(|ip| mine.contains(ip)),
            resolves_to: resolved.iter().map(IpAddr::to_string).collect(),
            value,
            source,
            rejected,
        },
        public,
        interfaces: interfaces
            .into_iter()
            .filter(|a| !matches!(a.scope, Scope::Loopback | Scope::LinkLocal))
            .collect(),
        only_private,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iface(name: &str, ip: &str) -> InterfaceAddress {
        let address: IpAddr = ip.parse().unwrap();
        InterfaceAddress {
            interface: name.into(),
            address,
            scope: scope(address),
        }
    }

    fn private_server() -> Vec<InterfaceAddress> {
        vec![
            iface("lo", "127.0.0.1"),
            iface("eth0", "10.0.0.7"),
            iface("eth0", "fe80::1"),
            iface("tailscale0", "100.64.0.10"),
            iface("tailscale0", "fd7a:115c:a1e0::10"),
            iface("docker0", "172.17.0.1"),
        ]
    }

    #[test]
    fn private_only_server_has_no_public_address() {
        let p = choose(None, None, None, None, &private_server());
        assert!(!p.known());
        let r = reachable(&p, &private_server());
        let got: Vec<(&str, &str)> = r
            .iter()
            .map(|a| (a.address.as_str(), a.scope.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("100.64.0.10", "tailscale"),
                ("10.0.0.7", "private"),
                ("fd7a:115c:a1e0::10", "tailscale"),
            ]
        );
    }

    #[test]
    fn setting_wins_then_env_then_interface() {
        let mut ifs = private_server();
        ifs.push(iface("eth1", "185.1.2.3"));
        let p = choose(None, None, None, None, &ifs);
        assert_eq!(p.ipv4, Some("185.1.2.3".parse().unwrap()));
        assert_eq!(p.ipv4_source, Source::Interface);
        let p = choose(None, None, Some("185.9.9.9".parse().unwrap()), None, &ifs);
        assert_eq!(p.ipv4_source, Source::Env);
        let p = choose(Some("85.1.1.1".parse().unwrap()), None, None, None, &ifs);
        assert_eq!(p.ipv4_source, Source::Setting);
        let r = reachable(&p, &ifs);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].address, "85.1.1.1");
        assert_eq!(r[0].scope, "public");
    }

    #[test]
    fn private_env_is_not_a_public_address() {
        // SAFETY: the variable is only read by this test.
        unsafe { std::env::set_var("METRIAL_TEST_NET_IPV4", "10.0.0.7") };
        assert_eq!(env_ip::<Ipv4Addr>("METRIAL_TEST_NET_IPV4"), None);
        unsafe { std::env::set_var("METRIAL_TEST_NET_IPV4", "185.1.2.3") };
        assert!(env_ip::<Ipv4Addr>("METRIAL_TEST_NET_IPV4").is_some());
    }

    #[test]
    fn mail_hostnames() {
        assert!(valid_mail_hostname("server1.example.com"));
        assert!(valid_mail_hostname("server1.tailnet-example.ts.net"));
        for bad in [
            "server1",
            "localhost",
            "localhost.localdomain",
            "srv.localdomain",
            "box.local",
            "10.0.0.7",
            "a..b",
            "-a.com",
        ] {
            assert!(!valid_mail_hostname(bad), "{bad}");
        }
        assert_eq!(
            choose_mail(None, Some("server1".into()), Some("server1".into())),
            (None, Source::Unset, Some("server1".into()))
        );
        assert_eq!(
            choose_mail(
                Some("Mail.Example.COM.".into()),
                Some("server1".into()),
                None
            ),
            (Some("mail.example.com".into()), Source::Setting, None)
        );
        assert_eq!(
            choose_mail(None, Some("server1".into()), Some("srv.example.net".into())),
            (
                Some("srv.example.net".into()),
                Source::System,
                Some("server1".into())
            )
        );
    }
}
