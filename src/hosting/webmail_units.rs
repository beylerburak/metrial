//! Doctor check for webmail's housekeeping units: the package's `roundcube-gc` and
//! `roundcube-cleandb` timers/services (scripts/webmail-setup.sh points them at metrial's
//! configuration) and any `metrial-webmail-*` unit. A failed one is named with its last error line.

use std::path::Path;
use std::process::{Command, Stdio};

use super::doctor::Check;

const CONFIG: &str = "/etc/metrial/webmail/config.inc.php";
const PATTERNS: [&str; 2] = ["roundcube-*", "metrial-webmail-*"];

/// The unit names in `systemctl list-units --failed --plain --no-legend` output.
fn parse_failed(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| {
            l.split_whitespace()
                .find(|w| w.ends_with(".service") || w.ends_with(".timer"))
        })
        .map(str::to_string)
        .collect()
}

/// The most telling line of a unit's journal: the last one that is not systemd's own summary of
/// the failure ("Main process exited", "Failed with result", ...), else the last line.
fn error_line(unit: &str, journal: &str) -> String {
    let lines: Vec<&str> = journal
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("-- "))
        .collect();
    let own = |l: &&str| {
        l.starts_with(unit)
            || l.starts_with("Main process exited")
            || l.starts_with("Failed with result")
            || l.starts_with("Failed to start")
            || l.starts_with("Consumed ")
            || l.starts_with("Starting ")
    };
    lines
        .iter()
        .rev()
        .find(|l| !own(l))
        .or(lines.last())
        .map(|l| l.chars().take(300).collect())
        .unwrap_or_else(|| "no journal output".into())
}

fn run(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

pub fn doctor() -> Vec<Check> {
    if !Path::new(CONFIG).is_file() || !Path::new("/run/systemd/system").is_dir() {
        return Vec::new();
    }
    let mut args = vec![
        "list-units",
        "--failed",
        "--plain",
        "--no-legend",
        "--no-pager",
    ];
    args.extend(PATTERNS);
    let failed = parse_failed(&run("systemctl", &args));
    if failed.is_empty() {
        return vec![
            Check::pass(
                "webmail.timers",
                "webmail housekeeping units have not failed",
            )
            .key("webmail.timers.ok"),
        ];
    }
    failed
        .into_iter()
        .map(|unit| {
            let journal = run(
                "journalctl",
                &["-u", &unit, "-n", "30", "--no-pager", "-o", "cat"],
            );
            let error = error_line(&unit, &journal);
            Check::warn(
                "webmail.timers",
                format!("{unit} failed: {error}"),
                format!(
                    "journalctl -u {unit}; run the installer again with --mail, then systemctl reset-failed {unit}"
                ),
            )
            .key("webmail.timers.failed")
            .param("unit", &unit)
            .param("error", error)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_units_are_read_from_systemctl() {
        let out = "roundcube-gc.service loaded failed failed Purge expired Roundcube sessions\n\
                   ● roundcube-cleandb.service loaded failed failed Purge Roundcube database\n\
                   roundcube-gc.timer loaded failed failed Purge\n\n";
        assert_eq!(
            parse_failed(out),
            [
                "roundcube-gc.service",
                "roundcube-cleandb.service",
                "roundcube-gc.timer"
            ]
        );
        assert!(parse_failed("").is_empty());
    }

    #[test]
    fn error_line_skips_systemds_summary() {
        let j = "PHP Fatal error: Unable to open /etc/roundcube/debian-db.php\n\
                 roundcube-gc.service: Main process exited, code=exited, status=255/EXCEPTION\n\
                 roundcube-gc.service: Failed with result 'exit-code'.\n\
                 Failed to start roundcube-gc.service - Purge expired Roundcube sessions.\n";
        assert_eq!(
            error_line("roundcube-gc.service", j),
            "PHP Fatal error: Unable to open /etc/roundcube/debian-db.php"
        );
        assert_eq!(
            error_line("x.service", "x.service: Failed with result 'timeout'.\n"),
            "x.service: Failed with result 'timeout'."
        );
        assert_eq!(error_line("x.service", ""), "no journal output");
    }
}
