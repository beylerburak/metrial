//! The build step's own transient systemd unit: `systemd-run` puts the build command into
//! `metrial-deploy-<site>-<id>.service` under the subscription's slice with a memory cap and a
//! low CPU/IO priority, so a build can never eat the server (or the helper's cgroup) and an
//! out-of-memory build kills only itself. While it runs a watcher thread reads the unit's
//! cgroup (`memory.peak`, `memory.events`), so the panel learns how much the site's builds need
//! and can tell an out-of-memory kill from an ordinary failure.
//!
//! Also the per-subscription package cache (`<cache root>/<user>`): pnpm's store, npm's, yarn's
//! and corepack's caches shared by all sites of the subscription.

use std::{
    io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use serde::{Deserialize, Serialize};

use super::super::{
    HostingConfig, exec,
    systemd::{SystemdConfig, slice_name},
    validate::{invalid, valid_sys_user},
};

/// Bounds of a build's memory cap (MiB).
pub const MIN_MEMORY_MB: u32 = 256;
pub const MAX_MEMORY_MB: u32 = 1_048_576;
/// The build's CPU and IO weight (systemd default: 100), so serving apps win under load.
const WEIGHT: u32 = 20;
const NICE: i32 = 10;
/// Builds are the first the kernel's OOM killer picks (apps keep the default 0).
const OOM_SCORE_ADJUST: i32 = 500;
/// How often the watcher reads the cgroup.
const POLL: Duration = Duration::from_millis(250);

/// How the build unit is limited (from the panel: the site's build memory).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildLimits {
    /// `MemoryMax` (MiB), swap off. No `MemoryHigh`: throttling below the cap lets a runaway
    /// build crawl just under it until the timeout instead of being killed at once.
    pub memory_mb: u32,
}

impl BuildLimits {
    pub fn validate(&self) -> io::Result<()> {
        if (MIN_MEMORY_MB..=MAX_MEMORY_MB).contains(&self.memory_mb) {
            Ok(())
        } else {
            Err(invalid(
                "build memory (MiB)",
                &format!("must be {MIN_MEMORY_MB}..{MAX_MEMORY_MB}"),
            ))
        }
    }
}

/// `metrial-deploy-<site>-<id>.service` (`metrial-deploy-<id>.service` for very long names).
pub fn unit_name(site: &str, release: i64) -> String {
    let name = format!("metrial-deploy-{site}-{release}.service");
    if name.len() <= 240 {
        name
    } else {
        format!("metrial-deploy-{release}.service")
    }
}

/// The cgroup of a slice relative to `/sys/fs/cgroup`: every `-` opens a parent slice
/// (`metrial-m27.slice` lives in `metrial.slice/metrial-m27.slice`).
pub fn slice_cgroup(slice: &str) -> String {
    let stem = slice.strip_suffix(".slice").unwrap_or(slice);
    let parts: Vec<&str> = stem.split('-').collect();
    (1..=parts.len())
        .map(|n| format!("{}.slice", parts[..n].join("-")))
        .collect::<Vec<_>>()
        .join("/")
}

/// The unit's cgroup relative to `/sys/fs/cgroup`.
pub fn unit_cgroup(user: &str, unit: &str) -> String {
    format!("{}/{unit}", slice_cgroup(&slice_name(user)))
}

/// Where systemd's own cgroup tree starts, from this process's cgroup (`0::<path>`): the part
/// before `/system.slice/` or `/user.slice/`. Empty on a normal server; inside a container with
/// the host's cgroup namespace it is the container's cgroup (the last such marker wins, the
/// container's own systemd tree sits under its scope).
pub fn cgroup_root() -> String {
    // PID 1 (systemd) sits in `<root>/init.scope`; that also holds for a process outside
    // systemd's units (a `docker exec`). Hidden from the panel (`ProtectProc`): its own then.
    if let Some(root) = std::fs::read_to_string("/proc/1/cgroup")
        .ok()
        .and_then(|t| init_root(&t))
    {
        return root;
    }
    let text = std::fs::read_to_string("/proc/self/cgroup").unwrap_or_default();
    root_of(&text)
}

/// The root of systemd's tree from PID 1's `0::<root>/init.scope`.
pub fn init_root(proc_cgroup: &str) -> Option<String> {
    let path = proc_cgroup.lines().find_map(|l| l.strip_prefix("0::"))?;
    let root = path.strip_suffix("/init.scope")?;
    Some(root.trim_matches('/').to_string())
}

pub fn root_of(proc_cgroup: &str) -> String {
    let Some(path) = proc_cgroup.lines().find_map(|l| l.strip_prefix("0::")) else {
        return String::new();
    };
    ["/system.slice/", "/user.slice/", "/metrial.slice/"]
        .iter()
        .filter_map(|m| path.rfind(m))
        .max()
        .map_or(String::new(), |i| path[..i].trim_matches('/').to_string())
}

