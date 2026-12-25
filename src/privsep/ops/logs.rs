//! Area `logs`: customer log files (read as the subscription's user), their rotation policy and
//! PHP slow-log settings, and the journal of node apps. See docs/privilege-separation.md.
//!
//! The web process keeps parsing, cursors, filtering and the `/proc` and cgroup reads; the
//! helper only opens and reads the files (as the customer's uid), and writes the root-owned log
//! tree (nginx's and PHP-FPM's logs live there, never in a home) and the other
//! root-owned configuration.

use std::{io, os::fd::OwnedFd};

use serde::{Deserialize, Serialize};

use super::{Ctx, Done, Request, no_fds};
use crate::{
    hosting::{
        observability::{self as obs, Batch, Chunk, LogQuery},
        valid_php_version,
    },
    privsep::{Fault, Host, account},
};

/// Log files a request may name (`node` is the journal, see [`Req::Journal`]).
const KINDS: [&str; 4] = ["access", "error", "php-error", "php-slow"];
/// Most bytes of file content in one answer: the wire frame is 4 MiB and JSON escaping can
/// multiply control characters by six.
pub const CHUNK_BYTES: usize = 512 * 1024;
/// Longest journald cursor accepted (real ones are about 150 bytes).
const MAX_CURSOR: usize = 512;
/// Most PHP versions one reload request may name.
const MAX_VERSIONS: usize = 16;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Req {
    /// The last lines of a log file matching `query`, read as the subscription's user.
    Read {
        main: String,
        domain: String,
        user: String,
        query: LogQuery,
    },
    /// First poll of a follow: the tail plus the cursor (inode, end of file) to continue from.
    FollowOpen {
        main: String,
        domain: String,
        user: String,
        query: LogQuery,
    },
    /// Complete lines after the cursor (`inode`, `position`): traffic collector and follow.
    Batch {
        main: String,
        domain: String,
        user: String,
        kind: String,
        inode: String,
        position: u64,
    },
    /// The complete lines of the window before `end` (`None`: the file's end), newest window
    /// first: the panel's log search scans files backwards.
    Chunk {
        main: String,
        domain: String,
        user: String,
        kind: String,
        inode: Option<String>,
        end: Option<u64>,
    },
    /// An open rotated copy of an nginx log, as a descriptor: `generation` 1 is `<kind>.log.1`
    /// (plain), 2 to 14 are `<kind>.log.<n>.gz`. The helper builds the name from the number and
    /// opens it as the subscription's user, `O_NOFOLLOW` all the way; the panel reads it (a
    /// gzip file cannot be read in windows, and it must not be inflated again for every one).
    Rotated {
        main: String,
        domain: String,
        user: String,
        kind: String,
        generation: u8,
    },
    /// Create the domain's folders and log files in the root-owned log tree (nothing in the home).
    Prepare {
        main: String,
        domain: String,
        user: String,
    },
    /// Write the logrotate policy of the subscription.
    Rotation {
        main: String,
        user: String,
    },
    RemoveRotation {
        main: String,
    },
    /// Add the slow-log settings to the domain's PHP pools; the versions that changed.
    PhpSlowlog {
        domain: String,
    },
    /// Reload PHP-FPM for these versions (after [`Req::PhpSlowlog`]).
    PhpReload {
        versions: Vec<String>,
    },
    /// The unit journal of a node app, after `cursor` (empty: from the end).
    Journal {
        /// The subscription's user (see the unit requests).
        user: String,
        domain: String,
        cursor: String,
        lines: usize,
    },
}

/// What a file read found: `None` when the log does not exist yet.
pub type Found = Option<Batch>;

/// What [`Req::Rotated`] says about the descriptor it returns (`None` when the copy is missing).
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RotatedMeta {
    /// When the copy was last written (Unix seconds): nothing in it is newer.
    pub mtime: i64,
    /// Size on disk (compressed for a `.gz`).
    pub size: u64,
    pub compressed: bool,
}

/// A rotated log opened by [`Host::logs_rotated`].
#[derive(Debug)]
pub struct RotatedLog {
    pub file: std::fs::File,
    pub meta: RotatedMeta,
}

/// Answer of [`Req::Prepare`].
#[derive(Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Prepared {
    /// Something in the log tree was created or repaired.
    pub changed: bool,
    /// The domain's vhost file still names log files outside the tree: render it again.
    pub vhost_stale: bool,
}

