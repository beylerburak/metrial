//! Test helper: executable scripts that can be run right away.
//!
//! Writing a script from the test process leaves a writable descriptor in this process; a
//! concurrent `fork` in another test thread copies it into its child until that child execs,
//! and running the script meanwhile fails with ETXTBSY ("Text file busy"). A short-lived
//! `sh` writes the file instead, so no descriptor to it ever exists here.

use std::{path::Path, process::Command};

/// Writes `content` to `path` as an executable file and returns the path as a string.
pub fn write_executable(path: &Path, content: &str) -> String {
    let status = Command::new("sh")
        .arg("-c")
        .arg("printf '%s' \"$0\" > \"$1\" && chmod 755 \"$1\"")
        .arg(content)
        .arg(path)
        .status()
        .expect("sh runs");
    assert!(status.success(), "could not write {}", path.display());
    path.display().to_string()
}
