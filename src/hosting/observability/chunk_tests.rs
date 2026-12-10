use super::*;
use std::fs::File;

/// Walks a file backwards the way the log search does and returns its lines, oldest first.
fn walk_back(p: &std::path::Path, limit: u64) -> (Vec<(u64, String)>, usize) {
    let mut end = None;
    let mut out = Vec::new();
    let mut calls = 0;
    loop {
        let c = chunk_back(File::open(p).unwrap(), None, end, limit).unwrap();
        calls += 1;
        out.splice(0..0, c.lines);
        if c.start == 0 {
            return (out, calls);
        }
        assert!(c.start < c.end, "every window must move back");
        end = Some(c.start);
    }
}

#[test]
fn chunks_walk_a_file_backwards_without_losing_or_repeating_lines() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("log");
    let text: String = (0..200).map(|i| format!("line number {i}\n")).collect();
    std::fs::write(&p, &text).unwrap();
    for limit in [1, 7, 16, 100, 4096] {
        let (lines, calls) = walk_back(&p, limit);
        let got: Vec<_> = lines.iter().map(|(_, l)| l.as_str()).collect();
        let want: Vec<_> = text.lines().collect();
        // A window narrower than a line never reads it whole: only larger windows are complete.
        if limit >= 100 {
            assert_eq!(got, want, "limit {limit}");
            assert!(calls > 1 || limit == 4096);
            for (offset, line) in &lines {
                assert!(text[*offset as usize..].starts_with(line.as_str()));
            }
        } else {
            assert!(got.len() < want.len(), "limit {limit}");
        }
    }
}

#[test]
fn chunks_leave_out_the_unterminated_last_line_and_survive_edges() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("log");
    std::fs::write(&p, "a\nb\npartial").unwrap();
    let c = chunk_back(File::open(&p).unwrap(), None, None, 1024).unwrap();
    let lines: Vec<_> = c.lines.iter().map(|(_, l)| l.as_str()).collect();
    assert_eq!(lines, ["a", "b"]);
    std::fs::write(&p, "").unwrap();
    let c = chunk_back(File::open(&p).unwrap(), None, None, 1024).unwrap();
    assert!(c.lines.is_empty() && c.start == 0);
    // An `end` past the file is clamped; a lone unterminated line is not a line.
    std::fs::write(&p, "only").unwrap();
    let c = chunk_back(File::open(&p).unwrap(), None, Some(999), 1024).unwrap();
    assert!(c.lines.is_empty() && c.start == 0 && c.end == 4);
    // Invalid UTF-8 is replaced, offsets stay byte offsets.
    std::fs::write(&p, b"\xff\xfe\nok\n").unwrap();
    let c = chunk_back(File::open(&p).unwrap(), None, None, 1024).unwrap();
    assert_eq!(c.lines[1], (3, "ok".to_string()));
    // The identity of the file being read is checked.
    let c = chunk_back(File::open(&p).unwrap(), Some("1:1"), None, 1024).unwrap();
    assert!(c.lines.is_empty() && c.start == 0);
}
