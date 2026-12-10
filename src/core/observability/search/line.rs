//! nginx access and error log lines for the search: every field the result shows.
//! (`hosting::observability::parse_access` keeps only what traffic statistics need.)
use chrono::{DateTime, NaiveDateTime, TimeZone, Utc};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Access,
    Error,
}
impl Kind {
    /// The log file name stem, also the `kind:` token.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Access => "access",
            Kind::Error => "error",
        }
    }
}

/// Longest path or message kept.
const MAX_FIELD: usize = 2048;

#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    pub time: DateTime<Utc>,
    pub kind: Kind,
    pub status: Option<u16>,
    pub method: Option<String>,
    pub path: Option<String>,
    pub ip: Option<String>,
    pub bytes: Option<u64>,
    pub ua: Option<String>,
    pub message: Option<String>,
    pub level: Option<String>,
}
impl Parsed {
    #[cfg(test)]
    pub fn blank(kind: Kind) -> Self {
        Parsed {
            time: DateTime::UNIX_EPOCH,
            kind,
            status: None,
            method: None,
            path: None,
            ip: None,
            bytes: None,
            ua: None,
            message: None,
            level: None,
        }
    }
}

fn cut(s: &str) -> String {
    s.chars().take(MAX_FIELD).collect()
}

/// A line of nginx's combined format or the panel's `metrial_noquery` variant (`$request_method
/// $uri $server_protocol`; the URI may hold spaces there). `None` for anything else.
pub fn parse_access(line: &str) -> Option<Parsed> {
    let (ip, rest) = line.split_once(' ')?;
    ip.parse::<std::net::IpAddr>().ok()?;
    let (_, rest) = rest.split_once('[')?;
    let (date, rest) = rest.split_once(']')?;
    let time = DateTime::parse_from_str(date, "%d/%b/%Y:%H:%M:%S %z")
        .ok()?
        .with_timezone(&Utc);
    let mut quoted = rest.split('"');
    quoted.next()?;
    let request = quoted.next()?;
    let (method, path) = match request.split_once(' ') {
        Some((m, target)) => (
            Some(m.to_string()),
            cut(target.rsplit_once(' ').map_or(target, |(uri, _)| uri)),
        ),
        // A garbled request line (TLS handshake on port 80, scanners): shown as it was sent.
        None => (None, cut(request)),
    };
    let mut fields = quoted.next()?.split_whitespace();
    let status: u16 = fields.next()?.parse().ok()?;
    if !(100..=599).contains(&status) {
        return None;
    }
    let bytes = match fields.next()? {
        "-" => 0,
        s => s.parse().ok()?,
    };
    quoted.next();
    quoted.next();
    let ua = quoted.next().filter(|u| !u.is_empty() && *u != "-");
    Some(Parsed {
        time,
        kind: Kind::Access,
        status: Some(status),
        method,
        path: Some(path),
        ip: Some(ip.to_string()),
        bytes: Some(bytes),
        ua: ua.map(cut),
        message: None,
        level: None,
    })
}

/// `2026/12/11 14:05:09 [error] 12#12: *45 message, client: 1.2.3.4, server: a.test, request:
/// "GET /x HTTP/1.1", host: "a.test"`. nginx writes the time in the server's local zone without
/// an offset, so `tz` (the server's zone) turns it into UTC.
pub fn parse_error<Tz: TimeZone>(line: &str, tz: &Tz) -> Option<Parsed> {
    let stamp = line.get(..19)?;
    let naive = NaiveDateTime::parse_from_str(stamp, "%Y/%m/%d %H:%M:%S").ok()?;
    // A time that does not exist (DST gap) or exists twice (fold): the earlier reading.
    let time = tz
        .from_local_datetime(&naive)
        .earliest()?
        .with_timezone(&Utc);
    let rest = line.get(19..)?.trim_start();
    let (level, rest) = rest.strip_prefix('[')?.split_once(']')?;
    let mut message = rest.trim_start();
    // `<pid>#<tid>: ` and the connection number `*<n> ` are noise in a list.
    if let Some((head, tail)) = message.split_once(": ")
        && let Some((pid, tid)) = head.split_once('#')
        && pid.bytes().all(|b| b.is_ascii_digit())
        && tid.bytes().all(|b| b.is_ascii_digit())
    {
        message = tail;
        if let Some(after) = message.strip_prefix('*')
            && let Some((n, tail)) = after.split_once(' ')
            && n.bytes().all(|b| b.is_ascii_digit())
        {
            message = tail;
        }
    }
    let ip = field(rest, "client: ", ',').filter(|v| v.parse::<std::net::IpAddr>().is_ok());
    let request = rest.split_once("request: \"").and_then(|(_, r)| {
        let end = r.find('"')?;
        Some(&r[..end])
    });
    let (method, path) = match request.and_then(|r| r.split_once(' ')) {
        Some((m, target)) => (
            Some(m.to_string()),
            Some(cut(target.rsplit_once(' ').map_or(target, |(uri, _)| uri))),
        ),
        None => (None, None),
    };
    Some(Parsed {
        time,
        kind: Kind::Error,
        status: None,
        method,
        path,
        ip: ip.map(str::to_string),
        bytes: None,
        ua: None,
        message: Some(cut(message)),
        level: Some(level.to_string()),
    })
}

