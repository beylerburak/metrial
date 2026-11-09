//! PHP settings from the source to the panel's validated [`PhpSettings`]. Known keys map to
//! the typed fields; other keys go to the additional directives only when the panel's allowlist
//! takes them. A value the panel would refuse keeps the panel default and is reported.

use std::collections::BTreeMap;

use crate::hosting::php::{PhpSettings, allowed_keys};

/// The source keys that become typed settings.
const TYPED: &[&str] = &[
    "memory_limit",
    "upload_max_filesize",
    "post_max_size",
    "max_execution_time",
    "max_input_vars",
    "display_errors",
    "opcache.enable",
    "date.timezone",
];

fn flag(v: &str) -> Option<bool> {
    match v.trim().to_ascii_lowercase().as_str() {
        "1" | "on" | "true" | "yes" => Some(true),
        "" | "0" | "off" | "false" | "no" | "stderr" => Some(false),
        _ => None,
    }
}

/// The settings to apply and, per key, what could not be taken over.
pub fn map(source: &BTreeMap<String, String>) -> (PhpSettings, Vec<String>) {
    let mut s = PhpSettings::default();
    let mut skipped = Vec::new();
    // Each change is kept only when the whole settings still validate.
    let mut try_set = |s: &mut PhpSettings, key: &str, f: &dyn Fn(&mut PhpSettings) -> bool| {
        let mut next = s.clone();
        if f(&mut next) && next.validate().is_ok() {
            *s = next;
        } else {
            skipped.push(format!(
                "{key} = {}",
                source.get(key).map(String::as_str).unwrap_or("")
            ));
        }
    };
    // post_max_size and upload_max_filesize move together (the upload limit must not exceed
    // the post limit, whichever way they move).
    if let (Some(post), Some(upload)) = (
        source.get("post_max_size"),
        source.get("upload_max_filesize"),
    ) {
        let (post, upload) = (post.trim().to_string(), upload.trim().to_string());
        let mut next = s.clone();
        next.post_max_size = post;
        next.upload_max_filesize = upload;
        if next.validate().is_ok() {
            s = next;
        }
    }
    for key in [
        "memory_limit",
        "post_max_size",
        "upload_max_filesize",
        "max_execution_time",
        "max_input_vars",
        "display_errors",
        "opcache.enable",
        "date.timezone",
    ] {
        let Some(v) = source.get(key) else { continue };
        let v = v.trim().to_string();
        match key {
            "memory_limit" => try_set(&mut s, key, &|n| {
                n.memory_limit = v.clone();
                true
            }),
            "post_max_size" => try_set(&mut s, key, &|n| {
                n.post_max_size = v.clone();
                true
            }),
            "upload_max_filesize" => try_set(&mut s, key, &|n| {
                n.upload_max_filesize = v.clone();
                true
            }),
            "max_execution_time" => try_set(&mut s, key, &|n| {
                v.parse().map(|x| n.max_execution_time = x).is_ok()
            }),
            "max_input_vars" => try_set(&mut s, key, &|n| {
                v.parse().map(|x| n.max_input_vars = x).is_ok()
            }),
            "display_errors" => try_set(&mut s, key, &|n| {
                flag(&v).map(|x| n.display_errors = x).is_some()
            }),
            "opcache.enable" => {
                try_set(&mut s, key, &|n| flag(&v).map(|x| n.opcache = x).is_some())
            }
            "date.timezone" if !v.is_empty() => try_set(&mut s, key, &|n| {
                n.timezone = v.clone();
                true
            }),
            _ => {}
        }
    }
    let allowed = allowed_keys();
    for (k, v) in source {
        if TYPED.contains(&k.as_str()) || !allowed.iter().any(|a| a == k) || v.trim().is_empty() {
            continue;
        }
        let value = match flag(v) {
            Some(true) if !v.trim().chars().all(|c| c.is_ascii_digit()) => "on".to_string(),
            Some(false) if !v.trim().chars().all(|c| c.is_ascii_digit()) => "off".to_string(),
            _ => v.trim().to_string(),
        };
        try_set(&mut s, k, &|n| {
            n.additional.insert(k.clone(), value.clone());
            true
        });
    }
    (s, skipped)
}

/// The source keys the panel takes over (for the plan).
pub fn mapped_keys(source: &BTreeMap<String, String>) -> Vec<String> {
    let (s, skipped) = map(source);
    let skipped: Vec<&str> = skipped
        .iter()
        .filter_map(|k| k.split(" = ").next())
        .collect();
    TYPED
        .iter()
        .filter(|k| source.contains_key(**k) && !skipped.contains(k))
        .map(|k| k.to_string())
        .chain(s.additional.keys().cloned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn src(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn plesk_defaults_map() {
        let (s, skipped) = map(&src(&[
            ("memory_limit", "128M"),
            ("max_execution_time", "30"),
            ("post_max_size", "8M"),
            ("upload_max_filesize", "2M"),
            ("opcache.enable", "1"),
            ("display_errors", ""),
            ("open_basedir", "{WEBSPACEROOT}"),
            ("short_open_tag", ""),
            ("max_input_time", "60"),
            ("error_reporting", "E_ALL & ~E_NOTICE"),
        ]));
        assert_eq!(s.memory_limit, "128M");
        assert_eq!(s.post_max_size, "8M");
        assert_eq!(s.upload_max_filesize, "2M");
        assert!(s.opcache && !s.display_errors);
        assert_eq!(
            s.additional.get("max_input_time").map(String::as_str),
            Some("60")
        );
        assert!(!s.additional.contains_key("open_basedir"));
        assert!(skipped.iter().any(|k| k.starts_with("error_reporting")));
        assert!(s.validate().is_ok());
    }

    #[test]
    fn out_of_range_values_keep_defaults() {
        let (s, skipped) = map(&src(&[
            ("memory_limit", "-1"),
            ("max_execution_time", "0"),
            ("date.timezone", "Europe/Istanbul"),
        ]));
        assert_eq!(s.memory_limit, PhpSettings::default().memory_limit);
        assert_eq!(s.timezone, "Europe/Istanbul");
        assert_eq!(skipped.len(), 2);
    }
}
