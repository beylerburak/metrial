//! A minimal DNS client (UDP, one question) to watch a challenge record appear on the
//! authoritative name servers before the CA is asked to validate. No resolver library: the
//! messages are small and only TXT and NS answers are read.
//!
//! `METRIAL_ACME_DNS_SERVERS` (comma separated `ip[:port]`) replaces the authoritative lookup,
//! for private DNS and tests (pebble-challtestsrv).
//!
//! Only address families this host can route to are queried (IPv4 first): an IPv4-only server
//! never waits on a name server's IPv6 addresses. Every lookup and query has a timeout.

use std::{
    net::{IpAddr, SocketAddr},
    time::{Duration, Instant},
};
use tokio::net::UdpSocket;

const TYPE_NS: u16 = 2;
const TYPE_TXT: u16 = 16;

#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    Txt(String),
    Ns(String),
}

fn build_query(id: u16, name: &str, qtype: u16) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(32 + name.len());
    out.extend_from_slice(&id.to_be_bytes());
    out.extend_from_slice(&[0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0]); // RD, one question
    for label in name.trim_end_matches('.').split('.') {
        if label.is_empty() || label.len() > 63 {
            return None;
        }
        out.push(label.len() as u8);
        out.extend_from_slice(label.as_bytes());
    }
    out.push(0);
    out.extend_from_slice(&qtype.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes()); // IN
    Some(out)
}

/// Reads a (possibly compressed) name at `pos`; returns it and the position after it.
fn read_name(buf: &[u8], mut pos: usize) -> Option<(String, usize)> {
    let mut name = String::new();
    let mut end = None;
    let mut jumps = 0;
    loop {
        let len = *buf.get(pos)? as usize;
        if len & 0xC0 == 0xC0 {
            let low = *buf.get(pos + 1)? as usize;
            end.get_or_insert(pos + 2);
            pos = ((len & 0x3F) << 8) | low;
            jumps += 1;
            if jumps > 16 {
                return None;
            }
        } else if len == 0 {
            return Some((name, end.unwrap_or(pos + 1)));
        } else {
            let label = buf.get(pos + 1..pos + 1 + len)?;
            if !name.is_empty() {
                name.push('.');
            }
            name.push_str(&String::from_utf8_lossy(label).to_ascii_lowercase());
            pos += 1 + len;
        }
    }
}

fn parse_response(buf: &[u8], id: u16) -> Option<Vec<Answer>> {
    if buf.len() < 12 || u16::from_be_bytes([buf[0], buf[1]]) != id || buf[2] & 0x80 == 0 {
        return None;
    }
    let questions = u16::from_be_bytes([buf[4], buf[5]]) as usize;
    let answers = u16::from_be_bytes([buf[6], buf[7]]) as usize;
    let mut pos = 12;
    for _ in 0..questions {
        pos = read_name(buf, pos)?.1 + 4;
    }
    let mut out = Vec::new();
    for _ in 0..answers {
        pos = read_name(buf, pos)?.1;
        let head = buf.get(pos..pos + 10)?;
        let kind = u16::from_be_bytes([head[0], head[1]]);
        let len = u16::from_be_bytes([head[8], head[9]]) as usize;
        let data = pos + 10;
        let rdata = buf.get(data..data + len)?;
        match kind {
            TYPE_TXT => {
                let mut text = Vec::new();
                let mut i = 0;
                while i < rdata.len() {
                    let n = rdata[i] as usize;
                    text.extend_from_slice(rdata.get(i + 1..i + 1 + n)?);
                    i += 1 + n;
                }
                out.push(Answer::Txt(String::from_utf8_lossy(&text).into_owned()));
            }
            TYPE_NS => out.push(Answer::Ns(read_name(buf, data)?.0)),
            _ => {}
        }
        pos = data + len;
    }
    Some(out)
}

