//! The optional build step of a deployment: a shell command run as the site user inside the
//! working copy, its environment, and the folder that is published afterwards.
//!
//! The environment never appears on a command line (other local users could read it from
//! `/proc/<pid>/cmdline`): it is written to the build shell's stdin as `export K='v'` lines and
//! evaluated before the command runs. Secret values are masked in the deployment log.

use std::{io, time::Duration};

use serde::{Deserialize, Serialize};

use super::super::validate::invalid;

/// Most variables a build may get.
pub const MAX_ENV_VARS: usize = 100;
/// Longest value of one variable.
pub const MAX_ENV_VALUE: usize = 8 * 1024;
/// Longest build command.
pub const MAX_COMMAND: usize = 2000;
/// Longest publish directory.
pub const MAX_PUBLISH_DIR: usize = 200;
/// Default and bounds of `METRIAL_BUILD_TIMEOUT` (seconds).
const DEFAULT_TIMEOUT_SECS: u64 = 15 * 60;
const TIMEOUT_RANGE: std::ops::RangeInclusive<u64> = 10..=4 * 60 * 60;
/// Secret values shorter than this are not masked (they would garble the whole log).
const MIN_MASKED_LEN: usize = 4;
pub const MASK: &str = "••••••";

/// Set by the panel for every command; a build cannot override them.
const RESERVED: [&str; 6] = ["HOME", "USER", "LOGNAME", "SHELL", "PWD", "IFS"];

/// What to build and publish. The default (no command, publish `.`) is the plain deployment.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildSpec {
    pub command: Option<String>,
    /// Relative to the working copy; `.` is the whole repository.
    pub publish_dir: String,
    /// `(key, value)` in order; secret ones are also in `secrets`.
    pub env: Vec<(String, String)>,
    /// Values to mask in the log.
    pub secrets: Vec<String>,
}

impl Default for BuildSpec {
    fn default() -> Self {
        Self {
            command: None,
            publish_dir: ".".into(),
            env: Vec::new(),
            secrets: Vec::new(),
        }
    }
}

impl BuildSpec {
    pub fn validate(&self) -> io::Result<()> {
        if let Some(cmd) = &self.command
            && !valid_command(cmd)
        {
            return Err(invalid("build command", "(hidden)"));
        }
        if !valid_publish_dir(&self.publish_dir) {
            return Err(invalid("publish directory", &self.publish_dir));
        }
        if self.env.len() > MAX_ENV_VARS {
            return Err(io::Error::other("too many build variables"));
        }
        for (key, value) in &self.env {
            if !valid_env_key(key) {
                return Err(invalid("variable name", key));
            }
            if !valid_env_value(value) {
                return Err(invalid("value of", key));
            }
        }
        Ok(())
    }
}

/// One line of printable text, at most [`MAX_COMMAND`] bytes, not blank.
pub fn valid_command(cmd: &str) -> bool {
    !cmd.trim().is_empty() && cmd.len() <= MAX_COMMAND && !cmd.chars().any(char::is_control)
}

/// `.` or a relative path of `[A-Za-z0-9._-]` components without `..`, `.git` or empty parts.
pub fn valid_publish_dir(dir: &str) -> bool {
    if dir == "." {
        return true;
    }
    dir.len() <= MAX_PUBLISH_DIR
        && dir.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && part != ".git"
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        })
}

/// Normalizes what a user typed: trims, drops `./` and trailing `/`; empty means `.`.
pub fn normalize_publish_dir(dir: &str) -> String {
    let mut d = dir.trim();
    while let Some(rest) = d.strip_prefix("./") {
        d = rest;
    }
    let d = d.trim_end_matches('/');
    if d.is_empty() { ".".into() } else { d.into() }
}

/// A shell variable name that is not reserved by the panel (`HOME`, `GIT_*`, ...).
pub fn valid_env_key(key: &str) -> bool {
    let mut bytes = key.bytes();
    let first_ok = bytes
        .next()
        .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_');
    first_ok
        && key.len() <= 128
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !RESERVED.contains(&key)
        && !key.starts_with("GIT_")
        && !key.starts_with("METRIAL_")
}

/// Any text without NUL, at most [`MAX_ENV_VALUE`] bytes.
pub fn valid_env_value(value: &str) -> bool {
    value.len() <= MAX_ENV_VALUE && !value.contains('\0')
}

/// The build's wall-clock limit: `METRIAL_BUILD_TIMEOUT` seconds (default 15 minutes).
pub fn timeout() -> Duration {
    let secs = std::env::var("METRIAL_BUILD_TIMEOUT")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|s| TIMEOUT_RANGE.contains(s))
        .unwrap_or(DEFAULT_TIMEOUT_SECS);
    Duration::from_secs(secs)
}

