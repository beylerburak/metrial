//! A minimal outbound SMTP client for panel mail (invites, notifications, test mail): one
//! message per connection, implicit TLS, STARTTLS or plain, AUTH PLAIN/LOGIN. No dependency
//! beyond rustls; the mail the panel hosts for customers is Postfix's business, not this.

use std::{io, sync::Arc, time::Duration};

use serde::{Deserialize, Serialize};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader},
    net::TcpStream,
    time::timeout,
};
use tokio_rustls::{TlsConnector, rustls};

const STEP: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TlsMode {
    /// Upgrade with STARTTLS (port 587).
    Starttls,
    /// TLS from the first byte (port 465).
    Tls,
    /// No encryption (local relays only).
    None,
}

impl TlsMode {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "starttls" => Some(Self::Starttls),
            "tls" => Some(Self::Tls),
            "none" => Some(Self::None),
            _ => None,
        }
    }
}

#[derive(Clone)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub user: Option<String>,
    pub password: Option<String>,
    pub from: String,
    pub tls: TlsMode,
}

pub struct Message<'a> {
    pub to: &'a str,
    pub subject: &'a str,
    pub body: &'a str,
}

fn err(msg: impl Into<String>) -> io::Error {
    io::Error::other(msg.into())
}

/// Header and address values must not carry line breaks (header injection).
pub fn clean_header(value: &str) -> bool {
    !value.contains(['\r', '\n', '\0'])
}

/// `a@b.c` or `Name <a@b.c>` -> the bare address.
pub fn bare_address(value: &str) -> Option<String> {
    let v = value.trim();
    let inner = match (v.rfind('<'), v.ends_with('>')) {
        (Some(i), true) => &v[i + 1..v.len() - 1],
        _ => v,
    };
    let ok = clean_header(inner)
        && inner.len() <= 254
        && !inner.contains(['<', '>', ' ', ',', ';', '"'])
        && inner
            .split_once('@')
            .is_some_and(|(l, d)| !l.is_empty() && d.contains('.') && !d.ends_with('.'));
    ok.then(|| inner.to_string())
}

fn connector() -> TlsConnector {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .expect("rustls protocol versions")
    .with_root_certificates(roots)
    .with_no_client_auth();
    TlsConnector::from(Arc::new(config))
}

fn server_name(host: &str) -> io::Result<rustls::pki_types::ServerName<'static>> {
    rustls::pki_types::ServerName::try_from(host.to_string()).map_err(|_| err("invalid host name"))
}

/// Sends one message. Errors carry the server's reply text, never the password.
pub async fn send(cfg: &SmtpConfig, msg: &Message<'_>) -> io::Result<()> {
    let to = bare_address(msg.to).ok_or_else(|| err("invalid recipient address"))?;
    let from = bare_address(&cfg.from).ok_or_else(|| err("invalid from address"))?;
    if !clean_header(msg.subject) {
        return Err(err("invalid subject"));
    }
    let tcp = timeout(STEP, TcpStream::connect((cfg.host.as_str(), cfg.port)))
        .await
        .map_err(|_| err("connection timed out"))?
        .map_err(|e| err(format!("cannot connect to {}:{}: {e}", cfg.host, cfg.port)))?;
    let data = render(cfg, &from, &to, msg);
    match cfg.tls {
        TlsMode::Tls => {
            let tls = connector()
                .connect(server_name(&cfg.host)?, tcp)
                .await
                .map_err(|e| err(format!("TLS: {e}")))?;
            let mut s = Session::new(tls);
            s.expect(&[220]).await?;
            s.transaction(cfg, &from, &to, &data).await
        }
        TlsMode::Starttls => {
            let mut s = Session::new(tcp);
            s.expect(&[220]).await?;
            s.command("EHLO metrial", &[250]).await?;
            s.command("STARTTLS", &[220]).await?;
            let tls = connector()
                .connect(server_name(&cfg.host)?, s.into_inner())
                .await
                .map_err(|e| err(format!("TLS: {e}")))?;
            Session::new(tls).transaction(cfg, &from, &to, &data).await
        }
        TlsMode::None => {
            let mut s = Session::new(tcp);
            s.expect(&[220]).await?;
            s.transaction(cfg, &from, &to, &data).await
        }
    }
}

