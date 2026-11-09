//! Counters from the subscription slice.
use std::{io, path::Path};
/// cgroup v2 counters of the panel-managed slice, never a user-supplied path.
pub fn resources(user: &str) -> io::Result<Option<(u64, u64)>> {
    if !crate::hosting::validate::valid_sys_user(user) {
        return Err(io::Error::other("invalid user"));
    }
    let path =
        Path::new("/sys/fs/cgroup/metrial.slice").join(crate::hosting::systemd::slice_name(user));
    let cpu = match std::fs::read_to_string(path.join("cpu.stat")) {
        Ok(s) => s,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let usage = cpu
        .lines()
        .find_map(|l| l.strip_prefix("usage_usec "))
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| io::Error::other("invalid cpu.stat"))?;
    let memory = std::fs::read_to_string(path.join("memory.current"))?
        .trim()
        .parse()
        .map_err(io::Error::other)?;
    Ok(Some((usage, memory)))
}
