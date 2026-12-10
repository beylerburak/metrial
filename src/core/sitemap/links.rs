//! Link detection of the site map: pure functions that decide from variable values and config
//! files which database or service a part of a subscription uses.

use std::collections::BTreeSet;

/// Characters a token (a database name, a host name, a variable word) may contain.
fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '-')
}

/// The tokens of `value` with their byte ranges: runs of `[A-Za-z0-9_$-]`.
fn tokens(value: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in value.char_indices() {
        match (is_token_char(c), start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                out.push((s, i));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push((s, value.len()));
    }
    out
}

/// Whether one token of `value` equals the database name exactly (case-sensitive).
pub(super) fn names_database(value: &str, database: &str) -> bool {
    !database.is_empty() && tokens(value).iter().any(|&(a, b)| &value[a..b] == database)
}

/// Whether the variable `key=value` points at the service `name` of the same stack: a token
/// equal to it follows `@` or `//` (`postgres://u:p@db:5432/app`) or is followed by `:`
/// (`redis:6379`), or the whole value is the name and the variable names a host
/// (`REDIS_HOST=redis`; `POSTGRES_USER=umami` is a user name, not the `umami` service). A
/// token that is part of a path (`/usr/bin:`) or a longer host name (`foo.db:`) does not count.
pub(super) fn names_service(key: &str, value: &str, name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    if value.trim() == name {
        return names_a_host(key);
    }
    tokens(value).iter().any(|&(a, b)| {
        if &value[a..b] != name {
            return false;
        }
        let before = &value[..a];
        let after = &value[b..];
        before.ends_with('@')
            || before.ends_with("//")
            || (after.starts_with(':') && !before.ends_with(['/', '.']))
    })
}

/// Whether a variable name says its value is a host (`REDIS_HOST`, `DB_SERVER`, `API_ADDR`).
fn names_a_host(key: &str) -> bool {
    let key = key.to_ascii_uppercase();
    ["HOST", "SERVER", "ADDR"].iter().any(|w| key.contains(w))
}

/// The names of the variables (`refers(key, value)`) that point at something, sorted.
pub(super) fn matching_keys<'a>(
    vars: impl IntoIterator<Item = (&'a String, &'a String)>,
    refers: impl Fn(&str, &str) -> bool,
) -> Vec<String> {
    vars.into_iter()
        .filter(|(k, v)| refers(k, v))
        .map(|(k, _)| k.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// Logo key of an image reference: its basename (then the other path segments), split at
/// `-`, `_` and `.`, decides.
pub(super) fn tech_of_image(image: &str) -> &'static str {
    let image = image.trim().to_ascii_lowercase();
    let name = image.split('@').next().unwrap_or_default();
    // A tag follows the last `:` after the last `/` (a registry port is before it).
    let name = match name.rfind(':') {
        Some(i) if !name[i..].contains('/') => &name[..i],
        _ => name,
    };
    let mut segments: Vec<&str> = name.split('/').collect();
    // The first segment is a registry host when it looks like one.
    if segments.len() > 1 && (segments[0].contains('.') || segments[0].contains(':')) {
        segments.remove(0);
    }
    segments
        .iter()
        .rev()
        .find_map(|seg| seg.split(['-', '_', '.']).find_map(tech_of_word))
        .unwrap_or("docker")
}

fn tech_of_word(w: &str) -> Option<&'static str> {
    Some(match w {
        "wordpress" => "wordpress",
        "mariadb" => "mariadb",
        "mysql" => "mysql",
        "redis" | "valkey" | "keydb" => "redis",
        "node" | "bun" => "node",
        "php" => "php",
        "nginx" | "caddy" | "httpd" => "nginx",
        w if w.starts_with("postgres") || w.starts_with("timescale") => "postgres",
        "postgis" => "postgres",
        w if w.starts_with("mongo") => "mongo",
        _ => return None,
    })
}

/// Tag of an image reference (`17-alpine` of `postgres:17-alpine`); `None` without one or
/// for a digest-only reference.
pub(super) fn image_tag(image: &str) -> Option<String> {
    let name = image.split('@').next().unwrap_or_default();
    let (path, tag) = name.rsplit_once(':')?;
    (!tag.is_empty() && !tag.contains('/') && !path.is_empty()).then(|| tag.to_string())
}

/// The reference as shown on the map: no `docker.io/library/` prefix. `None` for what is not
/// a registry reference (`build <context>`, `image of <service>`).
pub(super) fn clean_image(image: &str) -> Option<String> {
    let image = image.trim();
    if image.is_empty() || image.starts_with("build ") || image.starts_with("image of ") {
        return None;
    }
    let image = image.strip_prefix("docker.io/").unwrap_or(image);
    let image = image.strip_prefix("library/").unwrap_or(image);
    Some(image.to_string())
}