/// The absolute folder of a cgroup given relative to systemd's tree.
pub fn cgroup_dir(rel: &str) -> PathBuf {
    let root = cgroup_root();
    let mut p = PathBuf::from("/sys/fs/cgroup");
    if !root.is_empty() {
        p.push(root);
    }
    p.join(rel)
}

/// `systemd-run` arguments up to and including `--`; the command follows.
pub fn run_args(user: &str, unit: &str, limits: &BuildLimits, timeout: Duration) -> Vec<String> {
    let props = [
        format!("MemoryMax={}M", limits.memory_mb),
        "MemorySwapMax=0".to_string(),
        "MemoryAccounting=yes".to_string(),
        format!("CPUWeight={WEIGHT}"),
        format!("IOWeight={WEIGHT}"),
        format!("Nice={NICE}"),
        "OOMPolicy=stop".to_string(),
        // When the slice or the server runs short, the kernel kills a build before an app.
        format!("OOMScoreAdjust={OOM_SCORE_ADJUST}"),
        // The sandbox builds had inside the helper (they ran from its cgroup before).
        "NoNewPrivileges=yes".to_string(),
        "ProtectSystem=true".to_string(),
        "ProtectHome=true".to_string(),
        "PrivateTmp=yes".to_string(),
        "PrivateDevices=yes".to_string(),
        "ProtectKernelTunables=yes".to_string(),
        "ProtectKernelModules=yes".to_string(),
        "ProtectKernelLogs=yes".to_string(),
        "ProtectControlGroups=yes".to_string(),
        "RestrictSUIDSGID=yes".to_string(),
        "LockPersonality=yes".to_string(),
        format!("RuntimeMaxSec={}", timeout.as_secs() + 30),
        "TimeoutStopSec=15s".to_string(),
    ];
    let mut args = vec![
        format!("--unit={unit}"),
        format!("--slice={}", slice_name(user)),
        format!("--uid={user}"),
        format!("--gid={user}"),
        format!("--description=metrial build {unit}"),
        "--pipe".into(),
        "--wait".into(),
        "--quiet".into(),
    ];
    for p in props {
        args.push("-p".into());
        args.push(p);
    }
    args.push("--".into());
    args
}

/// `[Service]` lines with the same limits for a persistent build unit (container images).
pub fn directives(limits: &BuildLimits) -> String {
    format!(
        "MemoryAccounting=yes\nMemoryMax={}M\nMemorySwapMax=0\nCPUWeight={WEIGHT}\nIOWeight={WEIGHT}\nNice={NICE}\nOOMScoreAdjust={OOM_SCORE_ADJUST}\n",
        limits.memory_mb
    )
}

/// `Result` and `MemoryPeak` (bytes) of a unit that finished.
pub fn result_of(sd: &SystemdConfig, unit: &str) -> (Option<String>, Option<u64>) {
    let shown = sd
        .ctl_output(&["show", unit, "-p", "Result", "-p", "MemoryPeak"])
        .ok()
        .flatten()
        .unwrap_or_default();
    let (mut result, mut peak) = (None, None);
    for line in shown.lines() {
        if let Some(v) = line.strip_prefix("Result=") {
            result = Some(v.trim().to_string()).filter(|v| !v.is_empty());
        } else if let Some(v) = line.strip_prefix("MemoryPeak=") {
            peak = v.trim().parse::<u64>().ok();
        }
    }
    (result, peak)
}

/// What the build's unit used.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildStats {
    pub unit: String,
    /// Highest memory use seen (MiB); 0 when unknown.
    pub peak_mb: u32,
    pub cap_mb: u32,
    /// The kernel killed a process of the build for memory (its own cap, the slice's or the
    /// server's).
    pub oom: bool,
}

impl BuildStats {
    /// The build hit its own cap (as opposed to the subscription's slice or the whole server
    /// running out while other builds ran).
    pub fn own_cap(&self) -> bool {
        self.peak_mb as u64 * 100 >= self.cap_mb as u64 * 95
    }

    pub fn oom_message(&self) -> String {
        let why = if self.own_cap() {
            "raise this site's build memory (metrial build memory <domain> <MB>)"
        } else {
            "the subscription's or the server's memory ran short"
        };
        format!(
            "build ran out of memory: peak {}, limit {}; {why}",
            human_mb(self.peak_mb),
            human_mb(self.cap_mb)
        )
    }
}

