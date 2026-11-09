//! The client's address behind the panel's reverse proxy (nginx on the same server).
//!
//! The TCP peer of a proxied request is nginx on loopback, so the real client comes from the
//! forwarding headers nginx sets (`X-Forwarded-For`, `X-Real-IP`). They are believed **only**
//! when the peer is a trusted proxy (`METRIAL_TRUSTED_PROXIES`, default loopback) and, when
//! `METRIAL_PROXY_SECRET_FILE` is set (the installer sets it), the request also carries that
//! secret in `X-Metrial-Proxy`. Local processes (customer PHP, cron jobs) reach 127.0.0.1 as
//! well; without the secret they could put any address in `X-Forwarded-For` and get it banned.
//! Every other request counts as coming from its TCP peer.

use std::net::{IpAddr, SocketAddr};
use std::sync::OnceLock;

use axum::{
    extract::{ConnectInfo, Request},
    http::HeaderMap,
    middleware::Next,
    response::Response,
};
use sha2::{Digest, Sha256};

use crate::hosting::security as net;

/// The header nginx adds with the proxy secret (`/etc/metrial/nginx-proxy.conf`).
pub const SECRET_HEADER: &str = "x-metrial-proxy";
const MIN_SECRET_LEN: usize = 32;
/// Used when `METRIAL_TRUSTED_PROXIES` is not set: nginx on the same server.
const DEFAULT_PROXIES: [&str; 2] = ["127.0.0.0/8", "::1"];

/// Who may report the client address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trust {
    /// IPs/CIDRs, validated.
    proxies: Vec<String>,
    /// File holding the secret the proxy must send; `None`: the peer address alone decides.
    secret_file: Option<String>,
}

/// The resolved client of one request (a request extension, set by [`middleware`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ClientAddr {
    /// The client: the forwarded address from a trusted proxy, else the TCP peer.
    pub ip: Option<IpAddr>,
    /// The request came through a trusted proxy, so its `X-Forwarded-Proto` holds too.
    pub via_proxy: bool,
}

impl ClientAddr {
    pub fn ip_string(&self) -> Option<String> {
        self.ip.map(|ip| ip.to_string())
    }
}

/// Why [`Trust::check`] does not trust the forwarding headers.
#[derive(Debug)]
pub struct ClientIpProblem {
    pub message: String,
    /// It breaks bans (a failure rather than a warning).
    pub fail: bool,
    /// Doctor message key and its values.
    pub key: &'static str,
    pub params: Vec<(&'static str, String)>,
}

impl Trust {
    /// `proxies`: comma- or space-separated IPs/CIDRs; `none` or empty trusts nobody.
    /// Invalid entries are dropped with a warning (never widened to "everyone").
    pub fn new(proxies: Option<&str>, secret_file: Option<&str>) -> Self {
        let proxies = match proxies.map(str::trim) {
            None => DEFAULT_PROXIES.iter().map(|s| s.to_string()).collect(),
            Some(list) if list.eq_ignore_ascii_case("none") => Vec::new(),
            Some(list) => list
                .split([',', ' ', '\t'])
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .filter(|s| {
                    let ok = net::cidr(s).is_ok();
                    if !ok {
                        eprintln!("METRIAL_TRUSTED_PROXIES: ignoring invalid entry {s:?}");
                    }
                    ok
                })
                .map(str::to_string)
                .collect(),
        };
        let secret_file = secret_file
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        Self {
            proxies,
            secret_file,
        }
    }

    pub fn from_env() -> Self {
        Self::new(
            std::env::var("METRIAL_TRUSTED_PROXIES").ok().as_deref(),
            std::env::var("METRIAL_PROXY_SECRET_FILE").ok().as_deref(),
        )
    }

    /// Any proxy is trusted at all (the panel is meant to run behind one).
    pub fn has_proxies(&self) -> bool {
        !self.proxies.is_empty()
    }