pub fn handle(ctx: &Ctx, req: Req, fds: Vec<OwnedFd>) -> Result<Done, Fault> {
    no_fds(&fds)?;
    let cfg = &ctx.hosting;
    match req {
        Req::Read {
            main,
            domain,
            user,
            query,
        } => {
            check_file_request(ctx, &main, &domain, &user)?;
            check_query(&query)?;
            let kind = query.kind.clone().unwrap_or_else(|| "access".into());
            let lines = obs::as_log_user(cfg, &main, &user, || {
                match obs::log_file(cfg, &main, &domain, &kind) {
                    Ok(f) => obs::tail(f, &query),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
                    Err(e) => Err(e),
                }
            })?;
            Done::value(&fit(lines))
        }
        Req::FollowOpen {
            main,
            domain,
            user,
            query,
        } => {
            check_file_request(ctx, &main, &domain, &user)?;
            check_query(&query)?;
            let kind = query.kind.clone().unwrap_or_else(|| "access".into());
            let found: Found = obs::as_log_user(cfg, &main, &user, || {
                let file = match obs::log_file(cfg, &main, &domain, &kind) {
                    Ok(f) => f,
                    Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
                    Err(e) => return Err(e),
                };
                use std::os::unix::fs::MetadataExt;
                let m = file.metadata()?;
                Ok(Some(Batch {
                    inode: format!("{}:{}", m.dev(), m.ino()),
                    position: m.len(),
                    lines: fit(obs::tail(file, &query)?),
                    more: false,
                }))
            })?;
            Done::value(&found)
        }
        Req::Batch {
            main,
            domain,
            user,
            kind,
            inode,
            position,
        } => {
            check_file_request(ctx, &main, &domain, &user)?;
            check_kind(&kind)?;
            check_inode(&inode)?;
            let found: Found = obs::as_log_user(cfg, &main, &user, || {
                match obs::log_file(cfg, &main, &domain, &kind) {
                    Ok(f) => obs::batch_limited(f, &inode, position, CHUNK_BYTES as u64).map(Some),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
                    Err(e) => Err(e),
                }
            })?;
            Done::value(&found)
        }
        Req::Chunk {
            main,
            domain,
            user,
            kind,
            inode,
            end,
        } => {
            check_file_request(ctx, &main, &domain, &user)?;
            // The search reads what nginx writes; the PHP logs have their own viewers.
            if !["access", "error"].contains(&kind.as_str()) {
                return Err(Fault::refused("log kind", &kind));
            }
            if let Some(inode) = &inode {
                check_inode(inode)?;
            }
            let found: Option<Chunk> =
                obs::as_log_user(cfg, &main, &user, || {
                    match obs::log_file(cfg, &main, &domain, &kind) {
                        Ok(f) => {
                            obs::chunk_back(f, inode.as_deref(), end, CHUNK_BYTES as u64).map(Some)
                        }
                        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
                        Err(e) => Err(e),
                    }
                })?;
            Done::value(&found)
        }
        Req::Rotated {
            main,
            domain,
            user,
            kind,
            generation,
        } => {
            check_file_request(ctx, &main, &domain, &user)?;
            if !["access", "error"].contains(&kind.as_str()) {
                return Err(Fault::refused("log kind", &kind));
            }
            if !(1..=obs::ROTATED_GENERATIONS).contains(&generation) {
                return Err(Fault::refused("log generation", &generation.to_string()));
            }
            let found = obs::as_log_user(cfg, &main, &user, || {
                match obs::rotated_log_file(cfg, &main, &domain, &kind, generation) {
                    Ok(f) => {
                        use std::os::unix::fs::MetadataExt;
                        let m = f.metadata()?;
                        let meta = RotatedMeta {
                            mtime: m.mtime(),
                            size: m.len(),
                            compressed: generation >= 2,
                        };
                        Ok(Some((f, meta)))
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
                    Err(e) => Err(e),
                }
            })?;
            match found {
                Some((file, meta)) => {
                    Ok(Done::value(&Some(meta))?.with_fds(vec![OwnedFd::from(file)]))
                }
                None => Done::value(&None::<RotatedMeta>),
            }
        }
        Req::Prepare { main, domain, user } => {
            check_file_request(ctx, &main, &domain, &user)?;
            let changed = obs::prepare_logs(cfg, &main, &domain, &user)?;
            // The server-wide format of `access_log_query strip` exists on every server that
            // started this version, before any vhost names it.
            obs::ensure_log_format(cfg)?;
            let vhost_stale = obs::vhost_stale(cfg, &main, &domain)?;
            Done::value(&Prepared {
                changed,
                vhost_stale,
            })
        }
        Req::Rotation { main, user } => {
            account::site_user(cfg, &main, &user)?;
            Done::value(&obs::rotation(cfg, &main, &user)?)
        }
        Req::RemoveRotation { main } => {
            account::check_domain(&main)?;
            obs::remove_rotation(cfg, &main)?;
            Done::unit()
        }
        Req::PhpSlowlog { domain } => {
            account::check_domain(&domain)?;
            Done::value(&obs::ensure_php_logs(cfg, &domain)?)
        }
        Req::PhpReload { versions } => {
            if versions.len() > MAX_VERSIONS {
                return Err(Fault::refused("php versions", &versions.len().to_string()));
            }
            if let Some(v) = versions.iter().find(|v| !valid_php_version(v)) {
                return Err(Fault::refused("php version", v));
            }
            if cfg.system {
                for version in &versions {
                    crate::hosting::php::reload(cfg, version)?;
                }
            }
            Done::unit()
        }
        Req::Journal {
            user,
            domain,
            cursor,
            lines,
        } => {
            account::check_domain(&domain)?;
            super::units::owner_ok(ctx, &user)?;
            if !valid_cursor(&cursor) {
                return Err(Fault::refused("journal cursor", &cursor));
            }
            if !(1..=1000).contains(&lines) {
                return Err(Fault::refused("line count", &lines.to_string()));
            }
            let (lines, next) = obs::journal(&ctx.systemd, &domain, &user, &cursor, lines)?;
            Done::value(&(fit(lines), next))
        }
    }
}

fn check_file_request(ctx: &Ctx, main: &str, domain: &str, user: &str) -> Result<(), Fault> {
    account::check_domain(domain)?;
    account::site_user(&ctx.hosting, main, user)?;
    Ok(())
}

/// An inode is `<dev>:<ino>`; the value is only compared, never used as a path.
fn check_inode(inode: &str) -> Result<(), Fault> {
    if inode.len() > 64 || !inode.bytes().all(|b| b.is_ascii_digit() || b == b':') {
        return Err(Fault::refused("inode", inode));
    }
    Ok(())
}

fn check_kind(kind: &str) -> Result<(), Fault> {
    if KINDS.contains(&kind) {
        Ok(())
    } else {
        Err(Fault::refused("log kind", kind))
    }
}

/// Files only: `node` is a valid query kind for the panel but is served by the journal.
fn check_query(query: &LogQuery) -> Result<(), Fault> {
    query
        .validate()
        .map_err(|e| Fault::refused("log query", &e))?;
    check_kind(query.kind.as_deref().unwrap_or("access"))
}

/// journald cursors look like `s=...;i=1a;b=...;m=...;t=...;x=...`.
fn valid_cursor(cursor: &str) -> bool {
    cursor.len() <= MAX_CURSOR
        && cursor
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"=;-_".contains(&b))
}

