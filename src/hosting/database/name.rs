//! Database and user naming. Every customer database is `<owner>_<suffix>` and has one
//! database user with the same name. Names are validated, never escaped, before they reach SQL;
//! quoting helpers are a second layer.

use super::DbError;

/// Longest full name: MySQL 5.7 limits user names to 32 characters.
pub const MAX_NAME_LEN: usize = 32;
const MAX_SUFFIX_LEN: usize = 24;

/// Subscription owner (`m42`): `[a-z][a-z0-9]*`. No underscore, so `m1_a_x` can never be
/// claimed by two owners (`m1` and `m1_a`).
pub fn valid_owner(owner: &str) -> bool {
    let mut chars = owner.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && owner.len() <= 12
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

/// The part after `<owner>_`: `[a-z0-9_]`, starting with a letter or digit.
pub fn valid_suffix(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_SUFFIX_LEN
        && s.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// `m42` + `shop` -> `m42_shop`.
pub fn full_name(owner: &str, suffix: &str) -> Result<String, DbError> {
    if !valid_owner(owner) {
        return Err(DbError::InvalidName(format!("owner: {owner}")));
    }
    if !valid_suffix(suffix) {
        return Err(DbError::InvalidName(format!("name: {suffix}")));
    }
    let name = format!("{owner}_{suffix}");
    if name.len() > MAX_NAME_LEN {
        return Err(DbError::InvalidName(format!("too long: {name}")));
    }
    Ok(name)
}

/// Checks that `name` is a valid full name belonging to `owner`.
pub fn check_owned(owner: &str, name: &str) -> Result<(), DbError> {
    let suffix = name
        .strip_prefix(owner)
        .and_then(|rest| rest.strip_prefix('_'))
        .ok_or_else(|| DbError::InvalidName(format!("{name} is not owned by {owner}")))?;
    full_name(owner, suffix).map(|_| ())
}

/// MySQL identifier: backtick-quoted.
pub fn quote_mysql(ident: &str) -> String {
    format!("`{}`", ident.replace('`', "``"))
}

/// PostgreSQL identifier: double-quoted.
pub fn quote_pg(ident: &str) -> String {
    format!("\"{}\"", ident.replace('"', "\"\""))
}

/// Escapes `_` and `%`, which are wildcards in MySQL `GRANT ... ON db.*` and in `LIKE`.
pub fn escape_like(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('_', "\\_")
        .replace('%', "\\%")
}

/// Strong random password of `[A-Za-z0-9]` (safe inside a SQL string literal), ~160 bits.
pub fn generate_password() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
    let mut buf = [0u8; 28];
    getrandom::fill(&mut buf).expect("system randomness");
    // The modulo bias (256 % 56) is negligible for 28 characters.
    let password: String = buf
        .iter()
        .map(|b| ALPHABET[*b as usize % ALPHABET.len()] as char)
        .collect();
    debug_assert!(safe_password(&password));
    password
}

/// Only passwords made of `[A-Za-z0-9]` may be inlined into SQL.
pub fn safe_password(p: &str) -> bool {
    !p.is_empty() && p.len() <= 64 && p.chars().all(|c| c.is_ascii_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_names() {
        assert_eq!(full_name("m42", "shop").unwrap(), "m42_shop");
        assert_eq!(full_name("m42", "wp_2").unwrap(), "m42_wp_2");
        assert!(full_name("m42", "").is_err());
        assert!(full_name("m42", "Shop").is_err());
        assert!(full_name("m42", "a-b").is_err());
        assert!(full_name("m42", "a`; DROP DATABASE x;--").is_err());
        assert!(full_name("m42", "_x").is_err());
        assert!(full_name("m4_2", "x").is_err());
        assert!(full_name("root; x", "x").is_err());
        assert!(full_name("m42", &"a".repeat(25)).is_err());
        assert!(full_name("m42", &"a".repeat(24)).is_ok());
    }

    #[test]
    fn ownership() {
        assert!(check_owned("m42", "m42_shop").is_ok());
        assert!(check_owned("m4", "m42_shop").is_err());
        assert!(check_owned("m42", "m42shop").is_err());
        assert!(check_owned("m42", "mysql").is_err());
        assert!(check_owned("m42", "m42_").is_err());
        assert!(check_owned("m42", "m42_a b").is_err());
    }

    #[test]
    fn quoting_and_escaping() {
        assert_eq!(quote_mysql("a`b"), "`a``b`");
        assert_eq!(quote_pg("a\"b"), "\"a\"\"b\"");
        assert_eq!(escape_like("m42_shop"), "m42\\_shop");
        assert_eq!(escape_like("a%b"), "a\\%b");
    }

    #[test]
    fn passwords() {
        let (a, b) = (generate_password(), generate_password());
        assert_eq!(a.len(), 28);
        assert_ne!(a, b);
        assert!(safe_password(&a));
        assert!(!safe_password("a'b"));
        assert!(!safe_password(""));
    }
}
