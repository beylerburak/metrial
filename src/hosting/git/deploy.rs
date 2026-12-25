//! One deployment: fetch the branch into the site's working copy, optionally build it in the
//! site's subdirectory, copy the publish directory into a new release folder and switch the
//! docroot to it atomically. A failed fetch, build or copy never touches the live site.

use std::{
    path::Path,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

use super::{
    GitSpec, build, keys,
    logbuf::{LOG_CAP, LogBuf},
    paths::{Paths, SitePaths, remove_tree, sandbox},
    process::{Output, Sandbox, run, run_streaming},
    release, shared,
    unit::{self, BuildStats},
    workspace::{self, Workspace},
};
use crate::hosting::{HostingConfig, systemd::SystemdConfig};

/// Time the git and publish steps of a deployment may take together (the build has its own
/// limit on top, see [`build::timeout`]).
const DEPLOY_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// How often the log is handed to the progress callback while commands run.
const PROGRESS_EVERY: Duration = Duration::from_secs(1);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Commit {
    pub sha: String,
    pub subject: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub success: bool,
    pub commit: Option<Commit>,
    /// Everything the commands printed, bounded. Contains no keys or tokens; secret build
    /// variables are masked.
    pub log: String,
    /// Release folders that exist after the deployment (newest first); empty when it failed
    /// before releasing.
    #[serde(default)]
    pub kept: Vec<i64>,
    /// What the build's own unit used (builds that ran in a unit).
    #[serde(default)]
    pub build: Option<BuildStats>,
    /// The site's workspace packages at this commit (monorepos); `None` when the repository
    /// declares no workspace the site is a package of.
    #[serde(default)]
    pub workspace: Option<Workspace>,
}

/// Runs a deployment to the end and never fails as a function: problems are in the report.
/// Blocking; call from `spawn_blocking`.
pub fn deploy(cfg: &HostingConfig, spec: &GitSpec) -> Report {
    deploy_with_progress(cfg, None, spec, &mut |_| {})
}

/// Like [`deploy`]; `progress` gets the (masked) log so far about once a second. With `sd`
/// (systemd driven), a server and `spec.limits`, the build runs in its own capped unit.
pub fn deploy_with_progress(
    cfg: &HostingConfig,
    sd: Option<&SystemdConfig>,
    spec: &GitSpec,
    progress: &mut dyn FnMut(String),
) -> Report {
    let timeout = DEPLOY_TIMEOUT
        + if spec.build.command.is_some() {
            build::timeout()
        } else {
            Duration::ZERO
        };
    let sd = sd.filter(|sd| sd.enabled && cfg.system);
    deploy_within(cfg, sd, spec, timeout, progress)
}

fn deploy_within(
    cfg: &HostingConfig,
    sd: Option<&SystemdConfig>,
    spec: &GitSpec,
    timeout: Duration,
    progress: &mut dyn FnMut(String),
) -> Report {
    let mut log = Log {
        buf: LogBuf::new(LOG_CAP),
        secrets: &spec.build.secrets,
        progress,
        last: Instant::now(),
        dirty: false,
    };
    let mut stats = None;
    let mut ws = None;
    let (success, commit, kept) = match steps(cfg, sd, spec, timeout, &mut log, &mut stats, &mut ws)
    {
        Ok((commit, kept)) => {
            log.line("\nDeployment succeeded.");
            (true, commit, kept)
        }
        Err((message, commit)) => {
            log.line(&format!("\nDeployment failed: {message}"));
            (false, commit, Vec::new())
        }
    };
    let text = build::redact(&log.buf.finish(), &spec.build.secrets);
    Report {
        success,
        commit,
        log: text,
        kept,
        build: stats,
        workspace: ws,
    }
}

type Failure = (String, Option<Commit>);

/// The deployment log: bounded, reported to `progress` (throttled) with secrets masked.
struct Log<'a> {
    buf: LogBuf,
    secrets: &'a [String],
    progress: &'a mut dyn FnMut(String),
    last: Instant,
    /// Something was added since the last report.
    dirty: bool,
}

impl Log<'_> {
    /// Adds output; an empty chunk is just a clock tick for the throttled report.
    fn push(&mut self, bytes: &[u8]) {
        if !bytes.is_empty() {
            self.buf.push(bytes);
            self.dirty = true;
        }
        if self.dirty && self.last.elapsed() >= PROGRESS_EVERY {
            self.flush();
        }
    }

    fn line(&mut self, line: &str) {
        self.push(line.as_bytes());
        self.push(b"\n");
    }

    fn flush(&mut self) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        self.last = Instant::now();
        (self.progress)(build::redact(&self.buf.snapshot(), self.secrets));
    }
}

