//! Where the panel listens: `METRIAL_BIND` (`host:port`, `[v6]:port` or just a host), default
//! `127.0.0.1:8080` so a fresh install is only reachable through its nginx vhost.
//! `METRIAL_PORT` still sets the port when `METRIAL_BIND` has none.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

pub const DEFAULT_PORT: u16 = 8080;

/// The address from the environment.
pub fn from_env() -> Result<SocketAddr, String> {
    parse(
        std::env::var("METRIAL_BIND").ok().as_deref(),
        std::env::var("METRIAL_PORT").ok().as_deref(),
    )
}

pub fn parse(bind: Option<&str>, port: Option<&str>) -> Result<SocketAddr, String> {
    let port = match port.map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => p
            .parse::<u16>()
            .map_err(|_| format!("METRIAL_PORT is not a port: {p}"))?,
        None => DEFAULT_PORT,
    };
    let Some(bind) = bind.map(str::trim).filter(|b| !b.is_empty()) else {
        return Ok(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port));
    };
    if let Ok(addr) = bind.parse::<SocketAddr>() {
        return Ok(addr);
    }
    let host = bind.trim_start_matches('[').trim_end_matches(']');
    if bind == "localhost" {
        return Ok(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port));
    }
    host.parse::<IpAddr>()
        .map(|ip| SocketAddr::new(ip, port))
        .map_err(|_| {
            format!("METRIAL_BIND must be an IP address with optional port (e.g. 127.0.0.1:8080), got {bind}")
        })
}

/// True when other machines can reach the address (anything but loopback).
pub fn is_public(addr: &SocketAddr) -> bool {
    !addr.ip().is_loopback()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(bind: Option<&str>, port: Option<&str>) -> String {
        parse(bind, port).unwrap().to_string()
    }

    #[test]
    fn defaults_to_loopback() {
        assert_eq!(p(None, None), "127.0.0.1:8080");
        assert_eq!(p(Some(""), Some("9000")), "127.0.0.1:9000");
        assert!(!is_public(&parse(None, None).unwrap()));
    }

    #[test]
    fn explicit_addresses() {
        assert_eq!(p(Some("0.0.0.0:80"), Some("9000")), "0.0.0.0:80");
        assert_eq!(p(Some("10.0.0.5"), None), "10.0.0.5:8080");
        assert_eq!(p(Some("[::1]:8443"), None), "[::1]:8443");
        assert_eq!(p(Some("::"), Some("81")), "[::]:81");
        assert_eq!(p(Some("[::]"), None), "[::]:8080");
        assert_eq!(p(Some("localhost"), None), "127.0.0.1:8080");
        assert!(is_public(&parse(Some("0.0.0.0"), None).unwrap()));
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse(Some("example.com:80"), None).is_err());
        assert!(parse(Some("1.2.3.4:99999"), None).is_err());
        assert!(parse(None, Some("http")).is_err());
    }
}