/// The newest lines that fit [`CHUNK_BYTES`].
fn fit(mut lines: Vec<String>) -> Vec<String> {
    let mut total = 0;
    let mut keep = 0;
    for line in lines.iter().rev() {
        total += line.len() + 1;
        if total > CHUNK_BYTES {
            break;
        }
        keep += 1;
    }
    lines.drain(..lines.len() - keep);
    lines
}

/// Batches before the web side gives up for this tick (`BATCH_BYTES` in total, as before).
const MAX_BATCHES: usize = (obs::BATCH_BYTES as usize).div_ceil(CHUNK_BYTES);

impl Host {
    pub fn logs_read(
        &self,
        main: &str,
        domain: &str,
        user: &str,
        query: &LogQuery,
    ) -> Result<Vec<String>, Fault> {
        self.call(Request::Logs(Req::Read {
            main: main.into(),
            domain: domain.into(),
            user: user.into(),
            query: query.clone(),
        }))
    }

    /// The window of complete lines before `end` (`None`: the file's end) of an nginx log;
    /// `None` when the log does not exist yet.
    pub fn logs_chunk(
        &self,
        main: &str,
        domain: &str,
        user: &str,
        kind: &str,
        inode: Option<&str>,
        end: Option<u64>,
    ) -> Result<Option<Chunk>, Fault> {
        self.call(Request::Logs(Req::Chunk {
            main: main.into(),
            domain: domain.into(),
            user: user.into(),
            kind: kind.into(),
            inode: inode.map(str::to_owned),
            end,
        }))
    }

    /// The rotated copy `generation` (1-14) of an nginx log, open for reading; `None` when it
    /// does not exist (no older copy follows either).
    pub fn logs_rotated(
        &self,
        main: &str,
        domain: &str,
        user: &str,
        kind: &str,
        generation: u8,
    ) -> Result<Option<RotatedLog>, Fault> {
        let answer = self.call_with::<Option<RotatedMeta>>(
            Request::Logs(Req::Rotated {
                main: main.into(),
                domain: domain.into(),
                user: user.into(),
                kind: kind.into(),
                generation,
            }),
            &[],
        )?;
        let mut fds = answer.fds;
        match (answer.value, fds.pop(), fds.is_empty()) {
            (Some(meta), Some(fd), true) => Ok(Some(RotatedLog {
                file: std::fs::File::from(fd),
                meta,
            })),
            (None, None, _) => Ok(None),
            _ => Err(Fault::unavailable("unexpected descriptors from the helper")),
        }
    }

