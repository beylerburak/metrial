//! Run history of a cron job, rebuilt from journald (`journalctl -o json`).
//!
//! Each run is one systemd invocation: the job's own output carries
//! `_SYSTEMD_INVOCATION_ID`, systemd's lifecycle messages about the unit carry `INVOCATION_ID`
//! (and `EXIT_CODE`/`EXIT_STATUS` when the process failed).

use std::collections::HashMap;

use serde_json::Value;

/// How many trailing output lines / bytes are kept per run.
const TAIL_LINES: usize = 50;
const TAIL_BYTES: usize = 8 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub invocation: String,
    /// Unix milliseconds of the first journal entry of the run.
    pub started_ms: i64,
    /// Unix milliseconds of the last entry; `None` while the run has no final state.
    pub ended_ms: Option<i64>,
    /// `Some(0)` on success; the exit status when the command failed; `None` when killed by
    /// a signal, timed out or still running.
    pub exit_code: Option<i32>,
    /// `success`, `exit-code`, `timeout`, `signal`, `running` or the raw systemd result.
    pub result: String,
    pub output_tail: String,
}

#[derive(Default)]
struct Acc {
    first: i64,
    last: i64,
    exit_status: Option<i32>,
    exit_kind: Option<String>,
    result: Option<String>,
    success: bool,
    lines: Vec<String>,
}

/// Parses journalctl JSON lines (one object per line, oldest first) into runs, newest first,
/// at most `limit`.
pub fn parse(json_lines: &str, limit: usize) -> Vec<Run> {
    let mut order: Vec<String> = Vec::new();
    let mut runs: HashMap<String, Acc> = HashMap::new();
    for line in json_lines.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let own = text(&v, "_SYSTEMD_INVOCATION_ID");
        let sys = text(&v, "INVOCATION_ID");
        let Some(id) = own.clone().or(sys.clone()) else {
            continue;
        };
        let ts = text(&v, "__REALTIME_TIMESTAMP")
            .and_then(|t| t.parse::<i64>().ok())
            .map_or(0, |us| us / 1000);
        let acc = runs.entry(id.clone()).or_insert_with(|| {
            order.push(id.clone());
            Acc {
                first: ts,
                ..Default::default()
            }
        });
        acc.first = acc.first.min(ts);
        acc.last = acc.last.max(ts);
        let msg = message(&v);
        if own.is_some() {
            acc.lines.push(msg);
            continue;
        }
        if let Some(code) = text(&v, "EXIT_STATUS").and_then(|c| c.parse().ok()) {
            acc.exit_status = Some(code);
            acc.exit_kind = text(&v, "EXIT_CODE");
        }
        if msg.contains("Deactivated successfully") || msg.contains("Succeeded") {
            acc.success = true;
        }
        if let Some(rest) = msg.split("Failed with result '").nth(1) {
            acc.result = rest.split('\'').next().map(String::from);
        }
    }
    let mut out: Vec<Run> = order
        .iter()
        .filter_map(|id| runs.remove(id).map(|a| finish(id, a)))
        .collect();
    out.reverse();
    out.truncate(limit);
    out
}

fn finish(id: &str, a: Acc) -> Run {
    let (exit_code, result) = if a.success && a.result.is_none() {
        (Some(0), "success".to_string())
    } else if let Some(r) = a.result {
        let code = match a.exit_kind.as_deref() {
            Some("exited") => a.exit_status,
            _ => None,
        };
        let result = match (r.as_str(), a.exit_kind.as_deref()) {
            ("timeout", _) => "timeout".to_string(),
            (_, Some("killed" | "dumped")) => "signal".to_string(),
            (other, _) => other.to_string(),
        };
        (code, result)
    } else {
        (None, "running".to_string())
    };
    let finished = result != "running";
    Run {
        invocation: id.to_string(),
        started_ms: a.first,
        ended_ms: finished.then_some(a.last),
        exit_code,
        result,
        output_tail: tail(&a.lines),
    }
}

fn text(v: &Value, key: &str) -> Option<String> {
    match v.get(key)? {
        Value::String(s) => Some(s.clone()),
        _ => None,
    }
}

