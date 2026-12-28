//! DNS providers for ACME DNS-01: a trait that publishes and removes one TXT record, with a
//! Cloudflare implementation (API token scoped to Zone:DNS:Edit) and a test provider that
//! writes to pebble-challtestsrv. Tokens are never logged or put in error messages.

mod addresses;
pub use addresses::PublishResult;

use super::TlsError;
use serde::Deserialize;
use std::{future::Future, pin::Pin, time::Duration};

pub type Fut<'a, T> = Pin<Box<dyn Future<Output = Result<T, TlsError>> + Send + 'a>>;

fn dns_error(message: impl Into<String>) -> TlsError {
    TlsError::Dns(message.into())
}

/// Publishes and removes the TXT record of one challenge.
pub trait DnsProvider: Send + Sync {
    /// Creates the TXT record `name` = `value`; returns a handle for [`cleanup`](Self::cleanup).
    fn present<'a>(&'a self, name: &'a str, value: &'a str) -> Fut<'a, String>;
    /// Removes what [`present`](Self::present) created. Must succeed when it is already gone.
    fn cleanup<'a>(&'a self, name: &'a str, value: &'a str, handle: &'a str) -> Fut<'a, ()>;
}

fn client() -> Result<reqwest::Client, TlsError> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|_| dns_error("cannot create the HTTP client"))
}

pub const CLOUDFLARE_API: &str = "https://api.cloudflare.com/client/v4";

pub struct Cloudflare {
    token: String,
    base: String,
}

#[derive(Deserialize)]
struct Envelope {
    #[serde(default)]
    success: bool,
    #[serde(default)]
    errors: Vec<ApiError>,
    #[serde(default)]
    result: serde_json::Value,
}
#[derive(Deserialize)]
struct ApiError {
    #[serde(default)]
    code: i64,
    #[serde(default)]
    message: String,
}

impl Cloudflare {
    pub fn new(token: &str) -> Self {
        Self::with_base(token, CLOUDFLARE_API)
    }

    /// A different API root (tests).
    pub fn with_base(token: &str, base: &str) -> Self {
        Self {
            token: token.trim().to_string(),
            base: base.trim_end_matches('/').to_string(),
        }
    }

    async fn call(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<String>,
    ) -> Result<serde_json::Value, TlsError> {
        let mut request = client()?
            .request(method, format!("{}{path}", self.base))
            .bearer_auth(&self.token)
            .header("content-type", "application/json");
        if let Some(body) = body {
            request = request.body(body);
        }
        let response = request.send().await.map_err(|e| {
            dns_error(format!(
                "Cloudflare is not reachable ({})",
                reqwest_kind(&e)
            ))
        })?;
        let status = response.status();
        let text = response
            .text()
            .await
            .map_err(|_| dns_error("Cloudflare answer could not be read"))?;
        let envelope: Envelope = serde_json::from_str(&text)
            .map_err(|_| dns_error(format!("unexpected Cloudflare answer (HTTP {status})")))?;
        if !status.is_success() || !envelope.success {
            let detail = envelope
                .errors
                .first()
                .map(|e| {
                    format!(
                        "{} (code {})",
                        e.message.replace(&self.token, "[redacted]"),
                        e.code
                    )
                })
                .unwrap_or_else(|| format!("HTTP {status}"));
            return Err(dns_error(format!("Cloudflare: {detail}")));
        }
        Ok(envelope.result)
    }

    /// Checks that the token is valid and active.
    pub async fn verify(&self) -> Result<(), TlsError> {
        let result = self
            .call(reqwest::Method::GET, "/user/tokens/verify", None)
            .await?;
        match result["status"].as_str() {
            Some("active") => Ok(()),
            _ => Err(dns_error("Cloudflare: the token is not active")),
        }
    }