/// `DB_NAME` of a `wp-config.php`: `define( 'DB_NAME', 'x' );` with single or double quotes
/// and any spacing; commented-out lines and block comments are ignored. `None` when it is
/// not a plain string (an expression such as `getenv('DB_NAME')`).
pub(super) fn wp_db_name(text: &str) -> Option<String> {
    let text = strip_block_comments(text);
    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with("//") || t.starts_with('#') {
            continue;
        }
        let mut rest = line;
        while let Some(i) = rest.find("define") {
            rest = &rest[i + "define".len()..];
            if let Some(v) = define_value(rest, "DB_NAME") {
                return Some(v);
            }
        }
    }
    None
}

/// After `define`: `( 'NAME', 'value'`.
fn define_value(s: &str, wanted: &str) -> Option<String> {
    let s = s.trim_start().strip_prefix('(')?.trim_start();
    let (name, s) = quoted(s)?;
    if name != wanted {
        return None;
    }
    let s = s.trim_start().strip_prefix(',')?.trim_start();
    quoted(s).map(|(v, _)| v)
}

/// A single- or double-quoted string at the start of `s` (backslash escapes) and the rest.
fn quoted(s: &str) -> Option<(String, &str)> {
    let mut chars = s.char_indices();
    let (_, q) = chars.next()?;
    if q != '\'' && q != '"' {
        return None;
    }
    let mut out = String::new();
    let mut escaped = false;
    for (i, c) in chars {
        if escaped {
            out.push(c);
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == q {
            return Some((out, &s[i + 1..]));
        } else {
            out.push(c);
        }
    }
    None
}

fn strip_block_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("/*") {
        out.push_str(&rest[..i]);
        match rest[i + 2..].find("*/") {
            Some(j) => rest = &rest[i + 2 + j + 2..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// `KEY=value` lines of a `.env` file: comments, blank lines, `export`, quotes and a trailing
/// ` # comment` of unquoted values handled. Later lines win over earlier ones.
pub(super) fn dotenv(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").map_or(line, str::trim_start);
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let value = dotenv_value(value.trim());
        match out.iter_mut().find(|(k, _)| k == key) {
            Some(e) => e.1 = value,
            None => out.push((key.to_string(), value)),
        }
    }
    out
}

fn dotenv_value(v: &str) -> String {
    if let Some((inner, _)) = quoted(v) {
        return inner;
    }
    // Unquoted: a ` #` starts a comment.
    match v.find(" #") {
        Some(i) => v[..i].trim_end().to_string(),
        None => v.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn database_name_is_a_whole_token() {
        assert!(names_database("m12_shop", "m12_shop"));
        assert!(names_database(
            "mysql://m12_shop:secret@127.0.0.1/m12_shop",
            "m12_shop"
        ));
        assert!(names_database("host=db dbname=m12_shop user=x", "m12_shop"));
        assert!(names_database("m12_shop;", "m12_shop"));
        // Not a prefix, suffix or another case.
        assert!(!names_database("m12_shop2", "m12_shop"));
        assert!(!names_database("xm12_shop", "m12_shop"));
        assert!(!names_database("m12_shop-backup", "m12_shop"));
        assert!(!names_database("M12_SHOP", "m12_shop"));
        assert!(!names_database("", "m12_shop"));
        assert!(!names_database("anything", ""));
    }

    #[test]
    fn service_reference_rules() {
        // Whole value, only for a variable that names a host.
        assert!(names_service("REDIS_HOST", "redis", "redis"));
        assert!(names_service("db_server", "  redis ", "redis"));
        assert!(names_service("CACHE_ADDR", "redis", "redis"));
        assert!(!names_service("POSTGRES_USER", "umami", "umami"));
        assert!(!names_service("POSTGRES_DB", "umami", "umami"));
        // After `@` or `//`, or followed by `:`.
        assert!(names_service("URL", "postgres://u:p@db:5432/app", "db"));
        assert!(names_service("URL", "postgres://u:p@db/app", "db"));
        assert!(names_service("URL", "http://api:3000", "api"));
        assert!(names_service("URL", "http://api/v1", "api"));
        assert!(names_service("URL", "redis:6379", "redis"));
        // Negatives.
        assert!(!names_service("URL", "production", "prod"));
        assert!(!names_service("URL", "NODE_ENV=production", "prod"));
        assert!(!names_service("URL", "db.internal", "db"));
        assert!(!names_service("URL", "postgres://u:p@dbx:5432/app", "db"));
        assert!(!names_service("URL", "/usr/bin:/bin", "bin"));
        assert!(!names_service("URL", "foo.db:80", "db"));
        assert!(!names_service("URL", "a redis here", "redis"));
        assert!(!names_service("URL", "", "redis"));
        assert!(!names_service("URL", "x", ""));
    }

    #[test]
    fn matching_keys_are_sorted_and_unique() {
        let mut vars = std::collections::BTreeMap::new();
        vars.insert("B".to_string(), "m1_a".to_string());
        vars.insert("A".to_string(), "mysql://m1_a".to_string());
        vars.insert("C".to_string(), "other".to_string());
        assert_eq!(
            matching_keys(&vars, |_, v| names_database(v, "m1_a")),
            ["A", "B"]
        );
    }

    #[test]
    fn image_tech() {
        for (image, tech) in [
            ("postgres:17-alpine", "postgres"),
            ("postgis/postgis:16-3.4", "postgres"),
            ("timescale/timescaledb:latest-pg16", "postgres"),
            ("bitnami/postgresql", "postgres"),
            ("mariadb:11", "mariadb"),
            ("mysql:8", "mysql"),
            ("redis:7", "redis"),
            ("valkey/valkey:8", "redis"),
            ("eqalpha/keydb", "redis"),
            ("mongo:7", "mongo"),
            ("mongodb/mongodb-community-server", "mongo"),
            ("node:20-alpine", "node"),
            ("oven/bun:1", "node"),
            ("php:8.3-apache", "php"),
            ("wordpress:6-php8.3", "wordpress"),
            ("nginx:1.27", "nginx"),
            ("caddy:2", "nginx"),
            ("httpd:2.4", "nginx"),
            ("ghcr.io/acme/web:1.2", "docker"),
            ("grafana/grafana:11", "docker"),
            ("registry.example.com:5000/team/postgres:16", "postgres"),
            ("redis@sha256:abc", "redis"),
            ("", "docker"),
        ] {
            assert_eq!(tech_of_image(image), tech, "{image}");
        }
    }

    #[test]
    fn image_parts() {
        assert_eq!(
            image_tag("postgres:17-alpine").as_deref(),
            Some("17-alpine")
        );
        assert_eq!(image_tag("postgres"), None);
        assert_eq!(image_tag("registry:5000/team/app"), None);
        assert_eq!(image_tag("registry:5000/team/app:2").as_deref(), Some("2"));
        assert_eq!(
            clean_image("docker.io/library/postgres:17").as_deref(),
            Some("postgres:17")
        );
        assert_eq!(
            clean_image("docker.io/grafana/grafana:11").as_deref(),
            Some("grafana/grafana:11")
        );
        assert_eq!(clean_image("build stacks/app"), None);
        assert_eq!(clean_image("image of web"), None);
        assert_eq!(clean_image(""), None);
    }

    #[test]
    fn wp_config_db_name() {
        let wp = |s: &str| wp_db_name(s);
        assert_eq!(
            wp("define('DB_NAME', 'wp_example');").as_deref(),
            Some("wp_example")
        );
        assert_eq!(
            wp("define( \"DB_NAME\" , \"wp_example\" );").as_deref(),
            Some("wp_example")
        );
        assert_eq!(
            wp("<?php\ndefine('DB_USER', 'u');\ndefine('DB_NAME','m1_x');\n").as_deref(),
            Some("m1_x")
        );
        // Commented out, or only in a block comment.
        assert_eq!(
            wp("// define('DB_NAME', 'old');\ndefine('DB_NAME', 'new');").as_deref(),
            Some("new")
        );
        assert_eq!(wp("# define('DB_NAME', 'old');"), None);
        assert_eq!(wp("/* define('DB_NAME', 'old'); */"), None);
        assert_eq!(
            wp("/*\n define('DB_NAME', 'old');\n*/ define('DB_NAME', 'new');").as_deref(),
            Some("new")
        );
        // Expressions and other constants are not names.
        assert_eq!(wp("define('DB_NAME', getenv('DB_NAME'));"), None);
        assert_eq!(wp("define('DB_NAME_X', 'x');"), None);
        assert_eq!(wp("define('DB_USER', 'DB_NAME');"), None);
        assert_eq!(wp("define('DB_NAME', 'it\\'s');").as_deref(), Some("it's"));
        assert_eq!(wp(""), None);
    }

    #[test]
    fn dotenv_lines() {
        let env = dotenv(
            "# comment\n\nAPP_ENV=production\nDB_DATABASE=m1_shop\nexport DB_USER = \"m1_shop\"\nDATABASE_URL='postgres://u:p@h/m1_shop' # prod\nNOTE=a # trailing\nBAD LINE\n=x\nDB_DATABASE=m1_other\n",
        );
        let get = |k: &str| {
            env.iter()
                .find(|(key, _)| key == k)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(get("APP_ENV"), Some("production"));
        // The later line wins.
        assert_eq!(get("DB_DATABASE"), Some("m1_other"));
        assert_eq!(get("DB_USER"), Some("m1_shop"));
        assert_eq!(get("DATABASE_URL"), Some("postgres://u:p@h/m1_shop"));
        assert_eq!(get("NOTE"), Some("a"));
        assert_eq!(env.len(), 5);
    }
}
