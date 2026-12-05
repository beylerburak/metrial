//! `metrial doctor [--json]`: production readiness as PASS/WARN/FAIL lines.

use super::output::json;
use crate::core::doctor::{self, Report};
use crate::core::server::version;
use crate::hosting::doctor::Status;

/// Prints the report; `false` (exit 1) when a check failed.
pub async fn doctor(as_json: bool) -> bool {
    if !as_json {
        println!("{}", version());
    }
    let report = doctor::standalone().await;
    print!(
        "{}",
        if as_json {
            json(&report)
        } else {
            render(&report)
        }
    );
    report.ok
}

pub fn render(report: &Report) -> String {
    let width = report.checks.iter().map(|c| c.id.len()).max().unwrap_or(0);
    let mut out = String::new();
    for c in &report.checks {
        let status = match c.status {
            Status::Pass => "PASS",
            Status::Warn => "WARN",
            Status::Fail => "FAIL",
        };
        out.push_str(&format!("{status}  {:width$}  {}\n", c.id, c.message));
        if let Some(hint) = &c.hint {
            out.push_str(&format!("      {:width$}  -> {hint}\n", ""));
        }
    }
    out.push_str(&format!(
        "\n{} passed, {} warning(s), {} failed\n",
        report.pass, report.warn, report.fail
    ));
    out
}
