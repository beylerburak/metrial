//! Panel-owned security policy. Renderers reject syntax rather than escaping user directives.
pub mod block;
mod firewall;
pub mod loopback;
mod manage;
pub mod ports;
pub mod protect;
pub mod rewrite;
pub use firewall::*;
pub use manage::*;
use std::{io, net::IpAddr};

pub fn cidr(value: &str) -> io::Result<(IpAddr, u8)> {
    let (address, prefix) = value
        .split_once('/')
        .map_or((value, None), |(a, p)| (a, Some(p)));
    let ip: IpAddr = address.parse().map_err(|_| invalid("invalid IP/CIDR"))?;
    let max = if ip.is_ipv4() { 32 } else { 128 };
    let bits = prefix.map_or(Ok(max), |p| {
        // Digits only: `u8::from_str` would also take a leading `+`.
        if p.is_empty() || p.len() > 3 || !p.bytes().all(|b| b.is_ascii_digit()) {
            return Err(invalid("invalid CIDR prefix"));
        }
        p.parse::<u8>().map_err(|_| invalid("invalid CIDR prefix"))
    })?;
    if bits > max {
        return Err(invalid("invalid CIDR prefix"));
    }
    Ok((ip, bits))
}
pub fn contains(network: &str, address: IpAddr) -> bool {
    let Ok((ip, bits)) = cidr(network) else {
        return false;
    };
    match (ip, address) {
        (IpAddr::V4(a), IpAddr::V4(b)) => {
            (u32::from(a) ^ u32::from(b))
                .checked_shr(32 - u32::from(bits))
                .unwrap_or(0)
                == 0
        }
        (IpAddr::V6(a), IpAddr::V6(b)) => {
            (u128::from(a) ^ u128::from(b))
                .checked_shr(128 - u32::from(bits))
                .unwrap_or(0)
                == 0
        }
        _ => false,
    }
}
pub(super) fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses() {
        for s in ["127.0.0.1", "192.0.2.0/24", "::/0", "2001:db8::/32"] {
            assert!(cidr(s).is_ok(), "{s}");
        }
        for s in [
            "all",
            "1.2.3.4/33",
            "::/129",
            "1.2.3.4; accept",
            "::/1/2",
            "1.2.3.4\n",
            "1.2.3.4/+8",
            "1.2.3.4/",
        ] {
            assert!(cidr(s).is_err(), "{s}");
        }
        assert!(contains("0.0.0.0/0", "192.0.2.1".parse().unwrap()));
        assert!(contains("2001:db8::/32", "2001:db8::1".parse().unwrap()));
        assert!(!contains("192.0.2.0/24", "192.0.3.1".parse().unwrap()));
        assert!(!contains("::/0", "192.0.2.1".parse().unwrap()));
    }
}