/// `900 MB`, `2 GB`, `3.1 GB`.
pub fn human_mb(mb: u32) -> String {
    if mb < 1024 {
        return format!("{mb} MB");
    }
    let tenths = (mb as u64 * 10 + 512) / 1024;
    if tenths.is_multiple_of(10) {
        format!("{} GB", tenths / 10)
    } else {
        format!("{}.{} GB", tenths / 10, tenths % 10)
    }
}

/// Reads the cgroup of a running unit until stopped: highest `memory.peak` (or
/// `memory.current`) and the `oom_kill` count.
pub struct Watcher {
    stop: Arc<AtomicBool>,
    handle: thread::JoinHandle<(u64, u64)>,
}

impl Watcher {
    pub fn start(cgroup: PathBuf) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let handle = thread::spawn(move || {
            let (mut peak, mut kills) = (0u64, 0u64);
            loop {
                let last = flag.load(Ordering::Relaxed);
                let (p, k) = read_cgroup(&cgroup);
                peak = peak.max(p);
                kills = kills.max(k);
                if last {
                    return (peak, kills);
                }
                thread::sleep(POLL);
            }
        });
        Self { stop, handle }
    }

    /// Peak bytes and OOM kills seen.
    pub fn finish(self) -> (u64, u64) {
        self.stop.store(true, Ordering::Relaxed);
        self.handle.join().unwrap_or((0, 0))
    }
}

fn read_cgroup(dir: &Path) -> (u64, u64) {
    let num = |name: &str| {
        std::fs::read_to_string(dir.join(name))
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
    };
    let peak = num("memory.peak").or_else(|| num("memory.current"));
    let kills = std::fs::read_to_string(dir.join("memory.events"))
        .ok()
        .map(|s| parse_oom_kills(&s))
        .unwrap_or(0);
    (peak.unwrap_or(0), kills)
}

/// `oom_kill N` of a `memory.events` file.
pub fn parse_oom_kills(events: &str) -> u64 {
    events
        .lines()
        .find_map(|l| l.strip_prefix("oom_kill "))
        .and_then(|n| n.trim().parse().ok())
        .unwrap_or(0)
}

/// After the run: the unit's `Result` and `MemoryPeak` (a failed unit stays loaded until
/// `reset-failed`), then makes sure it is gone (stopped when the client timed out).
pub fn collect(sd: &SystemdConfig, unit: &str) -> (Option<String>, Option<u64>) {
    let (result, peak) = result_of(sd, unit);
    let _ = sd.ctl(&["stop", unit]);
    let _ = sd.ctl(&["reset-failed", unit]);
    (result, peak)
}

pub fn to_mb(bytes: u64) -> u32 {
    bytes.div_ceil(1024 * 1024).min(u32::MAX as u64) as u32
}

/// Root of the per-subscription package caches: `METRIAL_BUILD_CACHE_DIR`, by default
/// `/var/lib/metrial/cache` on a server and `var/build-cache` in development.
pub fn cache_root(cfg: &HostingConfig) -> PathBuf {
    match std::env::var("METRIAL_BUILD_CACHE_DIR") {
        Ok(v) if !v.trim().is_empty() => PathBuf::from(v.trim()),
        _ if cfg.system => PathBuf::from("/var/lib/metrial/cache"),
        _ => PathBuf::from("var/build-cache"),
    }
}

/// The subscription's cache folder: created `0700` and owned by the user (the root is `0711
/// root`, so users cannot see each other's). Refuses a symlink in its place.
pub fn ensure_cache(cfg: &HostingConfig, user: &str) -> io::Result<PathBuf> {
    if !valid_sys_user(user) {
        return Err(invalid("user", user));
    }
    let root = cache_root(cfg);
    let dir = root.join(user);
    if std::fs::symlink_metadata(&dir).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(io::Error::other(format!("{} is a symlink", dir.display())));
    }
    if !cfg.system {
        std::fs::create_dir_all(&dir)?;
        return std::fs::canonicalize(dir);
    }
    let (r, d) = (
        root.to_string_lossy().into_owned(),
        dir.to_string_lossy().into_owned(),
    );
    exec::run(
        "install",
        &["-d", "-m", "0711", "-o", "root", "-g", "root", &r],
    )?;
    exec::run("install", &["-d", "-m", "0700", "-o", user, "-g", user, &d])?;
    Ok(dir)
}

/// Package-manager settings that point every tool at the shared cache. Put before the site's
/// own variables, so a build can still override them.
pub fn cache_env(dir: &Path) -> Vec<(String, String)> {
    let at = |sub: &str| dir.join(sub).to_string_lossy().into_owned();
    vec![
        ("npm_config_store_dir".into(), at("pnpm-store")),
        // A working copy linked from another store is reinstalled instead of asking.
        ("npm_config_confirm_modules_purge".into(), "false".into()),
        ("npm_config_cache".into(), at("npm")),
        ("YARN_CACHE_FOLDER".into(), at("yarn")),
        ("COREPACK_HOME".into(), at("corepack")),
        ("BUN_INSTALL_CACHE_DIR".into(), at("bun")),
    ]
}

