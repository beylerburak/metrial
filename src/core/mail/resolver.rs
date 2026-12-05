//! A minimal DNS stub resolver (UDP with EDNS0, TCP when truncated) for the mail DNS check:
//! MX, TXT, SRV, A and AAAA. getaddrinfo cannot ask for MX or TXT, and this is far lighter
//! than a resolver crate. The server comes from `METRIAL_DNS_SERVER` or `/etc/resolv.conf`.

use std::{
    io,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    time::Duration,
};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpStream, UdpSocket},
    time::timeout,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    A = 1,
    Ptr = 12,
    Mx = 15,
    Txt = 16,
    Aaaa = 28,
    Srv = 33,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Ip(IpAddr),
    Mx(u16, String),
    Txt(String),
    Srv {
        port: u16,
        target: String,
    },
    /// A PTR target (reverse DNS).
    Name(String),
}

/// The reverse-DNS name of `ip`: `4.3.2.1.in-addr.arpa`, nibbles under `ip6.arpa`.
pub fn reverse_name(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            format!("{}.{}.{}.{}.in-addr.arpa", o[3], o[2], o[1], o[0])
        }
        IpAddr::V6(v6) => {
            let mut out = String::with_capacity(72);
            for b in v6.octets().iter().rev() {
                out.push_str(&format!("{:x}.{:x}.", b & 0x0f, b >> 4));
            }
            out.push_str("ip6.arpa");
            out
        }
    }
}

/// The PTR names of `ip` (lowercase, without the trailing dot); empty when none.
pub async fn ptr(ip: IpAddr) -> io::Result<Vec<String>> {
    Ok(query(&reverse_name(ip), Kind::Ptr)
        .await?
        .into_iter()
        .filter_map(|a| match a {
            Answer::Name(n) => Some(n.trim_end_matches('.').to_string()),
            _ => None,
        })
        .collect())
}

/// DNS A and AAAA records, with no addresses for a lookup that failed.
pub(crate) async fn addresses(name: String) -> Vec<IpAddr> {
    let (a, aaaa) = tokio::join!(query(&name, Kind::A), query(&name, Kind::Aaaa));
    a.into_iter()
        .chain(aaaa)
        .flatten()
        .filter_map(|x| match x {
            Answer::Ip(ip) => Some(ip),
            _ => None,
        })
        .collect()
}

const WAIT: Duration = Duration::from_secs(4);

fn server() -> SocketAddr {
    let from_env = std::env::var("METRIAL_DNS_SERVER")
        .ok()
        .and_then(|s| s.trim().parse::<IpAddr>().ok());
    let from_conf = || {
        std::fs::read_to_string("/etc/resolv.conf")
            .ok()?
            .lines()
            .filter_map(|l| l.trim().strip_prefix("nameserver"))
            .find_map(|ip| ip.trim().parse::<IpAddr>().ok())
    };
    let ip = from_env
        .or_else(from_conf)
        .unwrap_or(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)));
    SocketAddr::new(ip, 53)
}

/// The answers of type `kind` for `name`; an unknown name or no records is an empty list.
pub async fn query(name: &str, kind: Kind) -> io::Result<Vec<Answer>> {
    let id = (std::process::id() as u16) ^ (name.len() as u16).rotate_left(7);
    let packet = encode(id, name, kind)?;
    let addr = server();
    let bind = if addr.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    };
    let sock = UdpSocket::bind(bind).await?;
    sock.connect(addr).await?;
    let mut buf = vec![0u8; 4096];
    let mut reply = None;
    for _ in 0..2 {
        sock.send(&packet).await?;
        if let Ok(n) = timeout(WAIT, sock.recv(&mut buf)).await {
            let n = n?;
            if n >= 12 && buf[..2] == id.to_be_bytes() {
                reply = Some(buf[..n].to_vec());
                break;
            }
        }
    }
    let mut reply = reply.ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "dns timeout"))?;
    if reply[2] & 0x02 != 0 {
        reply = tcp(addr, &packet).await?;
    }
    decode(&reply, id, kind)
}

