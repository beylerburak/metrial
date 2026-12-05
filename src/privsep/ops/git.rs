//! Area `git`: deploy keys, repository detection and deployments of a site. Everything runs as
//! the site's system user inside the hosting module; this file is the boundary: it checks the
//! site/user pair, the repository URL (`file://` only when the *helper's* configuration allows
//! it), branch and build settings before anything is touched.
//!
//! Deploy progress: the web process creates a pipe and sends the write end with the request.
//! The helper writes whole-log snapshots into it as frames (`u32` big-endian length, then the
//! UTF-8 snapshot) and never blocks on a reader that went away; the final `Report` is the
//! answer of the request.

use std::{
    fs::File,
    io::{self, Read, Write},
    os::fd::{AsRawFd, OwnedFd},
    time::Duration,
};

use serde::{Deserialize, Serialize};

use super::{Ctx, Done, no_fds, want_fds};
use crate::{
    hosting::git::{self, ActivateSpec, GitSpec, Report, Source, Suggestion},
    privsep::{Fault, Host, Request, account, client::borrow},
};

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Req {
    /// The deploy key's public half, `null` when there is none.
    PublicKey {
        domain: String,
        user: String,
        #[serde(default = "legacy_key")]
        key: String,
    },
    /// Public key, generated first when missing.
    EnsureKey {
        domain: String,
        user: String,
        #[serde(default = "legacy_key")]
        key: String,
    },
    /// Removes a deploy key (with `id_ed25519` also the pre-0033 working copy).
    RemoveKey {
        domain: String,
        user: String,
        key: String,
    },
    /// Removes the working copy and the releases of one site; its live files stay.
    RemoveSite {
        domain: String,
        user: String,
        site: String,
    },
    /// Suggests build settings (answer: `(Source, Suggestion)`).
    Detect { spec: GitSpec },
    /// One deployment; exactly one descriptor: the write end of the progress pipe.
    Deploy { spec: GitSpec },
    /// Makes an existing release live again (rollback).
    Activate { spec: ActivateSpec },
}

fn legacy_key() -> String {
    git::LEGACY_KEY.into()
}

/// Most secret values a build may carry (they are a subset of its variables).
const MAX_SECRETS: usize = git::build::MAX_ENV_VARS;

fn check_key(key: &str) -> Result<(), Fault> {
    if git::valid_key_name(key) {
        Ok(())
    } else {
        Err(Fault::refused("deploy key name", key))
    }
}

/// Boundary check of a spec: the site/user pair, URL and branch against the helper's own
/// configuration, build settings and bounded secrets.
fn check_spec(ctx: &Ctx, spec: &GitSpec) -> Result<(), Fault> {
    account::site_user(&ctx.hosting, &spec.domain, &spec.sys_user)?;
    spec.validate(&ctx.hosting)
        .map_err(|e| Fault::refused("git request", &e.to_string()))?;
    let secrets = &spec.build.secrets;
    if secrets.len() > MAX_SECRETS || secrets.iter().any(|s| !git::build::valid_env_value(s)) {
        return Err(Fault::refused(
            "secret build variables",
            "(too many or too long)",
        ));
    }
    Ok(())
}

pub fn handle(ctx: &Ctx, req: Req, fds: Vec<OwnedFd>) -> Result<Done, Fault> {
    let cfg = &ctx.hosting;
    match req {
        Req::PublicKey { domain, user, key } => {
            no_fds(&fds)?;
            account::site_user(cfg, &domain, &user)?;
            check_key(&key)?;
            Done::value(&git::public_key(cfg, &domain, &user, &key)?)
        }
        Req::EnsureKey { domain, user, key } => {
            no_fds(&fds)?;
            account::site_user(cfg, &domain, &user)?;
            check_key(&key)?;
            Done::value(&git::ensure_key(cfg, &domain, &user, &key)?)
        }
        Req::RemoveKey { domain, user, key } => {
            no_fds(&fds)?;
            account::site_user(cfg, &domain, &user)?;
            check_key(&key)?;
            git::remove_key(cfg, &domain, &user, &key)?;
            Done::unit()
        }
        Req::RemoveSite { domain, user, site } => {
            no_fds(&fds)?;
            account::site_user(cfg, &domain, &user)?;
            if !crate::hosting::valid_domain(&site) {
                return Err(Fault::refused("site", &site));
            }
            git::remove_site(cfg, &domain, &user, &site)?;
            Done::unit()
        }
        Req::Activate { spec } => {
            no_fds(&fds)?;
            account::site_user(cfg, &spec.domain, &spec.sys_user)?;
            spec.validate()
                .map_err(|e| Fault::refused("git request", &e.to_string()))?;
            git::activate(cfg, &spec)?;
            Done::unit()
        }
        Req::Detect { spec } => {
            no_fds(&fds)?;
            check_spec(ctx, &spec)?;
            Done::value(&git::detect(cfg, &spec)?)
        }
        Req::Deploy { spec } => {
            let mut fds = want_fds(fds, 1)?;
            check_spec(ctx, &spec)?;
            let mut sink = Sink::new(File::from(fds.remove(0)));
            let report = git::deploy_with_progress(cfg, Some(&ctx.systemd), &spec, &mut |log| {
                sink.send(&log)
            });
            Done::value(&report)
        }
    }
}