fn render(cfg: &SmtpConfig, from: &str, to: &str, msg: &Message<'_>) -> String {
    // The configured value keeps a display name (`Panel <a@b.c>`); it was validated on save.
    let sender = if clean_header(&cfg.from) {
        cfg.from.trim()
    } else {
        from
    };
    let date = chrono::Utc::now().to_rfc2822();
    let mut out = format!(
        "From: {sender}\r\nTo: {to}\r\nSubject: {}\r\nDate: {date}\r\nMIME-Version: 1.0\r\n\
         Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: 8bit\r\n\r\n",
        encode_subject(msg.subject)
    );
    for line in msg.body.replace("\r\n", "\n").split('\n') {
        // Dot-stuffing: a line that starts with a dot gets a second one.
        if line.starts_with('.') {
            out.push('.');
        }
        out.push_str(line);
        out.push_str("\r\n");
    }
    out
}

/// RFC 2047 encoded word for non-ASCII subjects.
fn encode_subject(s: &str) -> String {
    if s.is_ascii() {
        return s.to_string();
    }
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut b64 = String::new();
    for c in s.as_bytes().chunks(3) {
        let n = c.iter().fold(0u32, |a, b| (a << 8) | *b as u32) << (8 * (3 - c.len()));
        for i in 0..=c.len() {
            b64.push(T[((n >> (18 - 6 * i)) & 63) as usize] as char);
        }
        for _ in c.len()..3 {
            b64.push('=');
        }
    }
    format!("=?UTF-8?B?{b64}?=")
}

/// Standard base64 with padding.
pub(crate) fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = c.iter().fold(0u32, |a, b| (a << 8) | *b as u32) << (8 * (3 - c.len()));
        for i in 0..=c.len() {
            out.push(T[((n >> (18 - 6 * i)) & 63) as usize] as char);
        }
        for _ in c.len()..3 {
            out.push('=');
        }
    }
    out
}

struct Session<S> {
    io: BufReader<S>,
}

impl<S: AsyncRead + AsyncWrite + Unpin> Session<S> {
    fn new(s: S) -> Self {
        Self {
            io: BufReader::new(s),
        }
    }

    fn into_inner(self) -> S {
        self.io.into_inner()
    }

    /// Reads one (possibly multi-line) reply; returns the code and the text of all lines.
    async fn reply(&mut self) -> io::Result<(u16, String)> {
        let mut text = String::new();
        loop {
            let mut line = String::new();
            let n = timeout(STEP, self.io.read_line(&mut line))
                .await
                .map_err(|_| err("the server did not answer in time"))??;
            if n == 0 {
                return Err(err("the server closed the connection"));
            }
            let line = line.trim_end();
            let code: u16 = line
                .get(..3)
                .and_then(|c| c.parse().ok())
                .ok_or_else(|| err(format!("unexpected reply: {line}")))?;
            text.push_str(line.get(4..).unwrap_or(""));
            text.push('\n');
            if line.as_bytes().get(3) != Some(&b'-') {
                return Ok((code, text));
            }
        }
    }

    async fn expect(&mut self, ok: &[u16]) -> io::Result<String> {
        let (code, text) = self.reply().await?;
        if ok.contains(&code) {
            Ok(text)
        } else {
            Err(err(format!("server replied {code}: {}", text.trim())))
        }
    }

    async fn send_line(&mut self, line: &str) -> io::Result<()> {
        let w = self.io.get_mut();
        timeout(STEP, async {
            w.write_all(line.as_bytes()).await?;
            w.write_all(b"\r\n").await?;
            w.flush().await
        })
        .await
        .map_err(|_| err("write timed out"))?
    }

    async fn command(&mut self, line: &str, ok: &[u16]) -> io::Result<String> {
        self.send_line(line).await?;
        self.expect(ok).await
    }