    /// For `metrial doctor`: whether forwarded addresses can be believed safely on a server
    /// (`Ok(summary)`), or why not (`Err(problem)`).
    pub fn check(&self) -> Result<String, ClientIpProblem> {
        let problem = |message: String,
                       fail: bool,
                       key: &'static str,
                       params: Vec<(&'static str, String)>| {
            ClientIpProblem {
                message,
                fail,
                key,
                params,
            }
        };
        if self.proxies.is_empty() {
            return Err(problem(
                "no trusted proxy: failed logins count against nginx's 127.0.0.1, never the client"
                    .into(),
                false,
                "panel.client_ip.no_proxy",
                vec![],
            ));
        }
        let Some(file) = &self.secret_file else {
            return Err(problem(
                "no proxy secret: any local process can choose the client address of its requests"
                    .into(),
                false,
                "panel.client_ip.no_secret",
                vec![],
            ));
        };
        match std::fs::read_to_string(file) {
            Ok(s) if s.trim().len() >= MIN_SECRET_LEN => Ok(format!(
                "client address from {} with the proxy secret",
                self.proxies.join(", ")
            )),
            Ok(_) => Err(problem(
                format!("{file} is shorter than {MIN_SECRET_LEN} characters"),
                true,
                "panel.client_ip.secret_short",
                vec![("file", file.clone()), ("min", MIN_SECRET_LEN.to_string())],
            )),
            Err(e) => Err(problem(
                format!("cannot read {file}: {e}"),
                true,
                "panel.client_ip.secret_unreadable",
                vec![("file", file.clone()), ("error", e.to_string())],
            )),
        }
    }

    /// The trusted proxies, comma separated.
    pub fn proxy_list(&self) -> String {
        self.proxies.join(", ")
    }

    fn is_proxy(&self, ip: IpAddr) -> bool {
        let ip = ip.to_canonical();
        self.proxies.iter().any(|n| net::contains(n, ip))
    }

    /// The peer is a trusted proxy and, when a secret is configured, sent it.
    fn trusts(&self, peer: IpAddr, headers: &HeaderMap) -> bool {
        if !self.is_proxy(peer) {
            return false;
        }
        let Some(file) = &self.secret_file else {
            return true;
        };
        let given = headers.get(SECRET_HEADER).and_then(|v| v.to_str().ok());
        match (given, std::fs::read_to_string(file)) {
            (Some(given), Ok(expected)) => {
                let expected = expected.trim();
                expected.len() >= MIN_SECRET_LEN && same(given.trim(), expected)
            }
            (_, Err(e)) => {
                eprintln!("proxy secret {file}: {e}; forwarded client addresses are ignored");
                false
            }
            _ => false,
        }
    }

    /// The client of a request whose TCP peer is `peer`.
    pub fn resolve(&self, peer: Option<IpAddr>, headers: &HeaderMap) -> ClientAddr {
        let peer = peer.map(|p| p.to_canonical());
        let Some(p) = peer else {
            return ClientAddr::default();
        };
        if !self.trusts(p, headers) {
            return ClientAddr {
                ip: peer,
                via_proxy: false,
            };
        }
        ClientAddr {
            ip: self.forwarded(headers).or(peer),
            via_proxy: true,
        }
    }

    /// The last `X-Forwarded-For` entry: the address the trusted proxy itself saw (nginx's
    /// `$remote_addr`). Entries left of it are whatever the client sent; they are never used,
    /// not even past a hop that is a trusted proxy (a local process going through nginx on
    /// 127.0.0.1 would otherwise choose its address). A proxy in front of nginx is nginx's job
    /// (`real_ip`). Without the header, `X-Real-IP`.
    fn forwarded(&self, headers: &HeaderMap) -> Option<IpAddr> {
        let mut values = headers.get_all("x-forwarded-for").iter();
        let Some(last) = values.next_back() else {
            let real = headers.get("x-real-ip")?.to_str().ok()?.trim();
            return real.parse::<IpAddr>().ok().map(|ip| ip.to_canonical());
        };
        let entry = last.to_str().ok()?.rsplit(',').next()?.trim();
        // Junk in the part the proxy wrote: nothing to believe.
        entry.parse::<IpAddr>().ok().map(|ip| ip.to_canonical())
    }
}

/// Equality that does not depend on where two secrets first differ.
fn same(a: &str, b: &str) -> bool {
    let (a, b) = (Sha256::digest(a.as_bytes()), Sha256::digest(b.as_bytes()));
    a.iter()
        .zip(b.iter())
        .fold(0u8, |acc, (x, y)| acc | (x ^ y))
        == 0
}

pub fn global() -> &'static Trust {
    static TRUST: OnceLock<Trust> = OnceLock::new();
    TRUST.get_or_init(Trust::from_env)
}