/// Command runner that shares the deadline and the log between all steps.
struct Runner<'a, 'l> {
    sandbox: Sandbox<'a>,
    deadline: Instant,
    log: &'a mut Log<'l>,
}

impl Runner<'_, '_> {
    /// Runs `program args`, logs the command line and streams its output into the log.
    /// `Err` carries the reason.
    fn step(&mut self, program: &str, args: &[&str]) -> Result<(), String> {
        self.log.line(&format!("$ {program} {}", args.join(" ")));
        let out = self.streamed(program, args, None, None)?;
        if out.success {
            Ok(())
        } else {
            let action = match args {
                ["-C", _, sub, ..] | [sub, ..] => *sub,
                [] => "",
            };
            Err(format!("`{program} {action}` failed"))
        }
    }

    /// Runs with output streamed into the log; `limit` caps the time below the deadline.
    fn streamed(
        &mut self,
        program: &str,
        args: &[&str],
        stdin: Option<Vec<u8>>,
        limit: Option<Duration>,
    ) -> Result<Output, String> {
        self.streamed_as(None, program, args, stdin, limit)
    }

    /// [`Self::streamed`] with another identity (`systemd-run` starts as root and switches).
    fn streamed_as(
        &mut self,
        sandbox: Option<&Sandbox>,
        program: &str,
        args: &[&str],
        stdin: Option<Vec<u8>>,
        limit: Option<Duration>,
    ) -> Result<Output, String> {
        let sandbox = sandbox.unwrap_or(&self.sandbox);
        let mut left = self.left()?;
        if let Some(limit) = limit {
            left = left.min(limit);
        }
        let log = &mut *self.log;
        let mut ends_with_newline = true;
        let out = run_streaming(sandbox, program, args, left, stdin, &mut |chunk| {
            if !chunk.is_empty() {
                ends_with_newline = chunk.ends_with(b"\n");
            }
            log.push(chunk);
        });
        if !ends_with_newline {
            log.push(b"\n");
        }
        if !out.success && out.text.contains("is not installed or not in PATH") {
            log.line(&out.text);
        }
        log.flush();
        Ok(out)
    }

    /// Runs a command whose output is wanted as a value, not as log.
    fn query(&mut self, program: &str, args: &[&str]) -> Option<String> {
        let left = self.left().ok()?;
        let out = run(&self.sandbox, program, args, left);
        out.success.then_some(out.text)
    }

    fn left(&self) -> Result<Duration, String> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            Err("overall deployment timeout reached".into())
        } else {
            Ok(left)
        }
    }
}

