//! Runs one program as the subscription's system user with a clean environment, a deadline
//! and combined stdout/stderr captured into a bounded buffer. Never goes through a shell.

use std::{
    io::{self, Read},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use super::logbuf::{LOG_CAP, LogBuf};

/// Who and how programs run.
pub struct Sandbox<'a> {
    /// Run through `runuser -u <user> --` (system mode); otherwise as the panel's own user.
    pub as_user: Option<&'a str>,
    /// The only environment the program sees.
    pub env: Vec<(String, String)>,
}

pub struct Output {
    pub success: bool,
    /// Combined stdout and stderr (bounded), or why the program could not run.
    pub text: String,
}

impl Output {
    fn failed(text: String) -> Self {
        Self {
            success: false,
            text,
        }
    }
}

/// Builds the command line. As a user it is `runuser -u U -- env -i K=V... program args...`.
/// `runuser` itself starts with a cleared environment too (only `PATH`, to find it and `env`):
/// what it starts already runs as the user, who can read `/proc/<pid>/environ` of it, so the
/// root environment (database URL, ...) must not even reach `env`.
pub fn command(sandbox: &Sandbox, program: &str, args: &[&str]) -> Command {
    let envs = sandbox.env.iter().map(|(k, v)| format!("{k}={v}"));
    let mut cmd;
    match sandbox.as_user {
        Some(user) => {
            cmd = Command::new("runuser");
            cmd.env_clear()
                .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
                .args(["-u", user, "--", "env", "-i"])
                .args(envs);
            cmd.arg(program);
        }
        None => {
            cmd = Command::new(program);
            cmd.env_clear().envs(sandbox.env.iter().cloned());
        }
    }
    cmd.args(args);
    cmd
}

/// Runs `program` and waits at most `timeout`; on timeout the whole process group is killed.
pub fn run(sandbox: &Sandbox, program: &str, args: &[&str], timeout: Duration) -> Output {
    run_streaming(sandbox, program, args, timeout, None, &mut |_| {})
}

/// How long output may keep arriving after the program exited (background children that
/// still hold the pipe) before the rest of its process group is killed.
const DRAIN_GRACE: Duration = Duration::from_secs(5);

/// Like [`run`], but writes `stdin` to the program (then closes it) and hands every output
/// chunk to `sink` as it arrives, so a caller can show progress. While the program is quiet,
/// `sink` gets an empty chunk every few milliseconds (a clock tick for time-based flushing).
pub fn run_streaming(
    sandbox: &Sandbox,
    program: &str,
    args: &[&str],
    timeout: Duration,
    stdin: Option<Vec<u8>>,
    sink: &mut dyn FnMut(&[u8]),
) -> Output {
    let (mut reader, writer) = match io::pipe() {
        Ok(pipe) => pipe,
        Err(e) => return Output::failed(format!("cannot create pipe: {e}")),
    };
    let writer_err = match writer.try_clone() {
        Ok(w) => w,
        Err(e) => return Output::failed(format!("cannot create pipe: {e}")),
    };

    let mut cmd = command(sandbox, program, args);
    use std::os::unix::process::CommandExt;
    let input = if stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    };
    cmd.stdin(input)
        .stdout(writer)
        .stderr(writer_err)
        .process_group(0);
    let spawned = cmd.spawn();
    // The parent's copies of the write ends live inside `cmd`; drop them so the reader sees EOF.
    drop(cmd);
    let mut child = match spawned {
        Ok(child) => child,
        Err(e) => {
            let hint = if e.kind() == io::ErrorKind::NotFound {
                format!("{program} is not installed or not in PATH")
            } else {
                e.to_string()
            };
            return Output::failed(hint);
        }
    };
    if let (Some(bytes), Some(mut pipe)) = (stdin, child.stdin.take()) {
        thread::spawn(move || {
            use std::io::Write;
            let _ = pipe.write_all(&bytes);
        });
    }

    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    thread::spawn(move || {
        let mut chunk = [0u8; 8192];
        while let Ok(n) = reader.read(&mut chunk) {
            if n == 0 || tx.send(chunk[..n].to_vec()).is_err() {
                break;
            }
        }
    });

    let mut log = LogBuf::new(LOG_CAP);
    let mut take = |chunk: Vec<u8>, log: &mut LogBuf| {
        log.push(&chunk);
        sink(&chunk);
    };
    let deadline = Instant::now() + timeout;
    let mut timed_out = false;
    let status = loop {
        while let Ok(chunk) = rx.try_recv() {
            take(chunk, &mut log);
        }
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() >= deadline => {
                timed_out = true;
                kill_group(child.id());
                let _ = child.kill();
                break child.wait().ok();
            }
            Ok(None) => {
                take(Vec::new(), &mut log);
                thread::sleep(Duration::from_millis(25));
            }
            Err(_) => break None,
        }
    };
    // Read what is left; a leftover background process may not hold the pipe forever.
    let drain_until = Instant::now() + DRAIN_GRACE;
    loop {
        let left = drain_until.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(chunk) => take(chunk, &mut log),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                kill_group(child.id());
                while let Ok(chunk) = rx.recv_timeout(Duration::from_millis(200)) {
                    take(chunk, &mut log);
                }
                break;
            }
        }
    }
    let mut text = log.finish();
    if timed_out {
        let note = format!("\n{program} timed out after {}s\n", timeout.as_secs());
        sink(note.as_bytes());
        text.push_str(&note);
    }
    Output {
        success: !timed_out && status.is_some_and(|s| s.success()),
        text,
    }
}