/// Removes the subscription's cache (subscription removal); a missing one is fine.
pub fn remove_cache(cfg: &HostingConfig, user: &str) -> io::Result<()> {
    if !valid_sys_user(user) {
        return Err(invalid("user", user));
    }
    let dir = cache_root(cfg).join(user);
    match std::fs::symlink_metadata(&dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
        Ok(m) if m.file_type().is_symlink() => std::fs::remove_file(dir),
        Ok(_) => std::fs::remove_dir_all(dir),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slice_paths_follow_dashes() {
        assert_eq!(
            slice_cgroup("metrial-m27.slice"),
            "metrial.slice/metrial-m27.slice"
        );
        assert_eq!(
            slice_cgroup("metrial-a-b.slice"),
            "metrial.slice/metrial-a.slice/metrial-a-b.slice"
        );
        assert_eq!(
            unit_cgroup("m27", "metrial-deploy-x.test-5.service"),
            "metrial.slice/metrial-m27.slice/metrial-deploy-x.test-5.service"
        );
    }

    #[test]
    fn cgroup_root_of_a_container() {
        assert_eq!(root_of("0::/system.slice/metrial.service\n"), "");
        assert_eq!(
            root_of("0::/system.slice/docker-ab.scope/system.slice/metrial.service\n"),
            "system.slice/docker-ab.scope"
        );
        assert_eq!(root_of("0::/\n"), "");
        assert_eq!(init_root("0::/init.scope\n").as_deref(), Some(""));
        assert_eq!(
            init_root("0::/system.slice/docker-ab.scope/init.scope\n").as_deref(),
            Some("system.slice/docker-ab.scope")
        );
        assert_eq!(init_root("0::/\n"), None);
        assert_eq!(root_of(""), "");
    }

    #[test]
    fn unit_names_stay_short() {
        assert_eq!(unit_name("a.test", 7), "metrial-deploy-a.test-7.service");
        let long = format!("{}.test", "a".repeat(240));
        assert_eq!(unit_name(&long, 7), "metrial-deploy-7.service");
    }

    #[test]
    fn run_args_cap_and_deprioritize() {
        let l = BuildLimits { memory_mb: 4096 };
        let a = run_args("m27", "u.service", &l, Duration::from_secs(900)).join(" ");
        for want in [
            "--unit=u.service",
            "--slice=metrial-m27.slice",
            "--uid=m27",
            "--pipe",
            "--wait",
            "MemoryMax=4096M",
            "MemorySwapMax=0",
            "CPUWeight=20",
            "IOWeight=20",
            "Nice=10",
            "RuntimeMaxSec=930",
            "OOMScoreAdjust=500",
        ] {
            assert!(a.contains(want), "{want} in {a}");
        }
        assert!(a.ends_with(" --"));
        assert!(
            !a.contains("MemoryHigh"),
            "throttling would stall a runaway build"
        );
    }

    #[test]
    fn limits_validate() {
        assert!(BuildLimits { memory_mb: 255 }.validate().is_err());
        assert!(BuildLimits { memory_mb: 256 }.validate().is_ok());
    }

    #[test]
    fn oom_kills_and_own_cap() {
        assert_eq!(
            parse_oom_kills("low 0\nhigh 3\nmax 9\noom 1\noom_kill 2\noom_group_kill 0\n"),
            2
        );
        assert_eq!(parse_oom_kills(""), 0);
        let s = |peak| BuildStats {
            unit: "u".into(),
            peak_mb: peak,
            cap_mb: 1000,
            oom: true,
        };
        assert!(s(990).own_cap());
        assert!(!s(600).own_cap());
        assert!(
            s(1000)
                .oom_message()
                .starts_with("build ran out of memory: peak 1000 MB, limit 1000 MB; raise")
        );
        let big = BuildStats {
            peak_mb: 3174,
            cap_mb: 2048,
            ..s(0)
        };
        assert!(
            big.oom_message()
                .starts_with("build ran out of memory: peak 3.1 GB, limit 2 GB;")
        );
        assert!(s(300).oom_message().contains("ran short"));
        assert_eq!(human_mb(1536), "1.5 GB");
    }

    #[test]
    fn cache_env_points_into_the_folder() {
        let env = cache_env(Path::new("/c/m1"));
        assert!(env.contains(&("npm_config_store_dir".into(), "/c/m1/pnpm-store".into())));
        assert!(
            env.iter()
                .all(|(k, _)| super::super::build::valid_env_key(k))
        );
    }
}