async fn tcp(addr: SocketAddr, packet: &[u8]) -> io::Result<Vec<u8>> {
    let work = async {
        let mut s = TcpStream::connect(addr).await?;
        s.write_all(&(packet.len() as u16).to_be_bytes()).await?;
        s.write_all(packet).await?;
        let len = s.read_u16().await? as usize;
        let mut out = vec![0u8; len];
        s.read_exact(&mut out).await?;
        Ok(out)
    };
    timeout(WAIT, work)
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "dns timeout"))?
}

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("dns: {what}"))
}

fn encode(id: u16, name: &str, kind: Kind) -> io::Result<Vec<u8>> {
    let mut p = Vec::with_capacity(64);
    p.extend_from_slice(&id.to_be_bytes());
    // Recursion desired; one question, one additional (EDNS0 OPT).
    p.extend_from_slice(&[0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 1]);
    for label in name.trim_end_matches('.').split('.') {
        if label.is_empty() || label.len() > 63 {
            return Err(bad("invalid name"));
        }
        p.push(label.len() as u8);
        p.extend_from_slice(label.as_bytes());
    }
    p.push(0);
    p.extend_from_slice(&(kind as u16).to_be_bytes());
    p.extend_from_slice(&[0, 1]);
    // OPT: root name, type 41, UDP payload 4096, no extended flags, no options.
    p.extend_from_slice(&[0, 0, 41, 0x10, 0, 0, 0, 0, 0, 0, 0]);
    Ok(p)
}

fn u16_at(m: &[u8], i: usize) -> io::Result<u16> {
    m.get(i..i + 2)
        .map(|b| u16::from_be_bytes([b[0], b[1]]))
        .ok_or_else(|| bad("short message"))
}

/// Reads a (possibly compressed) name at `i`; returns it and the offset after it.
fn read_name(m: &[u8], mut i: usize) -> io::Result<(String, usize)> {
    let mut labels: Vec<String> = Vec::new();
    let mut end = None;
    for _ in 0..128 {
        let len = *m.get(i).ok_or_else(|| bad("short name"))? as usize;
        if len == 0 {
            return Ok((labels.join("."), end.unwrap_or(i + 1)));
        }
        if len & 0xC0 == 0xC0 {
            let ptr = (u16_at(m, i)? & 0x3FFF) as usize;
            end.get_or_insert(i + 2);
            i = ptr;
            continue;
        }
        let label = m
            .get(i + 1..i + 1 + len)
            .ok_or_else(|| bad("short label"))?;
        labels.push(String::from_utf8_lossy(label).to_lowercase());
        i += 1 + len;
    }
    Err(bad("name loop"))
}

