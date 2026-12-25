//! `psql` takes backslash commands out of its input: `\!` runs a shell, `\copy`, `\i` and `\o`
//! read and write files. An imported file is a customer's, so it is fed behind
//! `\restrict <key>`, which refuses all of them until `\unrestrict <key>`, with a key the file
//! cannot know. A `psql` without `\restrict` (older than 13.22, 14.19, 15.14, 16.10, 17.6)
//! stops at that first line.

use std::{
    fs::File,
    io::{self, BufRead, BufReader, BufWriter, Read, Write},
    os::fd::OwnedFd,
};

use super::name;

/// The most of one line held at a time.
const CHUNK: u64 = 64 * 1024;

/// A pipe with the restriction followed by `sql`, fed by a thread that ends when `sql` does or
/// the reader goes away.
pub(super) fn behind(sql: OwnedFd) -> io::Result<OwnedFd> {
    let (reader, writer) = io::pipe()?;
    let key = name::generate_password();
    std::thread::Builder::new()
        .name("psql-restrict".into())
        .spawn(move || {
            // An error is the client gone: its own exit status is the answer.
            let _ = feed(File::from(sql), writer, &key);
        })?;
    Ok(reader.into())
}

fn feed(input: impl Read, output: impl Write, key: &str) -> io::Result<()> {
    let mut input = BufReader::with_capacity(CHUNK as usize, input);
    let mut output = BufWriter::new(output);
    writeln!(output, "\\restrict {key}")?;
    let mut chunk = Vec::new();
    let (mut first, mut line_start) = (true, true);
    let mut theirs = None;
    loop {
        if input.buffer().is_empty() {
            output.flush()?;
        }
        chunk.clear();
        if input.by_ref().take(CHUNK).read_until(b'\n', &mut chunk)? == 0 {
            return output.flush();
        }
        let whole = std::mem::replace(&mut line_start, chunk.ends_with(b"\n"));
        // `psql` skips a byte order mark on its first line only, which is now ours.
        let line = match chunk.strip_prefix(b"\xef\xbb\xbf") {
            Some(rest) if first => rest,
            _ => &chunk,
        };
        first = false;
        if !(whole && dumps_own(line, &mut theirs)) {
            output.write_all(line)?;
        }
    }
}

/// True for the `\restrict` line `pg_dump` itself writes, and the `\unrestrict` that matches
/// it: `psql` refuses a second `\restrict`, so both are left out. `open` is the dump's key.
fn dumps_own(line: &[u8], open: &mut Option<Vec<u8>>) -> bool {
    let line = line.trim_ascii_end();
    let key_after = |command: &[u8]| {
        line.strip_prefix(command)
            .filter(|k| !k.is_empty() && k.iter().all(u8::is_ascii_alphanumeric))
    };
    match open {
        None => {
            *open = key_after(b"\\restrict ").map(<[u8]>::to_vec);
            open.is_some()
        }
        Some(key) if key_after(b"\\unrestrict ") == Some(key.as_slice()) => {
            *open = None;
            true
        }
        Some(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fed(sql: &str) -> String {
        let mut out = Vec::new();
        feed(sql.as_bytes(), &mut out, "ours").unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn the_input_follows_the_restriction() {
        assert_eq!(fed("SELECT 1;"), "\\restrict ours\nSELECT 1;");
        assert_eq!(fed("\u{feff}SELECT 1;\n"), "\\restrict ours\nSELECT 1;\n");
    }

    #[test]
    fn only_a_dumps_own_pair_is_left_out() {
        let dump = "\\restrict abc\nA;\n\\restrict data\n\\unrestrict abc\n\
                    \\restrict def\r\nB;\n\\unrestrict def\r\n";
        assert_eq!(fed(dump), "\\restrict ours\nA;\n\\restrict data\nB;\n");
        // Nothing that would end the restriction is touched: `psql` judges it.
        for kept in [
            "\\unrestrict abc\n",
            "\\restrict a b\n",
            "SELECT 1 \\restrict a\n",
            "\\restrict a\\! sh\n",
        ] {
            assert_eq!(fed(kept), format!("\\restrict ours\n{kept}"));
        }
    }

    #[test]
    fn a_line_longer_than_the_buffer_passes_whole() {
        let long = format!("{}\\restrict abc\n", "x".repeat(CHUNK as usize));
        assert_eq!(fed(&long), format!("\\restrict ours\n{long}"));
    }
}
