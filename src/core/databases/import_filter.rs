//! Extension statements in a PostgreSQL import. The customer's role cannot create untrusted
//! extensions (`vector`) nor comment on or drop extensions the panel created, so a dump of a
//! database with extensions (`pg_dump` writes `CREATE EXTENSION`, `COMMENT ON EXTENSION` and,
//! with `--clean`, `DROP EXTENSION`) would fail as soon as it reaches them. For allowlisted
//! extensions the import does it the panel's way instead: `CREATE EXTENSION` is enabled by the
//! admin role (as `database extension enable` would) before the rest of the file reaches the
//! client, and the comment/drop lines are left out. Anything else is passed through unchanged
//! (the client then fails as before). Lines inside `COPY ... FROM stdin` data are never touched.

use crate::hosting::database::PgExtension;

/// What to do with one line of a PostgreSQL import.
#[derive(Debug, PartialEq, Eq)]
pub enum Line {
    Keep,
    /// Leave the line out (comment on / drop of an allowlisted extension).
    Skip,
    /// Enable the extension with the admin role, then leave the line out.
    Enable(PgExtension),
}

/// Tracks `COPY ... FROM stdin;` blocks so their data rows are never interpreted.
#[derive(Debug, Default)]
pub struct Filter {
    in_copy: bool,
}

impl Filter {
    pub fn line(&mut self, raw: &[u8]) -> Line {
        let text = String::from_utf8_lossy(raw);
        let line = text.trim();
        if self.in_copy {
            if line == "\\." {
                self.in_copy = false;
            }
            return Line::Keep;
        }
        let upper = line.to_ascii_uppercase();
        if upper.starts_with("COPY ") && upper.ends_with("FROM STDIN;") {
            self.in_copy = true;
            return Line::Keep;
        }
        classify(line, &upper)
    }
}

fn classify(line: &str, upper: &str) -> Line {
    if let Some(rest) = strip(line, upper, "CREATE EXTENSION ") {
        let rest = strip_kw(rest, "IF NOT EXISTS ").unwrap_or(rest);
        let Some((ext, tail)) = name(rest) else {
            return Line::Keep;
        };
        let tail = tail
            .trim()
            .trim_end_matches(';')
            .trim()
            .to_ascii_uppercase();
        if tail.is_empty() || tail == "WITH SCHEMA PUBLIC" || tail == "SCHEMA PUBLIC" {
            return Line::Enable(ext);
        }
        return Line::Keep;
    }
    if let Some(rest) = strip(line, upper, "COMMENT ON EXTENSION ")
        && let Some((_, tail)) = name(rest)
        && tail.trim_start().to_ascii_uppercase().starts_with("IS ")
        && line.ends_with(';')
    {
        return Line::Skip;
    }
    if let Some(rest) = strip(line, upper, "DROP EXTENSION ") {
        let rest = strip_kw(rest, "IF EXISTS ").unwrap_or(rest);
        if let Some((_, tail)) = name(rest) {
            let tail = tail
                .trim()
                .trim_end_matches(';')
                .trim()
                .to_ascii_uppercase();
            if tail.is_empty() || tail == "RESTRICT" || tail == "CASCADE" {
                return Line::Skip;
            }
        }
    }
    Line::Keep
}

/// `line` without the keyword prefix (matched case-insensitively via `upper`).
fn strip<'a>(line: &'a str, upper: &str, kw: &str) -> Option<&'a str> {
    upper.starts_with(kw).then(|| &line[kw.len()..])
}

fn strip_kw<'a>(s: &'a str, kw: &str) -> Option<&'a str> {
    let s = s.trim_start();
    s.get(..kw.len())
        .filter(|p| p.eq_ignore_ascii_case(kw))
        .map(|_| &s[kw.len()..])
}

/// An allowlisted extension name (bare or double-quoted) at the start, and the rest.
fn name(s: &str) -> Option<(PgExtension, &str)> {
    let s = s.trim_start();
    let (word, rest) = if let Some(q) = s.strip_prefix('"') {
        let end = q.find('"')?;
        (&q[..end], &q[end + 1..])
    } else {
        let end = s
            .find(|c: char| c.is_whitespace() || c == ';')
            .unwrap_or(s.len());
        (&s[..end], &s[end..])
    };
    PgExtension::parse(word).map(|e| (e, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(l: &str) -> Line {
        Filter::default().line(l.as_bytes())
    }

    #[test]
    fn pg_dump_extension_lines() {
        let vector = PgExtension::parse("vector").unwrap();
        let uuid = PgExtension::parse("uuid-ossp").unwrap();
        assert_eq!(
            one("CREATE EXTENSION IF NOT EXISTS vector WITH SCHEMA public;\n"),
            Line::Enable(vector)
        );
        assert_eq!(
            one("CREATE EXTENSION IF NOT EXISTS \"uuid-ossp\" WITH SCHEMA public;"),
            Line::Enable(uuid)
        );
        assert_eq!(one("create extension vector;"), Line::Enable(vector));
        assert_eq!(
            one(
                "COMMENT ON EXTENSION vector IS 'vector data type and ivfflat and hnsw access methods';"
            ),
            Line::Skip
        );
        assert_eq!(one("DROP EXTENSION IF EXISTS pg_trgm;"), Line::Skip);
        assert_eq!(one("DROP EXTENSION pg_trgm CASCADE;"), Line::Skip);
    }

    #[test]
    fn others_pass_through() {
        for l in [
            "CREATE EXTENSION IF NOT EXISTS plpython3u WITH SCHEMA public;",
            "CREATE EXTENSION IF NOT EXISTS vector WITH SCHEMA evil;",
            "CREATE EXTENSION vector; DROP TABLE x;",
            "COMMENT ON EXTENSION plpgsql IS 'PL/pgSQL procedural language';",
            "DROP EXTENSION IF EXISTS dblink;",
            "DROP EXTENSION vector, dblink;",
            "CREATE TABLE t (v vector(3));",
            "COMMENT ON EXTENSION vector IS 'multi",
        ] {
            assert_eq!(one(l), Line::Keep, "{l}");
        }
    }

    #[test]
    fn copy_data_is_never_interpreted() {
        let mut f = Filter::default();
        assert_eq!(
            f.line(b"COPY public.notes (id, body) FROM stdin;\n"),
            Line::Keep
        );
        assert_eq!(f.line(b"DROP EXTENSION IF EXISTS pg_trgm;\n"), Line::Keep);
        assert_eq!(f.line(b"\\.\n"), Line::Keep);
        assert_eq!(f.line(b"DROP EXTENSION IF EXISTS pg_trgm;\n"), Line::Skip);
    }
}
