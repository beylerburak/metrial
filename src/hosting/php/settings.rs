//! Per-subscription PHP settings: typed fields with ranges, plus the allowlisted extras.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{directives, error::PhpError};

const MB: u64 = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PhpSettings {
    /// `32M`..`2048M` (K/M/G suffix).
    pub memory_limit: String,
    /// `1M`..`2048M`; must not exceed `post_max_size`.
    pub upload_max_filesize: String,
    /// `1M`..`2048M`.
    pub post_max_size: String,
    /// Seconds, 1..=600.
    pub max_execution_time: u32,
    /// 100..=100000.
    pub max_input_vars: u32,
    pub display_errors: bool,
    pub opcache: bool,
    /// `UTC` or `Area/City` (letters, digits, `_`, `-`, `+`).
    pub timezone: String,
    /// Allowlisted extra directives, see [`directives`].
    pub additional: BTreeMap<String, String>,
    /// Envelope sender of PHP `mail()` (`sendmail -f`). Stored: the one chosen for the site
    /// (`None` = automatic). Rendered: the effective one the panel resolved (`None` = the
    /// server's default `<user>@<mail host name>`). docs/mail.md › Server mail.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mail_from: Option<String>,
}

impl Default for PhpSettings {
    fn default() -> Self {
        Self {
            memory_limit: "256M".into(),
            upload_max_filesize: "64M".into(),
            post_max_size: "64M".into(),
            max_execution_time: 30,
            max_input_vars: 1000,
            display_errors: false,
            opcache: true,
            timezone: "UTC".into(),
            additional: BTreeMap::new(),
            mail_from: None,
        }
    }
}

/// `256M`, `1g`, `512K` to bytes. Plain numbers are rejected: the unit must be explicit.
pub fn parse_size(s: &str) -> Option<u64> {
    let s = s.trim();
    // Split before the last character, not the last byte (`1é` must not panic).
    let (cut, _) = s.char_indices().last()?;
    let (digits, unit) = s.split_at(cut);
    if digits.is_empty() || digits.len() > 6 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: u64 = digits.parse().ok()?;
    let mult = match unit {
        "K" | "k" => 1024,
        "M" | "m" => MB,
        "G" | "g" => 1024 * MB,
        _ => return None,
    };
    Some(n * mult)
}

fn size(key: &str, value: &str, min: u64, max: u64) -> Result<(String, u64), PhpError> {
    let bytes = parse_size(value).ok_or_else(|| PhpError::invalid(key, "expected e.g. 128M"))?;
    if !(min..=max).contains(&bytes) {
        return Err(PhpError::invalid(
            key,
            format!("must be between {}M and {}M", min / MB, max / MB),
        ));
    }
    Ok((value.trim().to_ascii_uppercase(), bytes))
}

fn range(key: &str, v: u32, min: u32, max: u32) -> Result<(), PhpError> {
    if (min..=max).contains(&v) {
        Ok(())
    } else {
        Err(PhpError::invalid(key, format!("must be {min}..={max}")))
    }
}

fn valid_timezone(tz: &str) -> bool {
    tz == "UTC"
        || (tz.len() <= 40
            && tz.contains('/')
            && tz.split('/').all(|part| {
                !part.is_empty()
                    && part.starts_with(|c: char| c.is_ascii_alphabetic())
                    && part
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+'))
            }))
}

/// Settings that passed validation, with normalised values, ready to render.
#[derive(Debug)]
pub struct Validated {
    pub memory_limit: String,
    pub upload_max_filesize: String,
    pub post_max_size: String,
    pub max_execution_time: u32,
    pub max_input_vars: u32,
    pub display_errors: bool,
    pub opcache: bool,
    pub timezone: String,
    /// key -> (value, is_flag)
    pub additional: BTreeMap<String, (String, bool)>,
    pub mail_from: Option<String>,
}

/// An envelope sender for `sendmail -f` in a pool file (PHP runs `sendmail_path` through the
/// shell): lowercase `local@domain`, local part `[a-z0-9._+-]` only.
pub fn valid_mail_from(addr: &str) -> bool {
    crate::hosting::mail::validate::valid_target(addr)
        && addr.split('@').next().is_some_and(|l| {
            l.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._+-".contains(&b))
        })
}