    pub fn logs_follow_open(
        &self,
        main: &str,
        domain: &str,
        user: &str,
        query: &LogQuery,
    ) -> Result<Found, Fault> {
        self.call(Request::Logs(Req::FollowOpen {
            main: main.into(),
            domain: domain.into(),
            user: user.into(),
            query: query.clone(),
        }))
    }

    /// Lines after the cursor, up to `BATCH_BYTES` (several bounded requests when the log is
    /// busy). `None`: no such log yet.
    pub fn logs_batch(
        &self,
        main: &str,
        domain: &str,
        user: &str,
        kind: &str,
        inode: &str,
        position: u64,
    ) -> Result<Found, Fault> {
        let mut total: Found = None;
        for _ in 0..MAX_BATCHES {
            let (inode, position) = match &total {
                Some(b) => (b.inode.as_str(), b.position),
                None => (inode, position),
            };
            let got: Found = self.call(Request::Logs(Req::Batch {
                main: main.into(),
                domain: domain.into(),
                user: user.into(),
                kind: kind.into(),
                inode: inode.into(),
                position,
            }))?;
            let Some(next) = got else { return Ok(total) };
            let more = next.more;
            total = Some(match total {
                Some(mut b) => {
                    b.lines.extend(next.lines);
                    b.position = next.position;
                    b.more = more;
                    b
                }
                None => next,
            });
            if !more {
                break;
            }
        }
        Ok(total)
    }

    pub fn logs_prepare(&self, main: &str, domain: &str, user: &str) -> Result<Prepared, Fault> {
        self.call(Request::Logs(Req::Prepare {
            main: main.into(),
            domain: domain.into(),
            user: user.into(),
        }))
    }

    pub fn logs_rotation(&self, main: &str, user: &str) -> Result<bool, Fault> {
        self.call(Request::Logs(Req::Rotation {
            main: main.into(),
            user: user.into(),
        }))
    }

    pub fn logs_remove_rotation(&self, main: &str) -> Result<(), Fault> {
        self.call(Request::Logs(Req::RemoveRotation { main: main.into() }))
    }

    pub fn logs_php_slowlog(&self, domain: &str) -> Result<Vec<String>, Fault> {
        self.call(Request::Logs(Req::PhpSlowlog {
            domain: domain.into(),
        }))
    }

    pub fn logs_php_reload(&self, versions: Vec<String>) -> Result<(), Fault> {
        self.call(Request::Logs(Req::PhpReload { versions }))
    }