/// The build shell: `$1` is the working copy, `$2` the command. The environment arrives on
/// stdin, so after `cat` the build itself reads an empty stdin.
pub const SCRIPT: &str = r#"eval "$(cat)" || exit 70; cd -- "$1" || exit 71; exec /bin/sh -c "$2""#;

/// `export K='v'` lines for [`SCRIPT`]; keys are validated, values single-quoted.
pub fn env_script(env: &[(String, String)]) -> String {
    let mut out = String::from("export CI='1'\n");
    for (key, value) in env {
        out.push_str(&format!(
            "export {key}='{}'\n",
            value.replace('\'', r"'\''")
        ));
    }
    out
}

/// Replaces every secret value (of at least 4 bytes) in `text`, longest first so a secret
/// containing another is masked whole.
pub fn redact(text: &str, secrets: &[String]) -> String {
    let mut secrets: Vec<&str> = secrets
        .iter()
        .map(String::as_str)
        .filter(|s| s.len() >= MIN_MASKED_LEN)
        .collect();
    if secrets.is_empty() {
        return text.to_string();
    }
    secrets.sort_by_key(|s| std::cmp::Reverse(s.len()));
    let mut out = text.to_string();
    for secret in secrets {
        if out.contains(secret) {
            out = out.replace(secret, MASK);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publish_dirs() {
        for ok in [
            ".",
            "dist",
            "public",
            "shared",
            "build/web",
            ".output/public",
            "_site",
        ] {
            assert!(valid_publish_dir(ok), "{ok}");
        }
        for bad in [
            "", "/", "/etc", "../x", "a/../b", "a//b", "./dist", "dist/", ".git", "a/.git", "a b",
            "a\\b", "~", "$HOME",
        ] {
            assert!(!valid_publish_dir(bad), "{bad}");
        }
        assert!(!valid_publish_dir(&"a".repeat(201)));
        assert_eq!(normalize_publish_dir(" ./dist/ "), "dist");
        assert_eq!(normalize_publish_dir(""), ".");
        assert_eq!(normalize_publish_dir("./"), ".");
        assert_eq!(normalize_publish_dir("out"), "out");
    }

    #[test]
    fn commands() {
        assert!(valid_command("npm ci && npm run build"));
        assert!(valid_command("composer install --no-dev"));
        assert!(!valid_command("  "));
        assert!(!valid_command("a\nb"));
        assert!(!valid_command("a\0b"));
        assert!(!valid_command(&"x".repeat(MAX_COMMAND + 1)));
    }

    #[test]
    fn env_keys() {
        for ok in ["API_URL", "_X", "vite_key", "A1"] {
            assert!(valid_env_key(ok), "{ok}");
        }
        for bad in [
            "",
            "1A",
            "A-B",
            "A B",
            "HOME",
            "PWD",
            "GIT_SSH_COMMAND",
            "METRIAL_SYSTEM",
            "A=B",
        ] {
            assert!(!valid_env_key(bad), "{bad}");
        }
        assert!(valid_env_value("multi\nline 'quoted' $NOT_EXPANDED"));
        assert!(!valid_env_value("a\0"));
    }

    #[test]
    fn env_script_quotes_values() {
        let env = vec![
            ("A".to_string(), "it's $HOME `x`".to_string()),
            ("B".to_string(), String::new()),
        ];
        let script = env_script(&env);
        assert_eq!(
            script,
            "export CI='1'\nexport A='it'\\''s $HOME `x`'\nexport B=''\n"
        );
    }

    #[test]
    fn env_script_round_trips_through_sh() {
        let env = vec![
            ("TOKEN".to_string(), "s3cr'et\nline2 $X".to_string()),
            ("PLAIN".to_string(), "v".to_string()),
        ];
        let mut child = std::process::Command::new("sh")
            .args([
                "-c",
                SCRIPT,
                "metrial-build",
                "/",
                "printf '%s|%s|%s' \"$TOKEN\" \"$PLAIN\" \"$CI\"",
            ])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        use std::io::Write;
        child
            .stdin
            .take()
            .unwrap()
            .write_all(env_script(&env).as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "s3cr'et\nline2 $X|v|1"
        );
    }

    #[test]
    fn redaction() {
        let secrets = vec![
            "hunter22".to_string(),
            "abc".to_string(),
            "hunter2".to_string(),
        ];
        assert_eq!(
            redact("pw=hunter22 and hunter2, abc", &secrets),
            format!("pw={MASK} and {MASK}, abc")
        );
        assert_eq!(redact("nothing", &[]), "nothing");
    }

    #[test]
    fn spec_validation() {
        let mut spec = BuildSpec::default();
        assert!(spec.validate().is_ok());
        spec.publish_dir = "../x".into();
        assert!(spec.validate().is_err());
        spec.publish_dir = "dist".into();
        spec.env = vec![("HOME".into(), "/".into())];
        assert!(spec.validate().is_err());
    }
}
