//! Guarded, bounded file and journal reads.
use super::parse_access;
use crate::hosting::{HostingConfig, guard};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::fs::MetadataExt,
    },
};
/// Opens one log file. nginx's logs and the PHP slow log are read from the root-owned tree
/// (see [`super::sitelogs`]); `php-error`, written by the pool's worker as the user, from the
/// home. Every component is opened with `O_NOFOLLOW` through retained directory descriptors, so
/// a rename race cannot redirect the read.
pub fn log_file(cfg: &HostingConfig, main: &str, domain: &str, kind: &str) -> io::Result<File> {
    if !crate::hosting::valid_domain(domain) {
        return Err(io::Error::other("invalid domain"));
    }
    let (start, components) = match super::sitelogs::components(main, domain, kind)? {
        Some(parts) => (super::sitelogs::root(cfg), parts),
        None => (
            guard::site_dir(&cfg.vhosts_root, main)?
                .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?,
            vec!["logs".to_string(), "php-error.log".to_string()],
        ),
    };
    use std::os::unix::fs::OpenOptionsExt;
    let mut dir = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY)
        .open(start)?;
    for (i, component) in components.iter().enumerate() {
        let c = std::ffi::CString::new(component.as_str()).map_err(io::Error::other)?;
        let flags = libc::O_RDONLY
            | libc::O_NOFOLLOW
            | libc::O_CLOEXEC
            | libc::O_NONBLOCK
            | if i + 1 < components.len() {
                libc::O_DIRECTORY
            } else {
                0
            };
        // SAFETY: CString and owned directory descriptor are alive for the syscall.
        let fd = unsafe { libc::openat(dir.as_raw_fd(), c.as_ptr(), flags) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: openat returned a new descriptor, now exclusively owned by File.
        dir = unsafe { File::from_raw_fd(fd) };
    }
    let meta = dir.metadata()?;
    if !meta.is_file() || meta.nlink() != 1 {
        return Err(io::Error::other(
            "log must be a plain file with a single link",
        ));
    }
    Ok(dir)
}

#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct LogQuery {
    pub kind: Option<String>,
    pub lines: Option<usize>,
    pub filter: Option<String>,
    pub status: Option<u16>,
}
impl LogQuery {
    pub fn validate(&self) -> Result<(), String> {
        let kind = self.kind.as_deref().unwrap_or("access");
        if !["access", "error", "php-error", "php-slow", "node"].contains(&kind)
            || self.status.is_some() && kind != "access"
        {
            return Err("invalid log kind or status filter".into());
        }
        if self.lines.is_some_and(|n| !(1..=1000).contains(&n))
            || self.filter.as_ref().is_some_and(|s| s.len() > 512)
            || self.status.is_some_and(|n| !(100..=599).contains(&n))
        {
            return Err("invalid log filter".into());
        }
        Ok(())
    }
    pub fn matches(&self, line: &str) -> bool {
        self.filter.as_ref().is_none_or(|s| line.contains(s))
            && self
                .status
                .is_none_or(|s| parse_access(line).is_some_and(|v| v.status == s))
    }
}
pub fn tail(mut file: File, q: &LogQuery) -> io::Result<Vec<String>> {
    let len = file.metadata()?.len();
    let start = len.saturating_sub(2 * 1024 * 1024);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(len - start).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut lines: Vec<_> = text
        .lines()
        .skip(usize::from(start > 0))
        .filter(|s| q.matches(s))
        .map(str::to_owned)
        .collect();
    let n = q.lines.unwrap_or(200);
    if lines.len() > n {
        lines.drain(..lines.len() - n);
    }
    Ok(lines)
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct Batch {
    pub inode: String,
    pub position: u64,
    pub lines: Vec<String>,
    /// The read stopped at its byte limit: more may follow right away.
    #[serde(default)]
    pub more: bool,
}
/// Most bytes one traffic tick or follow poll reads.
pub const BATCH_BYTES: u64 = 4 * 1024 * 1024;
/// Complete lines only; at most `limit` bytes (the helper answers in bounded frames, the web
/// side asks again up to [`BATCH_BYTES`] per tick). Inode and truncation reset the cursor.
pub fn batch_limited(mut file: File, inode: &str, position: u64, limit: u64) -> io::Result<Batch> {
    let meta = file.metadata()?;
    let identity = format!("{}:{}", meta.dev(), meta.ino());
    let mut position = if identity == inode && position <= meta.len() {
        position
    } else {
        0
    };
    let start = position;
    file.seek(SeekFrom::Start(position))?;
    let mut reader = BufReader::new(file.take(limit));
    let mut lines = Vec::new();
    loop {
        let mut bytes = Vec::new();
        let n = reader.read_until(b'\n', &mut bytes)?;
        if n == 0 {
            break;
        }
        if !bytes.ends_with(b"\n") {
            // An overlong unterminated line must not stall the collector forever.
            if n >= 65536 {
                position += n as u64;
            }
            break;
        }
        position += n as u64;
        if n <= 65536 {
            lines.push(String::from_utf8_lossy(&bytes).into_owned());
        }
    }
    Ok(Batch {
        inode: identity,
        more: position - start + 65536 >= limit,
        position,
        lines,
    })
}
/// File log reads use the subscription identity, on the file engine's dedicated thread.
pub fn as_log_user<T: Send, F: FnOnce() -> io::Result<T> + Send>(
    cfg: &HostingConfig,
    main: &str,
    user: &str,
    f: F,
) -> io::Result<T> {
    let files = crate::hosting::files::Files::new(
        cfg,
        &crate::hosting::SiteSpec {
            domain: main.into(),
            sys_user: user.into(),
            php_version: None,
        },
        crate::hosting::files::Limits::default(),
    )
    .map_err(io::Error::other)?;
    files.with_identity(f)
}

/// Journald's opaque cursor preserves repeated identical messages across polls.
pub fn journal(
    cfg: &crate::hosting::systemd::SystemdConfig,
    domain: &str,
    cursor: &str,
    n: usize,
) -> io::Result<(Vec<String>, String)> {
    if !crate::hosting::valid_domain(domain) {
        return Err(io::Error::other("invalid domain"));
    }
    let unit = crate::hosting::runtime::unit_name(domain);
    let n = n.clamp(1, 1000).to_string();
    let mut args = vec!["-u", &unit, "-n", &n, "--no-pager", "-o", "json"];
    if !cursor.is_empty() {
        args.extend(["--after-cursor", cursor]);
    }
    let output = cfg.journal_output(&args)?.unwrap_or_default();
    let mut next = cursor.to_string();
    let mut lines = vec![];
    for line in output.lines() {
        if let Ok(entry) = serde_json::from_str::<serde_json::Value>(line) {
            if let Some(c) = entry["__CURSOR"].as_str() {
                next = c.to_string();
            }
            if let Some(message) = entry["MESSAGE"].as_str() {
                lines.push(message.to_string());
            }
        }
    }
    Ok((lines, next))
}
