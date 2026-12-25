//! Lines of any length in bounded memory. A line of a database dump is as long as the source's
//! `max_allowed_packet` or a row allows (up to 1 GiB), so it is passed on in pieces; what is
//! looked at or rewritten sits at the start of its statement, in the first piece.
use std::io::{self, BufRead, Read};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt};

/// Most of a line held in memory at once.
pub const PIECE: usize = 1 << 20;

/// The next bytes of the input, never past a line end.
pub struct Piece<'a> {
    pub bytes: &'a [u8],
    /// The piece begins a line.
    pub first: bool,
    /// The piece is all of a line longer than it: it has no end of line and more follows (or
    /// the input ends exactly here).
    pub cut: bool,
}

/// Reads an input piece by piece; see the module.
#[derive(Default)]
pub struct Pieces {
    buf: Vec<u8>,
    inside_line: bool,
}

impl Pieces {
    fn piece(&mut self) -> Option<Piece<'_>> {
        if self.buf.is_empty() {
            return None;
        }
        let first = !self.inside_line;
        let ended = self.buf.ends_with(b"\n");
        self.inside_line = !ended;
        Some(Piece {
            bytes: &self.buf,
            first,
            cut: !ended && self.buf.len() == PIECE,
        })
    }

    pub fn next<R: BufRead>(&mut self, input: &mut R) -> io::Result<Option<Piece<'_>>> {
        self.buf.clear();
        input.take(PIECE as u64).read_until(b'\n', &mut self.buf)?;
        Ok(self.piece())
    }

    pub async fn next_async<R: AsyncBufRead + Unpin>(
        &mut self,
        input: &mut R,
    ) -> io::Result<Option<Piece<'_>>> {
        self.buf.clear();
        input
            .take(PIECE as u64)
            .read_until(b'\n', &mut self.buf)
            .await?;
        Ok(self.piece())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_lines_come_in_pieces_and_nothing_is_lost() {
        let mut input = vec![b'x'; 2 * PIECE + 5];
        input.extend_from_slice(b"\nshort\n\nlast");
        let (mut pieces, mut reader) = (Pieces::default(), &input[..]);
        let (mut out, mut seen) = (Vec::new(), Vec::new());
        while let Some(p) = pieces.next(&mut reader).unwrap() {
            assert!(p.bytes.len() <= PIECE);
            seen.push((p.bytes.len(), p.first, p.cut));
            out.extend_from_slice(p.bytes);
        }
        assert_eq!(out, input);
        assert_eq!(
            seen,
            [
                (PIECE, true, true),
                (PIECE, false, true),
                (6, false, false),
                (6, true, false),
                (1, true, false),
                (4, true, false),
            ]
        );
    }
}
