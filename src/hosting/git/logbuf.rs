//! Bounded log buffer: keeps the most recent bytes (errors are at the end of git output).

pub const LOG_CAP: usize = 256 * 1024;

pub struct LogBuf {
    cap: usize,
    buf: Vec<u8>,
    truncated: bool,
}

impl LogBuf {
    pub fn new(cap: usize) -> Self {
        Self {
            cap,
            buf: Vec::new(),
            truncated: false,
        }
    }

    pub fn push(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
        // Trim lazily so a stream of small chunks does not shift the buffer every time.
        if self.buf.len() > self.cap * 2 {
            self.trim();
        }
    }

    fn trim(&mut self) {
        if self.buf.len() > self.cap {
            let excess = self.buf.len() - self.cap;
            self.buf.drain(..excess);
            self.truncated = true;
        }
    }

    /// The kept text (lossy UTF-8), prefixed with a notice when older output was dropped.
    pub fn finish(mut self) -> String {
        self.trim();
        self.snapshot()
    }

    /// The text so far, as [`finish`](Self::finish) would return it, without consuming.
    pub fn snapshot(&self) -> String {
        let start = self.buf.len().saturating_sub(self.cap);
        let truncated = self.truncated || start > 0;
        // Postgres text cannot hold NUL.
        let text = String::from_utf8_lossy(&self.buf[start..]).replace('\0', "\u{FFFD}");
        if truncated {
            format!(
                "[earlier output truncated, last {} KB kept]\n{text}",
                self.cap / 1024
            )
        } else {
            text
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_logs_are_kept_whole() {
        let mut log = LogBuf::new(100);
        log.push(b"hello\n");
        log.push(b"world");
        assert_eq!(log.finish(), "hello\nworld");
    }

    #[test]
    fn keeps_the_tail_when_over_the_cap() {
        let mut log = LogBuf::new(10);
        log.push(b"0123456789");
        log.push(b"abcdefghij");
        log.push(b"KLMNO");
        let text = log.finish();
        assert!(text.starts_with("[earlier output truncated"));
        assert!(text.ends_with("fghijKLMNO"), "{text}");
    }

    #[test]
    fn memory_stays_bounded_while_streaming() {
        let mut log = LogBuf::new(1024);
        for _ in 0..10_000 {
            log.push(&[b'x'; 100]);
            assert!(log.buf.len() <= 2048 + 100);
        }
        let text = log.finish();
        assert!(text.len() < 1024 + 100);
    }

    #[test]
    fn cut_inside_a_multibyte_char_is_still_valid_text() {
        let mut log = LogBuf::new(5);
        log.push("ççççç".as_bytes());
        let text = log.finish();
        assert!(text.contains("earlier output truncated"));
    }
}
