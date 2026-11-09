//! Allowlists for everything that ends up in a mail config file, a sieve script or a path.

use crate::hosting::valid_domain;

/// Most targets of one alias or catch-all.
pub const MAX_TARGETS: usize = 50;
/// Longest auto-reply subject and body.
pub const MAX_SUBJECT: usize = 200;
pub const MAX_BODY: usize = 4000;

/// Local part of a hosted mailbox or alias: `[a-z0-9._-]`, 1..=64, no leading/trailing dot,
/// no `..`. It becomes a maildir folder name and a map key, so it is deliberately narrow.
pub fn valid_local_part(l: &str) -> bool {
    (1..=64).contains(&l.len())
        && l.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
        && !l.starts_with('.')
        && !l.ends_with('.')
        && !l.starts_with('-')
        && !l.contains("..")
}

/// A target address (local or anywhere): lowercase, `local@domain`, local part of
/// `[a-z0-9._%+=-]` (plus addressing allowed), no separators that a map or sieve would split on.
pub fn valid_target(addr: &str) -> bool {
    let Some((local, domain)) = addr.rsplit_once('@') else {
        return false;
    };
    addr.len() <= 254
        && (1..=64).contains(&local.len())
        && local
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._%+=-".contains(&b))
        && !local.starts_with('.')
        && !local.ends_with('.')
        && !local.contains("..")
        && valid_domain(domain)
}

/// Splits a hosted address into `(local, domain)` when both parts are valid.
pub fn split_address(addr: &str) -> Option<(String, String)> {
    let addr = addr.trim().to_lowercase();
    let (local, domain) = addr.rsplit_once('@')?;
    (valid_local_part(local) && valid_domain(domain)).then(|| (local.into(), domain.into()))
}

/// DKIM selector: one DNS label of `[a-z0-9-]`.
pub fn valid_selector(s: &str) -> bool {
    (1..=63).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !s.starts_with('-')
        && !s.ends_with('-')
}

/// A stored password hash as rendered into the Dovecot passwd-file: a `{SCHEME}` prefix and
/// no character that the file format or a line break would split on.
pub fn valid_password_hash(h: &str) -> bool {
    h.starts_with("{ARGON2ID}$argon2id$")
        && h.len() <= 512
        && h.bytes()
            .all(|b| b.is_ascii_graphic() && b != b':' && b != b'#')
}

/// Auto-reply subject: one line, bounded.
pub fn valid_subject(s: &str) -> bool {
    s.chars().count() <= MAX_SUBJECT && !s.chars().any(char::is_control)
}

/// Auto-reply body: bounded, no control characters except newline and tab.
pub fn valid_body(s: &str) -> bool {
    s.chars().count() <= MAX_BODY
        && !s
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\t' && c != '\r')
}

/// A sieve quoted string: `\` and `"` escaped, CRLF normalised to LF.
pub fn sieve_quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.replace("\r\n", "\n").chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\r' => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_parts() {
        for ok in ["info", "a", "first.last", "a_b-c", "x1"] {
            assert!(valid_local_part(ok), "{ok}");
        }
        for bad in [
            "", ".a", "a.", "a..b", "-a", "A", "a b", "a+b", "a/b", "a@b", "../x", "a:b",
        ] {
            assert!(!valid_local_part(bad), "{bad}");
        }
        assert!(!valid_local_part(&"a".repeat(65)));
    }

    #[test]
    fn targets() {
        assert!(valid_target("bob@example.com"));
        assert!(valid_target("bob+tag@example.com"));
        assert!(!valid_target("bob@localhost"));
        assert!(!valid_target("Bob@example.com"));
        assert!(!valid_target("a,b@example.com"));
        assert!(!valid_target("a b@example.com"));
        assert!(!valid_target("@example.com"));
        assert!(!valid_target("a\n@example.com"));
        assert!(!valid_target("example.com"));
    }

    #[test]
    fn addresses_and_selectors() {
        assert_eq!(
            split_address(" Info@A.test "),
            Some(("info".into(), "a.test".into()))
        );
        assert_eq!(split_address("in fo@a.test"), None);
        assert_eq!(split_address("info"), None);
        assert!(valid_selector("m202611051200"));
        assert!(!valid_selector("a.b"));
        assert!(!valid_selector(""));
    }

    #[test]
    fn hashes_and_texts() {
        assert!(valid_password_hash(
            "{ARGON2ID}$argon2id$v=19$m=19456,t=2,p=1$c2FsdA$aGFzaA"
        ));
        assert!(!valid_password_hash("{PLAIN}secret"));
        assert!(!valid_password_hash("{ARGON2ID}$argon2id$a:b"));
        assert!(!valid_password_hash("{ARGON2ID}$argon2id$a\nb"));
        assert!(valid_subject("Out of office"));
        assert!(!valid_subject("a\nb"));
        assert!(valid_body("Hi,\n\tback on Monday.\r\n"));
        assert!(!valid_body("a\0b"));
        assert!(!valid_body(&"x".repeat(MAX_BODY + 1)));
    }

    #[test]
    fn sieve_strings() {
        assert_eq!(sieve_quote(r#"say "hi" \o/"#), r#""say \"hi\" \\o/""#);
        assert_eq!(sieve_quote("a\r\nb"), "\"a\nb\"");
    }
}
