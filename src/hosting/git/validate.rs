//! Strict checks for what a user may enter as repository URL and branch. Both end up as
//! arguments of git commands, so anything unusual is refused rather than escaped.

use std::{io, path::Path};

use super::SHARED_DIR;

/// Most persistent paths per site. The publish path validator also caps each at 200 bytes.
const MAX_SHARED_PATHS: usize = 20;

pub fn validate_shared_paths(paths: &[String]) -> io::Result<()> {
    if paths.len() > MAX_SHARED_PATHS {
        return Err(io::Error::other(format!(
            "at most {MAX_SHARED_PATHS} shared paths are allowed"
        )));
    }
    for (i, path) in paths.iter().enumerate() {
        if path == "." || !super::build::valid_publish_dir(path) {
            return Err(io::Error::other(format!(
                "shared path {} must be a relative path of at most 200 bytes without dot or .git segments",
                i + 1
            )));
        }
        for other in &paths[..i] {
            if Path::new(path).starts_with(other) || Path::new(other).starts_with(path) {
                return Err(io::Error::other(format!(
                    "shared paths `{path}` and `{other}` overlap"
                )));
            }
        }
    }
    Ok(())
}

pub fn validate_shared_roots(paths: &[String], docroot: &str, publish: &str) -> io::Result<()> {
    if !paths.is_empty() && Path::new(docroot).starts_with(SHARED_DIR) {
        return Err(io::Error::other(
            "the document root overlaps the shared directory",
        ));
    }
    if paths.iter().any(|p| Path::new(publish).starts_with(p)) {
        return Err(io::Error::other(
            "the publish directory overlaps a shared path",
        ));
    }
    Ok(())
}

fn url_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "._~:/@%+=,-".contains(c)
}

fn host_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '.' || c == '-'
}

/// `host` or `host:port` (no user info).
fn valid_host_port(authority: &str) -> bool {
    let (host, port) = match authority.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    !host.is_empty()
        && !host.starts_with(['.', '-'])
        && host.chars().all(host_char)
        && port
            .is_none_or(|p| !p.is_empty() && p.len() <= 5 && p.bytes().all(|b| b.is_ascii_digit()))
}

/// `user@host` where `user` is a plain account name.
fn valid_user_host(s: &str) -> bool {
    s.split_once('@').is_some_and(|(user, host)| {
        !user.is_empty()
            && !user.starts_with('-')
            && user
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
            && valid_host_port(host)
    })
}

/// Accepted forms: `https://host/path`, `ssh://[user@]host[:port]/path`, `user@host:path`
/// and, only with `allow_file`, `file:///path`. Everything else (`ext::`, `http:`, `git:`, plain
/// paths, credentials in the URL, whitespace, leading `-`) is refused.
pub fn valid_repo_url(url: &str, allow_file: bool) -> bool {
    if url.is_empty() || url.len() > 2048 || url.starts_with('-') || !url.chars().all(url_char) {
        return false;
    }
    if let Some(rest) = url.strip_prefix("https://") {
        return rest
            .split_once('/')
            .is_some_and(|(authority, path)| valid_host_port(authority) && !path.is_empty());
    }
    if let Some(rest) = url.strip_prefix("ssh://") {
        return rest.split_once('/').is_some_and(|(authority, path)| {
            let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
            let user_ok = authority
                .rsplit_once('@')
                .is_none_or(|(u, _)| valid_user_host(&format!("{u}@{host}")));
            user_ok && valid_host_port(host) && !path.is_empty()
        });
    }
    if let Some(rest) = url.strip_prefix("file://") {
        return allow_file && rest.starts_with('/') && rest.len() > 1;
    }
    if url.contains("://") {
        return false;
    }
    // scp-like `user@host:path`
    url.split_once(':').is_some_and(|(user_host, path)| {
        valid_user_host(user_host) && !path.is_empty() && !path.starts_with(':')
    })
}

/// A branch name made of ref-safe characters only: no leading `-` or `/`, no `..`, `//`,
/// trailing `/`, `.` or `.lock`, and no component starting with `.`.
pub fn valid_branch(branch: &str) -> bool {
    !branch.is_empty()
        && branch.len() <= 100
        && !branch.starts_with(['-', '/'])
        && !branch.ends_with(['/', '.'])
        && !branch.ends_with(".lock")
        && !branch.contains("..")
        && !branch.contains("//")
        && branch.split('/').all(|part| !part.starts_with('.'))
        && branch
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._/-".contains(c))
}

/// A repository subdirectory: `""` (the root) or a relative path of `[A-Za-z0-9._-]`
/// components without `.`, `..`, `.git` or empty parts.
pub fn valid_subdir(dir: &str) -> bool {
    dir.is_empty() || (dir != "." && super::build::valid_publish_dir(dir))
}