async fn query(server: SocketAddr, name: &str, qtype: u16, wait: Duration) -> Option<Vec<Answer>> {
    let mut random = [0u8; 2];
    getrandom::fill(&mut random).ok()?;
    let id = u16::from_be_bytes(random);
    let packet = build_query(id, name, qtype)?;
    let bind: SocketAddr = if server.is_ipv4() {
        "0.0.0.0:0".parse().ok()?
    } else {
        "[::]:0".parse().ok()?
    };
    let socket = UdpSocket::bind(bind).await.ok()?;
    socket.connect(server).await.ok()?;
    socket.send(&packet).await.ok()?;
    let mut buf = vec![0u8; 4096];
    let n = tokio::time::timeout(wait, socket.recv(&mut buf))
        .await
        .ok()?
        .ok()?;
    parse_response(&buf[..n], id)
}

/// TXT strings `name` has on `server` (empty when none or unreachable).
#[cfg(test)]
pub async fn txt(server: SocketAddr, name: &str) -> Vec<String> {
    txt_answer(server, name).await.unwrap_or_default()
}

/// TXT strings `name` has on `server`; `None` when the server did not answer.
async fn txt_answer(server: SocketAddr, name: &str) -> Option<Vec<String>> {
    let answers = query(server, name, TYPE_TXT, Duration::from_secs(3)).await?;
    Some(
        answers
            .into_iter()
            .filter_map(|a| match a {
                Answer::Txt(t) => Some(t),
                Answer::Ns(_) => None,
            })
            .collect(),
    )
}

async fn ns(server: SocketAddr, zone: &str) -> Vec<String> {
    query(server, zone, TYPE_NS, Duration::from_secs(3))
        .await
        .unwrap_or_default()
        .into_iter()
        .filter_map(|a| match a {
            Answer::Ns(n) => Some(n),
            Answer::Txt(_) => None,
        })
        .collect()
}

fn with_port(text: &str) -> Option<SocketAddr> {
    let text = text.trim();
    text.parse::<SocketAddr>().ok().or_else(|| {
        text.parse::<IpAddr>()
            .ok()
            .map(|ip| SocketAddr::new(ip, 53))
    })
}

/// Resolvers of this machine (`/etc/resolv.conf`).
fn system_resolvers() -> Vec<SocketAddr> {
    std::fs::read_to_string("/etc/resolv.conf")
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.trim().strip_prefix("nameserver"))
        .filter_map(with_port)
        .collect()
}

/// Which address families this host can send to: (IPv4, IPv6). A UDP `connect` only asks the
/// kernel for a route (no packet leaves), so it fails at once without a global route of that
/// family (an IPv4-only host with IPv6 link-local addresses only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Families {
    pub v4: bool,
    pub v6: bool,
}

impl Families {
    pub fn of_host() -> Self {
        let routed = |bind: &str, target: &str| {
            std::net::UdpSocket::bind(bind).is_ok_and(|s| s.connect(target).is_ok())
        };
        Self {
            v4: routed("0.0.0.0:0", "192.0.2.1:53"),
            v6: routed("[::]:0", "[2001:db8::1]:53"),
        }
    }

    fn allows(self, addr: &SocketAddr) -> bool {
        match addr.ip() {
            // Loopback answers whatever the routes say (a local resolver).
            ip if ip.is_loopback() => true,
            IpAddr::V4(_) => self.v4,
            IpAddr::V6(v6) => self.v6 || v6.to_ipv4_mapped().is_some() && self.v4,
        }
    }
}

/// The addresses of one name server this host can reach, IPv4 first, without duplicates.
fn usable(addrs: impl IntoIterator<Item = SocketAddr>, families: Families) -> Vec<SocketAddr> {
    let mut out: Vec<SocketAddr> = Vec::new();
    for a in addrs {
        if families.allows(&a) && !out.contains(&a) {
            out.push(a);
        }
    }
    out.sort_by_key(|a| a.is_ipv6());
    out
}

/// One name server: its reachable addresses.
type Group = Vec<SocketAddr>;

/// Keeps only reachable addresses and drops servers left with none.
fn reachable_groups(groups: Vec<Group>, families: Families) -> Vec<Group> {
    groups
        .into_iter()
        .map(|g| usable(g, families))
        .filter(|g| !g.is_empty())
        .collect()
}