impl PhpSettings {
    pub fn validate(&self) -> Result<Validated, PhpError> {
        let (memory_limit, _) = size("memory_limit", &self.memory_limit, 32 * MB, 2048 * MB)?;
        let (upload_max_filesize, upload) = size(
            "upload_max_filesize",
            &self.upload_max_filesize,
            MB,
            2048 * MB,
        )?;
        let (post_max_size, post) = size("post_max_size", &self.post_max_size, MB, 2048 * MB)?;
        if upload > post {
            return Err(PhpError::invalid(
                "upload_max_filesize",
                "must not exceed post_max_size",
            ));
        }
        range("max_execution_time", self.max_execution_time, 1, 600)?;
        range("max_input_vars", self.max_input_vars, 100, 100_000)?;
        if !valid_timezone(&self.timezone) {
            return Err(PhpError::invalid("timezone", "expected UTC or Area/City"));
        }
        let mail_from = match self.mail_from.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(a) if valid_mail_from(&a.to_lowercase()) => Some(a.to_lowercase()),
            Some(_) => {
                return Err(PhpError::invalid(
                    "mail_from",
                    "expected an address such as noreply@example.com",
                ));
            }
        };
        Ok(Validated {
            memory_limit,
            upload_max_filesize,
            post_max_size,
            max_execution_time: self.max_execution_time,
            max_input_vars: self.max_input_vars,
            display_errors: self.display_errors,
            opcache: self.opcache,
            timezone: self.timezone.clone(),
            additional: directives::check_all(&self.additional)?,
            mail_from,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        PhpSettings::default().validate().unwrap();
    }

    /// The helper validates these from untrusted requests; a panic there would abort it.
    #[test]
    fn multibyte_input_is_rejected_without_panicking() {
        for v in ["1é", "é", "1€", "€M", "\u{1F600}", "12\u{0301}", ""] {
            assert_eq!(parse_size(v), None, "{v:?}");
            let s = PhpSettings {
                memory_limit: v.into(),
                upload_max_filesize: v.into(),
                post_max_size: v.into(),
                timezone: v.into(),
                ..Default::default()
            };
            assert!(s.validate().is_err());
        }
    }

    #[test]
    fn sizes() {
        assert_eq!(parse_size("256M"), Some(256 * MB));
        assert_eq!(parse_size("1g"), Some(1024 * MB));
        assert_eq!(parse_size("512K"), Some(512 * 1024));
        assert_eq!(parse_size("256"), None);
        assert_eq!(parse_size("M"), None);
        assert_eq!(parse_size("-1"), None);
        assert_eq!(parse_size("1M; x"), None);
        assert_eq!(parse_size(""), None);
    }

    #[test]
    fn enforces_ranges() {
        let bad = |f: fn(&mut PhpSettings)| {
            let mut s = PhpSettings::default();
            f(&mut s);
            assert!(s.validate().is_err());
        };
        bad(|s| s.memory_limit = "-1".into());
        bad(|s| s.memory_limit = "8M".into());
        bad(|s| s.memory_limit = "64G".into());
        bad(|s| s.upload_max_filesize = "128M".into()); // > post_max_size 64M
        bad(|s| s.max_execution_time = 0);
        bad(|s| s.max_execution_time = 601);
        bad(|s| s.max_input_vars = 99);
        bad(|s| s.timezone = "Europe/Istanbul\nopen_basedir=/".into());
        bad(|s| s.timezone = "../etc".into());
        bad(|s| s.timezone = "Istanbul".into());
        bad(|s| {
            s.additional.insert("open_basedir".into(), "/".into());
        });
        bad(|s| s.mail_from = Some("a@b.test; rm -rf /".into()));
        bad(|s| s.mail_from = Some("a b@b.test".into()));
        bad(|s| s.mail_from = Some("a%x@b.test".into()));
        bad(|s| s.mail_from = Some("noreply".into()));
    }

    #[test]
    fn mail_from_is_normalised() {
        let s = PhpSettings {
            mail_from: Some(" NoReply@A.test ".into()),
            ..Default::default()
        };
        assert_eq!(
            s.validate().unwrap().mail_from.as_deref(),
            Some("noreply@a.test")
        );
        let empty = PhpSettings {
            mail_from: Some(String::new()),
            ..Default::default()
        };
        assert_eq!(empty.validate().unwrap().mail_from, None);
    }

    #[test]
    fn normalises() {
        let s = PhpSettings {
            memory_limit: "512m".into(),
            timezone: "Europe/Istanbul".into(),
            ..Default::default()
        };
        assert_eq!(s.validate().unwrap().memory_limit, "512M");
    }

    #[test]
    fn serde_defaults_missing_fields() {
        let s: PhpSettings = serde_json::from_str(r#"{"memory_limit":"512M"}"#).unwrap();
        assert_eq!(s.max_input_vars, 1000);
        assert!(serde_json::from_str::<PhpSettings>(r#"{"bogus":1}"#).is_err());
    }
}