    pub fn logs_journal(
        &self,
        user: &str,
        domain: &str,
        cursor: &str,
        lines: usize,
    ) -> Result<(Vec<String>, String), Fault> {
        self.call(Request::Logs(Req::Journal {
            user: user.into(),
            domain: domain.into(),
            cursor: cursor.into(),
            lines,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        hosting::{HostingConfig, mail::MailConfig, systemd::SystemdConfig},
        privsep::{Kind, ops::dispatch},
    };
    use std::{fs, os::fd::OwnedFd};

    /// A development helper context whose sites live under `root`.
    fn ctx(root: &std::path::Path) -> Ctx {
        Ctx {
            hosting: HostingConfig {
                vhosts_root: root.join("vhosts"),
                nginx_sites: root.join("nginx/sites"),
                php_pool_dir: root.join("pool.d").display().to_string(),
                ..HostingConfig::dev()
            },
            systemd: SystemdConfig::dev(),
            mail: MailConfig::from_env(),
        }
    }

    fn run(ctx: &Ctx, req: Req) -> Result<Done, Fault> {
        dispatch(ctx, Request::Logs(req), Vec::new())
    }

    fn assert_refused(ctx: &Ctx, req: Req) {
        match run(ctx, req) {
            Err(f) => assert_eq!(f.kind, Kind::Refused, "{f}"),
            Ok(_) => panic!("accepted"),
        }
    }

    fn site(root: &std::path::Path) {
        // The home exists (readers pin it) but holds no nginx logs; those are in the tree.
        fs::create_dir_all(root.join("vhosts/a.test")).unwrap();
        fs::create_dir_all(root.join("nginx/sitelogs/a.test/b.test")).unwrap();
        fs::write(
            root.join("nginx/sitelogs/a.test/access.log"),
            "one\ntwo error\nthree\n",
        )
        .unwrap();
    }

    fn query(kind: &str) -> LogQuery {
        LogQuery {
            kind: Some(kind.into()),
            ..Default::default()
        }
    }

    #[test]
    fn domains_users_and_kinds_are_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ctx(tmp.path());
        for bad in ["a.test;id", "../x", "a.test\n", "", "A.TEST"] {
            assert_refused(
                &ctx,
                Req::Read {
                    main: bad.into(),
                    domain: "a.test".into(),
                    user: "m1".into(),
                    query: LogQuery::default(),
                },
            );
            assert_refused(
                &ctx,
                Req::Read {
                    main: "a.test".into(),
                    domain: bad.into(),
                    user: "m1".into(),
                    query: LogQuery::default(),
                },
            );
            assert_refused(
                &ctx,
                Req::Prepare {
                    main: "a.test".into(),
                    domain: bad.into(),
                    user: "m1".into(),
                },
            );
            assert_refused(&ctx, Req::RemoveRotation { main: bad.into() });
            assert_refused(&ctx, Req::PhpSlowlog { domain: bad.into() });
            assert_refused(
                &ctx,
                Req::Journal {
                    user: "m5".into(),
                    domain: bad.into(),
                    cursor: String::new(),
                    lines: 10,
                },
            );
            assert_refused(
                &ctx,
                Req::Rotation {
                    main: bad.into(),
                    user: "m1".into(),
                },
            );
        }
        for bad in ["root", "m1;id", "m0", "m", "www-data", "../m1", "m1\n"] {
            for req in [
                Req::Read {
                    main: "a.test".into(),
                    domain: "a.test".into(),
                    user: bad.into(),
                    query: LogQuery::default(),
                },
                Req::FollowOpen {
                    main: "a.test".into(),
                    domain: "a.test".into(),
                    user: bad.into(),
                    query: LogQuery::default(),
                },
                Req::Batch {
                    main: "a.test".into(),
                    domain: "a.test".into(),
                    user: bad.into(),
                    kind: "access".into(),
                    inode: String::new(),
                    position: 0,
                },
                Req::Prepare {
                    main: "a.test".into(),
                    domain: "a.test".into(),
                    user: bad.into(),
                },
                Req::Rotation {
                    main: "a.test".into(),
                    user: bad.into(),
                },
            ] {
                assert_refused(&ctx, req);
            }
        }
        for kind in ["../../etc/shadow", "node", "", "access.log", "ACCESS"] {
            assert_refused(
                &ctx,
                Req::Read {
                    main: "a.test".into(),
                    domain: "a.test".into(),
                    user: "m1".into(),
                    query: query(kind),
                },
            );
            assert_refused(
                &ctx,
                Req::FollowOpen {
                    main: "a.test".into(),
                    domain: "a.test".into(),
                    user: "m1".into(),
                    query: query(kind),
                },
            );
            assert_refused(
                &ctx,
                Req::Batch {
                    main: "a.test".into(),
                    domain: "a.test".into(),
                    user: "m1".into(),
                    kind: kind.into(),
                    inode: String::new(),
                    position: 0,
                },
            );
        }
    }

    #[test]
    fn queries_cursors_lines_and_versions_are_bounded() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ctx(tmp.path());
        for q in [
            LogQuery {
                lines: Some(0),
                ..Default::default()
            },
            LogQuery {
                lines: Some(1001),
                ..Default::default()
            },
            LogQuery {
                filter: Some("x".repeat(513)),
                ..Default::default()
            },
            LogQuery {
                status: Some(99),
                ..Default::default()
            },
            LogQuery {
                status: Some(200),
                kind: Some("error".into()),
                ..Default::default()
            },
        ] {
            assert_refused(
                &ctx,
                Req::Read {
                    main: "a.test".into(),
                    domain: "a.test".into(),
                    user: "m1".into(),
                    query: q,
                },
            );
        }
        for inode in ["a:b", "1:2\n", "../1", &"1".repeat(65)] {
            assert_refused(
                &ctx,
                Req::Batch {
                    main: "a.test".into(),
                    domain: "a.test".into(),
                    user: "m1".into(),
                    kind: "access".into(),
                    inode: inode.into(),
                    position: 0,
                },
            );
        }
        for cursor in [
            "s=1\nb=2".to_string(),
            "a b".into(),
            "--output=x".replace('-', "+"),
            "a".repeat(513),
            "$(id)".into(),
        ] {
            assert_refused(
                &ctx,
                Req::Journal {
                    user: "m5".into(),
                    domain: "a.test".into(),
                    cursor,
                    lines: 10,
                },
            );
        }
        for lines in [0, 1001, usize::MAX] {
            assert_refused(
                &ctx,
                Req::Journal {
                    user: "m5".into(),
                    domain: "a.test".into(),
                    cursor: String::new(),
                    lines,
                },
            );
        }
        for versions in [
            vec!["8.3;id".to_string()],
            vec!["../8.3".into()],
            vec!["".into()],
            vec!["8.3".to_string(); 17],
        ] {
            assert_refused(&ctx, Req::PhpReload { versions });
        }
        assert!(
            run(
                &ctx,
                Req::PhpReload {
                    versions: vec!["8.3".into()]
                }
            )
            .is_ok()
        );
    }

    #[test]
    fn chunk_requests_are_checked_and_read_backwards() {
        let tmp = tempfile::tempdir().unwrap();
        site(tmp.path());
        let ctx = ctx(tmp.path());
        let chunk = |main: &str, user: &str, kind: &str, inode: Option<&str>| Req::Chunk {
            main: main.into(),
            domain: "a.test".into(),
            user: user.into(),
            kind: kind.into(),
            inode: inode.map(str::to_owned),
            end: None,
        };
        for bad in ["a.test;id", "../x", ""] {
            assert_refused(&ctx, chunk(bad, "m1", "access", None));
        }
        for bad in ["root", "m1;id", "m0", "../m1"] {
            assert_refused(&ctx, chunk("a.test", bad, "access", None));
        }
        for kind in ["php-slow", "php-error", "node", "../../etc/shadow", ""] {
            assert_refused(&ctx, chunk("a.test", "m1", kind, None));
        }
        for inode in ["a:b", "1:2\n", "../1", &"1".repeat(65)] {
            assert_refused(&ctx, chunk("a.test", "m1", "access", Some(inode)));
        }
        let host = Host::Local(std::sync::Arc::new(ctx));
        let got = host
            .logs_chunk("a.test", "a.test", "m1", "access", None, None)
            .unwrap()
            .unwrap();
        let lines: Vec<_> = got.lines.iter().map(|(_, l)| l.as_str()).collect();
        assert_eq!(lines, ["one", "two error", "three"]);
        assert_eq!((got.start, got.end), (0, 20));
        // A missing log is `None`, not an error.
        assert!(
            host.logs_chunk("a.test", "a.test", "m1", "error", None, None)
                .unwrap()
                .is_none()
        );
        // Another inode ends the scan without lines.
        let other = host
            .logs_chunk("a.test", "a.test", "m1", "access", Some("1:1"), None)
            .unwrap()
            .unwrap();
        assert!(other.lines.is_empty() && other.start == 0);
    }

    #[test]
    fn rotated_requests_are_checked_and_open_only_the_named_generation() {
        use std::io::Read;
        use std::os::unix::fs::symlink;
        let tmp = tempfile::tempdir().unwrap();
        site(tmp.path());
        let logs = tmp.path().join("nginx/sitelogs/a.test");
        fs::write(logs.join("access.log.1"), "old one\nold two\n").unwrap();
        fs::write(logs.join("access.log.2.gz"), b"gz bytes").unwrap();
        fs::write(logs.join("b.test/error.log.14.gz"), b"deep").unwrap();
        let ctx = ctx(tmp.path());
        let rotated =
            |main: &str, domain: &str, user: &str, kind: &str, generation: u8| Req::Rotated {
                main: main.into(),
                domain: domain.into(),
                user: user.into(),
                kind: kind.into(),
                generation,
            };
        // Only generations 1 to 14 exist; the number is all that names the file.
        for generation in [0, 15, 16, 100, 255] {
            assert_refused(
                &ctx,
                rotated("a.test", "a.test", "m1", "access", generation),
            );
        }
        for bad in ["a.test;id", "../x", ""] {
            assert_refused(&ctx, rotated(bad, "a.test", "m1", "access", 1));
            assert_refused(&ctx, rotated("a.test", bad, "m1", "access", 1));
        }
        for bad in ["root", "m1;id", "m0", "../m1"] {
            assert_refused(&ctx, rotated("a.test", "a.test", bad, "access", 1));
        }
        for kind in [
            "php-slow",
            "php-error",
            "node",
            "access.log",
            "../../etc/shadow",
            "",
        ] {
            assert_refused(&ctx, rotated("a.test", "a.test", "m1", kind, 1));
        }
        // A generation that is not a small integer does not even decode (the helper's wire).
        for bad in ["-1", "256", "1.5", "\"1\"", "null"] {
            let json = format!(
                r#"{{"logs":{{"rotated":{{"main":"a.test","domain":"a.test","user":"m1","kind":"access","generation":{bad}}}}}}}"#
            );
            assert!(serde_json::from_str::<Request>(&json).is_err(), "{bad}");
        }
        let host = Host::Local(std::sync::Arc::new(ctx));
        // `.1` is plain, the others gzip; the descriptor reads the file and the meta describes it.
        let one = host
            .logs_rotated("a.test", "a.test", "m1", "access", 1)
            .unwrap()
            .unwrap();
        assert!(!one.meta.compressed && one.meta.size == 16 && one.meta.mtime > 0);
        let mut text = String::new();
        { one.file }.read_to_string(&mut text).unwrap();
        assert_eq!(text, "old one\nold two\n");
        let two = host
            .logs_rotated("a.test", "a.test", "m1", "access", 2)
            .unwrap()
            .unwrap();
        assert!(two.meta.compressed && two.meta.size == 8);
        // An additional domain has its own folder; a missing copy is `None`, not an error.
        let deep = host
            .logs_rotated("a.test", "b.test", "m1", "error", 14)
            .unwrap();
        assert!(deep.is_some_and(|d| d.meta.compressed));
        assert!(
            host.logs_rotated("a.test", "a.test", "m1", "access", 3)
                .unwrap()
                .is_none()
        );
        assert!(
            host.logs_rotated("a.test", "a.test", "m1", "error", 1)
                .unwrap()
                .is_none()
        );

        // A symlink in place of a rotated copy is never followed, whoever made it and wherever
        // it points; neither is a link in place of a folder, nor a second hard link.
        let secret = tmp.path().join("secret");
        fs::write(&secret, "not a log").unwrap();
        symlink(&secret, logs.join("access.log.3.gz")).unwrap();
        symlink(&secret, logs.join("error.log.1")).unwrap();
        symlink("/etc/hostname", logs.join("error.log.2.gz")).unwrap();
        for (kind, generation) in [("access", 3), ("error", 1), ("error", 2)] {
            let got = host.logs_rotated("a.test", "a.test", "m1", kind, generation);
            assert!(got.is_err(), "{kind}.{generation} followed a link");
        }
        fs::hard_link(logs.join("access.log.1"), tmp.path().join("second-name")).unwrap();
        assert!(
            host.logs_rotated("a.test", "a.test", "m1", "access", 1)
                .is_err()
        );
        fs::remove_dir_all(logs.join("b.test")).unwrap();
        symlink(tmp.path(), logs.join("b.test")).unwrap();
        fs::write(tmp.path().join("error.log.14.gz"), b"outside").unwrap();
        assert!(
            host.logs_rotated("a.test", "b.test", "m1", "error", 14)
                .is_err()
        );
    }

    #[test]
    fn descriptors_are_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ctx(tmp.path());
        let fd = OwnedFd::from(tempfile::tempfile().unwrap());
        let err = dispatch(
            &ctx,
            Request::Logs(Req::RemoveRotation {
                main: "a.test".into(),
            }),
            vec![fd],
        )
        .err()
        .unwrap();
        assert_eq!(err.kind, Kind::Refused);
    }