fn steps(
    cfg: &HostingConfig,
    sd: Option<&SystemdConfig>,
    spec: &GitSpec,
    timeout: Duration,
    log: &mut Log,
    stats: &mut Option<BuildStats>,
    ws: &mut Option<Workspace>,
) -> Result<(Option<Commit>, Vec<i64>), Failure> {
    let bare = |msg: String| (msg, None);
    spec.validate(cfg).map_err(|e| bare(e.to_string()))?;
    let paths = Paths::of(cfg, &spec.domain, &spec.key).map_err(|e| bare(e.to_string()))?;
    keys::ensure_key(cfg, &spec.domain, &spec.sys_user, &spec.key)
        .map_err(|e| bare(e.to_string()))?;
    let site = paths.site(&spec.site);
    let docroot = paths.base.join(&spec.docroot);

    let mut runner = Runner {
        sandbox: sandbox(cfg, &spec.sys_user, &paths),
        deadline: Instant::now() + timeout,
        log,
    };
    runner
        .query("rsync", &["--version"])
        .ok_or_else(|| bare("rsync is not installed on this server".into()))?;
    runner
        .query("git", &["--version"])
        .ok_or_else(|| bare("git is not installed on this server".into()))?;

    update_working_copy(&mut runner, spec, &site).map_err(bare)?;

    let repo = site.repo.to_string_lossy().into_owned();
    let commit = runner
        .query("git", &["-C", &repo, "log", "-1", "--format=%H%n%s"])
        .and_then(|text| parse_commit(&text));
    let fail = |e: String| (e, commit.clone());

    let workdir = site.workdir(&spec.subdir);
    if !spec.subdir.is_empty() && !release::is_dir(&runner.sandbox, &workdir) {
        return Err(fail(format!(
            "subdirectory `{}` does not exist on branch {}; the live site was not changed",
            spec.subdir, spec.branch
        )));
    }
    *ws = workspace::resolve_as_user(cfg, &paths.base, &spec.sys_user, &site.repo, &spec.subdir);
    if let Some(w) = ws.as_ref() {
        runner.log.line(&format!(
            "\nWorkspace: {} of {} package(s) are dependencies of {}{}{}",
            w.deps.len(),
            w.packages.len(),
            spec.subdir,
            if w.deps.is_empty() { "" } else { ": " },
            w.deps.join(", ")
        ));
    }
    prepare_release(&mut runner, cfg, sd, spec, &paths, &site, stats).map_err(fail)?;
    runner.log.line(&format!(
        "\n== Switch {} to release {}",
        spec.docroot, spec.release
    ));
    runner.log.flush();
    release::go_live(
        cfg,
        &runner.sandbox,
        &paths,
        &site,
        &docroot,
        spec.release,
        &spec.shared_paths,
    )
    .map_err(|e| {
        let _ = remove_tree(&runner.sandbox, &site.release(spec.release));
        fail(format!("{e}; the live site was not changed"))
    })?;
    let kept = release::prune(&runner.sandbox, &site, spec.keep, spec.release);
    runner.log.line(&format!(
        "Live. {} release(s) kept: {}",
        kept.len(),
        kept.iter()
            .map(i64::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    ));
    Ok((commit, kept))
}

fn prepare_release(
    r: &mut Runner,
    cfg: &HostingConfig,
    sd: Option<&SystemdConfig>,
    spec: &GitSpec,
    paths: &Paths,
    site: &SitePaths,
    stats: &mut Option<BuildStats>,
) -> Result<(), String> {
    let workdir = site.workdir(&spec.subdir);
    if spec.shared_paths.is_empty() {
        run_build(r, cfg, sd, spec, &workdir, stats)?;
        return make_release(r, spec, site, &workdir);
    }

    let files = shared::open(cfg, &paths.base, &spec.sys_user).map_err(|e| e.to_string())?;
    let relative = |p: &Path| p.strip_prefix(&paths.base).unwrap().to_path_buf();
    let target = site.release(spec.release);
    let release_dir = relative(&target);
    let result = if spec.build.command.is_some() {
        // Copy the whole workspace so monorepo builds keep their repository-relative paths.
        // The checkout stays available to git reset/clean and never contains shared links.
        let stage = site.state.join("build");
        remove_tree(&r.sandbox, &stage).map_err(|e| e.to_string())?;
        let result = (|| {
            r.log.line("\n== Prepare build workspace and shared paths");
            let from = format!("{}/", site.repo.display());
            let to = format!("{}/", stage.display());
            r.step("rsync", &["-rlt", "--safe-links", "--", &from, &to])?;
            let workdir = stage.join(&spec.subdir);
            let build_dir = relative(&workdir);
            let publish_dir = build_dir.join(&spec.build.publish_dir);
            let seeds = if spec.build.publish_dir == "." {
                vec![build_dir.as_path()]
            } else {
                vec![publish_dir.as_path(), build_dir.as_path()]
            };
            shared::install(&files, &build_dir, &site.shared, &spec.shared_paths, &seeds)?;
            run_build(r, cfg, sd, spec, &workdir, stats)?;
            make_release(r, spec, site, &workdir)?;
            shared::install(&files, &release_dir, &site.shared, &spec.shared_paths, &[])
        })();
        let cleanup = remove_tree(&r.sandbox, &stage).map_err(|e| e.to_string());
        result.and(cleanup)
    } else {
        make_release(r, spec, site, &workdir).and_then(|()| {
            shared::install(
                &files,
                &release_dir,
                &site.shared,
                &spec.shared_paths,
                &[&release_dir],
            )
        })
    };
    if result.is_err() {
        let _ = remove_tree(&r.sandbox, &target);
    }
    result
}

/// Clone on first use, otherwise point `origin` at the current URL, fetch and hard-reset.
fn update_working_copy(r: &mut Runner, spec: &GitSpec, site: &SitePaths) -> Result<(), String> {
    let repo = site.repo.to_string_lossy().into_owned();
    let branch = &spec.branch;
    if site.repo.join(".git").is_dir() {
        let refspec = format!("+refs/heads/{branch}:refs/remotes/origin/{branch}");
        let remote_ref = format!("refs/remotes/origin/{branch}");
        r.step(
            "git",
            &["-C", &repo, "remote", "set-url", "origin", &spec.url],
        )?;
        r.step(
            "git",
            &["-C", &repo, "fetch", "--prune", "origin", &refspec],
        )?;
        r.step("git", &["-C", &repo, "reset", "--hard", &remote_ref])?;
        // Build output of earlier deployments must not leak into this one's release.
        r.step(
            "git",
            &["-C", &repo, "clean", "-ffdq", "-e", "node_modules"],
        )
    } else {
        // A leftover folder without a repository would make `git clone` refuse.
        let _ = remove_tree(&r.sandbox, &site.repo);
        let cloned = r.step(
            "git",
            &[
                "clone",
                "--branch",
                branch,
                "--single-branch",
                "--",
                &spec.url,
                &repo,
            ],
        );
        if cloned.is_err() {
            let _ = remove_tree(&r.sandbox, &site.repo);
        }
        cloned
    }
}

/// Runs the build command (if any) in the site's folder of the working copy as the site user,
/// on a server in its own capped unit ([`unit`]). The environment goes in on stdin (see
/// [`build::SCRIPT`]); only the command itself is logged.
fn run_build(
    r: &mut Runner,
    cfg: &HostingConfig,
    sd: Option<&SystemdConfig>,
    spec: &GitSpec,
    workdir: &std::path::Path,
    stats: &mut Option<BuildStats>,
) -> Result<(), String> {
    let Some(command) = &spec.build.command else {
        return Ok(());
    };
    let limit = build::timeout();
    let capped = sd.zip(spec.limits.as_ref());
    r.log.line(&format!(
        "\n== Build (as {}, in {}, {} variable(s), limit {}s{})\n$ {command}",
        spec.sys_user,
        if spec.subdir.is_empty() {
            "/"
        } else {
            &spec.subdir
        },
        spec.build.env.len(),
        limit.as_secs(),
        match capped {
            Some((_, l)) => format!(
                ", memory {} MB, unit {}",
                l.memory_mb,
                unit::unit_name(&spec.site, spec.release)
            ),
            None => String::new(),
        }
    ));
    let mut env = match unit::ensure_cache(cfg, &spec.sys_user) {
        Ok(dir) => unit::cache_env(&dir),
        Err(e) => {
            r.log.line(&format!(
                "(no shared package cache: {e}; building without it)"
            ));
            Vec::new()
        }
    };
    env.extend(spec.build.env.iter().cloned());
    let dir = workdir.to_string_lossy().into_owned();
    let stdin = build::env_script(&env).into_bytes();
    let started = Instant::now();
    let shell = ["-c", build::SCRIPT, "metrial-build", &dir, command];
    let out = match capped {
        None => r.streamed("/bin/sh", &shell, Some(stdin), Some(limit))?,
        Some((sd, limits)) => {
            let name = unit::unit_name(&spec.site, spec.release);
            let mut args = unit::run_args(&spec.sys_user, &name, limits, limit);
            args.extend(["env".to_string(), "-i".to_string()]);
            args.extend(r.sandbox.env.iter().map(|(k, v)| format!("{k}={v}")));
            args.push("/bin/sh".into());
            args.extend(shell.iter().map(|a| a.to_string()));
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let root = Sandbox {
                as_user: None,
                env: vec![(
                    "PATH".into(),
                    "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin".into(),
                )],
            };
            let watcher =
                unit::Watcher::start(unit::cgroup_dir(&unit::unit_cgroup(&spec.sys_user, &name)));
            let out = r.streamed_as(Some(&root), "systemd-run", &args, Some(stdin), Some(limit));
            let (peak, kills) = watcher.finish();
            let (result, shown) = unit::collect(sd, &name);
            let s = BuildStats {
                unit: name,
                peak_mb: unit::to_mb(peak.max(shown.unwrap_or(0))),
                cap_mb: limits.memory_mb,
                oom: kills > 0 || result.as_deref() == Some("oom-kill"),
            };
            r.log.line(&format!(
                "Build memory: peak {} MB of {} MB.",
                s.peak_mb, s.cap_mb
            ));
            let oom = s.oom;
            let message = s.oom_message();
            *stats = Some(s);
            let out = out?;
            if oom {
                return Err(format!("{message}; the live site was not changed"));
            }
            out
        }
    };
    if out.success {
        r.log.line(&format!(
            "Build finished in {}s.",
            started.elapsed().as_secs()
        ));
        Ok(())
    } else {
        Err("the build failed; the live site was not changed".into())
    }
}

/// Copies the publish directory into the new release folder: never `.git`; files end up
/// 644/755 (exec bit kept) so nginx reads them through the "other" bits (the home is `750`).
/// Unchanged files are hard links into the newest earlier release (`--link-dest`), so keeping
/// releases costs little disk. `--checksum` because size+mtime can match for a changed file
/// when two deployments land within the same second. Symlinks that point outside the tree are
/// skipped.
fn make_release(
    r: &mut Runner,
    spec: &GitSpec,
    site: &SitePaths,
    workdir: &std::path::Path,
) -> Result<(), String> {
    let source = match spec.build.publish_dir.as_str() {
        "." => workdir.to_path_buf(),
        dir => workdir.join(dir),
    };
    if spec.build.publish_dir != "." {
        // Checked as the site user: the folder is theirs and may be a symlink.
        if !release::is_dir(&r.sandbox, &source) {
            return Err(format!(
                "publish directory `{}` does not exist; the live site was not changed",
                spec.build.publish_dir
            ));
        }
    }
    let previous = release::list(&r.sandbox, site)
        .into_iter()
        .find(|id| *id != spec.release);
    let target = site.release(spec.release);
    let _ = remove_tree(&r.sandbox, &target);
    let releases = site.releases.to_string_lossy().into_owned();
    r.step("mkdir", &["-p", "--", &releases])?;
    r.log.line(&format!(
        "\n== Release {} from {}",
        spec.release,
        match (spec.subdir.as_str(), spec.build.publish_dir.as_str()) {
            ("", dir) => format!("{dir}/"),
            (sub, ".") => format!("{sub}/"),
            (sub, dir) => format!("{sub}/{dir}/"),
        }
    ));
    let from = format!("{}/", source.display());
    let to = format!("{}/", target.display());
    let link = previous.map(|id| format!("--link-dest={}", site.release(id).display()));
    let mut args = vec![
        "-rlt",
        "--checksum",
        "--safe-links",
        "--delete",
        "--exclude=.git",
        "--chmod=D755,Fu+rw,Fgo+r,Fgo-w",
    ];
    if let Some(link) = &link {
        args.push(link);
    }
    // Build-enabled deploys already seeded these paths before the build. Even if the
    // build materialized them as regular output, the release gets links instead of copies.
    let shared_filters: Vec<_> = spec
        .shared_paths
        .iter()
        .filter(|_| spec.build.command.is_some())
        .map(|path| format!("--exclude=/{path}"))
        .collect();
    args.extend(shared_filters.iter().map(String::as_str));
    args.extend([from.as_str(), to.as_str()]);
    let copied = r.step("rsync", &args);
    if copied.is_err() {
        let _ = remove_tree(&r.sandbox, &target);
    }
    copied
}

/// `<sha>\n<subject>` as printed by `git log -1 --format=%H%n%s`.
fn parse_commit(text: &str) -> Option<Commit> {
    let mut lines = text.lines();
    let sha = lines.next()?.trim();
    let valid = (40..=64).contains(&sha.len()) && sha.bytes().all(|b| b.is_ascii_hexdigit());
    valid.then(|| Commit {
        sha: sha.to_string(),
        subject: lines
            .next()
            .unwrap_or("")
            .trim()
            .chars()
            .take(500)
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    use crate::hosting::git::BuildSpec;

    #[test]
    fn parses_git_log_output() {
        let sha = "a".repeat(40);
        let c = parse_commit(&format!("{sha}\nFix the footer\n")).unwrap();
        assert_eq!(c.sha, sha);
        assert_eq!(c.subject, "Fix the footer");
        assert!(parse_commit("").is_none());
        assert!(parse_commit("not-a-sha\nx").is_none());
        let c = parse_commit(&format!("{sha}\n")).unwrap();
        assert_eq!(c.subject, "");
    }

    fn sh(dir: &std::path::Path, args: &[&str]) {
        let ok = std::process::Command::new(args[0])
            .args(&args[1..])
            .current_dir(dir)
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@t")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@t")
            .status()
            .unwrap()
            .success();
        assert!(ok, "{args:?}");
    }

    fn tools_missing() -> bool {
        ["git", "rsync", "ssh-keygen"].iter().any(|t| {
            std::process::Command::new(t)
                .arg("--version")
                .output()
                .is_err()
        })
    }

    /// A bare origin plus a working clone `work` under a fresh temp dir with a site folder.
    fn fixture(name: &str) -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
        let tmp = std::env::temp_dir().join(format!("metrial-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let root = tmp.join("vhosts");
        fs::create_dir_all(root.join("a.test/httpdocs")).unwrap();
        fs::write(root.join("a.test/httpdocs/old.txt"), "placeholder").unwrap();
        let origin = tmp.join("origin.git");
        fs::create_dir_all(&origin).unwrap();
        sh(&origin, &["git", "init", "--bare", "-b", "main", "."]);
        sh(&tmp, &["git", "clone", origin.to_str().unwrap(), "work"]);
        (tmp.clone(), root, tmp.join("work"))
    }

    /// Every call is a new release (deployment id).
    fn spec_for(tmp: &std::path::Path, branch: &str, build: BuildSpec) -> GitSpec {
        static NEXT: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(1);
        GitSpec {
            domain: "a.test".into(),
            sys_user: "m1".into(),
            site: "a.test".into(),
            docroot: "httpdocs".into(),
            key: crate::hosting::git::LEGACY_KEY.into(),
            url: format!("file://{}", tmp.join("origin.git").display()),
            branch: branch.into(),
            subdir: String::new(),
            build,
            release: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            keep: 2,
            limits: None,
            shared_paths: Vec::new(),
        }
    }

    #[test]
    fn shared_paths_survive_publishing_builds_and_rollback() {
        if tools_missing() {
            eprintln!("skipped: git, rsync and ssh-keygen are required");
            return;
        }
        let (tmp, root, work) = fixture("deploy-shared");
        let from = work.join("apps/shop");
        fs::create_dir_all(from.join("dist/data")).unwrap();
        fs::write(from.join("dist/data/app.json"), "seed").unwrap();
        fs::write(from.join("dist/index.html"), "first").unwrap();
        sh(&work, &["git", "add", "."]);
        sh(&work, &["git", "commit", "-m", "first"]);
        sh(&work, &["git", "push", "origin", "HEAD:main"]);

        let cfg = HostingConfig {
            vhosts_root: root.clone(),
            ..HostingConfig::dev()
        };
        let base = root.join("a.test");
        let live = base.join("sites/shop");
        let paths = vec!["data/app.json".into(), "uploads".into()];
        let spec = |command| GitSpec {
            site: "shop.a.test".into(),
            subdir: "apps/shop".into(),
            docroot: "sites/shop".into(),
            shared_paths: paths.clone(),
            ..spec_for(
                &tmp,
                "main",
                BuildSpec {
                    command,
                    publish_dir: "dist".into(),
                    ..BuildSpec::default()
                },
            )
        };
        let first = spec(None);
        let report = deploy(&cfg, &first);
        assert!(report.success, "{}", report.log);
        let first_release = base.join(format!(".deploy/shop.a.test/releases/{}", first.release));
        assert_eq!(
            fs::read_to_string(first_release.join("data/app.json")).unwrap(),
            "seed"
        );
        assert_eq!(
            fs::read_to_string(live.join("data/app.json")).unwrap(),
            "seed"
        );
        fs::write(live.join("data/app.json"), "live edit").unwrap();
        fs::write(live.join("uploads/photo"), "runtime upload").unwrap();

        fs::write(from.join("dist/data/app.json"), "changed repository seed").unwrap();
        sh(&work, &["git", "commit", "-am", "second"]);
        sh(&work, &["git", "push", "origin", "HEAD:main"]);
        let second = spec(Some(
            "test -L data/app.json && test -L uploads && cat data/app.json uploads/photo > dist/index.html"
                .into(),
        ));
        let report = deploy(&cfg, &second);
        assert!(report.success, "{}", report.log);
        assert_eq!(
            fs::read_to_string(live.join("index.html")).unwrap(),
            "live editruntime upload"
        );
        assert_eq!(
            fs::read_to_string(live.join("data/app.json")).unwrap(),
            "live edit"
        );
        assert_eq!(
            fs::read_to_string(base.join("shared/shop.a.test/uploads/photo")).unwrap(),
            "runtime upload"
        );
        assert!(!base.join(".deploy/shop.a.test/build").exists());

        let cleared = GitSpec {
            shared_paths: Vec::new(),
            ..spec(None)
        };
        let report = deploy(&cfg, &cleared);
        assert!(report.success, "{}", report.log);
        assert!(!live.join("uploads").exists());
        super::super::activate(
            &cfg,
            &crate::hosting::git::ActivateSpec {
                domain: second.domain,
                sys_user: second.sys_user,
                site: second.site,
                docroot: second.docroot,
                release: second.release,
                shared_paths: second.shared_paths,
            },
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(live.join("uploads/photo")).unwrap(),
            "runtime upload"
        );
        assert_eq!(
            fs::read_to_string(live.join("data/app.json")).unwrap(),
            "live edit"
        );
        fs::remove_dir_all(tmp).unwrap();
    }

    #[test]
    fn shared_paths_are_isolated_per_site_within_a_subscription() {
        if tools_missing() {
            eprintln!("skipped: git, rsync and ssh-keygen are required");
            return;
        }
        let (tmp, root, work) = fixture("deploy-shared-isolation");
        fs::create_dir(work.join("data")).unwrap();
        fs::write(work.join("data/value"), "seed").unwrap();
        sh(&work, &["git", "add", "."]);
        sh(&work, &["git", "commit", "-m", "Seed"]);
        sh(&work, &["git", "push", "origin", "HEAD:main"]);

        let base = root.join("a.test");
        let cfg = HostingConfig {
            vhosts_root: root,
            ..HostingConfig::dev()
        };
        for (site, docroot) in [("a.test", "httpdocs"), ("shop.a.test", "shop")] {
            let spec = GitSpec {
                site: site.into(),
                docroot: docroot.into(),
                shared_paths: vec!["data".into()],
                ..spec_for(&tmp, "main", BuildSpec::default())
            };
            let report = deploy(&cfg, &spec);
            assert!(report.success, "{}", report.log);
            let live = base.join(docroot).join("data");
            assert_eq!(
                fs::read_link(&live).unwrap(),
                Path::new(&format!("../shared/{site}/data"))
            );
            assert_eq!(fs::read_to_string(live.join("value")).unwrap(), "seed");
            fs::write(live.join("value"), site).unwrap();
        }
        for site in ["a.test", "shop.a.test"] {
            assert_eq!(
                fs::read_to_string(base.join("shared").join(site).join("data/value")).unwrap(),
                site
            );
        }
        fs::remove_dir_all(tmp).unwrap();
    }

    /// Deploys a local repository in dev mode: first publish, update with a deleted file,
    /// and a failing deploy that must leave the published files alone.
    #[test]
    fn deploys_a_local_repository_and_keeps_content_on_failure() {
        if tools_missing() {
            eprintln!("skipped: git, rsync and ssh-keygen are required");
            return;
        }
        let (tmp, root, work) = fixture("deploy");
        fs::write(work.join("index.html"), "one").unwrap();
        fs::write(work.join("gone.html"), "bye").unwrap();
        sh(&work, &["git", "add", "."]);
        sh(&work, &["git", "commit", "-m", "First"]);
        sh(&work, &["git", "push", "origin", "HEAD:main"]);

        let cfg = HostingConfig {
            vhosts_root: root.clone(),
            ..HostingConfig::dev()
        };
        let spec = |branch: &str| spec_for(&tmp, branch, BuildSpec::default());
        let docs = root.join("a.test/httpdocs");

        let first = deploy(&cfg, &spec("main"));
        assert!(first.success, "{}", first.log);
        assert_eq!(first.commit.as_ref().unwrap().subject, "First");
        assert_eq!(fs::read_to_string(docs.join("index.html")).unwrap(), "one");
        assert!(!docs.join("old.txt").exists(), "rsync --delete");
        assert!(!docs.join(".git").exists());

        fs::write(work.join("index.html"), "two").unwrap();
        sh(&work, &["git", "rm", "-q", "gone.html"]);
        sh(&work, &["git", "commit", "-qam", "Second"]);
        sh(&work, &["git", "push", "-q", "origin", "HEAD:main"]);
        let second = deploy(&cfg, &spec("main"));
        assert!(second.success, "{}", second.log);
        assert_eq!(second.commit.as_ref().unwrap().subject, "Second");
        assert_eq!(fs::read_to_string(docs.join("index.html")).unwrap(), "two");
        assert!(!docs.join("gone.html").exists());

        let failed = deploy(&cfg, &spec("missing"));
        assert!(!failed.success);
        assert!(failed.log.contains("Deployment failed"), "{}", failed.log);
        assert_eq!(fs::read_to_string(docs.join("index.html")).unwrap(), "two");

        let _ = fs::remove_dir_all(&tmp);
    }

    /// A build writes `dist/` from the environment; only `dist/` is published, secrets are
    /// masked in the log and the progress reports, and a failing build keeps the live site.
    #[test]
    fn builds_publishes_the_publish_dir_and_keeps_the_site_on_failure() {
        if tools_missing() {
            eprintln!("skipped: git, rsync and ssh-keygen are required");
            return;
        }
        let (tmp, root, work) = fixture("build");
        fs::write(work.join("src.txt"), "source").unwrap();
        sh(&work, &["git", "add", "."]);
        sh(&work, &["git", "commit", "-m", "Init"]);
        sh(&work, &["git", "push", "origin", "HEAD:main"]);
        let cfg = HostingConfig {
            vhosts_root: root.clone(),
            ..HostingConfig::dev()
        };
        let docs = root.join("a.test/httpdocs");
        let build = |command: &str| BuildSpec {
            command: Some(command.into()),
            publish_dir: "dist".into(),
            env: vec![
                ("GREETING".into(), "hello".into()),
                ("API_TOKEN".into(), "tok-s3cret-value".into()),
            ],
            secrets: vec!["tok-s3cret-value".into()],
        };

        let mut reports = Vec::new();
        let ok = deploy_with_progress(
            &cfg,
            None,
            &spec_for(
                &tmp,
                "main",
                build(
                    "mkdir -p dist && printf '%s' \"$GREETING\" > dist/index.html && \
                     echo token=$API_TOKEN ci=$CI && test ! -t 0",
                ),
            ),
            &mut |log| reports.push(log),
        );
        assert!(ok.success, "{}", ok.log);
        assert_eq!(
            fs::read_to_string(docs.join("index.html")).unwrap(),
            "hello"
        );
        assert!(!docs.join("src.txt").exists(), "only dist/ is published");
        assert!(ok.log.contains("token=•••••• ci=1"), "{}", ok.log);
        assert!(!ok.log.contains("tok-s3cret-value"));
        assert!(!reports.is_empty());
        assert!(reports.iter().all(|r| !r.contains("tok-s3cret-value")));

        let failed = deploy(
            &cfg,
            &spec_for(
                &tmp,
                "main",
                build("mkdir -p dist && echo broken > dist/index.html && exit 3"),
            ),
        );
        assert!(!failed.success);
        assert!(failed.log.contains("the build failed"), "{}", failed.log);
        assert_eq!(
            fs::read_to_string(docs.join("index.html")).unwrap(),
            "hello"
        );

        let missing = deploy(
            &cfg,
            &spec_for(
                &tmp,
                "main",
                BuildSpec {
                    publish_dir: "nope".into(),
                    ..build("true")
                },
            ),
        );
        assert!(!missing.success);
        assert!(
            missing.log.contains("publish directory `nope`"),
            "{}",
            missing.log
        );
        assert_eq!(
            fs::read_to_string(docs.join("index.html")).unwrap(),
            "hello"
        );

        let _ = fs::remove_dir_all(&tmp);
    }

    /// A monorepo site deploys only its subdirectory into releases; old releases are pruned
    /// down to `keep` and an earlier one can be made live again.
    #[test]
    fn monorepo_subdir_releases_and_rollback() {
        if tools_missing() {
            eprintln!("skipped: git, rsync and ssh-keygen are required");
            return;
        }
        let (tmp, root, work) = fixture("mono");
        fs::create_dir_all(work.join("sites/one")).unwrap();
        fs::create_dir_all(work.join("sites/two")).unwrap();
        fs::write(work.join("sites/one/index.html"), "one v1").unwrap();
        fs::write(work.join("sites/two/index.html"), "two v1").unwrap();
        sh(&work, &["git", "add", "."]);
        sh(&work, &["git", "commit", "-m", "v1"]);
        sh(&work, &["git", "push", "origin", "HEAD:main"]);
        let cfg = HostingConfig {
            vhosts_root: root.clone(),
            ..HostingConfig::dev()
        };
        let spec = || GitSpec {
            subdir: "sites/one".into(),
            ..spec_for(&tmp, "main", BuildSpec::default())
        };
        let docs = root.join("a.test/httpdocs");
        let live = || fs::read_to_string(docs.join("index.html")).unwrap();

        let first = spec();
        let r1 = deploy(&cfg, &first);
        assert!(r1.success, "{}", r1.log);
        assert_eq!(live(), "one v1");
        assert!(
            !docs.join("sites").exists(),
            "only the subdirectory is released"
        );
        assert_eq!(r1.kept, vec![first.release]);

        for v in ["v2", "v3"] {
            fs::write(work.join("sites/one/index.html"), format!("one {v}")).unwrap();
            sh(&work, &["git", "commit", "-qam", v]);
            sh(&work, &["git", "push", "-q", "origin", "HEAD:main"]);
            let r = deploy(&cfg, &spec());
            assert!(r.success, "{}", r.log);
        }
        assert_eq!(live(), "one v3");
        let releases = root.join("a.test/.deploy/a.test/releases");
        let mut on_disk: Vec<String> = fs::read_dir(&releases)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        on_disk.sort();
        assert_eq!(on_disk.len(), 2, "keep = 2: {on_disk:?}");
        assert!(!on_disk.contains(&first.release.to_string()));

        let previous: i64 = on_disk
            .iter()
            .map(|n| n.parse::<i64>().unwrap())
            .min()
            .unwrap();
        crate::hosting::git::activate(
            &cfg,
            &crate::hosting::git::ActivateSpec {
                domain: "a.test".into(),
                sys_user: "m1".into(),
                site: "a.test".into(),
                docroot: "httpdocs".into(),
                release: previous,
                shared_paths: Vec::new(),
            },
        )
        .unwrap();
        assert_eq!(live(), "one v2");

        let missing = deploy(
            &cfg,
            &GitSpec {
                subdir: "sites/nope".into(),
                ..spec()
            },
        );
        assert!(!missing.success);
        assert!(
            missing.log.contains("subdirectory `sites/nope`"),
            "{}",
            missing.log
        );
        assert_eq!(live(), "one v2");

        let _ = fs::remove_dir_all(&tmp);
    }
}
