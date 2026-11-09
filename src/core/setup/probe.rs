//! The two outbound probes of the setup wizard. Both run only when the admin asks for them
//! (never during a status read) and each is one action-log entry:
//!
//! - the IP echo service (`ip_echo_url`, default `https://api64.ipify.org`), asked once over
//!   IPv4 and once over IPv6, for a server behind NAT that cannot see its public address;
//! - outbound SMTP: a TCP connection to port 25 of a well-known MX, which many providers block.

use std::{net::IpAddr, time::Duration};

use serde::Serialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::checks::{parse_echo, smtp_greeting_ok};

/// MX hosts that answer on port 25 for everyone.
pub const SMTP_TARGETS: &[&str] = &["gmail-smtp-in.l.google.com", "mx01.mail.icloud.com"];
const WAIT: Duration = Duration::from_secs(8);

/// What the IP echo service answered.
#[derive(Debug, Clone, Serialize)]
pub struct Echo {
    pub endpoint: String,
    pub ipv4: Option<IpAddr>,
    pub ipv6: Option<IpAddr>,
    /// Why a family gave no address (no route, timeout, unexpected answer).
    pub errors: Vec<String>,
}

async fn ask(endpoint: &str, v6: bool) -> Result<IpAddr, String> {
    let local: IpAddr = if v6 {
        "::".parse().expect("address")
    } else {
        "0.0.0.0".parse().expect("address")
    };
    let client = reqwest::Client::builder()
        .local_address(local)
        .timeout(WAIT)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("metrial/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())?;
    let family = if v6 { "IPv6" } else { "IPv4" };
    let res = client
        .get(endpoint)
        .send()
        .await
        .map_err(|e| format!("{family}: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("{family}: HTTP {}", res.status().as_u16()));
    }
    let body = res.text().await.map_err(|e| format!("{family}: {e}"))?;
    let body: String = body.chars().take(256).collect();
    parse_echo(&body, v6).ok_or_else(|| format!("{family}: the answer is not an address"))
}

pub async fn echo(endpoint: &str) -> Echo {
    let (v4, v6) = tokio::join!(ask(endpoint, false), ask(endpoint, true));
    let mut errors = Vec::new();
    let ipv4 = v4.map_err(|e| errors.push(e)).ok();
    let ipv6 = v6.map_err(|e| errors.push(e)).ok();
    Echo {
        endpoint: endpoint.to_string(),
        ipv4,
        ipv6,
        errors,
    }
}

/// Outbound port 25.
#[derive(Debug, Clone, Serialize)]
pub struct SmtpProbe {
    pub reachable: bool,
    /// The MX that answered, or the last one tried.
    pub target: String,
    /// Its greeting line.
    pub banner: Option<String>,
    pub error: Option<String>,
    /// Stable code of `error` for localized texts: `blocked` (no answer), `no_greeting`,
    /// `bad_greeting` or `connect_failed` (the error names the reason).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_code: Option<&'static str>,
}

async fn try_one(host: &str) -> Result<String, (&'static str, String)> {
    let mut stream = tokio::time::timeout(WAIT, tokio::net::TcpStream::connect((host, 25)))
        .await
        .map_err(|_| {
            (
                "blocked",
                "no answer within 8 s (port 25 is probably blocked)".to_string(),
            )
        })?
        .map_err(|e| ("connect_failed", e.to_string()))?;
    let mut buf = [0u8; 512];
    let n = tokio::time::timeout(WAIT, stream.read(&mut buf))
        .await
        .map_err(|_| {
            (
                "no_greeting",
                "connected, but no greeting within 8 s".to_string(),
            )
        })?
        .map_err(|e| ("connect_failed", e.to_string()))?;
    let banner = String::from_utf8_lossy(&buf[..n]).to_string();
    let _ = stream.write_all(b"QUIT\r\n").await;
    let first = banner
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(200)
        .collect();
    if smtp_greeting_ok(&banner) {
        Ok(first)
    } else {
        Err(("bad_greeting", format!("unexpected greeting: {first}")))
    }
}

pub async fn smtp() -> SmtpProbe {
    let mut last = SmtpProbe {
        reachable: false,
        target: String::new(),
        banner: None,
        error: None,
        error_code: None,
    };
    for host in SMTP_TARGETS {
        match try_one(host).await {
            Ok(banner) => {
                return SmtpProbe {
                    reachable: true,
                    target: host.to_string(),
                    banner: Some(banner),
                    error: None,
                    error_code: None,
                };
            }
            Err((code, e)) => {
                last.target = host.to_string();
                last.error = Some(e);
                last.error_code = Some(code);
            }
        }
    }
    last
}