    async fn transaction(
        &mut self,
        cfg: &SmtpConfig,
        from: &str,
        to: &str,
        data: &str,
    ) -> io::Result<()> {
        let ehlo = self.command("EHLO metrial", &[250]).await?.to_uppercase();
        if let (Some(user), Some(pass)) = (&cfg.user, &cfg.password) {
            if ehlo.contains("PLAIN") || !ehlo.contains("LOGIN") {
                let token = base64(format!("\0{user}\0{pass}").as_bytes());
                self.command(&format!("AUTH PLAIN {token}"), &[235])
                    .await
                    .map_err(|e| err(format!("login failed ({e})")))?;
            } else {
                self.command("AUTH LOGIN", &[334]).await?;
                self.command(&base64(user.as_bytes()), &[334]).await?;
                self.command(&base64(pass.as_bytes()), &[235])
                    .await
                    .map_err(|e| err(format!("login failed ({e})")))?;
            }
        }
        self.command(&format!("MAIL FROM:<{from}>"), &[250]).await?;
        self.command(&format!("RCPT TO:<{to}>"), &[250, 251])
            .await?;
        self.command("DATA", &[354]).await?;
        let w = self.io.get_mut();
        timeout(STEP, async {
            w.write_all(data.as_bytes()).await?;
            w.write_all(b".\r\n").await?;
            w.flush().await
        })
        .await
        .map_err(|_| err("write timed out"))??;
        self.expect(&[250]).await?;
        let _ = self.command("QUIT", &[221]).await;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[test]
    fn addresses() {
        assert_eq!(bare_address("a@b.co").as_deref(), Some("a@b.co"));
        assert_eq!(
            bare_address("Panel <panel@b.co>").as_deref(),
            Some("panel@b.co")
        );
        assert_eq!(bare_address("a@b.co\r\nBcc: x@y.zz"), None);
        assert_eq!(bare_address("no-at"), None);
        assert_eq!(bare_address("a b@c.de"), None);
    }

    #[test]
    fn base64_and_subject() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(encode_subject("plain"), "plain");
        assert_eq!(encode_subject("é"), "=?UTF-8?B?w6k=?=");
    }

    #[test]
    fn dot_stuffing() {
        let cfg = SmtpConfig {
            host: "h".into(),
            port: 25,
            user: None,
            password: None,
            from: "a@b.co".into(),
            tls: TlsMode::None,
        };
        let m = Message {
            to: "c@d.ee",
            subject: "s",
            body: "a\n.b\n",
        };
        let text = render(&cfg, "a@b.co", "c@d.ee", &m);
        assert!(text.contains("\r\n..b\r\n"));
        assert!(text.starts_with("From: a@b.co\r\n"));
    }

    /// A scripted server: greets, accepts AUTH PLAIN and one message; returns what it saw.
    #[tokio::test]
    async fn sends_through_a_plain_server() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (sock, _) = listener.accept().await.unwrap();
            let mut s = Session::new(sock);
            s.send_line("220 hi").await.unwrap();
            let mut seen = Vec::new();
            loop {
                let mut line = String::new();
                s.io.read_line(&mut line).await.unwrap();
                let line = line.trim_end().to_string();
                seen.push(line.clone());
                if line.starts_with("EHLO") {
                    s.send_line("250-x").await.unwrap();
                    s.send_line("250 AUTH PLAIN LOGIN").await.unwrap();
                } else if line.starts_with("AUTH") {
                    s.send_line("235 ok").await.unwrap();
                } else if line == "DATA" {
                    s.send_line("354 go").await.unwrap();
                    loop {
                        let mut l = String::new();
                        s.io.read_line(&mut l).await.unwrap();
                        if l == ".\r\n" {
                            break;
                        }
                        seen.push(l.trim_end().to_string());
                    }
                    s.send_line("250 queued").await.unwrap();
                } else if line == "QUIT" {
                    s.send_line("221 bye").await.unwrap();
                    break;
                } else {
                    s.send_line("250 ok").await.unwrap();
                }
            }
            seen
        });
        let cfg = SmtpConfig {
            host: "127.0.0.1".into(),
            port,
            user: Some("u".into()),
            password: Some("p".into()),
            from: "Panel <panel@example.com>".into(),
            tls: TlsMode::None,
        };
        send(
            &cfg,
            &Message {
                to: "ayse@example.org",
                subject: "Test",
                body: "hello",
            },
        )
        .await
        .unwrap();
        let seen = server.await.unwrap();
        assert!(seen.contains(&"MAIL FROM:<panel@example.com>".to_string()));
        assert!(seen.contains(&"RCPT TO:<ayse@example.org>".to_string()));
        assert!(seen.iter().any(|l| l == "hello"));
        assert!(seen.iter().any(|l| l == "AUTH PLAIN AHUAcA=="));
    }
}
