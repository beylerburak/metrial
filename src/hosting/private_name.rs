//! Private names of projects without an address. Everything on the server (home folder, units,
//! vhost, logs) is named after a domain-shaped name; a project that goes by a plain name gets
//! `<slug>.metrial.internal`. `.internal` is reserved for private use, so it never resolves.

pub const SUFFIX: &str = ".metrial.internal";

/// SQL: whether the column holds a public name. Keep in sync with [`SUFFIX`] (a test checks).
#[macro_export]
macro_rules! is_public_sql {
    ($col:literal) => {
        concat!($col, " NOT LIKE '%.metrial.internal'")
    };
}

/// Longest slug; leaves room for a `-<n>` suffix in one DNS label (63).
const MAX_SLUG: usize = 40;

/// Whether `name` is the private name of a project, or under one.
pub fn is_private(name: &str) -> bool {
    name.ends_with(SUFFIX) || name == &SUFFIX[1..]
}

/// `name` for people to read: without the private ending.
pub fn shown(name: &str) -> &str {
    name.strip_suffix(SUFFIX).unwrap_or(name)
}

/// `Bungoo API` -> `bungoo-api`; `project` when nothing usable is left.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'ı' | 'î' | 'í' | 'ì' | 'ï' => 'i',
            'ş' => 's',
            'ğ' => 'g',
            'ü' | 'û' | 'ú' | 'ù' => 'u',
            'ö' | 'ô' | 'ó' | 'ò' => 'o',
            'ç' => 'c',
            'â' | 'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'ñ' => 'n',
            // `İ` lowers to `i` and a combining dot.
            '\u{307}' | '\'' | '’' => continue,
            c if c.is_ascii_alphanumeric() => c,
            _ => '-',
        };
        if out.len() < MAX_SLUG && !(c == '-' && (out.is_empty() || out.ends_with('-'))) {
            out.push(c);
        }
    }
    let out = out.trim_end_matches('-');
    if out.is_empty() {
        "project".into()
    } else {
        out.into()
    }
}

/// The `n`th candidate for `slug` (from 1): `bungoo.metrial.internal`, `bungoo-2.metrial…`.
pub fn candidate(slug: &str, n: u32) -> String {
    if n <= 1 {
        format!("{slug}{SUFFIX}")
    } else {
        format!("{slug}-{n}{SUFFIX}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_are_valid_labels() {
        for (name, want) in [
            ("Bungoo", "bungoo"),
            ("  Bungoo API v2 ", "bungoo-api-v2"),
            ("Işık İçin Şube", "isik-icin-sube"),
            ("a.b/c__d", "a-b-c-d"),
            ("日本", "project"),
            ("--x--", "x"),
        ] {
            assert_eq!(slug(name), want, "{name}");
        }
        let long = slug(&"ab-".repeat(40));
        assert!(long.len() <= MAX_SLUG);
        assert!(crate::hosting::valid_domain(&candidate(&long, 9999)));
        assert_eq!(candidate("x", 1), "x.metrial.internal");
        assert_eq!(candidate("x", 2), "x-2.metrial.internal");
    }

    #[test]
    fn private_names() {
        assert_eq!(shown("x.metrial.internal"), "x");
        assert_eq!(shown("x.test"), "x.test");
        assert!(is_private("x.metrial.internal"));
        assert!(is_private("a.x.metrial.internal"));
        assert!(is_private("metrial.internal"));
        assert!(!is_private("x.internal"), "someone's own private zone");
        assert!(!is_private("notmetrial.internal"));
        assert_eq!(
            is_public_sql!("d.name"),
            format!("d.name NOT LIKE '%{SUFFIX}'")
        );
    }
}