/// The value after `label` up to `end` (or the line's end).
fn field<'a>(s: &'a str, label: &str, end: char) -> Option<&'a str> {
    let (_, after) = s.split_once(label)?;
    Some(after.split(end).next().unwrap_or(after).trim())
}

pub fn parse<Tz: TimeZone>(kind: Kind, line: &str, tz: &Tz) -> Option<Parsed> {
    match kind {
        Kind::Access => parse_access(line),
        Kind::Error => parse_error(line, tz),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    #[test]
    fn combined_line() {
        let p = parse_access("203.0.113.9 - - [11/Dec/2026:14:05:09 +0300] \"GET /a?b=1 HTTP/2.0\" 502 17 \"https://x.test/\" \"Mozilla/5.0 (X11)\"").unwrap();
        assert_eq!(p.time.to_rfc3339(), "2026-12-11T11:05:09+00:00");
        assert_eq!(p.status, Some(502));
        assert_eq!(p.method.as_deref(), Some("GET"));
        assert_eq!(p.path.as_deref(), Some("/a?b=1"));
        assert_eq!(p.ip.as_deref(), Some("203.0.113.9"));
        assert_eq!(p.bytes, Some(17));
        assert_eq!(p.ua.as_deref(), Some("Mozilla/5.0 (X11)"));
    }

    #[test]
    fn noquery_ipv6_and_garbled_requests() {
        let p = parse_access("2001:db8::1 - - [11/Dec/2026:14:05:09 +0000] \"GET /my page HTTP/1.1\" 200 - \"-\" \"-\"").unwrap();
        assert_eq!(p.path.as_deref(), Some("/my page"));
        assert_eq!(p.bytes, Some(0));
        assert_eq!(p.ua, None);
        let g = parse_access(
            "198.51.100.4 - - [11/Dec/2026:14:05:09 +0000] \"\\x16\\x03\\x01\" 400 150 \"-\" \"-\"",
        )
        .unwrap();
        assert_eq!((g.method, g.status), (None, Some(400)));
        assert_eq!(g.path.as_deref(), Some("\\x16\\x03\\x01"));
    }

    #[test]
    fn rejects_what_is_not_an_access_line() {
        for bad in [
            "",
            "junk",
            "not-an-ip - - [11/Dec/2026:14:05:09 +0000] \"GET / HTTP/1.1\" 200 1 \"-\" \"-\"",
            "1.2.3.4 - - [bad date] \"GET / HTTP/1.1\" 200 1 \"-\" \"-\"",
            "1.2.3.4 - - [11/Dec/2026:14:05:09 +0000] \"GET / HTTP/1.1\" 999 1 \"-\" \"-\"",
            "2026/12/11 14:05:09 [error] 1#1: *2 boom",
        ] {
            assert!(parse_access(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn error_line_with_a_zone() {
        let tz = FixedOffset::east_opt(3 * 3600).unwrap();
        let p = parse_error("2026/12/11 14:05:09 [error] 12#12: *45 open() \"/srv/x\" failed (2: No such file or directory), client: 203.0.113.9, server: a.test, request: \"GET /missing.png HTTP/1.1\", host: \"a.test\"", &tz).unwrap();
        assert_eq!(p.time.to_rfc3339(), "2026-12-11T11:05:09+00:00");
        assert_eq!(p.level.as_deref(), Some("error"));
        assert!(
            p.message
                .as_deref()
                .unwrap()
                .starts_with("open() \"/srv/x\" failed")
        );
        assert_eq!(p.ip.as_deref(), Some("203.0.113.9"));
        assert_eq!(p.method.as_deref(), Some("GET"));
        assert_eq!(p.path.as_deref(), Some("/missing.png"));
        assert_eq!(p.status, None);
    }

    #[test]
    fn error_line_without_request_or_client() {
        let p = parse_error(
            "2026/12/11 14:05:09 [notice] 1#1: signal process started",
            &Utc,
        )
        .unwrap();
        assert_eq!(p.message.as_deref(), Some("signal process started"));
        assert_eq!((p.ip, p.method, p.path), (None, None, None));
        assert_eq!(p.time.to_rfc3339(), "2026-12-11T14:05:09+00:00");
        for bad in [
            "",
            "garbage",
            "2026/12/11 14:05:09",
            "2026/13/40 14:05:09 [error] x",
        ] {
            assert!(parse_error(bad, &Utc).is_none(), "{bad}");
        }
    }
}
