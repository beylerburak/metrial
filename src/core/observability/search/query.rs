//! The search box: free text plus `site:`, `status:`, `kind:`, `method:` and `path:` tokens.
use super::line::{Kind, Parsed};
use crate::core::access::absent::Absent;

/// Longest query text accepted.
const MAX_QUERY: usize = 512;
/// Most free-text terms in one query.
const MAX_TERMS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusSpec {
    /// `404`
    Exact(u16),
    /// `5xx`
    Class(u16),
}
impl StatusSpec {
    fn parse(s: &str) -> Result<Self, String> {
        let s = s.to_ascii_lowercase();
        if let Some(class) = s.strip_suffix("xx")
            && let Ok(c) = class.parse::<u16>()
            && (1..=5).contains(&c)
        {
            return Ok(Self::Class(c));
        }
        match s.parse::<u16>() {
            Ok(n) if (100..=599).contains(&n) => Ok(Self::Exact(n)),
            _ => Err(format!("invalid status '{s}' (use 404 or 5xx)")),
        }
    }
    fn matches(self, status: u16) -> bool {
        match self {
            Self::Exact(n) => n == status,
            Self::Class(c) => status / 100 == c,
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Filter {
    /// Lowercased; every one must occur in the raw line.
    pub terms: Vec<String>,
    pub site: Option<String>,
    pub status: Vec<StatusSpec>,
    pub kind: Option<Kind>,
    pub method: Option<String>,
    pub path: Option<String>,
    /// Not from the query: lines naming a project that does not exist for the searcher.
    pub absent: Absent,
}

/// Splits on whitespace; double quotes group words (`"two words"`, `path:"/a b"`).
fn tokens(q: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut quoted = false;
    let mut any = false;
    for c in q.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            c => {
                cur.push(c);
                any = true;
            }
        }
    }
    if any {
        out.push(cur);
    }
    out
}

pub fn parse_query(q: &str) -> Result<Filter, String> {
    if q.len() > MAX_QUERY {
        return Err(format!("the query is longer than {MAX_QUERY} characters"));
    }
    let mut f = Filter::default();
    for token in tokens(q) {
        let named = token
            .split_once(':')
            .map(|(k, v)| (k.to_ascii_lowercase(), v))
            .filter(|(k, _)| ["site", "status", "kind", "method", "path"].contains(&k.as_str()));
        let Some((key, value)) = named else {
            if !token.is_empty() {
                f.terms.push(token.to_lowercase());
            }
            continue;
        };
        // A token still being typed (`site:`) filters nothing yet.
        if value.is_empty() {
            continue;
        }
        match key.as_str() {
            "site" => f.site = Some(value.to_lowercase()),
            "status" => {
                // `status:404 status:5xx` means either.
                for spec in value.split(',') {
                    f.status.push(StatusSpec::parse(spec)?);
                }
            }
            "kind" => {
                f.kind = Some(match value.to_ascii_lowercase().as_str() {
                    "access" => Kind::Access,
                    "error" => Kind::Error,
                    _ => return Err(format!("invalid kind '{value}' (use access or error)")),
                });
            }
            "method" => f.method = Some(value.to_ascii_uppercase()),
            _ => f.path = Some(value.to_lowercase()),
        }
    }
    if f.terms.len() > MAX_TERMS {
        return Err(format!("more than {MAX_TERMS} search words"));
    }
    Ok(f)
}

impl Filter {
    /// Whether a domain is selected by `site:`: the domain itself or one of its subdomains.
    pub fn site_matches(&self, domain: &str) -> bool {
        self.site
            .as_ref()
            .is_none_or(|s| domain == s || domain.ends_with(&format!(".{s}")))
    }

    pub fn kind_matches(&self, kind: Kind) -> bool {
        self.kind.is_none_or(|k| k == kind)
    }

    /// The cheap test on the raw line, before it is parsed.
    pub fn text_matches(&self, raw: &str) -> bool {
        if self.absent.mentions(raw) {
            return false;
        }
        if self.terms.is_empty() {
            return true;
        }
        let lower = raw.to_lowercase();
        self.terms.iter().all(|t| lower.contains(t))
    }

