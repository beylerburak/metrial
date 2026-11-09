//! What the build queue reads from the machine: memory, cores and the memory use of running
//! build units (world-readable cgroup files, no helper needed).

/// `MemTotal` and `MemAvailable` in MiB from `/proc/meminfo`.
pub fn meminfo() -> (u64, u64) {
    let text = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    parse_meminfo(&text)
}

pub fn parse_meminfo(text: &str) -> (u64, u64) {
    let field = |name: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(name))
            .and_then(|rest| {
                rest.trim()
                    .trim_end_matches("kB")
                    .trim()
                    .parse::<u64>()
                    .ok()
            })
            .map(|kb| kb / 1024)
    };
    (
        field("MemTotal:").unwrap_or(0),
        field("MemAvailable:").unwrap_or(0),
    )
}

pub fn cores() -> u32 {
    std::thread::available_parallelism().map_or(1, |n| n.get() as u32)
}

/// `memory.current` of a cgroup (relative to `/sys/fs/cgroup`) in MiB; 0 when unknown.
pub fn cgroup_current_mb(cgroup: &str) -> u32 {
    if cgroup.split('/').any(|p| p == "..") {
        return 0;
    }
    std::fs::read_to_string(crate::hosting::git::unit::cgroup_dir(cgroup).join("memory.current"))
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .map_or(0, crate::hosting::git::unit::to_mb)
}

/// `memory.current` of a subscription user's slice in MiB (its apps and builds); 0 when
/// unknown.
pub fn slice_current_mb(user: &str) -> u32 {
    if !crate::hosting::valid_sys_user(user) {
        return 0;
    }
    let slice = crate::hosting::git::unit::slice_cgroup(&crate::hosting::systemd::slice_name(user));
    cgroup_current_mb(&slice)
}

/// Server-derived defaults: (concurrent builds, safety reserve MiB, build memory MiB).
pub fn defaults(cores: u32, total_mb: u64) -> (u32, u32, u32) {
    let by_ram = (total_mb / 4096) as u32;
    let concurrency = (cores / 2).min(by_ram).clamp(1, 64);
    let reserve = (total_mb / 10).clamp(1024, (total_mb / 2).max(1024)) as u32;
    let memory = (total_mb / 2).clamp(512, 4096) as u32;
    (concurrency, reserve, memory)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meminfo_parses() {
        let t = "MemTotal:       28672000 kB\nMemFree:  100 kB\nMemAvailable:   20480000 kB\n";
        assert_eq!(parse_meminfo(t), (28000, 20000));
        assert_eq!(parse_meminfo(""), (0, 0));
    }

    #[test]
    fn defaults_follow_the_server() {
        // server1: 10 vCPU, 28 GB.
        assert_eq!(defaults(10, 28_672), (5, 2867, 4096));
        // A small VPS: 2 cores, 2 GB.
        assert_eq!(defaults(2, 2048), (1, 1024, 1024));
        assert_eq!(defaults(64, 512_000), (32, 51_200, 4096));
    }
}
