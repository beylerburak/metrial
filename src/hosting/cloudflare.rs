//! Cloudflare in front of customer sites: the address ranges Cloudflare connects from, the nginx
//! real-IP config that turns `CF-Connecting-IP` into the visitor address, and range matching for
//! "is this domain proxied by Cloudflare?".
//!
//! nginx's realip module only believes the header when the TCP peer is inside a
//! `set_real_ip_from` range, so a client that is not Cloudflare cannot choose its address. The
//! config is one server-wide file (`conf.d/metrial-realip.conf`, http context); it is removed
//! when the feature is off. A list fetched from cloudflare.com must pass [`Ranges::validate`]
//! before it replaces the last good one (fail safe).

use std::{
    fs, io,
    net::IpAddr,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::{
    HostingConfig, exec,
    net::{Scope, scope},
    security as net,
};

/// Date of the shipped list (from https://www.cloudflare.com/ips-v4 and /ips-v6).
pub const SHIPPED_VERSION: &str = "2026-11-07";
pub const SHIPPED_V4: &[&str] = &[
    "173.245.48.0/20",
    "103.21.244.0/22",
    "103.22.200.0/22",
    "103.31.4.0/22",
    "141.101.64.0/18",
    "108.162.192.0/18",
    "190.93.240.0/20",
    "188.114.96.0/20",
    "197.234.240.0/22",
    "198.41.128.0/17",
    "162.158.0.0/15",
    "104.16.0.0/13",
    "104.24.0.0/14",
    "172.64.0.0/13",
    "131.0.72.0/22",
];
pub const SHIPPED_V6: &[&str] = &[
    "2400:cb00::/32",
    "2606:4700::/32",
    "2803:f800::/32",
    "2405:b500::/32",
    "2405:8100::/32",
    "2a06:98c0::/29",
    "2c0f:f248::/32",
];
pub const URL_V4: &str = "https://www.cloudflare.com/ips-v4";
pub const URL_V6: &str = "https://www.cloudflare.com/ips-v6";
/// The header Cloudflare sets with the visitor's address.
pub const HEADER: &str = "CF-Connecting-IP";
/// Test-only extra ranges (`scripts/e2e`): read by the panel (detection) and the helper (nginx).
/// Never set on a real server: it makes these peers' header believed.
pub const TEST_RANGES_ENV: &str = "METRIAL_CLOUDFLARE_TEST_RANGES";

/// Most ranges per family accepted from a fetched list (Cloudflare publishes ~15 + ~7).
const MAX_PER_FAMILY: usize = 100;
/// Widest prefix accepted: a broader one would trust a large part of the internet.
const MIN_PREFIX_V4: u8 = 8;
const MIN_PREFIX_V6: u8 = 16;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ranges {
    pub v4: Vec<String>,
    pub v6: Vec<String>,
}

impl Ranges {
    pub fn shipped() -> Self {
        Self {
            v4: SHIPPED_V4.iter().map(|s| s.to_string()).collect(),
            v6: SHIPPED_V6.iter().map(|s| s.to_string()).collect(),
        }
    }

    /// A list that may replace the last good one: both families present, every entry a
    /// canonical public CIDR of its family, not too broad, not too many.
    pub fn validate(&self) -> Result<(), String> {
        for (list, v6) in [(&self.v4, false), (&self.v6, true)] {
            let family = if v6 { "IPv6" } else { "IPv4" };
            if list.is_empty() {
                return Err(format!("no {family} ranges"));
            }
            if list.len() > MAX_PER_FAMILY {
                return Err(format!("too many {family} ranges ({})", list.len()));
            }
            for entry in list {
                check_range(entry, v6).map_err(|e| format!("{entry:?}: {e}"))?;
            }
        }
        Ok(())
    }

    /// The address is inside one of the ranges.
    pub fn contains(&self, ip: IpAddr) -> bool {
        let ip = canonical(ip);
        let list = if ip.is_ipv4() { &self.v4 } else { &self.v6 };
        list.iter().any(|r| net::contains(r, ip))
    }

    pub fn len(&self) -> usize {
        self.v4.len() + self.v6.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// IPv4-mapped IPv6 addresses compare as IPv4.
fn canonical(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(ip, IpAddr::V4),
        v4 => v4,
    }
}

fn check_range(entry: &str, v6: bool) -> Result<(), String> {
    let (ip, bits) = net::cidr(entry).map_err(|e| e.to_string())?;
    if !entry.contains('/') {
        return Err("a CIDR range is expected".into());
    }
    if ip.is_ipv6() != v6 {
        return Err("wrong address family".into());
    }
    let min = if v6 { MIN_PREFIX_V6 } else { MIN_PREFIX_V4 };
    if bits < min {
        return Err(format!("prefix shorter than /{min}"));
    }
    if !net::contains(entry, ip) || host_bits_set(ip, bits) {
        return Err("host bits set".into());
    }
    if scope(ip) != Scope::Public {
        return Err("not a public range".into());
    }
    Ok(())
}

fn host_bits_set(ip: IpAddr, bits: u8) -> bool {
    match ip {
        IpAddr::V4(a) => {
            let v = u32::from(a);
            bits < 32 && v & (u32::MAX >> bits) != 0
        }
        IpAddr::V6(a) => {
            let v = u128::from(a);
            bits < 128 && v & (u128::MAX >> bits) != 0
        }
    }
}

/// One family's list as cloudflare.com serves it: one CIDR per line (blank lines ignored).
pub fn parse_list(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// Test-only extra ranges from [`TEST_RANGES_ENV`]: valid IPs/CIDRs only (any scope).
pub fn test_ranges() -> Vec<String> {
    std::env::var(TEST_RANGES_ENV)
        .unwrap_or_default()
        .split([',', ' '])
        .map(str::trim)
        .filter(|s| !s.is_empty() && net::cidr(s).is_ok())
        .map(str::to_string)
        .collect()
}

/// Where the server-wide file lives: `METRIAL_NGINX_REALIP`, else `conf.d/metrial-realip.conf`
/// next to the site folder (`/etc/nginx/metrial.d` -> `/etc/nginx/conf.d/...`).
pub fn config_path(cfg: &HostingConfig) -> PathBuf {
    if let Ok(p) = std::env::var("METRIAL_NGINX_REALIP")
        && !p.trim().is_empty()
    {
        return PathBuf::from(p.trim());
    }
    cfg.nginx_sites
        .parent()
        .unwrap_or(Path::new("."))
        .join("conf.d")
        .join("metrial-realip.conf")
}

/// The http-context config. `ranges` must be validated; `extra` are test-only ranges.
pub fn render(ranges: &Ranges, extra: &[String]) -> String {
    let mut out = String::from(
        "# Managed by metrial: visitor addresses behind Cloudflare. Manual changes are overwritten.\n\
         # The header is believed only when the connection comes from one of these ranges.\n",
    );
    for r in ranges.v4.iter().chain(&ranges.v6) {
        out.push_str(&format!("set_real_ip_from {r};\n"));
    }
    for r in extra {
        out.push_str(&format!("set_real_ip_from {r};  # test only\n"));
    }
    out.push_str(&format!("real_ip_header {HEADER};\n"));
    out
}

/// Writes (`Some`) or removes (`None`) the file; with `reload`, tests and reloads nginx and puts
/// the previous file back when the test fails. Returns whether anything changed.
pub fn apply(path: &Path, conf: Option<&str>, reload: bool) -> io::Result<bool> {
    let previous = fs::read_to_string(path).ok();
    if previous.as_deref() == conf {
        return Ok(false);
    }
    match conf {
        Some(text) => {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            let tmp = path.with_extension("conf.tmp");
            fs::write(&tmp, text)?;
            fs::rename(&tmp, path)?;
        }
        None => match fs::remove_file(path) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(e),
        },
    }
    if reload {
        if let Err(e) = exec::run("nginx", &["-t"]) {
            match &previous {
                Some(old) => {
                    let _ = fs::write(path, old);
                }
                None => {
                    let _ = fs::remove_file(path);
                }
            }
            return Err(e);
        }
        exec::run("nginx", &["-s", "reload"])?;
    }
    Ok(true)
}

/// For `metrial doctor`: the file's `set_real_ip_from` count, `None` when absent.
pub fn installed_ranges(path: &Path) -> Option<usize> {
    let text = fs::read_to_string(path).ok()?;
    Some(
        text.lines()
            .filter(|l| l.trim_start().starts_with("set_real_ip_from "))
            .count(),
    )
}

/// nginx was built with the realip module (`nginx -V`); `None` when nginx cannot be run.
pub fn realip_module() -> Option<bool> {
    let out = std::process::Command::new("nginx")
        .arg("-V")
        .output()
        .ok()?;
    let text =
        String::from_utf8_lossy(&out.stderr).to_string() + &String::from_utf8_lossy(&out.stdout);
    Some(text.contains("http_realip_module"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn shipped_list_is_valid() {
        Ranges::shipped().validate().unwrap();
    }

    #[test]
    fn matching() {
        let r = Ranges::shipped();
        assert!(r.contains(ip("104.16.1.2")));
        assert!(r.contains(ip("172.67.200.1")));
        assert!(r.contains(ip("2606:4700::6810:84e5")));
        assert!(r.contains(ip("::ffff:104.16.1.2")));
        assert!(!r.contains(ip("5.6.7.8")));
        assert!(!r.contains(ip("2001:db8::1")));
        assert!(!r.contains(ip("127.0.0.1")));
    }

    #[test]
    fn fetched_lists_are_checked() {
        let ok = |v4: &[&str], v6: &[&str]| {
            Ranges {
                v4: v4.iter().map(|s| s.to_string()).collect(),
                v6: v6.iter().map(|s| s.to_string()).collect(),
            }
            .validate()
        };
        assert!(ok(&["173.245.48.0/20"], &["2400:cb00::/32"]).is_ok());
        assert!(ok(&[], &["2400:cb00::/32"]).is_err());
        assert!(ok(&["173.245.48.0/20"], &[]).is_err());
        assert!(ok(&["0.0.0.0/0"], &["2400:cb00::/32"]).is_err());
        assert!(ok(&["8.0.0.0/7"], &["2400:cb00::/32"]).is_err());
        assert!(ok(&["173.245.48.0/20"], &["::/0"]).is_err());
        assert!(ok(&["10.0.0.0/8"], &["2400:cb00::/32"]).is_err());
        assert!(ok(&["127.0.0.0/8"], &["2400:cb00::/32"]).is_err());
        assert!(ok(&["173.245.48.1/20"], &["2400:cb00::/32"]).is_err());
        assert!(ok(&["173.245.48.1"], &["2400:cb00::/32"]).is_err());
        assert!(ok(&["2400:cb00::/32"], &["2400:cb00::/32"]).is_err());
        assert!(ok(&["<html>"], &["2400:cb00::/32"]).is_err());
        assert!(ok(&["1.2.3.0/24; include /etc/x"], &["2400:cb00::/32"]).is_err());
        let many: Vec<String> = (0..101).map(|i| format!("45.{i}.0.0/16")).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        assert!(ok(&many, &["2400:cb00::/32"]).is_err());
    }

    #[test]
    fn parses_the_published_format() {
        assert_eq!(
            parse_list("173.245.48.0/20\n103.21.244.0/22\n\n"),
            vec!["173.245.48.0/20", "103.21.244.0/22"]
        );
    }

    #[test]
    fn renders_trusted_peers_and_header() {
        let conf = render(&Ranges::shipped(), &["127.0.0.1/32".into()]);
        assert!(conf.contains("set_real_ip_from 173.245.48.0/20;\n"));
        assert!(conf.contains("set_real_ip_from 2c0f:f248::/32;\n"));
        assert!(conf.contains("set_real_ip_from 127.0.0.1/32;  # test only\n"));
        assert!(conf.ends_with("real_ip_header CF-Connecting-IP;\n"));
        // Never recursive: the client cannot add hops of its own.
        assert!(!conf.contains("real_ip_recursive"));
    }

    #[test]
    fn apply_writes_removes_and_reports_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("conf.d/metrial-realip.conf");
        assert!(apply(&path, Some("a\n"), false).unwrap());
        assert!(!apply(&path, Some("a\n"), false).unwrap());
        assert_eq!(installed_ranges(&path), Some(0));
        assert!(apply(&path, None, false).unwrap());
        assert!(!apply(&path, None, false).unwrap());
        assert_eq!(installed_ranges(&path), None);
    }
}
