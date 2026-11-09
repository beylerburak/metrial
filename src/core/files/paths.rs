//! Path spelling accepted from the surfaces. The engine does the real validation and
//! confinement; this only turns `/httpdocs/` into `httpdocs` and rejects obvious garbage early.

use super::ArchiveFormat;
use crate::core::{CoreError, CoreResult};

/// Trims whitespace and leading/trailing slashes and collapses `//` and `./`; `""` is the
/// home. `..`, backslashes and NUL are refused.
pub fn normalize(path: &str) -> CoreResult<String> {
    let path = path.trim();
    if path.contains('\0') || path.contains('\\') {
        return Err(CoreError::invalid(format!("invalid path: {path}")));
    }
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => return Err(CoreError::invalid(format!("invalid path: {path}"))),
            p => parts.push(p),
        }
    }
    Ok(parts.join("/"))
}

/// Like [`normalize`] but the home itself is not allowed (writes).
pub fn required(path: &str) -> CoreResult<String> {
    let p = normalize(path)?;
    if p.is_empty() {
        return Err(CoreError::invalid(
            "the home folder itself cannot be changed",
        ));
    }
    Ok(p)
}

/// The last component.
pub fn name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Everything before the last component; `""` for top-level entries.
pub fn parent(path: &str) -> &str {
    path.rsplit_once('/').map(|(p, _)| p).unwrap_or("")
}

pub fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

/// Archive format from the file name: `.zip`, `.tar.gz` or `.tgz`.
pub fn archive_format(path: &str) -> CoreResult<ArchiveFormat> {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".zip") {
        Ok(ArchiveFormat::Zip)
    } else if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        Ok(ArchiveFormat::TarGz)
    } else {
        Err(CoreError::invalid(
            "unsupported archive: use .zip, .tar.gz or .tgz",
        ))
    }
}

/// `httpdocs/site.tar.gz` -> `httpdocs/site`: a new folder next to the archive.
pub fn default_extract_dir(archive: &str) -> String {
    let file = name(archive);
    let lower = file.to_ascii_lowercase();
    let stem_len = [".tar.gz", ".tgz", ".zip"]
        .iter()
        .find(|ext| lower.ends_with(*ext))
        .map(|ext| file.len() - ext.len())
        .unwrap_or(file.len());
    let stem = if stem_len == 0 {
        "extracted"
    } else {
        &file[..stem_len]
    };
    join(parent(archive), stem)
}

/// Octal permission bits as typed by people: `755`, `0644`, `0o600`.
pub fn parse_mode(mode: &str) -> CoreResult<u32> {
    let digits = mode.trim();
    let digits = digits.strip_prefix("0o").unwrap_or(digits);
    if digits.is_empty() || digits.len() > 4 {
        return Err(CoreError::invalid("mode must be octal, e.g. 644 or 755"));
    }
    u32::from_str_radix(digits, 8)
        .ok()
        .filter(|m| *m <= 0o777)
        .ok_or_else(|| CoreError::invalid("mode must be octal between 000 and 777"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_user_spelling() {
        assert_eq!(normalize("").unwrap(), "");
        assert_eq!(normalize("/").unwrap(), "");
        assert_eq!(normalize(" /httpdocs/ ").unwrap(), "httpdocs");
        assert_eq!(
            normalize("httpdocs//a/./b.txt").unwrap(),
            "httpdocs/a/b.txt"
        );
        assert!(normalize("httpdocs/../../etc").is_err());
        assert!(normalize("..").is_err());
        assert!(normalize("a\\b").is_err());
        assert!(normalize("a\0b").is_err());
        assert!(required("/").is_err());
        assert_eq!(required("/a").unwrap(), "a");
    }

    #[test]
    fn splits_paths() {
        assert_eq!(name("a/b/c.txt"), "c.txt");
        assert_eq!(name("c.txt"), "c.txt");
        assert_eq!(parent("a/b/c.txt"), "a/b");
        assert_eq!(parent("c.txt"), "");
        assert_eq!(join("", "x"), "x");
        assert_eq!(join("a", "x"), "a/x");
    }

    #[test]
    fn parses_modes() {
        assert_eq!(parse_mode("755").unwrap(), 0o755);
        assert_eq!(parse_mode("0644").unwrap(), 0o644);
        assert_eq!(parse_mode("0o600").unwrap(), 0o600);
        assert!(parse_mode("4755").is_err());
        assert!(parse_mode("8").is_err());
        assert!(parse_mode("").is_err());
        assert!(parse_mode("rwx").is_err());
    }

    #[test]
    fn detects_archives() {
        assert!(matches!(archive_format("a/B.ZIP"), Ok(ArchiveFormat::Zip)));
        assert!(matches!(
            archive_format("x.tar.gz"),
            Ok(ArchiveFormat::TarGz)
        ));
        assert!(matches!(archive_format("x.tgz"), Ok(ArchiveFormat::TarGz)));
        assert!(archive_format("x.rar").is_err());
        assert_eq!(default_extract_dir("httpdocs/site.tar.gz"), "httpdocs/site");
        assert_eq!(default_extract_dir("b.zip"), "b");
        assert_eq!(default_extract_dir("d/.zip"), "d/extracted");
    }
}
