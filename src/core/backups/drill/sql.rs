//! MariaDB/MySQL dumps name the account that owns each view, trigger and routine
//! (`DEFINER=`m1_shop`@`localhost``). Restoring them as any other account is refused without the
//! global SUPER right, which the scratch account must never have. A restore test therefore
//! imports a copy of the dump with those clauses removed (the objects then belong to the account
//! that imports them); the staged dump is a scratch copy, the backup itself is not changed.
use crate::hosting::lines::Pieces;
use regex::bytes::Regex;
use std::borrow::Cow;
use std::io::{self, Write};
use std::path::Path;
use std::sync::OnceLock;

fn definer() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r#"(?-u)DEFINER[ \t]*=[ \t]*(?:`[^`]*`|'[^']*'|"[^"]*"|[A-Za-z0-9_$]+)@(?:`[^`]*`|'[^']*'|"[^"]*"|[A-Za-z0-9_.%:-]+)"#,
        )
        .expect("definer pattern")
    })
}

/// One line of a dump without its `DEFINER=user@host` clauses. Data rows (`INSERT`, `REPLACE`) are
/// never touched.
pub(super) fn strip_definers(line: &[u8]) -> Cow<'_, [u8]> {
    if line.starts_with(b"INSERT ") || line.starts_with(b"REPLACE ") {
        return Cow::Borrowed(line);
    }
    definer().replace_all(line, &b""[..])
}

/// Writes `src` to `dst` (a new file) without the definer clauses, line by line in bounded
/// pieces (the clauses are at the start of their statements).
pub(super) fn strip_definers_file(src: &Path, dst: &Path) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut input = io::BufReader::with_capacity(256 * 1024, std::fs::File::open(src)?);
    let mut out = io::BufWriter::with_capacity(
        256 * 1024,
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(dst)?,
    );
    let mut pieces = Pieces::default();
    while let Some(piece) = pieces.next(&mut input)? {
        // Only a line's beginning is rewritten: a later piece may well be data.
        if piece.first {
            out.write_all(&strip_definers(piece.bytes))?;
        } else {
            out.write_all(piece.bytes)?;
        }
    }
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip(s: &str) -> String {
        String::from_utf8(strip_definers(s.as_bytes()).into_owned()).unwrap()
    }

    #[test]
    fn definers_of_views_triggers_and_routines_go() {
        assert_eq!(
            strip("/*!50013 DEFINER=`m1_shop`@`localhost` SQL SECURITY DEFINER */\n"),
            "/*!50013  SQL SECURITY DEFINER */\n"
        );
        assert_eq!(
            strip(
                "/*!50003 CREATE*/ /*!50017 DEFINER=`root`@`%`*/ /*!50003 TRIGGER t BEFORE INSERT ON a FOR EACH ROW SET NEW.x = 1 */;;\n"
            ),
            "/*!50003 CREATE*/ /*!50017 */ /*!50003 TRIGGER t BEFORE INSERT ON a FOR EACH ROW SET NEW.x = 1 */;;\n"
        );
        assert_eq!(
            strip("CREATE DEFINER='app'@'10.0.0.%' PROCEDURE p() BEGIN END;\n"),
            "CREATE  PROCEDURE p() BEGIN END;\n"
        );
        assert_eq!(
            strip("CREATE DEFINER = app@localhost FUNCTION f() RETURNS INT RETURN 1;\n"),
            "CREATE  FUNCTION f() RETURNS INT RETURN 1;\n"
        );
    }

    #[test]
    fn other_lines_and_data_stay() {
        for keep in [
            "INSERT INTO t VALUES ('DEFINER=`a`@`b`');\n",
            "REPLACE INTO t VALUES ('DEFINER=`a`@`b`');\n",
            "CREATE TABLE t (a int);\n",
            "/*!50013 SQL SECURITY DEFINER */\n",
            "CREATE DEFINER=CURRENT_USER VIEW v AS SELECT 1;\n",
        ] {
            assert_eq!(strip(keep), keep);
        }
    }

    #[test]
    fn long_lines_keep_their_data() {
        use crate::hosting::lines::PIECE;
        let dir = tempfile::tempdir().unwrap();
        let (src, dst) = (dir.path().join("a.sql"), dir.path().join("b.sql"));
        let filler = "x".repeat(PIECE - "INSERT INTO t VALUES ('".len());
        // The second piece of the row begins with what a definer clause looks like.
        let row = format!("INSERT INTO t VALUES ('{filler}DEFINER=`a`@`b`{filler}');\n");
        let view = format!("CREATE DEFINER=`a`@`b` VIEW v AS SELECT '{filler}{filler}';\n");
        std::fs::write(&src, format!("{row}{view}")).unwrap();
        strip_definers_file(&src, &dst).unwrap();
        let out = std::fs::read_to_string(&dst).unwrap();
        assert!(out == format!("{row}{}", view.replace("DEFINER=`a`@`b`", "")));
    }

    #[test]
    fn a_file_is_copied_line_by_line() {
        let dir = tempfile::tempdir().unwrap();
        let (src, dst) = (dir.path().join("a.sql"), dir.path().join("b.sql"));
        std::fs::write(
            &src,
            "CREATE TABLE t (a int);\n/*!50013 DEFINER=`x`@`y` SQL SECURITY DEFINER */\nlast line without newline",
        )
        .unwrap();
        strip_definers_file(&src, &dst).unwrap();
        assert_eq!(
            std::fs::read_to_string(&dst).unwrap(),
            "CREATE TABLE t (a int);\n/*!50013  SQL SECURITY DEFINER */\nlast line without newline"
        );
        // A new file only: an existing destination is never overwritten.
        assert!(strip_definers_file(&src, &dst).is_err());
    }
}
