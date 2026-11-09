//! Test helper: a systemd-as-PID-1 container (`tests/docker/systemd/Dockerfile`) that the
//! cron and runtime integration tests drive through `docker exec <name> systemctl`.
//! Enabled by `METRIAL_TEST_SYSTEMD_IMAGE=mt-cronrt-systemd`; containers are `mt-cronrt-*`
//! (`METRIAL_TEST_SYSTEMD_PREFIX` changes the prefix, e.g. per agent).

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{Duration, Instant},
};

use super::systemd::SystemdConfig;

pub struct SdBox {
    pub name: String,
    pub root: PathBuf,
    pub cfg: SystemdConfig,
}

pub fn image() -> Option<String> {
    let img = std::env::var("METRIAL_TEST_SYSTEMD_IMAGE").ok();
    if img.is_none() {
        eprintln!("skipped: METRIAL_TEST_SYSTEMD_IMAGE not set");
    }
    img
}

impl SdBox {
    /// Starts the container and waits until systemd is up. Unit files written to
    /// `cfg.unit_dir` appear as `/etc/systemd/system` inside; `cfg.env_dir` is mounted at the
    /// same path on both sides because units reference it.
    pub fn start(tag: &str, image: &str) -> SdBox {
        let prefix =
            std::env::var("METRIAL_TEST_SYSTEMD_PREFIX").unwrap_or_else(|_| "mt-cronrt".into());
        let name = format!("{prefix}-{tag}");
        let root = PathBuf::from(format!("/tmp/{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (units, env) = (root.join("units"), root.join("env"));
        fs::create_dir_all(&units).unwrap();
        fs::create_dir_all(&env).unwrap();
        docker(&["rm", "-f", &name]);
        let out = docker(&[
            "run",
            "-d",
            "--name",
            &name,
            "--privileged",
            "--cgroupns=host",
            "-v",
            "/sys/fs/cgroup:/sys/fs/cgroup:rw",
            "--tmpfs",
            "/run",
            "--tmpfs",
            "/run/lock",
            "-v",
            &format!("{}:/etc/systemd/system", units.display()),
            "-v",
            &format!("{0}:{0}", env.display()),
            image,
        ]);
        assert!(out.status.success(), "{}", text(&out.stderr));
        let b = SdBox {
            cfg: SystemdConfig {
                unit_dir: units,
                env_dir: env,
                enabled: true,
                systemctl: format!("docker exec {name} systemctl"),
                journalctl: format!("docker exec {name} journalctl"),
            },
            name,
            root,
        };
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let state = b.out("systemctl is-system-running 2>&1 || true");
            if state == "running" || state == "degraded" {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "systemd did not come up: {state}"
            );
            std::thread::sleep(Duration::from_millis(500));
        }
        b
    }

    /// Runs a shell snippet as root inside the container.
    pub fn sh(&self, script: &str) -> Output {
        docker(&["exec", &self.name, "sh", "-c", script])
    }

    /// Runs a shell snippet inside the container and returns trimmed stdout.
    pub fn out(&self, script: &str) -> String {
        text(&self.sh(script).stdout).trim().to_string()
    }

    /// Creates a nologin user whose home is `home`.
    pub fn add_user(&self, user: &str, home: &Path) {
        let h = home.display();
        let o = self.sh(&format!(
            "mkdir -p {h} && useradd --system -M -d {h} -s /usr/sbin/nologin -U {user} && chown {user}:{user} {h}"
        ));
        assert!(o.status.success(), "{}", text(&o.stderr));
    }

    /// Polls `check` every 500 ms until it returns `Some`, or panics after `secs`.
    pub fn wait<T>(&self, what: &str, secs: u64, mut check: impl FnMut() -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(secs);
        loop {
            if let Some(v) = check() {
                return v;
            }
            if Instant::now() > deadline {
                let log = self.out("journalctl --no-pager -n 40 2>&1 | tail -40");
                panic!("timed out waiting for {what}\n{log}");
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }
}

impl Drop for SdBox {
    fn drop(&mut self) {
        docker(&["rm", "-f", "-v", &self.name]);
        let _ = fs::remove_dir_all(&self.root);
    }
}

pub fn docker(args: &[&str]) -> Output {
    Command::new("docker").args(args).output().unwrap()
}

pub fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}