    /// The tests on the parsed fields.
    pub fn fields_match(&self, p: &Parsed) -> bool {
        if !self.status.is_empty()
            && !p
                .status
                .is_some_and(|s| self.status.iter().any(|spec| spec.matches(s)))
        {
            return false;
        }
        if let Some(m) = &self.method
            && p.method.as_deref() != Some(m.as_str())
        {
            return false;
        }
        if let Some(path) = &self.path
            && !p
                .path
                .as_deref()
                .is_some_and(|v| v.to_lowercase().contains(path))
        {
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_tokens_and_free_text() {
        let f = parse_query("Timeout site:Example.com status:5xx kind:error method:get path:/api")
            .unwrap();
        assert_eq!(f.terms, ["timeout"]);
        assert_eq!(f.site.as_deref(), Some("example.com"));
        assert_eq!(f.status, [StatusSpec::Class(5)]);
        assert_eq!(f.kind, Some(Kind::Error));
        assert_eq!(f.method.as_deref(), Some("GET"));
        assert_eq!(f.path.as_deref(), Some("/api"));
    }

    #[test]
    fn quotes_group_words_and_unknown_keys_are_text() {
        let f = parse_query(r#""connection reset" http://x path:"/a b""#).unwrap();
        assert_eq!(f.terms, ["connection reset", "http://x"]);
        assert_eq!(f.path.as_deref(), Some("/a b"));
        assert_eq!(parse_query("").unwrap(), Filter::default());
        assert_eq!(parse_query("   ").unwrap(), Filter::default());
    }

    #[test]
    fn status_lists_and_classes() {
        let f = parse_query("status:404,5XX").unwrap();
        assert_eq!(f.status, [StatusSpec::Exact(404), StatusSpec::Class(5)]);
        for bad in [
            "status:6xx",
            "status:99",
            "status:abc",
            "status:404,",
            "status:0xx",
        ] {
            assert!(parse_query(bad).is_err(), "{bad}");
        }
        // Repeated tokens add up.
        let f = parse_query("status:404 status:5xx").unwrap();
        assert_eq!(f.status, [StatusSpec::Exact(404), StatusSpec::Class(5)]);
        assert!(StatusSpec::Class(4).matches(404));
        assert!(!StatusSpec::Class(4).matches(500));
        assert!(StatusSpec::Exact(404).matches(404));
    }

    #[test]
    fn incomplete_tokens_and_bad_values() {
        let f = parse_query("site: status: kind: boom").unwrap();
        assert_eq!(
            f,
            Filter {
                terms: vec!["boom".into()],
                ..Default::default()
            }
        );
        assert!(parse_query("kind:php").is_err());
        assert!(parse_query(&"a".repeat(MAX_QUERY + 1)).is_err());
        let many = (0..=MAX_TERMS).map(|i| format!("w{i}")).collect::<Vec<_>>();
        assert!(parse_query(&many.join(" ")).is_err());
    }

    #[test]
    fn site_covers_subdomains_only_on_a_dot() {
        let f = parse_query("site:example.com").unwrap();
        assert!(f.site_matches("example.com"));
        assert!(f.site_matches("www.example.com"));
        assert!(!f.site_matches("badexample.com"));
        assert!(Filter::default().site_matches("any.test"));
    }

    #[test]
    fn matches_fields_and_text() {
        let f = parse_query("status:4xx method:post path:LOGIN boom").unwrap();
        let p = Parsed {
            status: Some(404),
            method: Some("POST".into()),
            path: Some("/wp-login.php".into()),
            ..Parsed::blank(Kind::Access)
        };
        assert!(f.fields_match(&p));
        assert!(f.text_matches("x BOOM y"));
        assert!(!f.text_matches("x y"));
        let get = Parsed {
            method: Some("GET".into()),
            ..p.clone()
        };
        assert!(!f.fields_match(&get));
        // Error lines carry no status.
        let e = Parsed::blank(Kind::Error);
        assert!(!parse_query("status:5xx").unwrap().fields_match(&e));
        assert!(parse_query("kind:error").unwrap().fields_match(&e));
    }
}
