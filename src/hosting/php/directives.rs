//! Allowlist for the free-form "additional directives" box. Only keys listed here are accepted,
//! each with a typed range, so a customer can never reach `open_basedir`, `disable_functions`,
//! `auto_prepend_file`, `extension`, `error_log`, paths, or anything else that moves the
//! security boundary. All listed keys can be changed per pool (PHP_INI_PERDIR/ALL).

use std::collections::BTreeMap;

use super::error::PhpError;

pub const MAX_DIRECTIVES: usize = 32;

enum Kind {
    Bool,
    Int(i64, i64),
    Enum(&'static [&'static str]),
}

use Kind::{Bool, Enum, Int};

const ALLOWED: &[(&str, Kind)] = &[
    ("display_startup_errors", Bool),
    ("html_errors", Bool),
    ("short_open_tag", Bool),
    ("error_reporting", Int(0, 32767)),
    ("max_input_time", Int(-1, 600)),
    ("max_input_nesting_level", Int(1, 256)),
    ("max_file_uploads", Int(1, 200)),
    ("default_socket_timeout", Int(1, 600)),
    ("output_buffering", Int(0, 1_048_576)),
    ("precision", Int(-1, 20)),
    ("serialize_precision", Int(-1, 20)),
    ("zend.assertions", Int(-1, 1)),
    ("pcre.backtrack_limit", Int(1000, 10_000_000)),
    ("pcre.jit", Bool),
    ("session.gc_maxlifetime", Int(60, 2_592_000)),
    ("session.cookie_lifetime", Int(0, 31_536_000)),
    ("session.use_strict_mode", Bool),
    ("session.cookie_httponly", Bool),
    ("session.cookie_secure", Bool),
    ("session.cookie_samesite", Enum(&["Lax", "Strict", "None"])),
    ("opcache.revalidate_freq", Int(0, 3600)),
    ("opcache.validate_timestamps", Bool),
];

/// Normalised `on`/`off` for boolean spellings.
pub fn parse_bool(v: &str) -> Option<&'static str> {
    match v.to_ascii_lowercase().as_str() {
        "on" | "1" | "true" | "yes" => Some("on"),
        "off" | "0" | "false" | "no" => Some("off"),
        _ => None,
    }
}

/// Validates one directive and returns its normalised value and whether it is a flag.
pub fn check(key: &str, value: &str) -> Result<(String, bool), PhpError> {
    let Some((_, kind)) = ALLOWED.iter().find(|(k, _)| *k == key) else {
        return Err(PhpError::ForbiddenDirective(key.to_string()));
    };
    let value = value.trim();
    match kind {
        Bool => parse_bool(value)
            .map(|b| (b.to_string(), true))
            .ok_or_else(|| PhpError::invalid(key, "expected on or off")),
        Int(min, max) => {
            let n: i64 = value
                .parse()
                .map_err(|_| PhpError::invalid(key, "expected an integer"))?;
            if (*min..=*max).contains(&n) {
                Ok((n.to_string(), false))
            } else {
                Err(PhpError::invalid(key, format!("must be {min}..={max}")))
            }
        }
        Enum(options) => options
            .iter()
            .find(|o| o.eq_ignore_ascii_case(value))
            .map(|o| (o.to_string(), false))
            .ok_or_else(|| PhpError::invalid(key, format!("one of {}", options.join(", ")))),
    }
}

/// Validates the whole map; returns it normalised as `key -> (value, is_flag)`.
pub fn check_all(
    map: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, (String, bool)>, PhpError> {
    if map.len() > MAX_DIRECTIVES {
        return Err(PhpError::TooManyDirectives);
    }
    map.iter()
        .map(|(k, v)| Ok((k.clone(), check(k, v)?)))
        .collect()
}

/// Parses the text box: one `key = value` per line; blank lines and `;`/`#` comments skipped.
pub fn parse_text(text: &str) -> Result<BTreeMap<String, String>, PhpError> {
    let mut map = BTreeMap::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        let (k, v) = line
            .split_once('=')
            .ok_or_else(|| PhpError::BadLine(line.chars().take(80).collect()))?;
        map.insert(k.trim().to_string(), v.trim().to_string());
    }
    check_all(&map)?;
    Ok(map)
}

/// Names of allowed keys, for UI hints and help output.
pub fn allowed_keys() -> Vec<&'static str> {
    ALLOWED.iter().map(|(k, _)| *k).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_allowed_and_normalises() {
        assert_eq!(check("pcre.jit", "TRUE").unwrap(), ("on".into(), true));
        assert_eq!(
            check("max_input_time", " 120 ").unwrap(),
            ("120".into(), false)
        );
        assert_eq!(
            check("session.cookie_samesite", "strict").unwrap().0,
            "Strict"
        );
    }

    #[test]
    fn rejects_security_keys() {
        for key in [
            "open_basedir",
            "disable_functions",
            "disable_classes",
            "auto_prepend_file",
            "auto_append_file",
            "extension",
            "zend_extension",
            "error_log",
            "sendmail_path",
            "mail.force_extra_parameters",
            "upload_tmp_dir",
            "session.save_path",
            "allow_url_include",
            "doc_root",
            "user_dir",
            "include_path",
            "memory_limit",
            "Display_Startup_Errors",
            "",
        ] {
            assert!(
                matches!(check(key, "1"), Err(PhpError::ForbiddenDirective(_))),
                "{key} must be rejected"
            );
        }
    }

    #[test]
    fn rejects_bad_values() {
        assert!(check("max_input_time", "9999").is_err());
        assert!(check("max_input_time", "abc").is_err());
        assert!(check("pcre.jit", "maybe").is_err());
        assert!(check("session.cookie_samesite", "x").is_err());
        assert!(check("max_input_time", "5\nopen_basedir=/").is_err());
    }

    #[test]
    fn parses_text_box() {
        let m = parse_text("; comment\n\nmax_input_time = 90\npcre.jit=off\n").unwrap();
        assert_eq!(m.len(), 2);
        assert!(matches!(parse_text("nonsense"), Err(PhpError::BadLine(_))));
        assert!(matches!(
            parse_text("open_basedir = /"),
            Err(PhpError::ForbiddenDirective(_))
        ));
    }

    #[test]
    fn caps_entries() {
        let map: BTreeMap<String, String> = (0..40)
            .map(|i| (format!("k{i}"), "1".to_string()))
            .collect();
        assert!(matches!(check_all(&map), Err(PhpError::TooManyDirectives)));
    }
}
