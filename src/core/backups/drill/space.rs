//! Disk budget of a restore test. The database dumps of a backup are staged on this server's
//! disk (twice for MariaDB/MySQL, whose dumps are copied without their definer clauses), so a
//! test first looks at the free space, and the staging stops at what that allows instead of
//! filling the disk of every site on the server.
use crate::hosting::space::RESERVE;
pub(in crate::core::backups) use crate::hosting::space::{free_bytes, restore_budget};
use std::cell::Cell;
use std::io::{self, Write};
use std::path::Path;

/// Below this much usable space beyond the reserve a test does not start.
const MIN_BUDGET: u64 = 256 << 20;

/// How many bytes of dumps may be staged given `free` bytes: half of what is left after the
/// reserve (the second copy takes the other half). `None` when there is too little to test.
pub(super) fn dump_budget(free: u64) -> Option<u64> {
    let usable = free.saturating_sub(RESERVE);
    (usable >= MIN_BUDGET).then_some(usable / 2)
}

/// The budget for the folder `dir`, or why there is none.
pub(super) fn budget_for(dir: &Path) -> io::Result<u64> {
    dump_budget(free_bytes(dir)?).ok_or_else(|| {
        io::Error::other("not enough free disk space on the server for a restore test")
    })
}

/// "1.5 GiB" style text for error messages.
pub(in crate::core::backups) fn human(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// The error for dumps that do not fit the budget.
pub(super) fn too_large(budget: u64) -> io::Error {
    io::Error::other(format!(
        "the database dumps are larger than the free disk space allows for a restore test ({} at most)",
        human(budget)
    ))
}

/// A writer that stops at what is left of a budget shared by all the files of one restore.
pub(in crate::core::backups) struct Capped<'a, W> {
    inner: W,
    left: &'a Cell<u64>,
}

impl<'a, W> Capped<'a, W> {
    pub(in crate::core::backups) fn new(inner: W, left: &'a Cell<u64>) -> Self {
        Self { inner, left }
    }
}

impl<W: Write> Write for Capped<'_, W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if data.len() as u64 > self.left.get() {
            return Err(io::Error::new(
                io::ErrorKind::StorageFull,
                "the backup unpacks to more than the free disk space on the server allows",
            ));
        }
        let written = self.inner.write(data)?;
        self.left.set(self.left.get() - written as u64);
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_of_what_is_left_after_the_reserve() {
        assert_eq!(dump_budget(0), None);
        assert_eq!(dump_budget(RESERVE), None);
        assert_eq!(dump_budget(RESERVE + MIN_BUDGET - 1), None);
        assert_eq!(dump_budget(RESERVE + MIN_BUDGET), Some(MIN_BUDGET / 2));
        assert_eq!(dump_budget(RESERVE + (10 << 30)), Some(5 << 30));
    }

    #[test]
    fn files_of_one_restore_share_the_budget() {
        let left = Cell::new(10);
        let mut a = Capped::new(Vec::new(), &left);
        a.write_all(b"123456").unwrap();
        let mut b = Capped::new(Vec::new(), &left);
        b.write_all(b"1234").unwrap();
        let full = b.write_all(b"5").unwrap_err();
        assert_eq!(full.kind(), io::ErrorKind::StorageFull);
        assert_eq!(b.inner, b"1234");
    }

    #[test]
    fn sizes_read_plainly() {
        assert_eq!(human(0), "0 B");
        assert_eq!(human(1536), "1.5 KiB");
        assert_eq!(human(5 << 30), "5.0 GiB");
        assert!(too_large(2 << 20).to_string().contains("2.0 MiB"));
    }
}
