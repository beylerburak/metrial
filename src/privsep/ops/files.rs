//! Area `files`: the file manager's engine (`hosting::files::Files`) behind one request.
//!
//! `files { site: {domain, user}, limits, op }`. The helper checks the site pair
//! (`account::site_user`), clamps the limits to the engine's maxima (the web process cannot
//! raise them), checks the descriptors of the operation and the upload id, and then runs the
//! engine, which confines every path to the home with cap-std and works **as the customer's
//! uid** (the helper never touches customer files as root).
//!
//! Bulk data moves as descriptors, never as JSON: uploads read a descriptor, downloads return
//! one, ZIP and backup write into one, restore reads one.

use std::{
    fs::File,
    io::{BufReader, BufWriter, Write},
    os::fd::{BorrowedFd, OwnedFd},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use super::{Ctx, Done, want_fds};
use crate::hosting::{
    SiteSpec,
    files::{ArchiveFormat, Files, FilesError, Limits, Upload},
};
use crate::privsep::{Answer, Fault, Host, Kind, account};

/// The subscription: its main domain and its `m<id>` account.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteRef {
    pub domain: String,
    pub user: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Req {
    pub site: SiteRef,
    pub limits: Limits,
    pub op: FilesOp,
}

/// One variant per engine operation. Descriptors: `upload`, `upload_chunk`, `restore` and `import` take
/// the read end (1); `zip` and `backup` take the write end (1); `download` returns the read
/// end of the opened file. All others take and return none.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum FilesOp {
    List {
        path: String,
    },
    Stat {
        path: String,
    },
    ReadText {
        path: String,
    },
    WriteText {
        path: String,
        text: String,
    },
    CreateFile {
        path: String,
    },
    CreateDir {
        path: String,
    },
    CreateDirAll {
        path: String,
    },
    Rename {
        from: String,
        to: String,
    },
    Copy {
        from: String,
        to: String,
    },
    Delete {
        path: String,
    },
    Chmod {
        path: String,
        mode: u32,
    },
    Usage,
    /// fd in: the bytes of the new file.
    Upload {
        path: String,
    },
    BeginUpload {
        path: String,
    },
    /// fd in: the chunk.
    UploadChunk {
        upload: Upload,
        offset: u64,
    },
    FinishUpload {
        upload: Upload,
        size: u64,
    },
    CancelUpload {
        upload: Upload,
    },
    /// fd out: the file, opened as the customer.
    Download {
        path: String,
    },
    /// fd in: the write end the ZIP is streamed into.
    Zip {
        paths: Vec<String>,
    },
    ZipToFile {
        paths: Vec<String>,
        dest: String,
    },
    Extract {
        source: String,
        dest: String,
        format: ArchiveFormat,
    },
    /// fd in: the write end for the tar of the home.
    Backup {
        excludes: Vec<String>,
    },
    /// fd in: the read end of the tar.
    Restore {
        only: Option<String>,
    },
    /// fd in: the read end of a tar stream from another server. Links, devices and bad paths
    /// are skipped and reported (`ImportReport`), never written.
    Import {},
}

impl FilesOp {
    /// Descriptors the request must carry.
    fn fds_in(&self) -> usize {
        match self {
            Self::Upload { .. }
            | Self::UploadChunk { .. }
            | Self::Zip { .. }
            | Self::Backup { .. }
            | Self::Restore { .. }
            | Self::Import { .. } => 1,
            _ => 0,
        }
    }
}

/// Largest JSON answer the helper builds (the frame limit is 4 MiB).
const MAX_ANSWER: usize = 3 << 20;

/// The most the web process may ask for. Restores of a backup need larger archive and entry
/// bounds than every other operation; the upload ceiling follows the helper's own
/// `METRIAL_UPLOAD_MAX_MB` (same environment file as the panel's).
fn caps(op: &FilesOp) -> Limits {
    let mut caps = Limits::default();
    caps.upload_bytes = caps.upload_bytes.max(env_upload_bytes());
    if matches!(op, FilesOp::Restore { .. }) {
        caps.archive_bytes = 1 << 40;
        caps.entries = 1_000_000;
    }
    if matches!(op, FilesOp::Import { .. }) {
        caps.archive_bytes = 1 << 40;
        caps.entries = 5_000_000;
    }
    caps
}

fn env_upload_bytes() -> u64 {
    std::env::var("METRIAL_UPLOAD_MAX_MB")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(|mb| mb.saturating_mul(1024 * 1024))
        .unwrap_or(0)
}

fn clamp(asked: &Limits, caps: &Limits) -> Limits {
    Limits {
        text_bytes: asked.text_bytes.min(caps.text_bytes),
        upload_bytes: asked.upload_bytes.min(caps.upload_bytes),
        archive_bytes: asked.archive_bytes.min(caps.archive_bytes),
        entries: asked.entries.min(caps.entries),
        depth: asked.depth.min(caps.depth),
    }
}

/// `.metrial-files-` and 48 hex digits: what `begin_upload` hands out.
fn check_upload_id(u: &Upload) -> Result<(), Fault> {
    let ok = u.id.len() == 63
        && u.id.starts_with(".metrial-files-")
        && u.id[15..].bytes().all(|b| b.is_ascii_hexdigit());
    if ok {
        Ok(())
    } else {
        Err(Fault::refused("upload id", &u.id))
    }
}

pub(super) fn fault(e: FilesError) -> Fault {
    let kind = match &e {
        FilesError::InvalidPath(_)
        | FilesError::InvalidInput(_)
        | FilesError::Limit(_)
        | FilesError::Archive(_) => Kind::Invalid,
        FilesError::NotFound(_) => Kind::NotFound,
        FilesError::PermissionDenied(_) => Kind::PermissionDenied,
        FilesError::AlreadyExists(_) => Kind::AlreadyExists,
        FilesError::Io(_) | FilesError::Identity(_) => Kind::Other,
    };
    Fault::typed(kind, &e)
}

fn value<T: Serialize>(v: &T) -> Result<Done, Fault> {
    Done::value(v)
}

/// A JSON answer that fits one frame; larger ones are a limit error (not a protocol failure).
fn bounded<T: Serialize>(v: &T, what: &str) -> Result<Done, Fault> {
    let done = Done::value(v)?;
    if done.value.to_string().len() > MAX_ANSWER {
        return Err(fault(FilesError::Limit(what.into())));
    }
    Ok(done)
}

