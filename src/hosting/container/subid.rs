//! Subordinate uid/gid ranges (`/etc/subuid`, `/etc/subgid`) for rootless Podman. Panel users are
//! system accounts, which `useradd` gives no range, so the helper hands each container user one
//! block of 65536 ids above every range already in use (same start in both files). `userdel`
//! drops the ranges again.

use std::{fs, io, path::Path, sync::Mutex};

use super::super::{
    exec,
    validate::{invalid, valid_sys_user},
};

pub const BLOCK: u64 = 65_536;
/// Where allocation starts (the shadow default `SUB_UID_MIN`).
const FIRST: u64 = 100_000;
/// Ids must stay below 2^32 - 1.
const LIMIT: u64 = u32::MAX as u64;

static LOCK: Mutex<()> = Mutex::new(());

/// `(start, count)` ranges of `user` in a subid file's text.
fn ranges_of<'a>(text: &'a str, user: &'a str) -> impl Iterator<Item = (u64, u64)> + 'a {
    entries(text)
        .filter(move |(u, _, _)| *u == user)
        .map(|(_, s, c)| (s, c))
}

fn entries(text: &str) -> impl Iterator<Item = (&str, u64, u64)> {
    text.lines().filter_map(|l| {
        let mut p = l.trim().split(':');
        let (u, s, c) = (p.next()?, p.next()?.parse().ok()?, p.next()?.parse().ok()?);
        Some((u, s, c))
    })
}

/// Whether `user` already has a full block in the text.
fn has_block(text: &str, user: &str) -> bool {
    ranges_of(text, user).any(|(_, c)| c >= BLOCK)
}

/// First id above every range in both files (at least [`FIRST`]).
pub fn next_start(subuid: &str, subgid: &str) -> io::Result<u64> {
    let end = entries(subuid)
        .chain(entries(subgid))
        .map(|(_, s, c)| s.saturating_add(c))
        .max()
        .unwrap_or(0)
        .max(FIRST);
    let start = end;
    if start + BLOCK > LIMIT {
        return Err(io::Error::other("no subordinate id range left"));
    }
    Ok(start)
}

/// Gives `user` a subuid and subgid block unless it has both already. Returns the start of the
/// new block, `None` when nothing changed.
pub fn ensure(dir: &Path, user: &str) -> io::Result<Option<u64>> {
    if !valid_sys_user(user) {
        return Err(invalid("user", user));
    }
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let read = |name: &str| match fs::read_to_string(dir.join(name)) {
        Ok(t) => Ok(t),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e),
    };
    let (uids, gids) = (read("subuid")?, read("subgid")?);
    if has_block(&uids, user) && has_block(&gids, user) {
        return Ok(None);
    }
    let start = next_start(&uids, &gids)?;
    let range = format!("{start}-{}", start + BLOCK - 1);
    exec::run(
        "usermod",
        &["--add-subuids", &range, "--add-subgids", &range, user],
    )?;
    Ok(Some(start))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_blocks_and_the_next_start() {
        let uids = "admin:100000:65536\nm5:165536:65536\n";
        let gids = "admin:100000:65536\n";
        assert!(has_block(uids, "m5"));
        assert!(!has_block(gids, "m5"));
        assert!(!has_block(uids, "m"));
        assert_eq!(next_start(uids, gids).unwrap(), 231_072);
        assert_eq!(next_start("", "").unwrap(), 100_000);
        assert_eq!(next_start("x:100000:10\n", "").unwrap(), 100_010);
        assert_eq!(next_start("junk\n#c\n", "").unwrap(), 100_000);
        assert!(next_start(&format!("a:{}:65536", u32::MAX as u64 - 70_000), "").is_err());
    }

    #[test]
    fn refuses_bad_users() {
        assert!(ensure(Path::new("/nonexistent"), "root").is_err());
        assert!(ensure(Path::new("/nonexistent"), "a:b").is_err());
    }
}
