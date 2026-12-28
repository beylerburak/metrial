//! The helper returns only the server's own Tailscale identity.
use std::{
    io::{self, Read},
    net::IpAddr,
    process::{Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

const MAX_OUTPUT: u64 = 2 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Connected,
    SignedOut,
    Disconnected,
    NotInstalled,
    Unavailable,
}

impl State {
    pub fn summary(self) -> &'static str {
        match self {
            Self::Connected => "Connected",
            Self::SignedOut => "Signed out. Run tailscale up and sign in.",
            Self::Disconnected => "Disconnected. Run tailscale up to connect.",
            Self::NotInstalled => "Tailscale is not installed. Install it and run tailscale up.",
            Self::Unavailable => "Tailscale status unavailable. Check that tailscaled is running.",
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Status {
    pub state: State,
    pub tailnet: Option<String>,
    pub server: Option<String>,
    pub addresses: Vec<IpAddr>,
}

impl Status {
    fn new(state: State) -> Self {
        Self {
            state,
            tailnet: None,
            server: None,
            addresses: Vec::new(),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct WireStatus {
    backend_state: String,
    current_tailnet: Option<Tailnet>,
    #[serde(rename = "Self")]
    server: Option<Server>,
    #[serde(rename = "TailscaleIPs", default)]
    addresses: Option<Vec<IpAddr>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Tailnet {
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Server {
    host_name: Option<String>,
    #[serde(rename = "DNSName")]
    dns_name: Option<String>,
}

fn identity(value: Option<String>) -> Option<String> {
    value.filter(|s| !s.is_empty() && s.len() <= 253 && !s.chars().any(char::is_control))
}

fn parse(output: &[u8]) -> Option<Status> {
    let info: WireStatus = serde_json::from_slice(output).ok()?;
    let state = match info.backend_state.as_str() {
        "Running" => State::Connected,
        "NeedsLogin" => State::SignedOut,
        "Stopped" | "NoState" | "Starting" | "NeedsMachineAuth" => State::Disconnected,
        _ => State::Unavailable,
    };
    if state != State::Connected {
        return Some(Status::new(state));
    }
    Some(Status {
        state,
        tailnet: identity(info.current_tailnet.and_then(|t| t.name)),
        server: info.server.and_then(|s| {
            identity(s.dns_name.map(|n| n.trim_end_matches('.').to_owned()))
                .or_else(|| identity(s.host_name))
        }),
        addresses: info
            .addresses
            .unwrap_or_default()
            .into_iter()
            .take(16)
            .collect(),
    })
}

pub(super) fn read() -> Status {
    let mut command = Command::new("/usr/bin/tailscale");
    command.args(["status", "--json"]);
    read_command(command, TIMEOUT)
}

fn read_command(mut command: Command, timeout: Duration) -> Status {
    let child = command
        .env_clear()
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Status::new(State::NotInstalled),
        Err(_) => return Status::new(State::Unavailable),
    };
    let stdout = child.stdout.take().expect("piped stdout");
    let deadline = Instant::now() + timeout;
    let (send, receive) = mpsc::sync_channel(1);
    let reader = std::thread::Builder::new().spawn(move || {
        let mut bytes = Vec::new();
        let result = stdout.take(MAX_OUTPUT + 1).read_to_end(&mut bytes);
        let _ = send.send(
            result
                .ok()
                .filter(|&n| n as u64 <= MAX_OUTPUT)
                .map(|_| bytes),
        );
    });
    if reader.is_ok()
        && let Ok(Some(bytes)) =
            receive.recv_timeout(deadline.saturating_duration_since(Instant::now()))
    {
        while Instant::now() < deadline {
            match child.try_wait() {
                Ok(Some(_)) => {
                    return parse(&bytes).unwrap_or_else(|| Status::new(State::Unavailable));
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(10)),
                Err(_) => break,
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    Status::new(State::Unavailable)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_limits_runtime_and_output() {
        let mut slow = Command::new("/bin/sleep");
        slow.arg("30");
        let start = Instant::now();
        assert_eq!(
            read_command(slow, Duration::from_millis(50)).state,
            State::Unavailable
        );
        assert!(start.elapsed() < Duration::from_secs(5));

        let mut large = Command::new("/usr/bin/head");
        large.args(["-c", &(MAX_OUTPUT + 1).to_string(), "/dev/zero"]);
        assert_eq!(read_command(large, TIMEOUT).state, State::Unavailable);
    }

    #[test]
    fn status_allowlists_only_the_local_identity() {
        let probe = br#"{
            "BackendState":"Running",
            "CurrentTailnet":{"Name":"owner@example.test","Other":"sensitive"},
            "Self":{"HostName":"the-server","DNSName":"the-server.example.test.","PublicKey":"sensitive"},
            "TailscaleIPs":["100.64.0.1","fd7a:115c:a1e0::1"],
            "AuthURL":"https://sensitive","Peer":{"sensitive":{"HostName":"sensitive"}}
        }"#;
        let status = parse(probe).unwrap();
        assert_eq!(status.state, State::Connected);
        assert_eq!(status.tailnet.as_deref(), Some("owner@example.test"));
        assert_eq!(status.server.as_deref(), Some("the-server.example.test"));
        assert_eq!(status.addresses.len(), 2);
        assert!(
            !serde_json::to_string(&status)
                .unwrap()
                .contains("sensitive")
        );
        let signed_out =
            parse(br#"{"BackendState":"NeedsLogin","CurrentTailnet":{"Name":"stale"}}"#).unwrap();
        assert_eq!(signed_out.state, State::SignedOut);
        assert!(signed_out.tailnet.is_none());
        assert!(parse(b"not JSON").is_none());
    }
}
