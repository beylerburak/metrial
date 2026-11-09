//! Whether a database server change leaves customer databases behind. A server is its
//! (host, port); the admin user and password are not part of its identity. Pure, so the
//! decision is unit-tested without a database.

use serde::Serialize;

use crate::core::CoreError;

/// Where a server is: host and port only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Endpoint {
    pub host: String,
    pub port: u16,
}

impl Endpoint {
    pub fn new(host: &str, port: u16) -> Self {
        Self {
            host: host.trim().to_string(),
            port,
        }
    }

    /// `host:port`, IPv6 literals in brackets.
    pub fn display(&self) -> String {
        let host = self.host.trim_start_matches('[').trim_end_matches(']');
        if host.contains(':') {
            format!("[{host}]:{}", self.port)
        } else {
            format!("{host}:{}", self.port)
        }
    }
}

/// Lowercase, without IPv6 brackets or a trailing dot; the loopback names are one host.
fn canonical_host(host: &str) -> String {
    let h = host
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    match h.as_str() {
        "localhost" | "127.0.0.1" | "::1" => "localhost".into(),
        _ => h,
    }
}

/// The same server: same port and the same host (case-insensitive, loopback aliases equal).
pub(super) fn same_server(a: &Endpoint, b: &Endpoint) -> bool {
    a.port == b.port && canonical_host(&a.host) == canonical_host(&b.host)
}

/// A customer database of an engine, for listings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ServerDatabase {
    pub name: String,
    pub subscription_id: i64,
    pub domain: String,
}

/// A customer database that stays on the old server after a forced change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LeftBehind {
    pub name: String,
    pub subscription_id: i64,
    pub domain: String,
    /// The old server, `host:port`.
    pub server: String,
}

/// Names shown in a refusal before "and N more".
const NAMES_SHOWN: usize = 10;

