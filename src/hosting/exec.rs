use std::{io, process::Command};

/// Runs a program with explicit arguments (never through a shell). Fails with the
/// program's stderr when it exits non-zero.
pub fn run(program: &str, args: &[&str]) -> io::Result<()> {
    let out = Command::new(program).args(args).output()?;
    if out.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "{program} {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        )))
    }
}

/// Like [`run`], but only reports whether the program exited successfully.
pub fn succeeds(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .output()
        .is_ok_and(|o| o.status.success())
}

/// Runs a command line given as one string, split on whitespace (no quoting, no shell).
pub fn run_line(line: &str) -> io::Result<()> {
    let mut parts = line.split_whitespace();
    let program = parts
        .next()
        .ok_or_else(|| io::Error::other("empty command"))?;
    let args: Vec<&str> = parts.collect();
    run(program, &args)
}
