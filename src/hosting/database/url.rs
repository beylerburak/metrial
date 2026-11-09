//! Minimal parser for `scheme://user:password@host:port/db` admin URLs, needed to hand
//! credentials to `mysqldump`/`pg_dump` through the environment instead of the command line.

#[derive(Clone, PartialEq, Eq)]
pub struct AdminUrl {
    pub user: String,
    pub password: String,
    pub host: String,
    pub port: Option<u16>,
}

impl std::fmt::Debug for AdminUrl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "AdminUrl({}@{}:{:?})", self.user, self.host, self.port)
    }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl AdminUrl {
    pub fn parse(url: &str) -> Option<Self> {
        let rest = url.split_once("://")?.1;
        let authority = rest.split(['/', '?']).next()?;
        let (creds, hostport) = authority.rsplit_once('@')?;
        let (user, password) = creds.split_once(':').unwrap_or((creds, ""));
        let (host, port) = match hostport.rsplit_once(':') {
            Some((h, p)) if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) => {
                (h, Some(p.parse().ok()?))
            }
            _ => (hostport, None),
        };
        if host.is_empty() || user.is_empty() {
            return None;
        }
        Some(Self {
            user: percent_decode(user),
            password: percent_decode(password),
            host: host.trim_matches(['[', ']']).to_string(),
            port,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses() {
        let u = AdminUrl::parse("mysql://root:p%40ss@127.0.0.1:3307/").unwrap();
        assert_eq!(u.user, "root");
        assert_eq!(u.password, "p@ss");
        assert_eq!(u.host, "127.0.0.1");
        assert_eq!(u.port, Some(3307));
        let u = AdminUrl::parse("postgres://postgres:secret@db/postgres").unwrap();
        assert_eq!((u.host.as_str(), u.port), ("db", None));
        assert!(AdminUrl::parse("nonsense").is_none());
        assert!(AdminUrl::parse("mysql://@h/").is_none());
        assert!(!format!("{u:?}").contains("secret"));
    }
}