fn names(databases: &[ServerDatabase]) -> String {
    let mut text = databases
        .iter()
        .take(NAMES_SHOWN)
        .map(|d| d.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    if databases.len() > NAMES_SHOWN {
        text.push_str(&format!(" and {} more", databases.len() - NAMES_SHOWN));
    }
    text
}

/// Whether going from `current` to `next` moves away from the server the databases are on.
/// No current server (none configured) is not a change: nothing can be left behind on it.
pub(super) fn changes_server(current: Option<&Endpoint>, next: &Endpoint) -> bool {
    current.is_some_and(|c| !same_server(c, next))
}

/// The decision for a write that makes `next` the effective server (`None`: no server at
/// all, i.e. a clear without an environment fallback). `Ok` holds the databases left on the
/// old server (empty when nothing changes); `Err` is the refusal.
pub(super) fn decide(
    current: Option<&Endpoint>,
    next: Option<&Endpoint>,
    databases: &[ServerDatabase],
    force: bool,
) -> Result<Vec<LeftBehind>, CoreError> {
    if databases.is_empty() {
        return Ok(Vec::new());
    }
    let Some(next) = next else {
        // No escape: without any server the databases cannot be managed at all.
        return Err(CoreError::conflict(format!(
            "{} customer database(s) still use this server; remove them first",
            databases.len()
        )));
    };
    let Some(old) = current.filter(|_| changes_server(current, next)) else {
        return Ok(Vec::new());
    };
    if !force {
        return Err(CoreError::conflict(format!(
            "{} customer database(s) are on the current server {} ({}); switching to {} leaves \
             them behind. Remove them first, or force the change",
            databases.len(),
            old.display(),
            names(databases),
            next.display()
        )));
    }
    let server = old.display();
    Ok(databases
        .iter()
        .map(|d| LeftBehind {
            name: d.name.clone(),
            subscription_id: d.subscription_id,
            domain: d.domain.clone(),
            server: server.clone(),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ep(host: &str, port: u16) -> Endpoint {
        Endpoint::new(host, port)
    }

    fn dbs(n: usize) -> Vec<ServerDatabase> {
        (0..n)
            .map(|i| ServerDatabase {
                name: format!("m1_db{i}"),
                subscription_id: 1,
                domain: "example.com".into(),
            })
            .collect()
    }

    #[test]
    fn host_is_case_insensitive() {
        assert!(same_server(
            &ep("DB1.Example.com", 3306),
            &ep("db1.example.com", 3306)
        ));
        assert!(same_server(
            &ep(" db1.example.com. ", 3306),
            &ep("db1.example.com", 3306)
        ));
    }

    #[test]
    fn loopback_aliases_are_one_host() {
        for a in ["localhost", "127.0.0.1", "::1", "[::1]", "LOCALHOST"] {
            for b in ["localhost", "127.0.0.1", "::1"] {
                assert!(same_server(&ep(a, 5432), &ep(b, 5432)), "{a} vs {b}");
            }
        }
        assert!(!same_server(&ep("127.0.0.2", 5432), &ep("localhost", 5432)));
    }

    #[test]
    fn port_change_is_a_change() {
        assert!(!same_server(&ep("db", 3306), &ep("db", 3307)));
        assert!(changes_server(Some(&ep("db", 3306)), &ep("db", 3307)));
        assert!(!changes_server(None, &ep("db", 3307)));
    }

    #[test]
    fn display_brackets_ipv6() {
        assert_eq!(ep("::1", 5432).display(), "[::1]:5432");
        assert_eq!(ep("[fd00::2]", 5432).display(), "[fd00::2]:5432");
        assert_eq!(ep("db", 3306).display(), "db:3306");
    }

    #[test]
    fn same_server_is_never_refused() {
        // New password or admin user: same host and port.
        let left = decide(
            Some(&ep("localhost", 3306)),
            Some(&ep("127.0.0.1", 3306)),
            &dbs(3),
            false,
        );
        assert_eq!(left.unwrap(), vec![]);
    }

    #[test]
    fn no_databases_is_never_refused() {
        assert!(
            decide(Some(&ep("a", 1)), Some(&ep("b", 2)), &[], false)
                .unwrap()
                .is_empty()
        );
        assert!(
            decide(Some(&ep("a", 1)), None, &[], false)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn other_server_is_refused_with_names_and_code() {
        let err = decide(
            Some(&ep("db1", 3306)),
            Some(&ep("db2", 3306)),
            &dbs(2),
            false,
        )
        .unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("2 customer database(s)"), "{msg}");
        assert!(msg.contains("m1_db0, m1_db1"), "{msg}");
        assert!(
            msg.contains("db1:3306") && msg.contains("db2:3306"),
            "{msg}"
        );
        let code = err.code();
        assert_eq!(code.code, "database_server_in_use");
        assert_eq!(code.limit, Some(2));
    }

    #[test]
    fn long_name_lists_are_cut() {
        let err = decide(
            Some(&ep("db1", 3306)),
            Some(&ep("db2", 3306)),
            &dbs(12),
            false,
        )
        .unwrap_err();
        assert!(err.to_string().contains("and 2 more"));
    }

    #[test]
    fn force_lists_what_stays_behind() {
        let left = decide(
            Some(&ep("db1", 3306)),
            Some(&ep("db2", 3306)),
            &dbs(2),
            true,
        )
        .unwrap();
        assert_eq!(left.len(), 2);
        assert_eq!(left[0].name, "m1_db0");
        assert_eq!(left[0].server, "db1:3306");
        assert_eq!(left[0].domain, "example.com");
    }

    #[test]
    fn environment_fallback_at_another_address_needs_force() {
        // A clear: the panel server goes, the environment server takes over.
        let panel = ep("panel.db", 3306);
        let env = ep("localhost", 3306);
        assert!(decide(Some(&panel), Some(&env), &dbs(1), false).is_err());
        assert_eq!(
            decide(Some(&panel), Some(&env), &dbs(1), true)
                .unwrap()
                .len(),
            1
        );
        // The environment points at the same server: nothing is left behind.
        let same = ep("PANEL.db", 3306);
        assert!(
            decide(Some(&panel), Some(&same), &dbs(1), false)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn no_fallback_has_no_force_escape() {
        let err = decide(Some(&ep("db1", 3306)), None, &dbs(1), true).unwrap_err();
        assert!(err.to_string().contains("still use this server"));
        assert_eq!(err.code().code, "database_server_required");
    }

    #[test]
    fn no_current_server_is_not_a_change() {
        assert!(
            decide(None, Some(&ep("db2", 3306)), &dbs(1), false)
                .unwrap()
                .is_empty()
        );
    }
}