/// The name servers to watch for `name` (one group of addresses per server): the override,
/// else the authoritative servers of the closest enclosing zone, else the system resolvers.
async fn server_groups(name: &str, families: Families) -> Vec<Group> {
    if let Ok(list) = std::env::var("METRIAL_ACME_DNS_SERVERS") {
        let groups: Vec<Group> = list
            .split(',')
            .filter_map(with_port)
            .map(|a| vec![a])
            .collect();
        if !groups.is_empty() {
            return reachable_groups(groups, families);
        }
    }
    let resolvers = usable(system_resolvers(), families);
    let labels: Vec<&str> = name.trim_end_matches('.').split('.').collect();
    for start in 0..labels.len().saturating_sub(1) {
        let zone = labels[start..].join(".");
        for resolver in &resolvers {
            let names = ns(*resolver, &zone).await;
            if names.is_empty() {
                continue;
            }
            let mut groups = Vec::new();
            for host in names {
                let lookup = tokio::net::lookup_host((host, 53));
                if let Ok(Ok(addrs)) = tokio::time::timeout(Duration::from_secs(5), lookup).await {
                    groups.push(addrs.collect());
                }
            }
            let groups = reachable_groups(groups, families);
            if !groups.is_empty() {
                return groups;
            }
        }
    }
    resolvers.into_iter().map(|r| vec![r]).collect()
}

/// What one name server shows for the record.
#[derive(Debug, PartialEq, Eq)]
enum Seen {
    All,
    /// It answered without (every) value.
    Missing(SocketAddr),
    /// None of its addresses answered.
    Silent,
}

async fn look(group: &Group, name: &str, values: &[String]) -> Seen {
    for server in group {
        if let Some(found) = txt_answer(*server, name).await {
            return if values.iter().all(|v| found.contains(v)) {
                Seen::All
            } else {
                Seen::Missing(*server)
            };
        }
    }
    Seen::Silent
}

/// Done when no name server lacks a value and at least one shows them all. A server none of
/// whose reachable addresses answers does not block: the CA asks the others too.
fn verdict(seen: &[Seen]) -> Result<(), String> {
    if let Some(Seen::Missing(server)) = seen.iter().find(|s| matches!(s, Seen::Missing(_))) {
        return Err(format!("is not visible on {server} yet"));
    }
    if seen.contains(&Seen::All) {
        Ok(())
    } else {
        Err("got no answer from any name server".into())
    }
}

