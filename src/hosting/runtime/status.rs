//! Parsing of `systemctl show` output for an app service.

use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppStatus {
    /// Unit file exists.
    pub installed: bool,
    /// systemd `ActiveState`: `active`, `inactive`, `activating`, `failed`, ...
    pub active_state: String,
    /// systemd `SubState`: `running`, `dead`, `auto-restart`, `failed`, ...
    pub sub_state: String,
    pub pid: Option<u32>,
    /// Memory of the whole service cgroup.
    pub memory_bytes: Option<u64>,
    /// Seconds since the service became active.
    pub uptime_secs: Option<u64>,
    /// Automatic restarts since the last manual start.
    pub restarts: u32,
    /// The unit's name while it is still the one an older version gave it.
    #[serde(default)]
    pub unit: Option<String>,
}

impl AppStatus {
    pub fn not_installed() -> Self {
        Self {
            installed: false,
            active_state: "inactive".into(),
            sub_state: "dead".into(),
            pid: None,
            memory_bytes: None,
            uptime_secs: None,
            restarts: 0,
            unit: None,
        }
    }

    #[cfg_attr(not(test), allow(dead_code))] // used by the tests
    pub fn is_running(&self) -> bool {
        self.active_state == "active"
    }
}

/// Properties requested from `systemctl show`.
pub const PROPERTIES: &str =
    "ActiveState,SubState,MainPID,MemoryCurrent,ActiveEnterTimestamp,NRestarts";

/// `show` output requested with `--timestamp=unix` (`ActiveEnterTimestamp=@1730000000`),
/// `now` as unix seconds.
pub fn parse(show: &str, now: u64) -> AppStatus {
    let props: HashMap<&str, &str> = show.lines().filter_map(|l| l.split_once('=')).collect();
    let get = |k: &str| props.get(k).copied().unwrap_or("").trim();
    let pid = get("MainPID").parse::<u32>().ok().filter(|p| *p > 0);
    let started = get("ActiveEnterTimestamp")
        .strip_prefix('@')
        .and_then(|t| t.parse::<u64>().ok());
    AppStatus {
        installed: true,
        active_state: or(get("ActiveState"), "unknown"),
        sub_state: or(get("SubState"), "unknown"),
        pid,
        memory_bytes: get("MemoryCurrent").parse().ok(),
        uptime_secs: started.map(|s| now.saturating_sub(s)),
        restarts: get("NRestarts").parse().unwrap_or(0),
        unit: None,
    }
}

fn or(s: &str, default: &str) -> String {
    if s.is_empty() { default } else { s }.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_running_service() {
        let s = parse(
            "ActiveState=active\nSubState=running\nMainPID=4242\nMemoryCurrent=12345678\nActiveEnterTimestamp=@1000\nNRestarts=2\n",
            1090,
        );
        assert!(s.is_running());
        assert_eq!(s.pid, Some(4242));
        assert_eq!(s.memory_bytes, Some(12_345_678));
        assert_eq!(s.uptime_secs, Some(90));
        assert_eq!(s.restarts, 2);
    }

    #[test]
    fn parses_stopped_service() {
        let s = parse(
            "ActiveState=inactive\nSubState=dead\nMainPID=0\nMemoryCurrent=[not set]\nActiveEnterTimestamp=\nNRestarts=0\n",
            5,
        );
        assert!(!s.is_running());
        assert_eq!((s.pid, s.memory_bytes, s.uptime_secs), (None, None, None));
        assert_eq!(parse("", 0).active_state, "unknown");
    }
}