    /// The zone id for the closest enclosing zone of `name` that the token can see.
    async fn zone_of(&self, name: &str) -> Result<String, TlsError> {
        let labels: Vec<&str> = name.trim_end_matches('.').split('.').collect();
        for start in 0..labels.len().saturating_sub(1) {
            let candidate = labels[start..].join(".");
            let result = self
                .call(
                    reqwest::Method::GET,
                    &format!("/zones?name={candidate}&status=active&per_page=1"),
                    None,
                )
                .await?;
            if let Some(id) = result.get(0).and_then(|z| z["id"].as_str()) {
                return Ok(id.to_string());
            }
        }
        Err(dns_error(format!(
            "Cloudflare: no zone for {name} is visible to this token"
        )))
    }
}

fn reqwest_kind(e: &reqwest::Error) -> &'static str {
    if e.is_timeout() {
        "timeout"
    } else if e.is_connect() {
        "connection failed"
    } else {
        "request failed"
    }
}

impl DnsProvider for Cloudflare {
    fn present<'a>(&'a self, name: &'a str, value: &'a str) -> Fut<'a, String> {
        Box::pin(async move {
            let zone = self.zone_of(name).await?;
            let body = serde_json::json!({
                "type": "TXT", "name": name, "content": value, "ttl": 60,
            })
            .to_string();
            let result = self
                .call(
                    reqwest::Method::POST,
                    &format!("/zones/{zone}/dns_records"),
                    Some(body),
                )
                .await?;
            let id = result["id"]
                .as_str()
                .ok_or_else(|| dns_error("Cloudflare did not return a record id"))?;
            Ok(format!("{zone}/{id}"))
        })
    }

    fn cleanup<'a>(&'a self, _name: &'a str, _value: &'a str, handle: &'a str) -> Fut<'a, ()> {
        Box::pin(async move {
            let (zone, id) = handle
                .split_once('/')
                .ok_or_else(|| dns_error("bad record handle"))?;
            if !zone
                .bytes()
                .chain(id.bytes())
                .all(|b| b.is_ascii_alphanumeric())
            {
                return Err(dns_error("bad record handle"));
            }
            match self
                .call(
                    reqwest::Method::DELETE,
                    &format!("/zones/{zone}/dns_records/{id}"),
                    None,
                )
                .await
            {
                // 81044: record does not exist; already gone is fine.
                Err(TlsError::Dns(m)) if m.contains("code 81044") => Ok(()),
                other => other.map(|_| ()),
            }
        })
    }
}

/// Test provider: writes TXT records to pebble-challtestsrv's management API (`url`, e.g.
/// `http://127.0.0.1:8055`). Only for development and the e2e tests.
pub struct Challtestsrv {
    url: String,
}

impl Challtestsrv {
    pub fn new(url: &str) -> Self {
        Self {
            url: url.trim_end_matches('/').to_string(),
        }
    }

    async fn post(&self, path: &str, body: serde_json::Value) -> Result<(), TlsError> {
        let response = client()?
            .post(format!("{}{path}", self.url))
            .body(body.to_string())
            .send()
            .await
            .map_err(|e| {
                dns_error(format!(
                    "challtestsrv is not reachable ({})",
                    reqwest_kind(&e)
                ))
            })?;
        if response.status().is_success() {
            Ok(())
        } else {
            Err(dns_error(format!(
                "challtestsrv: HTTP {}",
                response.status()
            )))
        }
    }
}

