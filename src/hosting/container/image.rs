//! Image references for the `image` source. Only the plain registry form is accepted
//! (`[registry[:port]/]name[/name...][:tag][@sha256:<64 hex>]`); transports (`docker://`,
//! `oci-archive:`, `containers-storage:`), options and local registries are refused. The result
//! is fully qualified (`docker.io/library/nginx:latest`) so Podman never has to resolve a short
//! name (which fails without a TTY).

use std::io;

use super::super::validate::invalid;

const MAX_LEN: usize = 255;

/// The normalized reference, or `InvalidInput`.
pub fn normalize(raw: &str) -> io::Result<String> {
    let s = raw.trim();
    let bad = || invalid("image", if s.len() > 80 { &s[..80] } else { s });
    if s.is_empty() || s.len() > MAX_LEN || !s.is_ascii() {
        return Err(bad());
    }
    let (rest, digest) = match s.split_once('@') {
        Some((r, d)) => {
            let hex = d.strip_prefix("sha256:").ok_or_else(bad)?;
            if hex.len() != 64
                || !hex
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            {
                return Err(bad());
            }
            (r, Some(d))
        }
        None => (s, None),
    };
    // The tag is after the last ':' that follows the last '/'.
    let slash = rest.rfind('/').map_or(0, |i| i + 1);
    let (name, tag) = match rest[slash..].rfind(':') {
        Some(i) => (&rest[..slash + i], Some(&rest[slash + i + 1..])),
        None => (rest, None),
    };
    if let Some(t) = tag
        && !valid_tag(t)
    {
        return Err(bad());
    }
    let mut parts: Vec<&str> = name.split('/').collect();
    let registry = if parts.len() > 1 && looks_like_registry(parts[0]) {
        let r = parts.remove(0);
        if !valid_registry(r) {
            return Err(bad());
        }
        r.to_string()
    } else {
        "docker.io".to_string()
    };
    if parts.is_empty() || !parts.iter().all(|p| valid_component(p)) {
        return Err(bad());
    }
    if registry == "docker.io" && parts.len() == 1 {
        parts.insert(0, "library");
    }
    let mut out = format!("{registry}/{}", parts.join("/"));
    match (tag, digest) {
        (Some(t), _) => out.push_str(&format!(":{t}")),
        (None, None) => out.push_str(":latest"),
        (None, Some(_)) => {}
    }
    if let Some(d) = digest {
        out.push('@');
        out.push_str(d);
    }
    if out.len() > MAX_LEN {
        return Err(bad());
    }
    Ok(out)
}

/// A first component is a registry when it has a dot or a port, as in Docker's rules.
fn looks_like_registry(p: &str) -> bool {
    p.contains('.') || p.contains(':') || p == "localhost"
}

/// `host[:port]`: DNS labels, no local or literal-IP registries.
fn valid_registry(r: &str) -> bool {
    let (host, port) = match r.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (r, None),
    };
    if let Some(p) = port
        && !(p.parse::<u16>().is_ok_and(|n| n > 0) && p.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    let lower = host.to_ascii_lowercase();
    if lower == "localhost"
        || lower.ends_with(".localhost")
        || lower.parse::<std::net::IpAddr>().is_ok()
    {
        return false;
    }
    host.len() <= 253
        && host.contains('.')
        && !host
            .split('.')
            .next_back()
            .is_some_and(|tld| tld.bytes().all(|b| b.is_ascii_digit()))
        && host.split('.').all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

/// `[a-z0-9]+((\.|_|__|-+)[a-z0-9]+)*`
fn valid_component(p: &str) -> bool {
    let b = p.as_bytes();
    if b.is_empty() || b.len() > 128 {
        return false;
    }
    let alnum = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit();
    if !alnum(b[0]) || !alnum(b[b.len() - 1]) {
        return false;
    }
    let mut i = 0;
    while i < b.len() {
        if alnum(b[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < b.len() && !alnum(b[i]) {
            i += 1;
        }
        let sep = &p[start..i];
        if !(sep == "." || sep == "_" || sep == "__" || sep.bytes().all(|c| c == b'-')) {
            return false;
        }
    }
    true
}

/// `[A-Za-z0-9_][A-Za-z0-9_.-]{0,127}`
fn valid_tag(t: &str) -> bool {
    let mut chars = t.chars();
    t.len() <= 128
        && chars
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_good_references() {
        for (raw, want) in [
            ("nginx", "docker.io/library/nginx:latest"),
            (" nginx:1.27-alpine ", "docker.io/library/nginx:1.27-alpine"),
            ("bitnami/redis:7", "docker.io/bitnami/redis:7"),
            ("ghcr.io/owner/app:v1.2.3", "ghcr.io/owner/app:v1.2.3"),
            (
                "registry.example.com:5000/team/app",
                "registry.example.com:5000/team/app:latest",
            ),
            (
                "quay.io/a/b/c_d__e-f.g:latest",
                "quay.io/a/b/c_d__e-f.g:latest",
            ),
        ] {
            assert_eq!(normalize(raw).unwrap(), want, "{raw}");
        }
        let d = format!("ghcr.io/o/a@sha256:{}", "a".repeat(64));
        assert_eq!(normalize(&d).unwrap(), d);
        let td = format!("o/a:1@sha256:{}", "0".repeat(64));
        assert_eq!(
            normalize(&td).unwrap(),
            format!("docker.io/o/a:1@sha256:{}", "0".repeat(64))
        );
    }

    #[test]
    fn refuses_everything_else() {
        for raw in [
            "",
            "docker://nginx",
            "oci-archive:/tmp/x.tar",
            "containers-storage:localhost/x",
            "dir:/etc",
            "--privileged",
            "-v/:/host nginx",
            "nginx latest",
            "Nginx",
            "nginx:",
            "nginx:-x",
            "nginx@sha256:abc",
            "localhost/app",
            "localhost:5000/app",
            "127.0.0.1:5000/app",
            "[::1]:5000/app",
            "10.0.0.1/app",
            "a..b/app",
            "ghcr.io//app",
            "app/",
            "app/../etc",
            "ünïcode",
            "ngi\nnx",
        ] {
            assert!(normalize(raw).is_err(), "{raw:?} must be refused");
        }
        assert!(normalize(&format!("a/{}", "b".repeat(300))).is_err());
    }
}
