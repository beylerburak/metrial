//! A database server as an admin enters it in the panel (host, port, admin user, password)
//! and the admin URL the engines connect with. Validation lives here so the panel, the CLI
//! and the tests agree on what is accepted.

use super::{Engine, url::AdminUrl};

/// One engine's server settings.
#[derive(Clone, PartialEq, Eq)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
}

impl std::fmt::Debug for ServerConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ServerConfig({}@{}:{})", self.user, self.host, self.port)
    }
}

/// Where a configured server lives, without its password (for display).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerAddress {
    pub host: String,
    pub port: u16,
    pub user: String,
}

pub fn default_port(engine: Engine) -> u16 {
    match engine {
        Engine::Mysql => 3306,
        Engine::Postgres => 5432,
    }
}

pub fn valid_host(host: &str) -> bool {
    if host.is_empty() || host.len() > 253 {
        return false;
    }
    if host.contains(':') {
        // IPv6 literal.
        return host
            .bytes()
            .all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.');
    }
    host.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'_')
}

fn clean(value: &str, max: usize) -> bool {
    !value.is_empty() && value.len() <= max && !value.chars().any(char::is_control)
}

impl ServerConfig {
    /// Checks every field; the message names the field.
    pub fn validate(&self) -> Result<(), String> {
        if !valid_host(&self.host) {
            return Err("host must be a host name or IP address".into());
        }
        if self.port == 0 {
            return Err("port must be between 1 and 65535".into());
        }
        if !clean(&self.user, 64) {
            return Err("admin user is required (at most 64 characters)".into());
        }
        if !clean(&self.password, 256) {
            return Err("password is required (at most 256 characters)".into());
        }
        Ok(())
    }

    /// The admin URL for `engine`, with user and password percent-encoded.
    pub fn admin_url(&self, engine: Engine) -> String {
        let host = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        let (scheme, path) = match engine {
            Engine::Mysql => ("mysql", ""),
            Engine::Postgres => ("postgres", "postgres"),
        };
        format!(
            "{scheme}://{}:{}@{host}:{}/{path}",
            encode(&self.user),
            encode(&self.password),
            self.port
        )
    }
}

/// Host, port and user of an admin URL (the environment fallback); `None` when unparsable.
pub fn address_of(engine: Engine, url: &str) -> Option<ServerAddress> {
    let u = AdminUrl::parse(url)?;
    Some(ServerAddress {
        host: u.host,
        port: u.port.unwrap_or_else(|| default_port(engine)),
        user: u.user,
    })
}

fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> ServerConfig {
        ServerConfig {
            host: "db.example.com".into(),
            port: 3307,
            user: "root".into(),
            password: "p@ss:w/rd?#%".into(),
        }
    }

    #[test]
    fn validates_fields() {
        assert!(cfg().validate().is_ok());
        let bad = |f: fn(&mut ServerConfig)| {
            let mut c = cfg();
            f(&mut c);
            c.validate().is_err()
        };
        assert!(bad(|c| c.host = "".into()));
        assert!(bad(|c| c.host = "a b".into()));
        assert!(bad(|c| c.host = "db/x".into()));
        assert!(bad(|c| c.port = 0));
        assert!(bad(|c| c.user = "".into()));
        assert!(bad(|c| c.user = "a\nb".into()));
        assert!(bad(|c| c.password = "".into()));
        assert!(bad(|c| c.password = "x".repeat(257)));
        let mut c = cfg();
        c.host = "::1".into();
        assert!(c.validate().is_ok());
    }

    #[test]
    fn url_round_trips_special_characters() {
        let url = cfg().admin_url(Engine::Mysql);
        assert!(url.starts_with("mysql://root:p%40ss%3Aw%2Frd%3F%23%25@db.example.com:3307/"));
        let u = AdminUrl::parse(&url).unwrap();
        assert_eq!(
            (u.user.as_str(), u.password.as_str()),
            ("root", "p@ss:w/rd?#%")
        );
        assert_eq!((u.host.as_str(), u.port), ("db.example.com", Some(3307)));
        let pg = cfg().admin_url(Engine::Postgres);
        assert!(pg.starts_with("postgres://") && pg.ends_with(":3307/postgres"));
    }

    #[test]
    fn ipv6_host_is_bracketed() {
        let mut c = cfg();
        c.host = "::1".into();
        let a = address_of(Engine::Mysql, &c.admin_url(Engine::Mysql)).unwrap();
        assert_eq!((a.host.as_str(), a.port), ("::1", 3307));
    }

    #[test]
    fn address_uses_default_port_and_hides_password() {
        let a = address_of(Engine::Postgres, "postgres://pg:secret@db/postgres").unwrap();
        assert_eq!(a.port, 5432);
        assert!(!format!("{a:?}{:?}", cfg()).contains("secret"));
        assert!(!format!("{:?}", cfg()).contains("p@ss"));
    }
}
