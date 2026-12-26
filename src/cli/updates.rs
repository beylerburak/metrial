//! Human output of `metrial upgrade --check` and `metrial changelog`.

use crate::core::updates::{ReleaseNotes, Status};

pub(super) fn check(status: &Status) -> String {
    let mut out = format!("installed: {}\n", status.current.version);
    if let Some(error) = &status.check_error {
        out.push_str(&format!("check failed: {error}\n"));
    }
    match &status.latest {
        Some(latest) if status.available => out.push_str(&format!(
            "available: {} ({})\nnotes:     metrial changelog {}\ninstall:   sudo metrial upgrade --latest\n",
            latest.version, latest.date, latest.version
        )),
        Some(latest) => out.push_str(&format!("latest:    {}\nup to date\n", latest.version)),
        None => {}
    }
    out
}

pub(super) fn changelog(releases: &[ReleaseNotes]) -> String {
    releases
        .iter()
        .map(|r| {
            let mark = match r.state {
                "new" => " (not installed)",
                "installed" => " (installed)",
                _ => "",
            };
            format!("## {} - {}{mark}\n\n{}\n\n", r.version, r.date, r.notes)
        })
        .collect()
}
