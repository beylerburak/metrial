//! Allowlists for domain values that end up in paths and nginx config.

use crate::hosting::git::SHARED_DIR;

/// Document root relative to the subscription home: 1-5 segments of `[A-Za-z0-9._-]`, no
/// hidden or dot segments, with `logs`, `repo` and `shared` reserved at the home root.
pub fn valid_docroot(rel: &str) -> bool {
    const RESERVED: [&str; 3] = ["logs", "repo", SHARED_DIR];
    let segments: Vec<&str> = rel.split('/').collect();
    rel.len() <= 200
        && (1..=5).contains(&segments.len())
        && !RESERVED.contains(&segments[0])
        && segments.iter().all(|s| {
            !s.is_empty()
                && !s.starts_with('.')
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
}

/// Redirect target: `http(s)://<host>[:port][/path?query#frag]` with a valid lower-case host
/// and only URL characters that are safe inside a double-quoted nginx string. Returns the
/// host on success.
pub fn redirect_host(url: &str) -> Option<&str> {
    if url.len() > 2000 {
        return None;
    }
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let (authority, tail) = match rest.find(['/', '?', '#']) {
        Some(i) => rest.split_at(i),
        None => (rest, ""),
    };
    let host = match authority.split_once(':') {
        Some((host, port)) => {
            let port: u16 = port.parse().ok()?;
            if port == 0 {
                return None;
            }
            host
        }
        None => authority,
    };
    let safe = |b: u8| b.is_ascii_alphanumeric() || b"-._~:/?#[]@!&'()*+,=%".contains(&b);
    (super::super::valid_domain(host) && tail.bytes().all(safe)).then_some(host)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docroots() {
        for ok in [
            "httpdocs",
            "shop.example.com",
            "httpdocs/shop",
            "sites/shared",
            "a/b/c/d/e",
            "public_html",
        ] {
            assert!(valid_docroot(ok), "{ok}");
        }
        for bad in [
            "",
            "/abs",
            "a//b",
            "../x",
            "a/../b",
            ".ssh",
            "a/.git",
            "logs",
            "logs/x",
            "repo",
            "shared",
            "shared/site",
            "a b",
            "a\nb",
            "a/b/c/d/e/f",
            "x$y",
            "x\"y",
            "a\\b",
            "a/",
        ] {
            assert!(!valid_docroot(bad), "{bad:?}");
        }
    }

    #[test]
    fn redirect_urls() {
        assert_eq!(redirect_host("https://example.com"), Some("example.com"));
        assert_eq!(
            redirect_host("http://new.example.com:8080/a/b?x=1&y=%20#top"),
            Some("new.example.com")
        );
        for bad in [
            "ftp://example.com",
            "https://",
            "https://Example.com",
            "https://exa mple.com",
            "https://example.com/\"; return 200",
            "https://example.com/$host",
            "https://example.com/a;b",
            "https://example.com/{x}",
            "https://example.com:0/",
            "https://example.com:99999/",
            "https://user@example.com/",
            "javascript:alert(1)",
            "https://example.com/a\nb",
        ] {
            assert_eq!(redirect_host(bad), None, "{bad:?}");
        }
    }
}