/// Writes progress frames; gives up for good on a closed or stalled reader.
struct Sink {
    pipe: File,
    alive: bool,
}

/// How long a full pipe may stay full before the reader counts as gone.
const STALL: Duration = Duration::from_secs(5);

impl Sink {
    fn new(pipe: File) -> Self {
        // Non-blocking so that a reader that stopped reading can never hold the deployment.
        let fd = pipe.as_raw_fd();
        let alive = unsafe {
            let flags = libc::fcntl(fd, libc::F_GETFL);
            flags >= 0 && libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) >= 0
        };
        Self { pipe, alive }
    }

    fn send(&mut self, snapshot: &str) {
        if !self.alive {
            return;
        }
        let mut frame = Vec::with_capacity(snapshot.len() + 4);
        frame.extend_from_slice(&(snapshot.len() as u32).to_be_bytes());
        frame.extend_from_slice(snapshot.as_bytes());
        if self.write_all(&frame).is_err() {
            self.alive = false;
        }
    }

    fn write_all(&mut self, mut buf: &[u8]) -> io::Result<()> {
        while !buf.is_empty() {
            match self.pipe.write(buf) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(n) => buf = &buf[n..],
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => self.wait_writable()?,
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn wait_writable(&self) -> io::Result<()> {
        let mut p = libc::pollfd {
            fd: self.pipe.as_raw_fd(),
            events: libc::POLLOUT,
            revents: 0,
        };
        let rc = unsafe { libc::poll(&mut p, 1, STALL.as_millis() as libc::c_int) };
        match rc {
            0 => Err(io::ErrorKind::TimedOut.into()),
            n if n < 0 && io::Error::last_os_error().kind() != io::ErrorKind::Interrupted => {
                Err(io::Error::last_os_error())
            }
            _ => Ok(()),
        }
    }
}

/// Reads progress frames until the pipe closes; a truncated last frame is dropped.
fn read_frames(mut pipe: impl Read, mut on: impl FnMut(String)) {
    loop {
        let mut len = [0u8; 4];
        if pipe.read_exact(&mut len).is_err() {
            return;
        }
        let len = u32::from_be_bytes(len) as usize;
        // The log is bounded far below this; anything bigger is corruption.
        if len > 4 * 1024 * 1024 {
            return;
        }
        let mut body = vec![0u8; len];
        if pipe.read_exact(&mut body).is_err() {
            return;
        }
        on(String::from_utf8_lossy(&body).into_owned());
    }
}

impl Host {
    pub fn git_public_key(
        &self,
        domain: &str,
        user: &str,
        key: &str,
    ) -> Result<Option<String>, Fault> {
        self.call(Request::Git(Req::PublicKey {
            domain: domain.into(),
            user: user.into(),
            key: key.into(),
        }))
    }

    pub fn git_ensure_key(&self, domain: &str, user: &str, key: &str) -> Result<String, Fault> {
        self.call(Request::Git(Req::EnsureKey {
            domain: domain.into(),
            user: user.into(),
            key: key.into(),
        }))
    }

    pub fn git_remove_key(&self, domain: &str, user: &str, key: &str) -> Result<(), Fault> {
        self.call(Request::Git(Req::RemoveKey {
            domain: domain.into(),
            user: user.into(),
            key: key.into(),
        }))
    }

    pub fn git_remove_site(&self, domain: &str, user: &str, site: &str) -> Result<(), Fault> {
        self.call(Request::Git(Req::RemoveSite {
            domain: domain.into(),
            user: user.into(),
            site: site.into(),
        }))
    }

    pub fn git_activate(&self, spec: &ActivateSpec) -> Result<(), Fault> {
        self.call(Request::Git(Req::Activate { spec: spec.clone() }))
    }

    pub fn git_detect(&self, spec: &GitSpec) -> Result<(Source, Suggestion), Fault> {
        self.call(Request::Git(Req::Detect { spec: spec.clone() }))
    }

    /// Runs a deployment and returns its report; `progress` gets the (redacted) log so far
    /// while it runs. Blocking: call from `spawn_blocking`.
    pub fn git_deploy(
        &self,
        spec: &GitSpec,
        progress: impl FnMut(String) + Send,
    ) -> Result<Report, Fault> {
        let (reader, writer) = io::pipe().map_err(Fault::from)?;
        let reader = File::from(OwnedFd::from(reader));
        let writer = OwnedFd::from(writer);
        std::thread::scope(|scope| {
            let pump = scope.spawn(move || read_frames(reader, progress));
            let answer = self.call_with::<Report>(
                Request::Git(Req::Deploy { spec: spec.clone() }),
                &borrow(std::slice::from_ref(&writer)),
            );
            // Our write end must go, or the reader never sees the end.
            drop(writer);
            let _ = pump.join();
            answer.map(|a| a.value)
        })
    }
}

#[cfg(test)]
mod tests {
    use std::{path::Path, process::Command, sync::Arc};

    use super::*;
    use crate::{hosting::HostingConfig, hosting::git::BuildSpec, privsep::ops::dispatch};

    fn ctx(allow_file: bool) -> (tempfile::TempDir, Ctx) {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join("a.test/httpdocs")).expect("site");
        let mut hosting = HostingConfig::dev();
        hosting.vhosts_root = dir.path().to_path_buf();
        hosting.git_allow_file = allow_file;
        let c = Ctx {
            hosting,
            systemd: crate::hosting::systemd::SystemdConfig::from_env(),
            mail: crate::hosting::mail::MailConfig::from_env(),
        };
        (dir, c)
    }

    fn spec(url: &str, branch: &str) -> GitSpec {
        GitSpec {
            domain: "a.test".into(),
            sys_user: "m1".into(),
            site: "a.test".into(),
            docroot: "httpdocs".into(),
            key: git::LEGACY_KEY.into(),
            url: url.into(),
            branch: branch.into(),
            subdir: String::new(),
            build: BuildSpec::default(),
            release: 1,
            keep: 5,
            limits: None,
            shared_paths: Vec::new(),
        }
    }

    fn pipe_fd() -> (File, OwnedFd) {
        let (r, w) = io::pipe().expect("pipe");
        (File::from(OwnedFd::from(r)), OwnedFd::from(w))
    }

    fn refused(c: &Ctx, req: Req, fds: Vec<OwnedFd>) -> bool {
        match dispatch(c, Request::Git(req), fds) {
            Err(f) => {
                f.kind == crate::privsep::Kind::Refused || f.kind == crate::privsep::Kind::Invalid
            }
            Ok(_) => false,
        }
    }

    fn key_reqs(domain: &str, user: &str) -> Vec<Req> {
        let (d, u) = (domain.to_string(), user.to_string());
        vec![
            Req::PublicKey {
                domain: d.clone(),
                user: u.clone(),
                key: git::LEGACY_KEY.into(),
            },
            Req::EnsureKey {
                domain: d.clone(),
                user: u.clone(),
                key: "git-2".into(),
            },
            Req::RemoveKey {
                domain: d.clone(),
                user: u.clone(),
                key: "git-2".into(),
            },
            Req::RemoveSite {
                domain: d.clone(),
                user: u.clone(),
                site: "shop.a.test".into(),
            },
            Req::Activate {
                spec: ActivateSpec {
                    domain: d,
                    sys_user: u,
                    site: "a.test".into(),
                    docroot: "httpdocs".into(),
                    release: 1,
                    shared_paths: Vec::new(),
                },
            },
        ]
    }

    #[test]
    fn key_requests_refuse_bad_sites_and_users() {
        let (_d, c) = ctx(false);
        for (domain, user) in [
            ("a.test;id", "m1"),
            ("../etc", "m1"),
            ("a.test", "root"),
            ("a.test", "m1;id"),
            ("a.test", "m0"),
            ("a.test", ""),
        ] {
            for req in key_reqs(domain, user) {
                let shown = format!("{req:?}");
                assert!(refused(&c, req, vec![]), "{shown}");
            }
        }
    }

    #[test]
    fn key_and_site_names_are_checked() {
        let (_d, c) = ctx(false);
        let (d, u) = ("a.test".to_string(), "m1".to_string());
        for key in ["../x", "a/b", "", "X"] {
            let req = Req::EnsureKey {
                domain: d.clone(),
                user: u.clone(),
                key: key.into(),
            };
            assert!(refused(&c, req, vec![]), "key {key:?}");
        }
        for site in ["../etc", "a b", ""] {
            let req = Req::RemoveSite {
                domain: d.clone(),
                user: u.clone(),
                site: site.into(),
            };
            assert!(refused(&c, req, vec![]), "site {site:?}");
        }
        for docroot in ["../x", ".deploy", "/etc", "logs", "shared", "shared/site"] {
            let req = Req::Activate {
                spec: ActivateSpec {
                    domain: d.clone(),
                    sys_user: u.clone(),
                    site: "a.test".into(),
                    docroot: docroot.into(),
                    release: 1,
                    shared_paths: Vec::new(),
                },
            };
            assert!(refused(&c, req, vec![]), "docroot {docroot:?}");
        }
    }

    #[test]
    fn key_requests_take_no_descriptors() {
        let (_d, c) = ctx(false);
        for req in key_reqs("a.test", "m1") {
            let (_r, w) = pipe_fd();
            assert!(refused(&c, req, vec![w]));
        }
        let (_r, w) = pipe_fd();
        assert!(refused(
            &c,
            Req::Detect {
                spec: spec("https://x.test/a.git", "main")
            },
            vec![w]
        ));
    }

    fn bad_specs() -> Vec<(&'static str, GitSpec)> {
        let ok = "https://github.com/a/b.git";
        let mut v = vec![
            ("url ext", spec("ext::sh -c id", "main")),
            ("url option", spec("--upload-pack=x", "main")),
            ("url file", spec("file:///etc", "main")),
            ("url scheme", spec("http://x.test/a", "main")),
            ("branch dash", spec(ok, "-x")),
            ("branch dots", spec(ok, "a..b")),
            ("branch empty", spec(ok, "")),
        ];
        let mut s = spec(ok, "main");
        s.domain = "a.test;id".into();
        v.push(("domain", s));
        for user in ["root", "m1;id", "m0"] {
            let mut s = spec(ok, "main");
            s.sys_user = user.into();
            v.push(("user", s));
        }
        let mut s = spec(ok, "main");
        s.build.publish_dir = "../..".into();
        v.push(("publish dir", s));
        for key in ["GIT_SSH_COMMAND", "METRIAL_X", "HOME", "A B", "1A"] {
            let mut s = spec(ok, "main");
            s.build.env = vec![(key.into(), "v".into())];
            v.push(("env key", s));
        }
        let mut s = spec(ok, "main");
        s.build.env = vec![("A".into(), "a\0b".into())];
        v.push(("env value", s));
        let mut s = spec(ok, "main");
        s.build.env = (0..101).map(|i| (format!("K{i}"), "v".into())).collect();
        v.push(("too many vars", s));
        let mut s = spec(ok, "main");
        s.build.secrets = (0..101).map(|i| format!("secret{i}")).collect();
        v.push(("too many secrets", s));
        let mut s = spec(ok, "main");
        s.build.command = Some("a\nb".into());
        v.push(("command", s));
        for subdir in ["..", "../x", "/etc", "a/../b", "."] {
            let mut s = spec(ok, "main");
            s.subdir = subdir.into();
            v.push(("subdir", s));
        }
        for docroot in ["..", ".deploy/x", "/var/www", "repo"] {
            let mut s = spec(ok, "main");
            s.docroot = docroot.into();
            v.push(("docroot", s));
        }
        let mut s = spec(ok, "main");
        s.key = "../../root/.ssh/id".into();
        v.push(("key", s));
        let mut s = spec(ok, "main");
        s.site = "a.test/../b".into();
        v.push(("site", s));
        let mut s = spec(ok, "main");
        s.keep = 0;
        v.push(("keep", s));
        v
    }

    #[test]
    fn detect_and_deploy_refuse_bad_specs() {
        let (_d, c) = ctx(false);
        for (what, s) in bad_specs() {
            assert!(
                refused(&c, Req::Detect { spec: s.clone() }, vec![]),
                "detect {what}"
            );
            let (_r, w) = pipe_fd();
            assert!(
                refused(&c, Req::Deploy { spec: s }, vec![w]),
                "deploy {what}"
            );
        }
    }

    #[test]
    fn deploy_needs_exactly_one_descriptor() {
        let (_d, c) = ctx(true);
        let s = spec("https://github.com/a/b.git", "main");
        assert!(refused(&c, Req::Deploy { spec: s.clone() }, vec![]));
        let (_r1, w1) = pipe_fd();
        let (_r2, w2) = pipe_fd();
        assert!(refused(&c, Req::Deploy { spec: s }, vec![w1, w2]));
    }

    #[test]
    fn the_wire_form_rejects_unknown_fields() {
        let spec = r#""domain":"a.test","sys_user":"m1","site":"a.test","docroot":"httpdocs","key":"id_ed25519","url":"u","branch":"b","subdir":"","release":1,"keep":5,"build":{"publish_dir":".","env":[],"secrets":[],"command":null}"#;
        let json = format!(r#"{{"git":{{"detect":{{"spec":{{{spec},"allow_file":true}}}}}}}}"#);
        assert!(serde_json::from_str::<Request>(&json).is_err());
        let json = format!(r#"{{"git":{{"detect":{{"spec":{{{spec}}}}}}}}}"#);
        assert!(serde_json::from_str::<Request>(&json).is_ok());
        // Requests from before per-site keys still mean the first key.
        let old = r#"{"git":{"public_key":{"domain":"a.test","user":"m1"}}}"#;
        assert!(serde_json::from_str::<Request>(old).is_ok());
    }

    #[test]
    fn frames_round_trip_and_truncation_is_dropped() {
        let (r, w) = pipe_fd();
        let mut sink = Sink::new(File::from(w));
        sink.send("one");
        sink.send("tw\u{f6}");
        sink.pipe.write_all(&9u32.to_be_bytes()).expect("partial");
        sink.pipe.write_all(b"abc").expect("partial");
        drop(sink);
        let mut got = Vec::new();
        read_frames(r, |s| got.push(s));
        assert_eq!(got, ["one", "tw\u{f6}"]);
    }

    #[test]
    fn a_full_pipe_never_blocks_for_ever() {
        let (_r, w) = pipe_fd();
        let mut sink = Sink::new(File::from(w));
        let big = "x".repeat(200 * 1024);
        let started = std::time::Instant::now();
        sink.send(&big);
        assert!(!sink.alive);
        assert!(started.elapsed() < STALL * 3);
    }

    fn have(tool: &str) -> bool {
        Command::new(tool)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
    }

    fn sh(dir: &Path, args: &[&str]) {
        let out = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t.test"])
            .args(args)
            .current_dir(dir)
            .output()
            .expect("git");
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn deploys_and_detects_a_local_repository() {
        if !have("git") || !have("rsync") || !have("ssh-keygen") {
            eprintln!("skipped: git, rsync or ssh-keygen missing");
            return;
        }
        let (dir, c) = ctx(true);
        let origin = dir.path().join("origin");
        std::fs::create_dir_all(&origin).expect("origin");
        sh(&origin, &["init", "-q", "-b", "main"]);
        std::fs::write(origin.join("index.html"), "hello").expect("file");
        sh(&origin, &["add", "."]);
        sh(&origin, &["commit", "-q", "-m", "first"]);
        let url = format!("file://{}", origin.display());
        let host = Host::Local(Arc::new(c));

        let (source, suggestion) = host.git_detect(&spec(&url, "main")).expect("detect");
        assert_eq!(source, Source::Remote);
        assert_eq!(suggestion.framework, "static");

        let mut seen = Vec::new();
        let report = host
            .git_deploy(&spec(&url, "main"), |log| seen.push(log))
            .expect("deploy");
        assert!(report.success, "{}", report.log);
        assert_eq!(
            report.commit.as_ref().map(|c| c.subject.as_str()),
            Some("first")
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("a.test/httpdocs/index.html"))
                .ok()
                .as_deref(),
            Some("hello")
        );
        assert!(!seen.is_empty(), "progress arrives through the pipe");
        assert!(report.log.contains("Deployment succeeded"));

        let key = host
            .git_ensure_key("a.test", "m1", "id_ed25519")
            .expect("key");
        assert!(key.starts_with("ssh-ed25519"));
        assert_eq!(
            host.git_public_key("a.test", "m1", "id_ed25519")
                .expect("pub"),
            Some(key)
        );
        let (source, _) = host.git_detect(&spec(&url, "main")).expect("detect again");
        assert_eq!(source, Source::WorkingCopy);
        host.git_remove_site("a.test", "m1", "a.test")
            .expect("remove site");
        host.git_remove_key("a.test", "m1", "id_ed25519")
            .expect("remove key");
        assert_eq!(
            host.git_public_key("a.test", "m1", "id_ed25519")
                .expect("pub"),
            None
        );
        assert!(!dir.path().join("a.test/.deploy/a.test").exists());
        assert_eq!(
            std::fs::read_to_string(dir.path().join("a.test/httpdocs/index.html"))
                .ok()
                .as_deref(),
            Some("hello"),
            "live files stay"
        );
    }
}