pub fn handle(ctx: &Ctx, req: Req, fds: Vec<OwnedFd>) -> Result<Done, Fault> {
    let Req { site, limits, op } = req;
    let mut fds = want_fds(fds, op.fds_in())?;
    account::site_user(&ctx.hosting, &site.domain, &site.user)?;
    match &op {
        FilesOp::UploadChunk { upload, .. }
        | FilesOp::FinishUpload { upload, .. }
        | FilesOp::CancelUpload { upload } => check_upload_id(upload)?,
        _ => {}
    }
    let limits = clamp(&limits, &caps(&op));
    let spec = SiteSpec {
        domain: site.domain,
        sys_user: site.user,
        php_version: None,
    };
    // A container subscription's home is read inside its user namespace (volume files of the
    // image's users); every other backup runs in-process as the subscription user.
    if let (FilesOp::Backup { excludes }, Some(out)) = (&op, fds.last())
        && let Some(skipped) =
            crate::hosting::files::userns::backup_to_fd(&ctx.hosting, &spec, out, excludes)
                .map_err(fault)?
    {
        return value(&skipped);
    }
    let f = Files::new(&ctx.hosting, &spec, limits).map_err(fault)?;
    run(&f, op, fds.pop()).map_err(|e| match e {
        Failure::Files(e) => fault(e),
        Failure::Fault(f) => f,
    })
}

enum Failure {
    Files(FilesError),
    Fault(Fault),
}

impl From<FilesError> for Failure {
    fn from(e: FilesError) -> Self {
        Failure::Files(e)
    }
}

impl From<Fault> for Failure {
    fn from(f: Fault) -> Self {
        Failure::Fault(f)
    }
}

fn run(f: &Files, op: FilesOp, fd: Option<OwnedFd>) -> Result<Done, Failure> {
    let fd = fd.map(File::from);
    Ok(match op {
        FilesOp::List { path } => bounded(&f.list(&path)?, "directory entries")?,
        FilesOp::Stat { path } => value(&f.stat(&path)?)?,
        FilesOp::ReadText { path } => {
            let text = f.read_text(&path).map_err(|e| match e {
                FilesError::Io(m) if m.contains("valid UTF-8") => {
                    FilesError::InvalidInput("not a UTF-8 text file".into())
                }
                other => other,
            })?;
            bounded(&text, "text size")?
        }
        FilesOp::WriteText { path, text } => {
            f.write_text(&path, &text)?;
            Done::unit()?
        }
        FilesOp::CreateFile { path } => {
            f.create_file(&path)?;
            Done::unit()?
        }
        FilesOp::CreateDir { path } => {
            f.create_dir(&path)?;
            Done::unit()?
        }
        FilesOp::CreateDirAll { path } => {
            f.create_dir_all(&path)?;
            Done::unit()?
        }
        FilesOp::Rename { from, to } => {
            f.rename(&from, &to)?;
            Done::unit()?
        }
        FilesOp::Copy { from, to } => value(&f.copy(&from, &to)?)?,
        FilesOp::Delete { path } => {
            f.delete(&path)?;
            Done::unit()?
        }
        FilesOp::Chmod { path, mode } => {
            f.chmod(&path, mode)?;
            Done::unit()?
        }
        FilesOp::Usage => value(&f.disk_usage()?)?,
        FilesOp::Upload { path } => {
            let mut input = fd.expect("one descriptor");
            f.upload(&path, &mut input)?;
            Done::unit()?
        }
        FilesOp::BeginUpload { path } => value(&f.begin_upload(&path)?)?,
        FilesOp::UploadChunk { upload, offset } => {
            let mut input = fd.expect("one descriptor");
            value(&f.upload_chunk(&upload, offset, &mut input)?)?
        }
        FilesOp::FinishUpload { upload, size } => {
            f.finish_upload(&upload, size)?;
            Done::unit()?
        }
        FilesOp::CancelUpload { upload } => {
            f.cancel_upload(&upload)?;
            Done::unit()?
        }
        FilesOp::Download { path } => {
            let file = f.download(&path)?;
            Done::unit()?.with_fds(vec![OwnedFd::from(file)])
        }
        FilesOp::Zip { paths } => {
            let out = fd.expect("one descriptor");
            value(&f.zip_to(&paths, out)?)?
        }
        FilesOp::ZipToFile { paths, dest } => value(&f.zip_to_file(&paths, &dest)?)?,
        FilesOp::Extract {
            source,
            dest,
            format,
        } => value(&f.extract(&source, &dest, format)?)?,
        FilesOp::Backup { excludes } => {
            let mut out = BufWriter::with_capacity(256 * 1024, fd.expect("one descriptor"));
            let skipped = f.backup_to(&mut out, &excludes)?;
            out.flush().map_err(FilesError::from)?;
            value(&skipped)?
        }
        FilesOp::Restore { only } => {
            let input = BufReader::with_capacity(256 * 1024, fd.expect("one descriptor"));
            f.restore_from(input, only)?;
            Done::unit()?
        }
        FilesOp::Import {} => {
            let input = BufReader::with_capacity(256 * 1024, fd.expect("one descriptor"));
            value(&f.import(input)?)?
        }
    })
}

