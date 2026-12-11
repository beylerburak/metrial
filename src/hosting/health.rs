//! Server health from `/proc`, `statvfs` and (in system mode) `systemctl`: what the dashboard
//! and `metrial server status` show. Read-only and cheap; no extra crates.

use std::{ffi::CString, fs, process::Command};

use serde::Serialize;

use super::HostingConfig;

#[derive(Debug, Clone, Serialize)]
pub struct Health {
    pub hostname: String,
    /// `PRETTY_NAME` from `/etc/os-release`.
    pub os: String,
    pub kernel: String,
    pub uptime_seconds: u64,
    /// 1, 5 and 15 minute load averages.
    pub load: [f64; 3],
    pub cpus: usize,
    pub memory: Memory,
    pub disks: Vec<Disk>,
    pub services: Vec<Service>,
    pub panel: Panel,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Memory {
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_bytes: u64,
    pub swap_total_bytes: u64,
    pub swap_used_bytes: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Disk {
    pub mount: String,
    pub fs_type: String,
    pub total_bytes: u64,
    pub used_bytes: u64,
    /// Free for unprivileged users (what a site can still write).
    pub available_bytes: u64,
    /// Use% as `df` shows it: used share of what unprivileged users can fill, rounded up.
    pub percent: u8,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Service {
    /// `nginx`, `php8.3-fpm`, `mariadb`, `postgresql`.
    pub name: String,
    /// `None` when unknown (dev mode or not installed).
    pub version: Option<String>,
    /// `active`, `inactive`, `failed`, `activating`, ..., `not_installed` or `unknown` (dev).
    pub state: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Panel {
    pub version: &'static str,
    pub commit: &'static str,
    pub build_date: &'static str,
    pub pid: u32,
    /// Resident memory of this process.
    pub rss_bytes: u64,
}

/// File systems that hold data (skips proc, tmpfs, overlay, network shares, ...).
const DATA_FS: &[&str] = &[
    "ext2", "ext3", "ext4", "xfs", "btrfs", "zfs", "f2fs", "jfs", "reiserfs", "bcachefs",
];

/// Collects everything; never fails (missing pieces read as zero / unknown).
pub fn collect(cfg: &HostingConfig, php_versions: &[String]) -> Health {
    let read = |p: &str| fs::read_to_string(p).unwrap_or_default();
    let build = crate::core::server::version();
    Health {
        hostname: read("/proc/sys/kernel/hostname").trim().to_string(),
        os: os_name(&read("/etc/os-release")),
        kernel: read("/proc/sys/kernel/osrelease").trim().to_string(),
        uptime_seconds: parse_uptime(&read("/proc/uptime")),
        load: parse_loadavg(&read("/proc/loadavg")),
        cpus: std::thread::available_parallelism().map_or(1, |n| n.get()),
        memory: parse_meminfo(&read("/proc/meminfo")),
        disks: disks(&read("/proc/mounts")),
        services: services(cfg.system, php_versions),
        panel: Panel {
            version: build.version,
            commit: build.commit,
            build_date: build.build_date,
            pid: std::process::id(),
            rss_bytes: parse_rss(&read("/proc/self/status")),
        },
    }
}

fn os_name(os_release: &str) -> String {
    os_release
        .lines()
        .find_map(|l| l.strip_prefix("PRETTY_NAME="))
        .map(|v| v.trim().trim_matches('"').to_string())
        .unwrap_or_else(|| "Linux".into())
}

fn parse_uptime(s: &str) -> u64 {
    s.split_whitespace()
        .next()
        .and_then(|v| v.parse::<f64>().ok())
        .map_or(0, |v| v as u64)
}

fn parse_loadavg(s: &str) -> [f64; 3] {
    let mut it = s.split_whitespace().map(|v| v.parse().unwrap_or(0.0));
    [
        it.next().unwrap_or(0.0),
        it.next().unwrap_or(0.0),
        it.next().unwrap_or(0.0),
    ]
}

/// `/proc/meminfo` values are in kB.
fn parse_meminfo(s: &str) -> Memory {
    let kb = |key: &str| -> u64 {
        s.lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))
            .and_then(|v| v.split_whitespace().next()?.parse::<u64>().ok())
            .unwrap_or(0)
            * 1024
    };
    let total = kb("MemTotal");
    let available = kb("MemAvailable");
    let swap_total = kb("SwapTotal");
    Memory {
        total_bytes: total,
        available_bytes: available,
        used_bytes: total.saturating_sub(available),
        swap_total_bytes: swap_total,
        swap_used_bytes: swap_total.saturating_sub(kb("SwapFree")),
    }
}

fn parse_rss(status: &str) -> u64 {
    status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .and_then(|v| v.split_whitespace().next()?.parse::<u64>().ok())
        .unwrap_or(0)
        * 1024
}

/// `(device, mount, fs type)` of data file systems, one per device, shortest mount first.
fn data_mounts(mounts: &str) -> Vec<(String, String, String)> {
    let mut found: Vec<(String, String, String)> = Vec::new();
    for line in mounts.lines() {
        let mut f = line.split_whitespace();
        let (Some(dev), Some(mount), Some(fs_type)) = (f.next(), f.next(), f.next()) else {
            continue;
        };
        if !DATA_FS.contains(&fs_type) || mount.starts_with("/snap/") {
            continue;
        }
        // `/proc/mounts` escapes spaces as \040.
        let mount = mount.replace("\\040", " ");
        match found.iter_mut().find(|(d, _, _)| d == dev) {
            Some(existing) if mount.len() < existing.1.len() => existing.1 = mount,
            Some(_) => {}
            None => found.push((dev.to_string(), mount, fs_type.to_string())),
        }
    }
    found.sort_by(|a, b| a.1.cmp(&b.1));
    found
}

fn disks(mounts: &str) -> Vec<Disk> {
    let mut list: Vec<Disk> = data_mounts(mounts)
        .into_iter()
        .filter_map(|(_, mount, fs_type)| statvfs(&mount, fs_type))
        .collect();
    if list.is_empty()
        && let Some(root) = statvfs("/", "unknown".into())
    {
        list.push(root);
    }
    list
}

fn statvfs(mount: &str, fs_type: String) -> Option<Disk> {
    let path = CString::new(mount).ok()?;
    // SAFETY: `path` is a valid C string and `st` a properly sized out-parameter.
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(path.as_ptr(), &mut st) } != 0 {
        return None;
    }
    let frsize = st.f_frsize as u64;
    let total = st.f_blocks as u64 * frsize;
    let free = st.f_bfree as u64 * frsize;
    let used = total.saturating_sub(free);
    let available = st.f_bavail as u64 * frsize;
    Some(Disk {
        mount: mount.to_string(),
        fs_type,
        total_bytes: total,
        used_bytes: used,
        available_bytes: available,
        percent: use_percent(used, available),
    })
}

/// `df`'s Use%: `used / (used + available)`, rounded up. Blocks reserved for root count as
/// neither, so a disk is 100% full when nothing more can be written, not when the reserve is gone.
fn use_percent(used: u64, available: u64) -> u8 {
    let usable = u128::from(used) + u128::from(available);
    if usable == 0 {
        return 0;
    }
    (u128::from(used) * 100).div_ceil(usable).min(100) as u8
}

/// Services the panel drives. Outside system mode nothing is asked: state `unknown`.
fn services(system: bool, php_versions: &[String]) -> Vec<Service> {
    let mut list = vec![service(system, "nginx", &["nginx", "-v"])];
    for v in php_versions {
        let unit = format!("php{v}-fpm");
        let binary = format!("php-fpm{v}");
        list.push(service(system, &unit, &[&binary, "-v"]));
    }
    let mariadb = service(system, "mariadb", &["mariadb", "--version"]);
    if mariadb.state == "not_installed" {
        list.push(service(system, "mysql", &["mysqld", "--version"]));
    } else {
        list.push(mariadb);
    }
    list.push(service(system, "postgresql", &["psql", "--version"]));
    list
}

fn service(system: bool, unit: &str, version_cmd: &[&str]) -> Service {
    if !system {
        return Service {
            name: unit.into(),
            version: None,
            state: "unknown".into(),
        };
    }
    let state = unit_state(unit);
    let version = (state != "not_installed")
        .then(|| command_output(version_cmd).and_then(|out| parse_version(&out)))
        .flatten();
    Service {
        name: unit.into(),
        version,
        state,
    }
}

fn unit_state(unit: &str) -> String {
    let out = command_output(&[
        "systemctl",
        "show",
        &format!("{unit}.service"),
        "-p",
        "LoadState,ActiveState",
    ])
    .unwrap_or_default();
    parse_unit_state(&out)
}

/// `LoadState=loaded\nActiveState=active` -> `active`; a missing unit -> `not_installed`.
pub(crate) fn parse_unit_state(out: &str) -> String {
    let get = |key: &str| {
        out.lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
            .map(str::trim)
    };
    match (get("LoadState"), get("ActiveState")) {
        (Some("not-found"), _) => "not_installed".into(),
        (_, Some(state)) if !state.is_empty() => state.into(),
        _ => "unknown".into(),
    }
}

/// stdout + stderr (nginx prints its version to stderr).
pub(crate) fn command_output(cmd: &[&str]) -> Option<String> {
    let (program, args) = cmd.split_first()?;
    let out = Command::new(program).args(args).output().ok()?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    Some(text)
}

/// The first `1.2` / `1.2.3` like token: `nginx version: nginx/1.24.0` -> `1.24.0`.
pub(crate) fn parse_version(out: &str) -> Option<String> {
    out.split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .map(|t| t.trim_matches('.'))
        .find(|t| t.contains('.') && t.split('.').all(|p| !p.is_empty()))
        .map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_files() {
        assert_eq!(parse_uptime("12345.67 9999.00\n"), 12345);
        assert_eq!(
            parse_loadavg("0.52 0.41 0.30 1/234 5678"),
            [0.52, 0.41, 0.30]
        );
        let mem = parse_meminfo(
            "MemTotal:        2048 kB\nMemFree: 100 kB\nMemAvailable:    1024 kB\nSwapTotal: 512 kB\nSwapFree: 256 kB\n",
        );
        assert_eq!(mem.total_bytes, 2048 * 1024);
        assert_eq!(mem.used_bytes, 1024 * 1024);
        assert_eq!(mem.swap_used_bytes, 256 * 1024);
        assert_eq!(
            parse_rss("Name: metrial\nVmRSS:\t   8120 kB\n"),
            8120 * 1024
        );
        assert_eq!(
            os_name("NAME=\"Ubuntu\"\nPRETTY_NAME=\"Ubuntu 24.04.1 LTS\"\n"),
            "Ubuntu 24.04.1 LTS"
        );
        assert_eq!(os_name(""), "Linux");
    }

    #[test]
    fn disk_percent_matches_df() {
        // a server on 2026-12-11: df said 83%; used / total gave 79%.
        assert_eq!(use_percent(334_301_569_024, 71_009_951_744), 83);
        assert_eq!(use_percent(50, 50), 50);
        assert_eq!(use_percent(1, 999), 1);
        assert_eq!(use_percent(10, 0), 100);
        assert_eq!(use_percent(0, 0), 0);
        assert_eq!(use_percent(u64::MAX, u64::MAX), 50);
    }

    #[test]
    fn keeps_one_data_mount_per_device() {
        let mounts = "proc /proc proc rw 0 0
/dev/sda1 / ext4 rw 0 0
tmpfs /run tmpfs rw 0 0
/dev/sda1 /var/lib/docker/x ext4 rw 0 0
/dev/sdb1 /srv/my\\040data xfs rw 0 0
/dev/loop0 /snap/core/1 squashfs ro 0 0
C:\\134 /mnt/c 9p rw 0 0";
        let found: Vec<_> = data_mounts(mounts)
            .into_iter()
            .map(|(_, m, t)| (m, t))
            .collect();
        assert_eq!(
            found,
            [
                ("/".to_string(), "ext4".to_string()),
                ("/srv/my data".to_string(), "xfs".to_string())
            ]
        );
    }

    #[test]
    fn parses_versions_and_states() {
        assert_eq!(
            parse_version("nginx version: nginx/1.24.0 (Ubuntu)").as_deref(),
            Some("1.24.0")
        );
        assert_eq!(
            parse_version("PHP 8.3.6 (fpm-fcgi) (built: Apr 15 2024)").as_deref(),
            Some("8.3.6")
        );
        assert_eq!(
            parse_version("mariadb  Ver 15.1 Distrib 10.11.8-MariaDB").as_deref(),
            Some("15.1")
        );
        assert_eq!(
            parse_version("psql (PostgreSQL) 16.4").as_deref(),
            Some("16.4")
        );
        assert_eq!(parse_version("no digits here"), None);
        assert_eq!(
            parse_unit_state("LoadState=loaded\nActiveState=active\n"),
            "active"
        );
        assert_eq!(
            parse_unit_state("LoadState=not-found\nActiveState=inactive\n"),
            "not_installed"
        );
        assert_eq!(parse_unit_state(""), "unknown");
    }

    #[test]
    fn dev_mode_asks_no_service() {
        let list = services(false, &["8.3".into()]);
        let names: Vec<_> = list.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["nginx", "php8.3-fpm", "mariadb", "postgresql"]);
        assert!(
            list.iter()
                .all(|s| s.state == "unknown" && s.version.is_none())
        );
    }

    #[test]
    fn collects_this_machine() {
        let h = collect(&HostingConfig::dev(), &[]);
        assert!(h.cpus >= 1);
        assert!(h.memory.total_bytes > 0);
        assert!(!h.disks.is_empty());
        assert!(h.panel.rss_bytes > 0);
        let panel = serde_json::to_value(h.panel).unwrap();
        let version = crate::core::server::version();
        assert_eq!(panel["version"], version.version);
        assert_eq!(panel["commit"], version.commit);
        assert_eq!(panel["build_date"], version.build_date);
    }
}