/// MESSAGE is a string, or an array of bytes when it is not valid UTF-8.
fn message(v: &Value) -> String {
    match v.get("MESSAGE") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(bytes)) => {
            let raw: Vec<u8> = bytes
                .iter()
                .filter_map(|b| b.as_u64().map(|b| b as u8))
                .collect();
            String::from_utf8_lossy(&raw).into_owned()
        }
        _ => String::new(),
    }
}

fn tail(lines: &[String]) -> String {
    let start = lines.len().saturating_sub(TAIL_LINES);
    let mut text = lines[start..].join("\n");
    if text.len() > TAIL_BYTES {
        let mut cut = text.len() - TAIL_BYTES;
        while !text.is_char_boundary(cut) {
            cut += 1;
        }
        text = text[cut..].to_string();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn out(inv: &str, ts: i64, msg: &str) -> String {
        format!(
            r#"{{"_SYSTEMD_INVOCATION_ID":"{inv}","__REALTIME_TIMESTAMP":"{}","MESSAGE":"{msg}"}}"#,
            ts * 1000
        )
    }

    fn sys(inv: &str, ts: i64, msg: &str, extra: &str) -> String {
        format!(
            r#"{{"INVOCATION_ID":"{inv}","__REALTIME_TIMESTAMP":"{}","MESSAGE":"{msg}"{extra}}}"#,
            ts * 1000
        )
    }

    #[test]
    fn groups_runs_newest_first() {
        let j = [
            sys("a", 1000, "Starting x.service...", ""),
            out("a", 1010, "hello"),
            sys("a", 1020, "x.service: Deactivated successfully.", ""),
            sys("b", 2000, "Starting x.service...", ""),
            out("b", 2005, "boom"),
            sys(
                "b",
                2010,
                "x.service: Main process exited, code=exited, status=3/n/a",
                r#","EXIT_CODE":"exited","EXIT_STATUS":"3""#,
            ),
            sys("b", 2011, "x.service: Failed with result 'exit-code'.", ""),
        ]
        .join("\n");
        let runs = parse(&j, 10);
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].invocation, "b");
        assert_eq!(runs[0].exit_code, Some(3));
        assert_eq!(runs[0].result, "exit-code");
        assert_eq!(runs[0].output_tail, "boom");
        assert_eq!((runs[0].started_ms, runs[0].ended_ms), (2000, Some(2011)));
        assert_eq!(runs[1].exit_code, Some(0));
        assert_eq!(runs[1].result, "success");
        assert_eq!(runs[1].output_tail, "hello");
        assert_eq!(parse(&j, 1).len(), 1);
    }

    #[test]
    fn timeout_signal_and_running() {
        let j = [
            sys("t", 1, "Starting", ""),
            sys(
                "t",
                9,
                "x.service: Main process exited, code=killed, status=15/TERM",
                r#","EXIT_CODE":"killed","EXIT_STATUS":"15""#,
            ),
            sys("t", 9, "x.service: Failed with result 'timeout'.", ""),
            sys("r", 20, "Starting", ""),
            out("r", 21, "still going"),
        ]
        .join("\n");
        let runs = parse(&j, 10);
        assert_eq!(runs[0].result, "running");
        assert_eq!(runs[0].ended_ms, None);
        assert_eq!(runs[1].result, "timeout");
        assert_eq!(runs[1].exit_code, None);
    }

    #[test]
    fn tolerates_noise_and_binary_messages() {
        let j = format!(
            "not json\n{}\n{}\n",
            r#"{"_SYSTEMD_INVOCATION_ID":"z","__REALTIME_TIMESTAMP":"5000","MESSAGE":[104,105,255]}"#,
            r#"{"MESSAGE":"no invocation"}"#
        );
        let runs = parse(&j, 5);
        assert_eq!(runs.len(), 1);
        assert!(runs[0].output_tail.starts_with("hi"));
    }

    #[test]
    fn tail_is_bounded() {
        let lines: Vec<String> = (0..200).map(|i| format!("line {i}")).collect();
        let t = tail(&lines);
        assert_eq!(t.lines().count(), TAIL_LINES);
        assert!(t.ends_with("line 199"));
        let big = vec!["é".repeat(20_000)];
        assert!(tail(&big).len() <= TAIL_BYTES);
    }
}