/// Resolves the client once per request: a [`ClientAddr`] extension for handlers (login
/// throttling and bans, sessions) and the address for the action log.
pub async fn middleware(mut req: Request, next: Next) -> Response {
    let peer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0.ip());
    let client = global().resolve(peer, req.headers());
    req.extensions_mut().insert(client);
    crate::core::actions::with_client_ip(client.ip, next.run(req)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn ip(s: &str) -> Option<IpAddr> {
        Some(s.parse().unwrap())
    }

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.append(
                axum::http::HeaderName::from_bytes(k.as_bytes()).unwrap(),
                v.parse().unwrap(),
            );
        }
        h
    }

    fn loopback() -> Trust {
        Trust::new(None, None)
    }

    /// Behind Cloudflare, nginx's realip module turns `CF-Connecting-IP` into `$remote_addr`
    /// (only for peers in Cloudflare's ranges) and passes it on in `X-Forwarded-For`. The panel
    /// itself never reads the Cloudflare header: from a direct client or a trusted proxy alike.
    #[test]
    fn cloudflare_header_is_never_read_directly() {
        let h = headers(&[("cf-connecting-ip", "198.51.100.9")]);
        let direct = loopback().resolve(ip("104.16.1.2"), &h);
        assert_eq!(direct.ip, ip("104.16.1.2"));
        let proxied = loopback().resolve(ip("127.0.0.1"), &h);
        assert_eq!(proxied.ip, ip("127.0.0.1"));
        let h = headers(&[
            ("cf-connecting-ip", "198.51.100.9"),
            ("x-forwarded-for", "203.0.113.7"),
        ]);
        assert_eq!(
            loopback().resolve(ip("127.0.0.1"), &h).ip,
            ip("203.0.113.7")
        );
    }

    #[test]
    fn loopback_proxy_reports_the_client() {
        let h = headers(&[
            ("x-forwarded-for", "203.0.113.7"),
            ("x-real-ip", "203.0.113.7"),
        ]);
        let c = loopback().resolve(ip("127.0.0.1"), &h);
        assert_eq!(c.ip, ip("203.0.113.7"));
        assert!(c.via_proxy);
        // nginx over IPv6 loopback, and the IPv4-mapped form of 127.0.0.1.
        assert_eq!(loopback().resolve(ip("::1"), &h).ip, ip("203.0.113.7"));
        assert_eq!(
            loopback().resolve(ip("::ffff:127.0.0.1"), &h).ip,
            ip("203.0.113.7")
        );
    }

    #[test]
    fn other_peers_are_never_believed() {
        let h = headers(&[
            ("x-forwarded-for", "203.0.113.7"),
            ("x-real-ip", "203.0.113.7"),
        ]);
        for peer in [
            "198.51.100.4",
            "10.0.0.1",
            "2001:db8::1",
            "::ffff:198.51.100.4",
        ] {
            let c = loopback().resolve(ip(peer), &h);
            assert_eq!(c.ip, ip(peer).map(|p| p.to_canonical()), "{peer}");
            assert!(!c.via_proxy, "{peer}");
        }
    }

    #[test]
    fn client_chosen_entries_are_ignored() {
        // The client sent `X-Forwarded-For: 198.51.100.1`; nginx appended the real peer.
        let h = headers(&[("x-forwarded-for", "198.51.100.1, 192.0.2.9")]);
        assert_eq!(loopback().resolve(ip("127.0.0.1"), &h).ip, ip("192.0.2.9"));
        // Several header lines: the last one is the proxy's.
        let h = headers(&[
            ("x-forwarded-for", "198.51.100.1"),
            ("x-forwarded-for", "192.0.2.9"),
        ]);
        assert_eq!(loopback().resolve(ip("127.0.0.1"), &h).ip, ip("192.0.2.9"));
        // Junk in the proxy's own entry: fall back to the peer (loopback, never counted).
        let h = headers(&[("x-forwarded-for", "192.0.2.9, junk")]);
        let c = loopback().resolve(ip("127.0.0.1"), &h);
        assert_eq!(c.ip, ip("127.0.0.1"));
        // A forged X-Real-IP does not beat the forwarded chain.
        let h = headers(&[
            ("x-forwarded-for", "192.0.2.9"),
            ("x-real-ip", "198.51.100.1"),
        ]);
        assert_eq!(loopback().resolve(ip("127.0.0.1"), &h).ip, ip("192.0.2.9"));
    }

    #[test]
    fn only_the_proxys_own_entry_counts() {
        // A local process went through nginx on 127.0.0.1 with a forged header: nginx's entry is
        // 127.0.0.1 (loopback, never counted), not the forged address before it.
        let h = headers(&[("x-forwarded-for", "203.0.113.9, 127.0.0.1")]);
        assert_eq!(loopback().resolve(ip("127.0.0.1"), &h).ip, ip("127.0.0.1"));
        let t = Trust::new(Some("127.0.0.1, 10.0.0.0/8"), None);
        let h = headers(&[("x-forwarded-for", "198.51.100.1, 203.0.113.7, 10.1.2.3")]);
        assert_eq!(t.resolve(ip("127.0.0.1"), &h).ip, ip("10.1.2.3"));
    }

    #[test]
    fn without_headers_the_peer_is_the_client() {
        let c = loopback().resolve(ip("127.0.0.1"), &HeaderMap::new());
        assert_eq!(c.ip, ip("127.0.0.1"));
        let h = headers(&[("x-real-ip", "203.0.113.7")]);
        assert_eq!(
            loopback().resolve(ip("127.0.0.1"), &h).ip,
            ip("203.0.113.7")
        );
        assert_eq!(loopback().resolve(None, &h), ClientAddr::default());
    }

    #[test]
    fn trusted_proxies_are_configurable() {
        let h = headers(&[("x-forwarded-for", "203.0.113.7")]);
        let none = Trust::new(Some("none"), None);
        assert!(!none.has_proxies());
        assert_eq!(none.resolve(ip("127.0.0.1"), &h).ip, ip("127.0.0.1"));
        let empty = Trust::new(Some(""), None);
        assert_eq!(empty.resolve(ip("127.0.0.1"), &h).ip, ip("127.0.0.1"));
        // Invalid entries are dropped, never turned into "trust everyone".
        let bad = Trust::new(Some("all, 0.0.0.0/33, 192.0.2.1"), None);
        assert_eq!(bad.proxies, vec!["192.0.2.1".to_string()]);
        assert_eq!(bad.resolve(ip("192.0.2.1"), &h).ip, ip("203.0.113.7"));
        assert_eq!(bad.resolve(ip("127.0.0.1"), &h).ip, ip("127.0.0.1"));
    }

    #[test]
    fn a_configured_secret_is_required() {
        let dir = std::env::temp_dir().join(format!("mt-proxy-secret-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("proxy.secret");
        let secret = "a".repeat(64);
        writeln!(std::fs::File::create(&file).unwrap(), "{secret}").unwrap();
        let t = Trust::new(None, file.to_str());
        let forged = headers(&[("x-forwarded-for", "203.0.113.7")]);
        // A local process without the secret: the peer, not its forged address.
        let c = t.resolve(ip("127.0.0.1"), &forged);
        assert_eq!(
            c,
            ClientAddr {
                ip: ip("127.0.0.1"),
                via_proxy: false
            }
        );
        let wrong = headers(&[("x-forwarded-for", "203.0.113.7"), (SECRET_HEADER, "nope")]);
        assert_eq!(t.resolve(ip("127.0.0.1"), &wrong).ip, ip("127.0.0.1"));
        let good = headers(&[("x-forwarded-for", "203.0.113.7"), (SECRET_HEADER, &secret)]);
        assert_eq!(t.resolve(ip("127.0.0.1"), &good).ip, ip("203.0.113.7"));
        // The secret does not make other peers trusted.
        assert_eq!(t.resolve(ip("198.51.100.4"), &good).ip, ip("198.51.100.4"));
        // A short secret or an unreadable file trusts nobody.
        std::fs::write(&file, "short").unwrap();
        let short = headers(&[("x-forwarded-for", "203.0.113.7"), (SECRET_HEADER, "short")]);
        assert_eq!(t.resolve(ip("127.0.0.1"), &short).ip, ip("127.0.0.1"));
        std::fs::remove_file(&file).unwrap();
        assert_eq!(t.resolve(ip("127.0.0.1"), &good).ip, ip("127.0.0.1"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