impl Host {
    /// One file manager request. `fds` are the descriptors the operation takes (see
    /// [`FilesOp`]); the answer carries the descriptor `download` returns. Engine errors
    /// arrive typed: `fault.into_typed::<FilesError>()`.
    pub fn files<T: DeserializeOwned>(
        &self,
        site: &SiteRef,
        limits: &Limits,
        op: FilesOp,
        fds: &[BorrowedFd<'_>],
    ) -> Result<Answer<T>, Fault> {
        self.call_with(
            super::Request::Files(Req {
                site: site.clone(),
                limits: limits.clone(),
                op,
            }),
            fds,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::files::pipe::pipe;
    use crate::hosting::{
        HostingConfig,
        files::{ImportReport, Usage},
    };
    use crate::privsep::{
        ops::{self, Request},
        peer::Allowed,
        server,
    };
    use std::{
        io::{Cursor, Read, Seek},
        os::{fd::AsFd, unix::net::UnixListener},
        path::PathBuf,
        sync::Arc,
    };

    fn ctx(root: &std::path::Path) -> Ctx {
        let mut hosting = HostingConfig::dev();
        hosting.vhosts_root = root.into();
        Ctx {
            hosting,
            systemd: crate::hosting::systemd::SystemdConfig::dev(),
            mail: crate::hosting::mail::MailConfig::from_env(),
        }
    }

    /// A vhosts root with `a.test/httpdocs`.
    fn fixture() -> (tempfile::TempDir, Ctx) {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("a.test/httpdocs")).unwrap();
        let ctx = ctx(tmp.path());
        (tmp, ctx)
    }

    fn home(tmp: &tempfile::TempDir) -> PathBuf {
        tmp.path().join("a.test")
    }

    fn site() -> SiteRef {
        SiteRef {
            domain: "a.test".into(),
            user: "m1".into(),
        }
    }

    fn req(op: FilesOp) -> Request {
        Request::Files(Req {
            site: site(),
            limits: Limits::default(),
            op,
        })
    }

    fn run_op(ctx: &Ctx, op: FilesOp, fds: Vec<OwnedFd>) -> Result<Done, Fault> {
        ops::dispatch(ctx, req(op), fds)
    }

    fn decode<T: DeserializeOwned>(done: Done) -> T {
        serde_json::from_value(done.value).unwrap()
    }

    /// The read end of a pipe that already holds `bytes` (small payloads only).
    fn bytes_fd(bytes: &[u8]) -> OwnedFd {
        let (r, w) = pipe().unwrap();
        File::from(w).write_all(bytes).unwrap();
        r
    }

    fn ok(ctx: &Ctx, op: FilesOp, fds: Vec<OwnedFd>) -> Done {
        run_op(ctx, op, fds).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn foreign_sites_and_users_are_refused_for_every_operation() {
        let (_tmp, ctx) = fixture();
        for (domain, user) in [
            ("a.test;id", "m1"),
            ("../a.test", "m1"),
            ("", "m1"),
            ("a.test", "root"),
            ("a.test", "www-data"),
            ("a.test", "m1;x"),
            ("a.test", "m01"),
            ("a.test", ""),
        ] {
            let err = ops::dispatch(
                &ctx,
                Request::Files(Req {
                    site: SiteRef {
                        domain: domain.into(),
                        user: user.into(),
                    },
                    limits: Limits::default(),
                    op: FilesOp::Stat {
                        path: "httpdocs".into(),
                    },
                }),
                vec![],
            )
            .err()
            .unwrap_or_else(|| panic!("accepted {domain:?} {user:?}"));
            assert_eq!(err.kind, Kind::Refused, "{domain:?} {user:?}: {err}");
        }
        // Wrong site pair in the fd-taking operations too.
        let err = ops::dispatch(
            &ctx,
            Request::Files(Req {
                site: SiteRef {
                    domain: "a.test".into(),
                    user: "root".into(),
                },
                limits: Limits::default(),
                op: FilesOp::Upload { path: "x".into() },
            }),
            vec![bytes_fd(b"x")],
        )
        .err()
        .unwrap();
        assert_eq!(err.kind, Kind::Refused);
        // The legitimate pair works.
        assert!(
            run_op(
                &ctx,
                FilesOp::Stat {
                    path: "httpdocs".into()
                },
                vec![]
            )
            .is_ok()
        );
    }

    /// Every operation with `bad` in each path position (and a good value elsewhere).
    fn ops_with(bad: &str) -> Vec<(FilesOp, Vec<OwnedFd>)> {
        let id = Upload {
            path: bad.into(),
            id: format!(".metrial-files-{}", "ab".repeat(24)),
        };
        let (r, w) = pipe().unwrap();
        let w2 = w.try_clone().unwrap();
        let r2 = r.try_clone().unwrap();
        let w3 = w.try_clone().unwrap();
        let s = |p: &str| p.to_string();
        vec![
            (FilesOp::List { path: s(bad) }, vec![]),
            (FilesOp::Stat { path: s(bad) }, vec![]),
            (FilesOp::ReadText { path: s(bad) }, vec![]),
            (
                FilesOp::WriteText {
                    path: s(bad),
                    text: s("x"),
                },
                vec![],
            ),
            (FilesOp::CreateFile { path: s(bad) }, vec![]),
            (FilesOp::CreateDir { path: s(bad) }, vec![]),
            (FilesOp::CreateDirAll { path: s(bad) }, vec![]),
            (
                FilesOp::Rename {
                    from: s(bad),
                    to: s("httpdocs/y"),
                },
                vec![],
            ),
            (
                FilesOp::Rename {
                    from: s("httpdocs"),
                    to: s(bad),
                },
                vec![],
            ),
            (
                FilesOp::Copy {
                    from: s(bad),
                    to: s("httpdocs/y"),
                },
                vec![],
            ),
            (
                FilesOp::Copy {
                    from: s("httpdocs"),
                    to: s(bad),
                },
                vec![],
            ),
            (FilesOp::Delete { path: s(bad) }, vec![]),
            (
                FilesOp::Chmod {
                    path: s(bad),
                    mode: 0o644,
                },
                vec![],
            ),
            (FilesOp::Upload { path: s(bad) }, vec![r]),
            (FilesOp::BeginUpload { path: s(bad) }, vec![]),
            (
                FilesOp::UploadChunk {
                    upload: id.clone(),
                    offset: 0,
                },
                vec![r2],
            ),
            (
                FilesOp::FinishUpload {
                    upload: id.clone(),
                    size: 0,
                },
                vec![],
            ),
            (FilesOp::CancelUpload { upload: id }, vec![]),
            (FilesOp::Download { path: s(bad) }, vec![]),
            (
                FilesOp::Zip {
                    paths: vec![s(bad)],
                },
                vec![w],
            ),
            (
                FilesOp::ZipToFile {
                    paths: vec![s(bad)],
                    dest: s("httpdocs/a.zip"),
                },
                vec![],
            ),
            (
                FilesOp::ZipToFile {
                    paths: vec![s("httpdocs")],
                    dest: s(bad),
                },
                vec![],
            ),
            (
                FilesOp::Extract {
                    source: s(bad),
                    dest: s("httpdocs/o"),
                    format: ArchiveFormat::Zip,
                },
                vec![],
            ),
            (
                FilesOp::Extract {
                    source: s("httpdocs/a.zip"),
                    dest: s(bad),
                    format: ArchiveFormat::Zip,
                },
                vec![],
            ),
            (
                FilesOp::Backup {
                    excludes: vec![s(bad)],
                },
                vec![w2],
            ),
            (FilesOp::Restore { only: Some(s(bad)) }, vec![bytes_fd(b"")]),
            // An import never aborts on a bad entry path; it skips it (see its own test).
            (
                FilesOp::Zip {
                    paths: vec![s(bad)],
                },
                vec![w3],
            ),
        ]
    }

    #[test]
    fn bad_paths_are_refused_by_every_operation() {
        let (tmp, ctx) = fixture();
        for bad in [
            "../../etc/passwd",
            "/etc/passwd",
            "httpdocs/../../x",
            ".metrial-files-abc",
            "a\\b",
            "a\0b",
        ] {
            for (n, (op, fds)) in ops_with(bad).into_iter().enumerate() {
                let name = format!("{op:?}");
                let err = run_op(&ctx, op, fds)
                    .err()
                    .unwrap_or_else(|| panic!("#{n} accepted {bad:?}: {name}"));
                // The upload ids of the chunk with a good id but a bad path may be refused by
                // the id check or the engine's path check, both refusals.
                assert!(
                    matches!(err.kind, Kind::Invalid | Kind::Refused),
                    "#{n} {bad:?}: {err} ({:?})",
                    err.kind
                );
            }
        }
        // Nothing appeared outside or inside the home.
        let names: Vec<_> = std::fs::read_dir(home(&tmp))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["httpdocs"]);
        assert_eq!(
            std::fs::read_dir(home(&tmp).join("httpdocs"))
                .unwrap()
                .count(),
            0
        );
    }

    #[test]
    fn upload_ids_must_match_the_staging_pattern() {
        let (_tmp, ctx) = fixture();
        let hex = "ab".repeat(24);
        for bad in [
            "x".to_string(),
            "".into(),
            ".metrial-files-zz".into(),
            format!(".metrial-files-{}", "g".repeat(48)),
            format!(".metrial-files-{hex}0"),
            format!(".metrial-files-{}", &hex[..46]),
            format!("../.metrial-files-{hex}"),
            format!("httpdocs/.metrial-files-{hex}"),
            format!("metrial-files-{hex}"),
        ] {
            let upload = Upload {
                path: "httpdocs/x".into(),
                id: bad.clone(),
            };
            for (op, fds) in [
                (
                    FilesOp::UploadChunk {
                        upload: upload.clone(),
                        offset: 0,
                    },
                    vec![bytes_fd(b"x")],
                ),
                (
                    FilesOp::FinishUpload {
                        upload: upload.clone(),
                        size: 1,
                    },
                    vec![],
                ),
                (FilesOp::CancelUpload { upload }, vec![]),
            ] {
                let err = run_op(&ctx, op, fds).err().unwrap();
                assert_eq!(err.kind, Kind::Refused, "{bad:?}: {err}");
            }
        }
    }

    #[test]
    fn descriptor_counts_are_enforced_per_operation() {
        let (_tmp, ctx) = fixture();
        let refused = |op: FilesOp, fds: Vec<OwnedFd>| {
            let err = run_op(&ctx, op, fds).err().unwrap();
            assert_eq!(err.kind, Kind::Refused, "{err}");
        };
        let upload = || Upload {
            path: "httpdocs/x".into(),
            id: format!(".metrial-files-{}", "ab".repeat(24)),
        };
        // Missing.
        refused(
            FilesOp::Upload {
                path: "httpdocs/x".into(),
            },
            vec![],
        );
        refused(
            FilesOp::UploadChunk {
                upload: upload(),
                offset: 0,
            },
            vec![],
        );
        refused(
            FilesOp::Zip {
                paths: vec!["httpdocs".into()],
            },
            vec![],
        );
        refused(FilesOp::Backup { excludes: vec![] }, vec![]);
        refused(FilesOp::Restore { only: None }, vec![]);
        refused(FilesOp::Import {}, vec![]);
        refused(FilesOp::Import {}, vec![bytes_fd(b""), bytes_fd(b"")]);
        // Too many.
        refused(
            FilesOp::Upload {
                path: "httpdocs/x".into(),
            },
            vec![bytes_fd(b""), bytes_fd(b"")],
        );
        refused(
            FilesOp::Restore { only: None },
            vec![bytes_fd(b""), bytes_fd(b"")],
        );
        // Extra descriptor on operations that take none.
        refused(FilesOp::List { path: "".into() }, vec![bytes_fd(b"")]);
        refused(
            FilesOp::Stat {
                path: "httpdocs".into(),
            },
            vec![bytes_fd(b"")],
        );
        refused(
            FilesOp::Download {
                path: "httpdocs/x".into(),
            },
            vec![bytes_fd(b"")],
        );
        refused(
            FilesOp::WriteText {
                path: "httpdocs/x".into(),
                text: "x".into(),
            },
            vec![bytes_fd(b"")],
        );
        refused(FilesOp::Usage, vec![bytes_fd(b"")]);
        refused(
            FilesOp::ZipToFile {
                paths: vec!["httpdocs".into()],
                dest: "a.zip".into(),
            },
            vec![bytes_fd(b"")],
        );
        refused(
            FilesOp::Extract {
                source: "a.zip".into(),
                dest: "o".into(),
                format: ArchiveFormat::Zip,
            },
            vec![bytes_fd(b"")],
        );
        refused(
            FilesOp::Delete {
                path: "httpdocs/x".into(),
            },
            vec![bytes_fd(b"")],
        );
        refused(
            FilesOp::BeginUpload {
                path: "httpdocs/x".into(),
            },
            vec![bytes_fd(b"")],
        );
    }

    #[test]
    fn limits_are_clamped_to_the_engine_maxima() {
        let huge = Limits {
            text_bytes: u64::MAX,
            upload_bytes: u64::MAX,
            archive_bytes: u64::MAX,
            entries: u64::MAX,
            depth: usize::MAX,
        };
        let d = Limits::default();
        let c = clamp(&huge, &caps(&FilesOp::Usage));
        assert_eq!(c.text_bytes, d.text_bytes);
        assert_eq!(c.archive_bytes, d.archive_bytes);
        assert_eq!(c.entries, d.entries);
        assert_eq!(c.depth, d.depth);
        assert!(c.upload_bytes >= d.upload_bytes);
        // Only a restore may go beyond the defaults, and only to its own maxima.
        let r = clamp(&huge, &caps(&FilesOp::Restore { only: None }));
        assert_eq!((r.archive_bytes, r.entries), (1 << 40, 1_000_000));
        assert_eq!(r.text_bytes, d.text_bytes);
        // Requests below the maxima are kept.
        let small = Limits {
            text_bytes: 10,
            ..Limits::default()
        };
        assert_eq!(clamp(&small, &caps(&FilesOp::Usage)).text_bytes, 10);

        // End to end: a text over the default limit is refused although the request asked
        // for more.
        let (tmp, ctx) = fixture();
        let big = vec![b'a'; (d.text_bytes + 1) as usize];
        std::fs::write(home(&tmp).join("httpdocs/big.txt"), &big).unwrap();
        let asked = |op| {
            Request::Files(Req {
                site: site(),
                limits: huge.clone(),
                op,
            })
        };
        let err = ops::dispatch(
            &ctx,
            asked(FilesOp::ReadText {
                path: "httpdocs/big.txt".into(),
            }),
            vec![],
        )
        .err()
        .unwrap();
        assert!(matches!(
            err.into_typed::<FilesError>(),
            Ok(FilesError::Limit(_))
        ));
        let err = ops::dispatch(
            &ctx,
            asked(FilesOp::WriteText {
                path: "httpdocs/w.txt".into(),
                text: String::from_utf8(big).unwrap(),
            }),
            vec![],
        )
        .err()
        .unwrap();
        assert!(matches!(
            err.into_typed::<FilesError>(),
            Ok(FilesError::Limit(_))
        ));
        assert!(!home(&tmp).join("httpdocs/w.txt").exists());
    }

    #[test]
    fn engine_errors_arrive_typed() {
        let (_tmp, ctx) = fixture();
        let err = run_op(
            &ctx,
            FilesOp::Stat {
                path: "httpdocs/nope".into(),
            },
            vec![],
        )
        .err()
        .unwrap();
        assert_eq!(err.kind, Kind::NotFound);
        assert!(matches!(
            err.into_typed::<FilesError>(),
            Ok(FilesError::NotFound(_))
        ));
        let err = run_op(
            &ctx,
            FilesOp::Stat {
                path: "../x".into(),
            },
            vec![],
        )
        .err()
        .unwrap();
        assert!(matches!(
            err.into_typed::<FilesError>(),
            Ok(FilesError::InvalidPath(_))
        ));
    }

    #[test]
    fn plain_operations_work() {
        let (tmp, ctx) = fixture();
        let p = |s: &str| s.to_string();
        ok(
            &ctx,
            FilesOp::CreateDir {
                path: p("httpdocs/d"),
            },
            vec![],
        );
        ok(
            &ctx,
            FilesOp::CreateDirAll {
                path: p("httpdocs/e/f/g"),
            },
            vec![],
        );
        ok(
            &ctx,
            FilesOp::CreateFile {
                path: p("httpdocs/d/new.txt"),
            },
            vec![],
        );
        ok(
            &ctx,
            FilesOp::WriteText {
                path: p("httpdocs/d/new.txt"),
                text: p("héllo"),
            },
            vec![],
        );
        let text: String = decode(ok(
            &ctx,
            FilesOp::ReadText {
                path: p("httpdocs/d/new.txt"),
            },
            vec![],
        ));
        assert_eq!(text, "héllo");
        let entries: Vec<crate::hosting::files::Entry> = decode(ok(
            &ctx,
            FilesOp::List {
                path: p("httpdocs/d"),
            },
            vec![],
        ));
        assert_eq!(entries.len(), 1);
        ok(
            &ctx,
            FilesOp::Chmod {
                path: p("httpdocs/d/new.txt"),
                mode: 0o600,
            },
            vec![],
        );
        let e: crate::hosting::files::Entry = decode(ok(
            &ctx,
            FilesOp::Stat {
                path: p("httpdocs/d/new.txt"),
            },
            vec![],
        ));
        assert_eq!(e.mode & 0o777, 0o600);
        ok(
            &ctx,
            FilesOp::Copy {
                from: p("httpdocs/d"),
                to: p("httpdocs/d2"),
            },
            vec![],
        );
        ok(
            &ctx,
            FilesOp::Rename {
                from: p("httpdocs/d2"),
                to: p("httpdocs/d3"),
            },
            vec![],
        );
        assert!(home(&tmp).join("httpdocs/d3/new.txt").exists());
        let u: Usage = decode(ok(&ctx, FilesOp::Usage, vec![]));
        assert!(u.entries > 5);
        ok(
            &ctx,
            FilesOp::Delete {
                path: p("httpdocs/d3"),
            },
            vec![],
        );
        assert!(!home(&tmp).join("httpdocs/d3").exists());
        // A non-UTF-8 file is a clean input error.
        std::fs::write(home(&tmp).join("httpdocs/bin"), [0xff, 0xfe]).unwrap();
        let err = run_op(
            &ctx,
            FilesOp::ReadText {
                path: p("httpdocs/bin"),
            },
            vec![],
        )
        .err()
        .unwrap();
        assert!(matches!(
            err.into_typed::<FilesError>(),
            Ok(FilesError::InvalidInput(_))
        ));
    }

    #[test]
    fn download_returns_a_readable_descriptor() {
        let (tmp, ctx) = fixture();
        std::fs::write(home(&tmp).join("httpdocs/f.txt"), "content").unwrap();
        let done = ok(
            &ctx,
            FilesOp::Download {
                path: "httpdocs/f.txt".into(),
            },
            vec![],
        );
        assert_eq!(done.fds.len(), 1);
        let mut file = File::from(done.fds.into_iter().next().unwrap());
        assert_eq!(file.metadata().unwrap().len(), 7);
        let mut text = String::new();
        file.read_to_string(&mut text).unwrap();
        assert_eq!(text, "content");
        // Folders and links are not downloadable.
        assert!(
            run_op(
                &ctx,
                FilesOp::Download {
                    path: "httpdocs".into()
                },
                vec![]
            )
            .is_err()
        );
        std::os::unix::fs::symlink("f.txt", home(&tmp).join("httpdocs/l")).unwrap();
        assert!(
            run_op(
                &ctx,
                FilesOp::Download {
                    path: "httpdocs/l".into()
                },
                vec![]
            )
            .is_err()
        );
    }

    #[test]
    fn upload_reads_the_descriptor() {
        let (tmp, ctx) = fixture();
        // Larger than a pipe buffer: fed from a thread while the helper reads.
        let data: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        let (r, w) = pipe().unwrap();
        let feed = data.clone();
        let t = std::thread::spawn(move || File::from(w).write_all(&feed).unwrap());
        ok(
            &ctx,
            FilesOp::Upload {
                path: "httpdocs/up.bin".into(),
            },
            vec![r],
        );
        t.join().unwrap();
        assert_eq!(
            std::fs::read(home(&tmp).join("httpdocs/up.bin")).unwrap(),
            data
        );
        // Over the limit: refused, nothing published, no staging file left.
        let limits = Limits {
            upload_bytes: 10,
            ..Limits::default()
        };
        let err = ops::dispatch(
            &ctx,
            Request::Files(Req {
                site: site(),
                limits,
                op: FilesOp::Upload {
                    path: "httpdocs/small.bin".into(),
                },
            }),
            vec![bytes_fd(&[1u8; 100])],
        )
        .err()
        .unwrap();
        assert!(matches!(
            err.into_typed::<FilesError>(),
            Ok(FilesError::Limit(_))
        ));
        assert!(!home(&tmp).join("httpdocs/small.bin").exists());
        let left: Vec<_> = std::fs::read_dir(home(&tmp).join("httpdocs"))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(left, ["up.bin"]);
    }

    #[test]
    fn chunked_upload_begin_chunk_finish_and_cancel() {
        let (tmp, ctx) = fixture();
        let upload: Upload = decode(ok(
            &ctx,
            FilesOp::BeginUpload {
                path: "httpdocs/c.txt".into(),
            },
            vec![],
        ));
        let chunk = |offset, bytes: &[u8]| {
            run_op(
                &ctx,
                FilesOp::UploadChunk {
                    upload: upload.clone(),
                    offset,
                },
                vec![bytes_fd(bytes)],
            )
        };
        assert_eq!(decode::<u64>(chunk(0, b"hello ").unwrap()), 6);
        // A wrong offset is refused and leaves the staged bytes alone.
        let err = chunk(0, b"zzz").err().unwrap();
        assert!(matches!(
            err.into_typed::<FilesError>(),
            Ok(FilesError::InvalidInput(_))
        ));
        assert_eq!(decode::<u64>(chunk(6, b"world").unwrap()), 11);
        ok(
            &ctx,
            FilesOp::FinishUpload {
                upload: upload.clone(),
                size: 11,
            },
            vec![],
        );
        assert_eq!(
            std::fs::read_to_string(home(&tmp).join("httpdocs/c.txt")).unwrap(),
            "hello world"
        );
        // A cancelled upload leaves nothing.
        let second: Upload = decode(ok(
            &ctx,
            FilesOp::BeginUpload {
                path: "httpdocs/d.txt".into(),
            },
            vec![],
        ));
        ok(
            &ctx,
            FilesOp::CancelUpload {
                upload: second.clone(),
            },
            vec![],
        );
        let err = run_op(&ctx, FilesOp::CancelUpload { upload: second }, vec![])
            .err()
            .unwrap();
        assert_eq!(err.kind, Kind::NotFound);
        let names: Vec<_> = std::fs::read_dir(home(&tmp).join("httpdocs"))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["c.txt"]);
    }

    fn read_zip(bytes: Vec<u8>) -> std::collections::BTreeMap<String, Vec<u8>> {
        let mut z = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut out = std::collections::BTreeMap::new();
        for i in 0..z.len() {
            let mut e = z.by_index(i).unwrap();
            let mut data = Vec::new();
            e.read_to_end(&mut data).unwrap();
            out.insert(e.name().unwrap().to_string(), data);
        }
        out
    }

    #[test]
    fn zip_streams_into_the_pipe() {
        let (tmp, ctx) = fixture();
        let root = home(&tmp).join("httpdocs");
        std::fs::create_dir_all(root.join("site/sub")).unwrap();
        std::fs::write(root.join("site/a.txt"), "A").unwrap();
        std::fs::write(root.join("site/sub/b.txt"), "B").unwrap();
        std::fs::write(root.join("c.txt"), "C").unwrap();
        std::os::unix::fs::symlink("c.txt", root.join("site/link")).unwrap();
        let (r, w) = pipe().unwrap();
        let reader = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            File::from(r).read_to_end(&mut bytes).unwrap();
            bytes
        });
        let done = ok(
            &ctx,
            FilesOp::Zip {
                paths: vec!["httpdocs/site".into(), "httpdocs//c.txt".into()],
            },
            vec![w],
        );
        let usage: Usage = decode(done);
        assert_eq!(usage.bytes, 3);
        let zip = read_zip(reader.join().unwrap());
        let names: Vec<_> = zip.keys().cloned().collect();
        assert_eq!(
            names,
            [
                "c.txt",
                "site/",
                "site/a.txt",
                "site/sub/",
                "site/sub/b.txt"
            ]
        );
        assert_eq!(zip["site/sub/b.txt"], b"B");
        // Failures are visible to the caller of the request (the stream just ends).
        let (r, w) = pipe().unwrap();
        let err = run_op(
            &ctx,
            FilesOp::Zip {
                paths: vec!["httpdocs/missing".into()],
            },
            vec![w],
        )
        .err()
        .unwrap();
        assert_eq!(err.kind, Kind::NotFound);
        drop(r);
        // A reader that went away makes the writer fail instead of hanging.
        let (r, w) = pipe().unwrap();
        drop(r);
        std::fs::write(root.join("big.bin"), vec![7u8; 4 << 20]).unwrap();
        assert!(
            run_op(
                &ctx,
                FilesOp::Zip {
                    paths: vec!["httpdocs/big.bin".into()]
                },
                vec![w]
            )
            .is_err()
        );
    }

    #[test]
    fn zip_to_file_publishes_only_complete_archives() {
        let (tmp, ctx) = fixture();
        let root = home(&tmp).join("httpdocs");
        std::fs::create_dir_all(root.join("site")).unwrap();
        std::fs::write(root.join("site/a.txt"), "A").unwrap();
        let usage: Usage = decode(ok(
            &ctx,
            FilesOp::ZipToFile {
                paths: vec!["httpdocs/site".into()],
                dest: "httpdocs/out.zip".into(),
            },
            vec![],
        ));
        assert_eq!(usage.bytes, 1);
        let zip = read_zip(std::fs::read(root.join("out.zip")).unwrap());
        assert_eq!(zip["site/a.txt"], b"A");
        // A missing source fails and publishes nothing.
        let err = run_op(
            &ctx,
            FilesOp::ZipToFile {
                paths: vec!["httpdocs/site".into(), "httpdocs/gone".into()],
                dest: "httpdocs/bad.zip".into(),
            },
            vec![],
        )
        .err()
        .unwrap();
        assert!(matches!(
            err.into_typed::<FilesError>(),
            Ok(FilesError::NotFound(_))
        ));
        assert!(!root.join("bad.zip").exists());
        // The archive cannot be inside its own selection.
        assert!(
            run_op(
                &ctx,
                FilesOp::ZipToFile {
                    paths: vec!["httpdocs".into()],
                    dest: "httpdocs/in.zip".into()
                },
                vec![],
            )
            .is_err()
        );
        // And it extracts again.
        ok(
            &ctx,
            FilesOp::Extract {
                source: "httpdocs/out.zip".into(),
                dest: "httpdocs/x".into(),
                format: ArchiveFormat::Zip,
            },
            vec![],
        );
        assert_eq!(std::fs::read(root.join("x/site/a.txt")).unwrap(), b"A");
        let names: Vec<_> = std::fs::read_dir(&root)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with(".metrial-files-"))
            .collect();
        assert!(names.is_empty(), "{names:?}");
    }

    #[test]
    fn backup_and_restore_round_trip_through_descriptors() {
        let (tmp, ctx) = fixture();
        let root = home(&tmp).join("httpdocs");
        std::fs::create_dir_all(root.join("keep")).unwrap();
        std::fs::create_dir_all(root.join("cache")).unwrap();
        std::fs::write(root.join("keep/a.txt"), "A").unwrap();
        std::fs::write(root.join("cache/skip.txt"), "S").unwrap();
        std::fs::write(root.join("index.html"), "I").unwrap();
        let mut tar = tempfile::tempfile().unwrap();
        ok(
            &ctx,
            FilesOp::Backup {
                excludes: vec!["httpdocs/cache".into()],
            },
            vec![tar.try_clone().unwrap().into()],
        );
        assert!(tar.metadata().unwrap().len() > 0);
        std::fs::remove_dir_all(&root).unwrap();
        std::fs::create_dir(&root).unwrap();
        tar.rewind().unwrap();
        ok(
            &ctx,
            FilesOp::Restore { only: None },
            vec![tar.try_clone().unwrap().into()],
        );
        assert_eq!(std::fs::read(root.join("keep/a.txt")).unwrap(), b"A");
        assert_eq!(std::fs::read(root.join("index.html")).unwrap(), b"I");
        assert!(!root.join("cache/skip.txt").exists());
        // Selective restore, and a selection that is not in the archive.
        std::fs::remove_file(root.join("keep/a.txt")).unwrap();
        std::fs::remove_file(root.join("index.html")).unwrap();
        tar.rewind().unwrap();
        ok(
            &ctx,
            FilesOp::Restore {
                only: Some("httpdocs/keep".into()),
            },
            vec![tar.try_clone().unwrap().into()],
        );
        assert!(root.join("keep/a.txt").exists());
        assert!(!root.join("index.html").exists());
        tar.rewind().unwrap();
        let err = run_op(
            &ctx,
            FilesOp::Restore {
                only: Some("nope".into()),
            },
            vec![tar.try_clone().unwrap().into()],
        )
        .err()
        .unwrap();
        assert!(matches!(
            err.into_typed::<FilesError>(),
            Ok(FilesError::NotFound(_))
        ));
        // Garbage is not a backup.
        let err = run_op(
            &ctx,
            FilesOp::Restore { only: None },
            vec![bytes_fd(&[0x42; 2048])],
        )
        .err()
        .unwrap();
        assert!(
            matches!(err.kind, Kind::Invalid | Kind::Other | Kind::NotFound),
            "{err}"
        );
    }

    /// One tar entry with a raw name (the builder API refuses `..` and absolute names).
    fn raw_entry(
        b: &mut tar::Builder<Vec<u8>>,
        name: &str,
        kind: tar::EntryType,
        mode: u32,
        mtime: u64,
        data: &[u8],
        link: Option<&str>,
    ) {
        let mut h = tar::Header::new_gnu();
        h.as_gnu_mut().unwrap().name[..name.len()].copy_from_slice(name.as_bytes());
        h.set_entry_type(kind);
        h.set_mode(mode);
        h.set_mtime(mtime);
        h.set_size(data.len() as u64);
        if let Some(l) = link {
            h.set_link_name(l).unwrap();
        }
        h.set_cksum();
        b.append(&h, data).unwrap();
    }

    #[test]
    fn import_skips_links_and_bad_paths_and_writes_the_rest() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        use tar::EntryType as T;
        let (tmp, ctx) = fixture();
        let root = home(&tmp).join("httpdocs");
        std::fs::write(root.join("old.txt"), "old").unwrap();
        let mut b = tar::Builder::new(Vec::new());
        raw_entry(&mut b, "./", T::Directory, 0o755, 0, b"", None);
        raw_entry(&mut b, "./httpdocs/", T::Directory, 0o4755, 0, b"", None);
        raw_entry(
            &mut b,
            "httpdocs/old.txt",
            T::Regular,
            0o4777,
            1_500_000_000,
            b"new",
            None,
        );
        raw_entry(
            &mut b,
            "httpdocs/sub/a.sh",
            T::Regular,
            0o2755,
            1_600_000_000,
            b"#!",
            None,
        );
        raw_entry(
            &mut b,
            "httpdocs/ln",
            T::Symlink,
            0o777,
            0,
            b"",
            Some("/etc/passwd"),
        );
        raw_entry(
            &mut b,
            "httpdocs/hard",
            T::Link,
            0o644,
            0,
            b"",
            Some("httpdocs/old.txt"),
        );
        raw_entry(&mut b, "httpdocs/pipe", T::Fifo, 0o644, 0, b"", None);
        raw_entry(&mut b, "../x", T::Regular, 0o644, 0, b"evil", None);
        raw_entry(&mut b, "/abs.txt", T::Regular, 0o644, 0, b"evil", None);
        raw_entry(
            &mut b,
            "httpdocs/../../y",
            T::Regular,
            0o644,
            0,
            b"evil",
            None,
        );
        raw_entry(
            &mut b,
            "httpdocs/.metrial-files-x",
            T::Regular,
            0o644,
            0,
            b"evil",
            None,
        );
        let tar = b.into_inner().unwrap();
        let done = ok(&ctx, FilesOp::Import {}, vec![bytes_fd_big(&tar)]);
        let r: ImportReport = decode(done);
        assert_eq!((r.files, r.dirs, r.bytes), (2, 1, 5), "{r:?}");
        assert_eq!(r.skipped_count, 7, "{r:?}");
        assert_eq!(r.skipped.len(), 7);
        assert!(r.skipped.iter().any(|s| s.contains("symlink")));
        assert!(r.skipped.iter().any(|s| s.contains("hardlink")));
        assert!(r.skipped.iter().any(|s| s.contains("fifo")));
        assert_eq!(std::fs::read(root.join("old.txt")).unwrap(), b"new");
        let m = std::fs::metadata(root.join("old.txt")).unwrap();
        assert_eq!(m.permissions().mode() & 0o7777, 0o777);
        assert_eq!(m.mtime(), 1_500_000_000);
        let m = std::fs::metadata(root.join("sub/a.sh")).unwrap();
        assert_eq!(m.permissions().mode() & 0o7777, 0o755);
        assert_eq!(m.mtime(), 1_600_000_000);
        assert!(std::fs::symlink_metadata(root.join("ln")).is_err());
        assert!(!root.join("hard").exists() && !root.join("pipe").exists());
        assert!(!tmp.path().join("x").exists() && !home(&tmp).join("x").exists());
        assert!(!tmp.path().join("abs.txt").exists() && !tmp.path().join("y").exists());
        // Re-runnable, and no staging files are left behind.
        let r: ImportReport = decode(ok(&ctx, FilesOp::Import {}, vec![bytes_fd_big(&tar)]));
        assert_eq!(r.files, 2);
        let left: Vec<_> = std::fs::read_dir(&root)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with(".metrial-files-")
            })
            .collect();
        assert!(left.is_empty());
    }

    #[test]
    fn import_does_not_follow_an_existing_symlink() {
        let (tmp, ctx) = fixture();
        let root = home(&tmp).join("httpdocs");
        let outside = tmp.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, root.join("esc")).unwrap();
        let mut b = tar::Builder::new(Vec::new());
        raw_entry(
            &mut b,
            "httpdocs/esc/pwn",
            tar::EntryType::Regular,
            0o644,
            0,
            b"x",
            None,
        );
        let tar = b.into_inner().unwrap();
        let r: ImportReport = decode(ok(&ctx, FilesOp::Import {}, vec![bytes_fd_big(&tar)]));
        assert_eq!((r.files, r.skipped_count), (0, 1), "{r:?}");
        assert!(!outside.join("pwn").exists());
    }

    /// A pipe fed from a thread, for payloads larger than the pipe buffer.
    fn bytes_fd_big(bytes: &[u8]) -> OwnedFd {
        let (r, w) = pipe().unwrap();
        let bytes = bytes.to_vec();
        std::thread::spawn(move || {
            let _ = File::from(w).write_all(&bytes);
        });
        r
    }

    #[test]
    fn import_caps_match_restore_and_are_clamped() {
        let huge = Limits {
            archive_bytes: u64::MAX,
            entries: u64::MAX,
            ..Limits::default()
        };
        let r = clamp(&huge, &caps(&FilesOp::Import {}));
        assert_eq!((r.archive_bytes, r.entries), (1 << 40, 5_000_000));
    }

    #[test]
    fn descriptors_travel_over_the_real_socket() {
        let (tmp, ctx) = fixture();
        std::fs::write(home(&tmp).join("httpdocs/f.txt"), "over the socket").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("helper.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let me = unsafe { libc::geteuid() };
        std::thread::spawn(move || server::serve(listener, Allowed::new([me]), Arc::new(ctx)));
        let host = Host::Helper(Arc::new(path));
        let (site, limits) = (site(), Limits::default());

        // Download: the answer carries the descriptor of the opened file.
        let answer = host
            .files::<()>(
                &site,
                &limits,
                FilesOp::Download {
                    path: "httpdocs/f.txt".into(),
                },
                &[],
            )
            .unwrap();
        assert_eq!(answer.fds.len(), 1);
        let mut text = String::new();
        File::from(answer.fds.into_iter().next().unwrap())
            .read_to_string(&mut text)
            .unwrap();
        assert_eq!(text, "over the socket");

        // Upload: the helper reads the pipe the client fills while the request runs.
        let (r, w) = pipe().unwrap();
        let data: Vec<u8> = (0..500_000u32).map(|i| (i % 253) as u8).collect();
        let feed = data.clone();
        let t = std::thread::spawn(move || File::from(w).write_all(&feed).unwrap());
        host.files::<()>(
            &site,
            &limits,
            FilesOp::Upload {
                path: "httpdocs/up.bin".into(),
            },
            &[r.as_fd()],
        )
        .unwrap();
        t.join().unwrap();
        assert_eq!(
            std::fs::read(home(&tmp).join("httpdocs/up.bin")).unwrap(),
            data
        );

        // ZIP: the helper writes into the pipe, the client reads it concurrently.
        let (r, w) = pipe().unwrap();
        let reader = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            File::from(r).read_to_end(&mut bytes).unwrap();
            bytes
        });
        let usage: Usage = host
            .files(
                &site,
                &limits,
                FilesOp::Zip {
                    paths: vec!["httpdocs/f.txt".into()],
                },
                &[w.as_fd()],
            )
            .unwrap()
            .value;
        drop(w);
        assert_eq!(usage.bytes, 15);
        assert_eq!(
            read_zip(reader.join().unwrap())["f.txt"],
            b"over the socket"
        );

        // Typed errors and refusals survive the socket.
        let err = host
            .files::<()>(
                &site,
                &limits,
                FilesOp::Download {
                    path: "httpdocs/none".into(),
                },
                &[],
            )
            .err()
            .unwrap();
        assert!(matches!(
            err.into_typed::<FilesError>(),
            Ok(FilesError::NotFound(_))
        ));
        let err = host
            .files::<()>(
                &site,
                &limits,
                FilesOp::Upload {
                    path: "httpdocs/x".into(),
                },
                &[],
            )
            .err()
            .unwrap();
        assert_eq!(err.kind, Kind::Refused);
        let evil = SiteRef {
            domain: "a.test".into(),
            user: "root".into(),
        };
        let err = host
            .files::<()>(&evil, &limits, FilesOp::Usage, &[])
            .err()
            .unwrap();
        assert_eq!(err.kind, Kind::Refused);
    }
}