/// What a user typed as subdirectory: trimmed, without `./`, leading or trailing `/`; `.` is
/// the root (`""`).
pub fn normalize_subdir(dir: &str) -> String {
    let mut d = dir.trim().trim_start_matches('/');
    while let Some(rest) = d.strip_prefix("./") {
        d = rest;
    }
    let d = d.trim_end_matches('/');
    if d == "." { String::new() } else { d.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_paths_are_bounded_relative_and_disjoint() {
        let paths = |values: &[&str]| values.iter().map(|p| p.to_string()).collect::<Vec<_>>();
        assert!(
            validate_shared_paths(&paths(&["uploads", "data/app.db", ".env", "data-old"])).is_ok()
        );
        assert!(validate_shared_paths(&[]).is_ok());
        for bad in [
            "",
            ".",
            "..",
            "/abs",
            "../escape",
            "a/../b",
            "a/./b",
            ".git",
            "a/.git/x",
            "x//y",
            "x/",
            "a b",
            "a\\b",
            &"a".repeat(201),
        ] {
            assert!(validate_shared_paths(&paths(&[bad])).is_err(), "{bad:?}");
        }
        for bad in [
            &["data", "data"][..],
            &["data", "data/file"],
            &["data/file", "data"],
        ] {
            assert!(validate_shared_paths(&paths(bad)).is_err(), "{bad:?}");
        }
        assert!(
            validate_shared_paths(&(0..21).map(|i| format!("path-{i}")).collect::<Vec<_>>())
                .is_err()
        );
        let paths = paths(&["data"]);
        assert!(validate_shared_roots(&paths, "sites/shop", "dist").is_ok());
        assert!(validate_shared_roots(&paths, "shared/site", ".").is_err());
        assert!(validate_shared_roots(&paths, "httpdocs", "data/dist").is_err());
    }

    #[test]
    fn accepts_the_supported_url_forms() {
        for url in [
            "https://github.com/acme/site.git",
            "https://gitlab.example.com:8443/group/sub/site.git",
            "git@github.com:acme/site.git",
            "deploy@git.example.com:/srv/git/site.git",
            "ssh://git@github.com/acme/site.git",
            "ssh://git.example.com:2222/acme/site.git",
        ] {
            assert!(valid_repo_url(url, false), "{url}");
        }
    }

    #[test]
    fn refuses_dangerous_or_unsupported_urls() {
        for url in [
            "",
            "-oProxyCommand=x",
            "--upload-pack=x",
            "ext::sh -c id",
            "ext::sh%20-c%20id",
            "http://github.com/a/b.git",
            "git://github.com/a/b.git",
            "ftp://x.test/a",
            "/srv/git/site.git",
            "github.com:acme/site.git",
            "https://user:token@github.com/a/b.git",
            "https://github.com",
            "https:///a/b",
            "https://-evil.test/a",
            "https://github.com/a b.git",
            "https://github.com/a\nb",
            "https://github.com/a;id",
            "https://github.com/$(id)",
            "git@host::x",
            "git@host:",
            "-git@host:a",
            "ssh://-oProxyCommand=x@host/a",
            "https://host:abc/a",
        ] {
            assert!(!valid_repo_url(url, false), "{url:?}");
        }
    }

    #[test]
    fn file_urls_need_the_switch() {
        assert!(!valid_repo_url("file:///srv/repo.git", false));
        assert!(valid_repo_url("file:///srv/repo.git", true));
        assert!(!valid_repo_url("file://repo.git", true));
        assert!(!valid_repo_url("file:/srv/repo.git", true));
        // The switch never loosens the other rules.
        assert!(!valid_repo_url("ext::sh -c id", true));
        assert!(!valid_repo_url("file:///a b", true));
    }

    #[test]
    fn branches() {
        for ok in ["main", "release/1.2", "feature/new-thing_2", "v1.0.0", "a"] {
            assert!(valid_branch(ok), "{ok}");
        }
        for bad in [
            "",
            "-main",
            "/main",
            "main/",
            "a..b",
            "a//b",
            "main.lock",
            "main.",
            ".hidden",
            "a/.hidden",
            "a b",
            "a;b",
            "a@{1}",
            "a~1",
            "a^",
            "a:b",
            "a*",
            "a\\b",
            &"x".repeat(101),
        ] {
            assert!(!valid_branch(bad), "{bad:?}");
        }
    }

    #[test]
    fn subdirectories() {
        for ok in ["", "sites/alpha", "apps/web-1", "a.b"] {
            assert!(valid_subdir(ok), "{ok}");
        }
        for bad in [
            ".", "..", "../x", "a/../b", "/abs", "a//b", "a/", ".git", "a/.git", "a b",
        ] {
            assert!(!valid_subdir(bad), "{bad}");
        }
        assert_eq!(normalize_subdir(" ./sites/alpha/ "), "sites/alpha");
        assert_eq!(normalize_subdir("/sites/x"), "sites/x");
        assert_eq!(normalize_subdir("."), "");
        assert_eq!(normalize_subdir("./"), "");
        assert_eq!(normalize_subdir(""), "");
    }
}