fn decode(m: &[u8], id: u16, kind: Kind) -> io::Result<Vec<Answer>> {
    if m.len() < 12 || u16_at(m, 0)? != id {
        return Err(bad("unexpected reply"));
    }
    let rcode = m[3] & 0x0F;
    if rcode == 3 {
        return Ok(Vec::new()); // NXDOMAIN
    }
    if rcode != 0 {
        return Err(bad(&format!("server error {rcode}")));
    }
    let (qd, an) = (u16_at(m, 4)?, u16_at(m, 6)?);
    let mut i = 12;
    for _ in 0..qd {
        i = read_name(m, i)?.1 + 4;
    }
    let mut out = Vec::new();
    for _ in 0..an {
        let (_, next) = read_name(m, i)?;
        let rtype = u16_at(m, next)?;
        let len = u16_at(m, next + 8)? as usize;
        let start = next + 10;
        let data = m
            .get(start..start + len)
            .ok_or_else(|| bad("short record"))?;
        i = start + len;
        if rtype != kind as u16 {
            continue; // CNAME chains etc.
        }
        out.push(match kind {
            Kind::A if len == 4 => Answer::Ip(IpAddr::V4(Ipv4Addr::new(
                data[0], data[1], data[2], data[3],
            ))),
            Kind::Aaaa if len == 16 => {
                let b: [u8; 16] = data.try_into().map_err(|_| bad("aaaa"))?;
                Answer::Ip(IpAddr::V6(Ipv6Addr::from(b)))
            }
            Kind::Mx => Answer::Mx(u16_at(m, start)?, read_name(m, start + 2)?.0),
            Kind::Ptr => Answer::Name(read_name(m, start)?.0),
            Kind::Srv => Answer::Srv {
                port: u16_at(m, start + 4)?,
                target: read_name(m, start + 6)?.0,
            },
            Kind::Txt => {
                let mut text = Vec::new();
                let mut j = 0;
                while j < data.len() {
                    let n = data[j] as usize;
                    text.extend_from_slice(data.get(j + 1..j + 1 + n).ok_or_else(|| bad("txt"))?);
                    j += 1 + n;
                }
                Answer::Txt(String::from_utf8_lossy(&text).into_owned())
            }
            _ => continue,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reverse_names() {
        assert_eq!(
            reverse_name("5.6.7.8".parse().unwrap()),
            "8.7.6.5.in-addr.arpa"
        );
        assert_eq!(
            reverse_name("2001:db8::567:89ab".parse().unwrap()),
            "b.a.9.8.7.6.5.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.8.b.d.0.1.0.0.2.ip6.arpa"
        );
    }

    /// A reply with the question echoed and the given answers (each `(type, rdata)`), using a
    /// compression pointer to the question name.
    fn reply(id: u16, name: &str, kind: Kind, answers: &[(u16, Vec<u8>)]) -> Vec<u8> {
        let q = encode(id, name, kind).unwrap();
        let qend = q.len() - 11; // without the OPT record
        let mut m = q[..qend].to_vec();
        m[2] = 0x81;
        m[3] = 0x80;
        m[6..8].copy_from_slice(&(answers.len() as u16).to_be_bytes());
        m[10..12].copy_from_slice(&[0, 0]);
        for (t, data) in answers {
            m.extend_from_slice(&[0xC0, 12]);
            m.extend_from_slice(&t.to_be_bytes());
            m.extend_from_slice(&[0, 1, 0, 0, 1, 0]);
            m.extend_from_slice(&(data.len() as u16).to_be_bytes());
            m.extend_from_slice(data);
        }
        m
    }

    fn wire(name: &str) -> Vec<u8> {
        let mut v = Vec::new();
        for l in name.split('.') {
            v.push(l.len() as u8);
            v.extend_from_slice(l.as_bytes());
        }
        v.push(0);
        v
    }

    #[test]
    fn decodes_answers() {
        let mut mx = vec![0, 10];
        mx.extend(wire("mail.a.test"));
        let m = reply(7, "a.test", Kind::Mx, &[(15, mx), (5, wire("x.test"))]);
        assert_eq!(
            decode(&m, 7, Kind::Mx).unwrap(),
            [Answer::Mx(10, "mail.a.test".into())]
        );
        let txt = [b"\x05v=spf".as_slice(), b"\x061 mx ~".as_slice()].concat();
        let m = reply(8, "a.test", Kind::Txt, &[(16, txt)]);
        assert_eq!(
            decode(&m, 8, Kind::Txt).unwrap(),
            [Answer::Txt("v=spf1 mx ~".into())]
        );
        let mut srv = vec![0, 0, 0, 1, 3, 225];
        srv.extend(wire("mail.a.test"));
        let m = reply(9, "_imaps._tcp.a.test", Kind::Srv, &[(33, srv)]);
        assert_eq!(
            decode(&m, 9, Kind::Srv).unwrap(),
            [Answer::Srv {
                port: 993,
                target: "mail.a.test".into()
            }]
        );
        let m = reply(10, "a.test", Kind::A, &[(1, vec![203, 0, 113, 7])]);
        assert_eq!(
            decode(&m, 10, Kind::A).unwrap(),
            [Answer::Ip("203.0.113.7".parse().unwrap())]
        );
        assert!(decode(&m, 11, Kind::A).is_err());
        let mut nx = m.clone();
        nx[3] = 0x83;
        assert!(decode(&nx, 10, Kind::A).unwrap().is_empty());
    }

    #[test]
    fn encodes_questions() {
        let q = encode(1, "a.test.", Kind::Txt).unwrap();
        assert_eq!(&q[12..20], b"\x01a\x04test\x00");
        assert!(encode(1, "a..test", Kind::A).is_err());
    }
}
