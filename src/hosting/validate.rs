use std::io;

/// Hostname made of dot-separated labels of `[a-z0-9-]`, as stored and rendered into configs.
pub fn valid_domain(d: &str) -> bool {
    d.len() <= 253
        && d.contains('.')
        && d.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        })
}

/// Linux account name: `[a-z_][a-z0-9_-]{0,31}`, minus accounts the panel must never adopt.
pub fn valid_sys_user(u: &str) -> bool {
    const RESERVED: [&str; 6] = ["root", "www-data", "nobody", "daemon", "nginx", "postgres"];
    let mut chars = u.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && u.len() <= 32
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
        && !RESERVED.contains(&u)
}

/// `<major>.<minor>`, e.g. `8.3`. The value ends up in paths and commands.
pub fn valid_php_version(v: &str) -> bool {
    let mut parts = v.split('.');
    let num = |p: Option<&str>| {
        p.is_some_and(|p| !p.is_empty() && p.len() <= 2 && p.bytes().all(|b| b.is_ascii_digit()))
    };
    num(parts.next()) && num(parts.next()) && parts.next().is_none()
}

pub fn invalid(what: &str, value: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("invalid {what}: {value}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domains() {
        assert!(valid_domain("a.test"));
        assert!(valid_domain("my-site.example.com"));
        assert!(!valid_domain("nodot"));
        assert!(!valid_domain("a..test"));
        assert!(!valid_domain("-a.test"));
        assert!(!valid_domain("a.test/../x"));
        assert!(!valid_domain("A.test"));
        assert!(!valid_domain("a b.test"));
    }

    #[test]
    fn sys_users() {
        assert!(valid_sys_user("m42"));
        assert!(valid_sys_user("_svc-1"));
        assert!(!valid_sys_user(""));
        assert!(!valid_sys_user("42m"));
        assert!(!valid_sys_user("root"));
        assert!(!valid_sys_user("M42"));
        assert!(!valid_sys_user("a;rm"));
        assert!(!valid_sys_user(&"a".repeat(33)));
        assert!(valid_sys_user(&"a".repeat(32)));
    }

    #[test]
    fn php_versions() {
        assert!(valid_php_version("8.3"));
        assert!(valid_php_version("10.12"));
        assert!(!valid_php_version("8"));
        assert!(!valid_php_version("8.3.1"));
        assert!(!valid_php_version("8.x"));
        assert!(!valid_php_version("../8"));
    }
}
