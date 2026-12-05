//! Temporary database accounts for the one-click database web UI login (`docs/features.md`, databases).
//!
//! An account is limited to one customer database, has the same rights on it as the customer's
//! own account, a small connection limit and a random password, and lives for minutes. Its name
//! carries its expiry (`mt_tmp_<unix seconds, 8 hex>_<8 random hex>`), so the sweep needs no
//! bookkeeping: every account with this prefix whose expiry has passed is dropped, also after a
//! crash or when the panel database was restored. Customer accounts (`m<id>_<name>`) can never
//! collide with this prefix, and only names that parse here are ever dropped.

use serde::Serialize;

use super::{DbError, Engine};

/// Every temporary account name starts with this.
pub const PREFIX: &str = "mt_tmp_";

/// Simultaneous connections of a temporary account (the web UI opens one per request).
pub const MAX_TEMP_CONNECTIONS: u32 = 5;

/// How long the account a database dump logs in as is valid at most. The dump drops it when it
/// ends; this is the margin for a long backup and the bound for one a crash left behind (the
/// sweep drops it after that).
pub const DUMP_ACCOUNT_SECONDS: i64 = 12 * 3600;

/// When a temporary account made now for a dump expires (Unix seconds).
pub fn dump_expiry() -> i64 {
    chrono::Utc::now().timestamp() + DUMP_ACCOUNT_SECONDS
}

/// A created temporary account. The password is only ever handed to the web UI login token.
#[derive(Clone, Serialize)]
pub struct TempAccount {
    pub engine: Engine,
    pub database: String,
    pub user: String,
    #[serde(skip)]
    pub password: String,
    /// Unix seconds.
    pub expires_at: i64,
}

impl std::fmt::Debug for TempAccount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "TempAccount({} on {})", self.user, self.database)
    }
}

/// A fresh account name that expires at `expires_at` (Unix seconds).
pub fn new_name(expires_at: i64) -> Result<String, DbError> {
    let expiry = u32::try_from(expires_at)
        .map_err(|_| DbError::InvalidName(format!("expiry: {expires_at}")))?;
    let mut random = [0u8; 4];
    getrandom::fill(&mut random).map_err(|e| DbError::Server(e.to_string()))?;
    Ok(format!(
        "{PREFIX}{expiry:08x}_{:08x}",
        u32::from_be_bytes(random)
    ))
}

/// The expiry encoded in a temporary account name; `None` for any other name, so the sweep
/// can never touch a customer or system account.
pub fn expiry_of(name: &str) -> Option<i64> {
    let rest = name.strip_prefix(PREFIX)?;
    let (expiry, random) = rest.split_once('_')?;
    let hex = |s: &str| s.len() == 8 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    if !hex(expiry) || !hex(random) {
        return None;
    }
    i64::from_str_radix(expiry, 16).ok()
}

/// True for a well-formed temporary account name whose expiry is at or before `now`.
pub fn is_expired(name: &str, now: i64) -> bool {
    expiry_of(name).is_some_and(|expiry| expiry <= now)
}

/// Refuses anything that is not a name made by [`new_name`] (it is inlined into SQL as an
/// identifier, quoted as a second layer).
pub fn check_name(name: &str) -> Result<(), DbError> {
    expiry_of(name)
        .map(|_| ())
        .ok_or_else(|| DbError::InvalidName(format!("not a temporary account: {name}")))
}

/// PostgreSQL `VALID UNTIL` literal (UTC) for Unix seconds.
pub fn pg_valid_until(expires_at: i64) -> String {
    chrono::DateTime::from_timestamp(expires_at, 0)
        .unwrap_or_default()
        .format("%Y-%m-%d %H:%M:%S+00")
        .to_string()
}

/// `host[:port]` as the web UIs expect the server (IPv6 literals in brackets).
pub fn adminer_server(host: &str, port: u16) -> String {
    if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_carry_their_expiry() {
        let name = new_name(1_800_000_000).unwrap();
        assert!(name.starts_with("mt_tmp_6b49d200_"), "{name}");
        assert_eq!(name.len(), PREFIX.len() + 8 + 1 + 8);
        assert_eq!(expiry_of(&name), Some(1_800_000_000));
        assert_ne!(new_name(1).unwrap(), new_name(1).unwrap());
        assert!(new_name(-1).is_err());
    }

    #[test]
    fn only_our_names_parse() {
        assert_eq!(expiry_of("mt_tmp_00000010_deadbeef"), Some(16));
        for bad in [
            "",
            "m42_shop",
            "root",
            "mt_tmp_",
            "mt_tmp_0000001_deadbeef",
            "mt_tmp_00000010_deadbee",
            "mt_tmp_00000010_deadbeeF",
            "mt_tmp_00000010_deadbeef_x",
            "mt_tmp_0000001g_deadbeef",
            "xmt_tmp_00000010_deadbeef",
            "mt_tmp_00000010_deadbeef'; DROP USER x;--",
        ] {
            assert_eq!(expiry_of(bad), None, "{bad}");
            assert!(check_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn expiry_decides() {
        let name = "mt_tmp_00000010_deadbeef";
        assert!(!is_expired(name, 15));
        assert!(is_expired(name, 16));
        assert!(is_expired(name, 17));
        assert!(!is_expired("m42_shop", i64::MAX));
    }

    #[test]
    fn valid_until_literal() {
        assert_eq!(pg_valid_until(1_800_000_000), "2027-01-15 08:00:00+00");
        assert_eq!(pg_valid_until(0), "1970-01-01 00:00:00+00");
    }

    #[test]
    fn server_field() {
        assert_eq!(adminer_server("127.0.0.1", 3306), "127.0.0.1:3306");
        assert_eq!(adminer_server("::1", 5432), "[::1]:5432");
    }
}