    #[test]
    fn reads_a_log_and_follows_it() {
        let tmp = tempfile::tempdir().unwrap();
        site(tmp.path());
        let host = Host::Local(std::sync::Arc::new(ctx(tmp.path())));
        let lines = host
            .logs_read("a.test", "a.test", "m1", &LogQuery::default())
            .unwrap();
        assert_eq!(lines, ["one", "two error", "three"]);
        let q = LogQuery {
            filter: Some("error".into()),
            ..Default::default()
        };
        assert_eq!(
            host.logs_read("a.test", "a.test", "m1", &q).unwrap(),
            ["two error"]
        );
        // A missing log is empty, not an error.
        assert!(
            host.logs_read("a.test", "b.test", "m1", &LogQuery::default())
                .unwrap()
                .is_empty()
        );
        assert!(
            host.logs_read("a.test", "a.test", "m1", &query("error"))
                .unwrap()
                .is_empty()
        );

        let open = host
            .logs_follow_open("a.test", "a.test", "m1", &LogQuery::default())
            .unwrap()
            .unwrap();
        assert_eq!(open.lines.len(), 3);
        assert_eq!(open.position, 20);
        let log = tmp.path().join("nginx/sitelogs/a.test/access.log");
        let mut text = fs::read_to_string(&log).unwrap();
        text.push_str("four\nfive");
        fs::write(&log, text).unwrap();
        // Same inode (rewritten in place): only complete lines after the cursor.
        let next = host
            .logs_batch(
                "a.test",
                "a.test",
                "m1",
                "access",
                &open.inode,
                open.position,
            )
            .unwrap()
            .unwrap();
        assert_eq!(next.lines, ["four\n"]);
        assert_eq!(next.position, 25);
        assert!(!next.more);
        assert!(
            host.logs_batch("a.test", "a.test", "m1", "error", "", 0)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn busy_logs_are_read_in_bounded_chunks() {
        let tmp = tempfile::tempdir().unwrap();
        site(tmp.path());
        let log = tmp.path().join("nginx/sitelogs/a.test/access.log");
        let line = format!("{}\n", "x".repeat(99));
        fs::write(&log, line.repeat(20_000)).unwrap(); // about 2 MB
        let host = Host::Local(std::sync::Arc::new(ctx(tmp.path())));
        let got = host
            .logs_batch("a.test", "a.test", "m1", "access", "", 0)
            .unwrap()
            .unwrap();
        assert_eq!(got.lines.len(), 20_000);
        assert!(!got.more);
        let one: Found = host
            .call(Request::Logs(Req::Batch {
                main: "a.test".into(),
                domain: "a.test".into(),
                user: "m1".into(),
                kind: "access".into(),
                inode: String::new(),
                position: 0,
            }))
            .unwrap();
        let one = one.unwrap();
        assert!(one.more);
        assert!(one.lines.iter().map(|l| l.len()).sum::<usize>() <= CHUNK_BYTES);
    }

    #[test]
    fn tail_answers_fit_the_frame() {
        let lines: Vec<String> = (0..5000).map(|n| format!("{n:0>200}")).collect();
        let kept = fit(lines.clone());
        assert!(kept.iter().map(|l| l.len() + 1).sum::<usize>() <= CHUNK_BYTES);
        assert_eq!(kept.last(), lines.last());
        assert_eq!(fit(vec!["a".into()]), ["a"]);
    }

    #[test]
    fn prepare_and_rotation_write_in_the_helpers_own_places() {
        let tmp = tempfile::tempdir().unwrap();
        site(tmp.path());
        let host = Host::Local(std::sync::Arc::new(ctx(tmp.path())));
        assert!(host.logs_rotation("a.test", "m1").unwrap());
        assert!(!host.logs_rotation("a.test", "m1").unwrap());
        let conf = tmp.path().join("nginx/logrotate/metrial-a.test");
        assert!(fs::read_to_string(&conf).unwrap().contains("su m1 m1"));
        host.logs_remove_rotation("a.test").unwrap();
        assert!(!conf.exists());
        host.logs_remove_rotation("a.test").unwrap();
        let first = host.logs_prepare("a.test", "a.test", "m1").unwrap();
        assert!(first.changed);
        // Everything is in the tree; nothing was created in the home.
        let tree = tmp.path().join("nginx/sitelogs/a.test");
        assert!(tree.join("php-slow.log").exists());
        assert!(tree.join("error.log").exists());
        assert!(!tmp.path().join("vhosts/a.test/logs").exists());
        // No vhost yet: nothing to re-render. A vhost naming the home's log files is stale.
        assert!(!first.vhost_stale);
        fs::create_dir_all(tmp.path().join("nginx/sites")).unwrap();
        let vhost = tmp.path().join("nginx/sites/a.test.conf");
        fs::write(
            &vhost,
            "access_log /var/www/vhosts/a.test/logs/access.log;\n",
        )
        .unwrap();
        let second = host.logs_prepare("a.test", "a.test", "m1").unwrap();
        assert!(!second.changed);
        assert!(second.vhost_stale);
        fs::write(
            &vhost,
            format!("access_log {}/access.log;\n", tree.display()),
        )
        .unwrap();
        assert!(
            !host
                .logs_prepare("a.test", "a.test", "m1")
                .unwrap()
                .vhost_stale
        );
        // A pool whose slow log still names the home is pointed at the tree (and reloaded).
        assert!(host.logs_php_slowlog("a.test").unwrap().is_empty());
        let pools = tmp.path().join("pool.d");
        fs::create_dir_all(&pools).unwrap();
        fs::write(
            pools.join("metrial-a.test.conf"),
            "[metrial-a.test]\nslowlog = /var/www/vhosts/a.test/logs/php-slow.log\n",
        )
        .unwrap();
        assert_eq!(host.logs_php_slowlog("a.test").unwrap(), [String::new()]);
        let pool = fs::read_to_string(pools.join("metrial-a.test.conf")).unwrap();
        assert!(pool.contains(&format!("slowlog = {}/php-slow.log\n", tree.display())));
        assert!(!pool.contains("/vhosts/"));
        assert!(host.logs_php_slowlog("a.test").unwrap().is_empty());
    }

    #[test]
    fn requests_have_stable_names_and_reject_unknown_fields() {
        assert_eq!(
            Request::Logs(Req::RemoveRotation {
                main: "a.test".into()
            })
            .name(),
            "logs.remove_rotation"
        );
        assert!(
            serde_json::from_str::<Request>(
                r#"{"logs":{"remove_rotation":{"main":"a.test","path":"/etc"}}}"#
            )
            .is_err()
        );
    }

    #[test]
    fn site_pairs_are_checked_on_a_server() {
        // In system mode a user whose home is another site is refused (see account.rs); here we
        // only check that development mode still validates the name shape.
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ctx(tmp.path());
        assert!(account::site_user(&ctx.hosting, "a.test", "m1").is_ok());
        assert!(account::site_user(&ctx.hosting, "a.test", "root").is_err());
    }
}