/// Waits until the name servers show every value as a TXT record of `name`.
pub async fn wait_for_txt(
    name: &str,
    values: &[String],
    timeout: Duration,
    interval: Duration,
) -> Result<(), String> {
    let families = Families::of_host();
    let groups = server_groups(name, families).await;
    if groups.is_empty() {
        return Err(format!(
            "no name server to check the TXT record on (reachable: {})",
            match (families.v4, families.v6) {
                (true, true) => "IPv4 and IPv6",
                (true, false) => "IPv4 only",
                (false, true) => "IPv6 only",
                (false, false) => "no network route",
            }
        ));
    }
    let deadline = Instant::now() + timeout;
    loop {
        let mut seen = Vec::with_capacity(groups.len());
        for group in &groups {
            seen.push(look(group, name, values).await);
        }
        match verdict(&seen) {
            Ok(()) => return Ok(()),
            Err(why) if Instant::now() + interval > deadline => {
                return Err(format!("the TXT record {name} {why}"));
            }
            Err(_) => tokio::time::sleep(interval).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A response with one TXT answer whose name is a pointer to the question.
    fn response(id: u16, txt: &str) -> Vec<u8> {
        let mut q = build_query(id, "_acme-challenge.example.com", TYPE_TXT).unwrap();
        q[2] = 0x81;
        q[7] = 1; // one answer
        q.extend_from_slice(&[0xC0, 12]);
        q.extend_from_slice(&[0, 16, 0, 1, 0, 0, 0, 60]);
        q.extend_from_slice(&((txt.len() + 1) as u16).to_be_bytes());
        q.push(txt.len() as u8);
        q.extend_from_slice(txt.as_bytes());
        q
    }

    #[test]
    fn query_has_labels_and_type() {
        let q = build_query(7, "a.example.com.", TYPE_TXT).unwrap();
        assert_eq!(&q[..2], &[0, 7]);
        assert_eq!(&q[12..14], &[1, b'a']);
        assert_eq!(&q[q.len() - 4..], &[0, 16, 0, 1]);
        assert!(build_query(1, "a..b", TYPE_NS).is_none());
    }

    #[test]
    fn parses_txt_answers_with_compression() {
        let r = response(9, "abc123");
        assert_eq!(
            parse_response(&r, 9),
            Some(vec![Answer::Txt("abc123".into())])
        );
        assert_eq!(parse_response(&r, 10), None);
    }

    #[test]
    fn rejects_pointer_loops_and_truncation() {
        let mut r = response(1, "x");
        // A name pointing at itself.
        assert!(read_name(&[0xC0, 0], 0).is_none());
        r.truncate(r.len() - 3);
        assert_eq!(parse_response(&r, 1), None);
    }

    fn addr(s: &str) -> SocketAddr {
        s.parse().unwrap()
    }

    #[test]
    fn unreachable_families_are_skipped_and_v4_comes_first() {
        let v4_only = Families {
            v4: true,
            v6: false,
        };
        let both = Families { v4: true, v6: true };
        let ns = [
            addr("[2001:db8::53]:53"),
            addr("192.0.2.53:53"),
            addr("192.0.2.53:53"),
            addr("[::1]:53"),
        ];
        assert_eq!(
            usable(ns, v4_only),
            [addr("192.0.2.53:53"), addr("[::1]:53")]
        );
        assert_eq!(
            usable(ns, both),
            [
                addr("192.0.2.53:53"),
                addr("[2001:db8::53]:53"),
                addr("[::1]:53")
            ]
        );
        // A name server with IPv6 addresses only is dropped on an IPv4-only host.
        let groups = vec![vec![addr("[2001:db8::1]:53")], vec![addr("192.0.2.1:53")]];
        assert_eq!(
            reachable_groups(groups, v4_only),
            [vec![addr("192.0.2.1:53")]]
        );
    }

    #[test]
    fn silent_servers_do_not_block_but_missing_values_do() {
        let s = addr("192.0.2.1:53");
        assert!(verdict(&[Seen::All, Seen::Silent]).is_ok());
        assert!(verdict(&[Seen::All, Seen::Missing(s)]).is_err());
        assert!(verdict(&[Seen::Silent, Seen::Silent]).is_err());
        assert!(verdict(&[]).is_err());
    }

    #[tokio::test]
    async fn waits_with_an_unreachable_v6_server_in_the_override() {
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let local = socket.local_addr().unwrap();
        tokio::spawn(async move {
            let mut buf = [0u8; 512];
            while let Ok((_, from)) = socket.recv_from(&mut buf).await {
                let id = u16::from_be_bytes([buf[0], buf[1]]);
                let _ = socket.send_to(&response(id, "v"), from).await;
            }
        });
        // An unrouted IPv6 server: skipped on a v4-only host; on a host with IPv6 it only stays
        // silent, which does not block either.
        let groups = reachable_groups(
            vec![vec![addr("[2001:db8::1]:53")], vec![local]],
            Families::of_host(),
        );
        let mut seen = Vec::new();
        for g in &groups {
            seen.push(look(g, "_acme-challenge.example.com", &["v".into()]).await);
        }
        assert!(verdict(&seen).is_ok(), "{seen:?}");
    }

    async fn wait_on(server: SocketAddr, name: &str, values: &[String]) -> bool {
        let found = txt(server, name).await;
        values.iter().all(|v| found.contains(v))
    }

    #[tokio::test]
    async fn waits_for_the_value_on_a_local_server() {
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let addr = socket.local_addr().unwrap();
        tokio::spawn(async move {
            let mut buf = [0u8; 512];
            loop {
                let Ok((n, from)) = socket.recv_from(&mut buf).await else {
                    return;
                };
                let id = u16::from_be_bytes([buf[0], buf[1]]);
                let _ = n;
                let _ = socket.send_to(&response(id, "token-value"), from).await;
            }
        });
        assert_eq!(
            txt(addr, "_acme-challenge.example.com").await,
            ["token-value"]
        );
        let ok = ["token-value".to_string()];
        let other = ["other".to_string()];
        assert!(wait_on(addr, "_acme-challenge.example.com", &ok).await);
        assert!(!wait_on(addr, "_acme-challenge.example.com", &other).await);
    }
}
