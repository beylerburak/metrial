//! Release notes built into the binary from `CHANGELOG.md`, so the installed version's notes and
//! the older ones are shown without asking any server. Only dated sections
//! (`## [x.y.z] - YYYY-MM-DD`) count; "Unreleased" is never shown.

use super::manifest::Version;

const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");

#[derive(Clone, Debug, PartialEq)]
pub struct Notes {
    pub version: Version,
    pub date: String,
    pub notes: String,
}

/// The released versions of this binary's changelog, newest first.
pub fn embedded() -> Vec<Notes> {
    parse(CHANGELOG)
}

fn heading(line: &str) -> Option<(Version, String)> {
    let (version, rest) = line.strip_prefix("## [")?.split_once(']')?;
    let date = rest.trim().strip_prefix('-')?.trim();
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?;
    Some((version.parse().ok()?, date.to_string()))
}

pub fn parse(text: &str) -> Vec<Notes> {
    fn close(current: &mut Option<Notes>, out: &mut Vec<Notes>) {
        if let Some(mut notes) = current.take() {
            notes.notes = notes.notes.trim().to_string();
            out.push(notes);
        }
    }
    let mut out = Vec::new();
    let mut current: Option<Notes> = None;
    for line in text.lines() {
        if line.starts_with("## ") {
            close(&mut current, &mut out);
            current = heading(line).map(|(version, date)| Notes {
                version,
                date,
                notes: String::new(),
            });
        } else if let Some(notes) = current.as_mut() {
            // Link definitions at the foot of the file are not part of a release's notes.
            if !(line.starts_with('[') && line.contains("]: http")) {
                notes.notes.push_str(line);
                notes.notes.push('\n');
            }
        }
    }
    close(&mut current, &mut out);
    out.sort_by_key(|n| std::cmp::Reverse(n.version));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_dated_sections_only() {
        let parsed = parse(
            "# Changelog\n\nintro\n\n## [Unreleased]\n\n- secret\n\n## [0.2.0] - 2027-01-10\n\n\
             ### Added\n\n- two\n\n## [0.3.0] - Unreleased\n\n- no\n\n## [0.1.0] - 2026-12-26\n\n\
             First.\n\n[0.1.0]: https://example.test\n",
        );
        assert_eq!(
            parsed
                .iter()
                .map(|n| (n.version.to_string(), n.date.clone(), n.notes.clone()))
                .collect::<Vec<_>>(),
            [
                (
                    "0.2.0".to_string(),
                    "2027-01-10".to_string(),
                    "### Added\n\n- two".to_string()
                ),
                (
                    "0.1.0".to_string(),
                    "2026-12-26".to_string(),
                    "First.".to_string()
                ),
            ]
        );
    }

    #[test]
    fn the_built_binary_has_notes_and_none_of_unreleased() {
        let notes = embedded();
        assert!(!notes.is_empty());
        // A pre-release build has no section of its own yet.
        assert!(
            env!("CARGO_PKG_VERSION").contains('-')
                || notes
                    .iter()
                    .any(|n| n.version == super::super::manifest::current_version()),
            "CHANGELOG.md has no dated section for the version in Cargo.toml"
        );
        assert!(notes.iter().all(|n| !n.notes.contains("## [Unreleased]")));
    }
}