/// SIGKILLs the child's process group (it was started with `process_group(0)`), so helpers
/// such as `ssh` do not keep the output pipe open.
fn kill_group(pid: u32) {
    let _ = Command::new("kill")
        .args(["-KILL", "--", &format!("-{pid}")])
        .stderr(Stdio::null())
        .status();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain() -> Sandbox<'static> {
        Sandbox {
            as_user: None,
            env: vec![
                ("PATH".into(), "/usr/bin:/bin".into()),
                ("FOO".into(), "bar".into()),
            ],
        }
    }

    #[test]
    fn captures_stdout_and_stderr_together() {
        let out = run(
            &plain(),
            "sh",
            &["-c", "echo out; echo err 1>&2; exit 3"],
            Duration::from_secs(5),
        );
        assert!(!out.success);
        assert!(
            out.text.contains("out") && out.text.contains("err"),
            "{}",
            out.text
        );
    }

    #[test]
    fn environment_is_exactly_what_was_given() {
        let out = run(&plain(), "env", &[], Duration::from_secs(5));
        assert!(out.success);
        assert!(out.text.contains("FOO=bar"));
        assert!(!out.text.contains("CARGO"), "{}", out.text);
    }

    #[test]
    fn deadline_kills_the_program() {
        let started = Instant::now();
        let out = run(&plain(), "sleep", &["30"], Duration::from_millis(200));
        assert!(!out.success);
        assert!(out.text.contains("timed out"));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn stdin_and_streamed_output() {
        let mut seen = Vec::new();
        let out = run_streaming(
            &plain(),
            "sh",
            &["-c", "read -r line; echo got:$line; echo second"],
            Duration::from_secs(5),
            Some(b"hello\n".to_vec()),
            &mut |chunk: &[u8]| seen.extend_from_slice(chunk),
        );
        assert!(out.success, "{}", out.text);
        assert_eq!(String::from_utf8_lossy(&seen), "got:hello\nsecond\n");
        assert_eq!(out.text, "got:hello\nsecond\n");
    }

    #[test]
    fn background_children_do_not_hold_the_run() {
        let started = Instant::now();
        let out = run(
            &plain(),
            "sh",
            &["-c", "sleep 60 & echo done"],
            Duration::from_secs(30),
        );
        assert!(out.success);
        assert!(out.text.contains("done"));
        assert!(started.elapsed() < Duration::from_secs(15));
    }

    #[test]
    fn missing_program_is_explained() {
        let out = run(
            &plain(),
            "definitely-not-installed-x",
            &[],
            Duration::from_secs(1),
        );
        assert!(!out.success);
        assert!(out.text.contains("not installed"));
    }

    #[test]
    fn runuser_command_line_clears_the_environment() {
        let sandbox = Sandbox {
            as_user: Some("m7"),
            env: vec![("HOME".into(), "/var/www/vhosts/a.test".into())],
        };
        let cmd = command(&sandbox, "git", &["status"]);
        let args: Vec<_> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(cmd.get_program(), "runuser");
        // Nothing of our own environment reaches `runuser` or the `env` it runs as the user.
        assert!(format!("{cmd:?}").starts_with("env -i "), "{cmd:?}");
        assert_eq!(cmd.get_envs().map(|(k, _)| k).collect::<Vec<_>>(), ["PATH"]);
        assert_eq!(
            args,
            [
                "-u",
                "m7",
                "--",
                "env",
                "-i",
                "HOME=/var/www/vhosts/a.test",
                "git",
                "status"
            ]
        );
    }
}