impl DnsProvider for Challtestsrv {
    fn present<'a>(&'a self, name: &'a str, value: &'a str) -> Fut<'a, String> {
        Box::pin(async move {
            self.post(
                "/set-txt",
                serde_json::json!({"host": format!("{name}."), "value": value}),
            )
            .await?;
            Ok(String::new())
        })
    }

    fn cleanup<'a>(&'a self, name: &'a str, _value: &'a str, _handle: &'a str) -> Fut<'a, ()> {
        Box::pin(async move {
            self.post(
                "/clear-txt",
                serde_json::json!({"host": format!("{name}.")}),
            )
            .await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    /// A one-thread mock HTTP server: records `(request line, authorization, body)` and
    /// answers with the next canned JSON body.
    pub(super) async fn mock(
        answers: Vec<&'static str>,
    ) -> (String, Arc<Mutex<Vec<(String, String, String)>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        tokio::spawn(async move {
            for answer in answers {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut buf = vec![0u8; 8192];
                let mut len = 0;
                loop {
                    let n = stream.read(&mut buf[len..]).await.unwrap();
                    len += n;
                    let text = String::from_utf8_lossy(&buf[..len]).to_string();
                    if let Some((head, body)) = text.split_once("\r\n\r\n") {
                        let want = head
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if body.len() >= want {
                            let auth = head
                                .lines()
                                .find(|l| l.to_ascii_lowercase().starts_with("authorization:"))
                                .unwrap_or("")
                                .to_string();
                            log.lock().unwrap().push((
                                head.lines().next().unwrap().to_string(),
                                auth,
                                body.to_string(),
                            ));
                            break;
                        }
                    }
                    if n == 0 {
                        break;
                    }
                }
                let reply = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}",
                    answer.len()
                );
                stream.write_all(reply.as_bytes()).await.unwrap();
            }
        });
        (url, seen)
    }

    #[tokio::test]
    async fn presents_and_cleans_up_a_record() {
        let (url, seen) = mock(vec![
            r#"{"success":true,"errors":[],"result":[]}"#,
            r#"{"success":true,"errors":[],"result":[{"id":"zone1"}]}"#,
            r#"{"success":true,"errors":[],"result":{"id":"rec9"}}"#,
            r#"{"success":true,"errors":[],"result":{"id":"rec9"}}"#,
        ])
        .await;
        let cf = Cloudflare::with_base("secret-token", &url);
        let handle = cf
            .present("_acme-challenge.sub.example.com", "v4lue")
            .await
            .unwrap();
        assert_eq!(handle, "zone1/rec9");
        cf.cleanup("_acme-challenge.sub.example.com", "v4lue", &handle)
            .await
            .unwrap();
        let seen = seen.lock().unwrap();
        // The zone is looked up from the most specific name upwards.
        assert!(
            seen[0]
                .0
                .starts_with("GET /zones?name=_acme-challenge.sub.example.com")
        );
        assert!(seen[1].0.starts_with("GET /zones?name=sub.example.com"));
        assert!(seen[2].0.starts_with("POST /zones/zone1/dns_records"));
        let body: serde_json::Value = serde_json::from_str(&seen[2].2).unwrap();
        assert_eq!(body["type"], "TXT");
        assert_eq!(body["name"], "_acme-challenge.sub.example.com");
        assert_eq!(body["content"], "v4lue");
        assert!(
            seen[2]
                .1
                .to_ascii_lowercase()
                .contains("bearer secret-token")
        );
        assert!(
            seen[3]
                .0
                .starts_with("DELETE /zones/zone1/dns_records/rec9")
        );
    }

    #[tokio::test]
    async fn errors_never_contain_the_token() {
        let (url, _) = mock(vec![
            r#"{"success":false,"errors":[{"code":9109,"message":"Invalid access token"}],"result":null}"#,
        ])
        .await;
        let cf = Cloudflare::with_base("secret-token", &url);
        let err = cf.verify().await.unwrap_err().to_string();
        assert!(err.contains("Invalid access token"), "{err}");
        assert!(!err.contains("secret-token"));
    }

    #[tokio::test]
    async fn verify_needs_an_active_token() {
        let (url, _) = mock(vec![
            r#"{"success":true,"errors":[],"result":{"status":"active"}}"#,
            r#"{"success":true,"errors":[],"result":{"status":"disabled"}}"#,
        ])
        .await;
        let cf = Cloudflare::with_base("t", &url);
        assert!(cf.verify().await.is_ok());
        assert!(cf.verify().await.is_err());
    }

    #[tokio::test]
    async fn already_deleted_record_is_fine() {
        let (url, _) = mock(vec![
            r#"{"success":false,"errors":[{"code":81044,"message":"Record does not exist."}],"result":null}"#,
        ])
        .await;
        let cf = Cloudflare::with_base("t", &url);
        assert!(cf.cleanup("n", "v", "zone1/rec1").await.is_ok());
        assert!(cf.cleanup("n", "v", "../x").await.is_err());
    }
}
