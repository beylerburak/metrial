//! The server's own network addresses, read from the interfaces (`getifaddrs`): no outbound
//! probe. Each address is classified so the panel can tell a public address (what DNS records
//! need) from a LAN, Tailscale or link-local one.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use serde::{Deserialize, Serialize};

/// What kind of address an interface has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// Reachable from the internet (as far as the address tells).
    Public,
    /// RFC 1918 / unique local (`fc00::/7`): only on the local network.
    Private,
    /// Tailscale (`100.64.0.0/10` CGNAT, `fd7a:115c:a1e0::/48`): only on the tailnet.
    Tailscale,
    Loopback,
    LinkLocal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterfaceAddress {
    pub interface: String,
    pub address: IpAddr,
    pub scope: Scope,
}

pub fn scope(ip: IpAddr) -> Scope {
    match ip {
        IpAddr::V4(v4) => scope_v4(v4),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => scope_v4(v4),
            None => scope_v6(v6),
        },
    }
}

/// True only for an address that is routable on the public internet: the one test every
/// outbound request to a user-supplied host (uptime probes, customer S3 endpoints) must pass
/// for each resolved address. Everything `scope` does not call `Public` is refused (loopback,
/// RFC 1918, link-local, CGNAT, ULA, multicast, unspecified, reserved, v4-mapped variants), plus
/// Teredo (`2001::/32`) and 6to4 (`2002::/16`) addresses whose embedded IPv4 is not public.
pub fn is_public(ip: IpAddr) -> bool {
    if scope(ip) != Scope::Public {
        return false;
    }
    match ip {
        IpAddr::V4(_) => true,
        IpAddr::V6(v6) => {
            let s = v6.segments();
            if s[0] == 0x2001 && s[1] == 0 {
                return false;
            }
            if s[0] == 0x2002 {
                return is_public(IpAddr::V4(Ipv4Addr::new(
                    (s[1] >> 8) as u8,
                    s[1] as u8,
                    (s[2] >> 8) as u8,
                    s[2] as u8,
                )));
            }
            true
        }
    }
}

fn scope_v4(ip: Ipv4Addr) -> Scope {
    let o = ip.octets();
    if ip.is_loopback() || ip.is_unspecified() {
        Scope::Loopback
    } else if ip.is_link_local() {
        Scope::LinkLocal
    } else if o[0] == 100 && (o[1] & 0xc0) == 64 {
        Scope::Tailscale
    } else if ip.is_private()
        || ip.is_documentation()
        || ip.is_broadcast()
        || ip.is_multicast()
        || o[0] == 0
        || o[0] >= 240
        || (o[0] == 198 && (o[1] & 0xfe) == 18)
        || (o[0] == 192 && o[1] == 0 && o[2] == 0)
    {
        Scope::Private
    } else {
        Scope::Public
    }
}

fn scope_v6(ip: Ipv6Addr) -> Scope {
    let s = ip.segments();
    if ip.is_loopback() || ip.is_unspecified() {
        Scope::Loopback
    } else if (s[0] & 0xffc0) == 0xfe80 {
        Scope::LinkLocal
    } else if s[0] == 0xfd7a && s[1] == 0x115c && s[2] == 0xa1e0 {
        Scope::Tailscale
    } else if (s[0] & 0xfe00) == 0xfc00 || ip.is_multicast() || s[0] == 0x2001 && s[1] == 0x0db8 {
        Scope::Private
    } else if (s[0] & 0xe000) == 0x2000 {
        Scope::Public
    } else {
        Scope::Private
    }
}

/// Every address of every interface that is up, in interface order. Empty when the
/// interfaces cannot be read.
pub fn interface_addresses() -> Vec<InterfaceAddress> {
    let mut out: Vec<InterfaceAddress> = Vec::new();
    let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs fills `head` with a list we free with freeifaddrs below; every node
    // and its fields are valid until then and only read here.
    unsafe {
        if libc::getifaddrs(&mut head) != 0 {
            return out;
        }
        let mut cur = head;
        while !cur.is_null() {
            let ifa = &*cur;
            cur = ifa.ifa_next;
            let up = ifa.ifa_flags & (libc::IFF_UP as libc::c_uint) != 0;
            if !up || ifa.ifa_addr.is_null() || ifa.ifa_name.is_null() {
                continue;
            }
            let address = match i32::from((*ifa.ifa_addr).sa_family) {
                libc::AF_INET => {
                    let sin = &*(ifa.ifa_addr as *const libc::sockaddr_in);
                    IpAddr::V4(Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr)))
                }
                libc::AF_INET6 => {
                    let sin6 = &*(ifa.ifa_addr as *const libc::sockaddr_in6);
                    IpAddr::V6(Ipv6Addr::from(sin6.sin6_addr.s6_addr))
                }
                _ => continue,
            };
            let interface = std::ffi::CStr::from_ptr(ifa.ifa_name)
                .to_string_lossy()
                .chars()
                .take(32)
                .collect();
            if !out.iter().any(|a| a.address == address) {
                out.push(InterfaceAddress {
                    interface,
                    scope: scope(address),
                    address,
                });
            }
        }
        libc::freeifaddrs(head);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(ip: &str) -> Scope {
        scope(ip.parse().unwrap())
    }

    #[test]
    fn scopes() {
        assert_eq!(s("10.0.0.7"), Scope::Private);
        assert_eq!(s("192.168.1.2"), Scope::Private);
        assert_eq!(s("172.20.0.1"), Scope::Private);
        assert_eq!(s("100.64.0.10"), Scope::Tailscale);
        assert_eq!(s("100.128.0.1"), Scope::Public);
        assert_eq!(s("127.0.0.1"), Scope::Loopback);
        assert_eq!(s("169.254.1.1"), Scope::LinkLocal);
        assert_eq!(s("203.0.113.5"), Scope::Private);
        assert_eq!(s("185.1.2.3"), Scope::Public);
        assert_eq!(s("fd7a:115c:a1e0::10"), Scope::Tailscale);
        assert_eq!(s("fe80::1"), Scope::LinkLocal);
        assert_eq!(s("fd00::1"), Scope::Private);
        assert_eq!(s("2001:db8::1"), Scope::Private);
        assert_eq!(s("2a01:4f8::1"), Scope::Public);
        assert_eq!(s("::1"), Scope::Loopback);
        assert_eq!(s("::ffff:10.0.0.1"), Scope::Private);
    }

    #[test]
    fn only_public_addresses_pass() {
        for ip in [
            "127.0.0.1",
            "0.0.0.0",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.0.1",
            "169.254.169.254",
            "100.64.0.1",
            "100.127.255.254",
            "224.0.0.1",
            "255.255.255.255",
            "240.0.0.1",
            "198.18.0.1",
            "::1",
            "::",
            "fe80::1",
            "fd00::1",
            "fc00::1",
            "ff02::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "::ffff:169.254.169.254",
            "64:ff9b::7f00:1",
            "2001::1",
            "2002:7f00:1::1",
            "2002:0a00:1::1",
        ] {
            assert!(!is_public(ip.parse().unwrap()), "{ip} must be refused");
        }
        for ip in [
            "1.1.1.1",
            "8.8.8.8",
            "100.128.0.1",
            "172.32.0.1",
            "2a01:4f8::1",
            "2606:4700::1111",
            "::ffff:8.8.8.8",
            "2002:0808:0808::1",
        ] {
            assert!(is_public(ip.parse().unwrap()), "{ip} must pass");
        }
    }

    #[test]
    fn reads_the_loopback() {
        assert!(
            interface_addresses()
                .iter()
                .any(|a| a.scope == Scope::Loopback)
        );
    }
}
