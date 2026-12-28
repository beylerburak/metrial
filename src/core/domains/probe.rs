//! HTTP-01 reachability probe: before Let's Encrypt is asked for a certificate of a domain behind
//! Cloudflare, the panel puts a random file into the challenge folder and fetches it through the
//! domain's public names, the way Let's Encrypt will (plain HTTP first, redirects followed to
//! ports 80/443, certificates not verified). When the file does not come back, the order would
//! fail too; the result says why in terms of Cloudflare settings ("Always Use HTTPS", redirect
//! rules, SSL mode, WAF challenges).
//!
//! The names and every redirect target are customer-controlled, so each hop is resolved here and
//! only fetched when all its addresses are public, pinned to exactly those (as the uptime monitor
//! and the S3 client do). At most `MAX_BODY` bytes of an answer are read.

use std::{
    net::{IpAddr, SocketAddr},
    time::Duration,
};

use serde::Serialize;

use super::{
    check_dns, get,
    ssl::{tls_blocking, tls_run},
};
use crate::core::{Actor, Core, CoreError, CoreResult, actions::Entry};

const MAX_REDIRECTS: usize = 10;
const MAX_BODY: usize = 4096;
/// The error of a hop that was not fetched. One text for "does not resolve" and "resolves to a
/// private address": the answer must not tell which internal names exist.
const NOT_PUBLIC: &str = "not connected: the name does not resolve to a public address";

/// Test-only (`scripts/e2e`): addresses and CIDR ranges the probe may fetch although they are not
/// public, comma or space separated. Only the service environment sets it (never a setting, API
/// field or tool), and it is ignored while certificates come from Let's Encrypt, so it does nothing
/// on a real server.
const TEST_RANGES_ENV: &str = "METRIAL_PROBE_TEST_RANGES";

/// One public name fetched.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ProbeCheck {
    pub name: String,
    pub url: String,
    /// The file came back with the right content.
    pub ok: bool,
    /// Last HTTP status.
    pub status: Option<u16>,
    /// Redirect targets, in order.
    pub redirects: Vec<String>,
    /// The answer came from Cloudflare (`cf-ray` / `server: cloudflare`).
    pub via_cloudflare: bool,
    /// Connection error or timeout.
    pub error: Option<String>,
    /// After a failure: this server itself serves the file for the name (asked directly over the
    /// scheme the public request ended on). `true` means the public request went elsewhere.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub served_here: Option<bool>,
    /// Why it failed, see [`hint_message`]; `null` when ok.
    pub hint: Option<&'static str>,
    /// The name itself resolves here to a non-public address (split-horizon DNS behind NAT, a
    /// hosts file entry): this server cannot check it, see [`ProbeResult::blocks_order`].
    #[serde(skip)]
    pub local_only: bool,
}

#[derive(Debug, Serialize)]
pub struct ProbeResult {
    pub domain: String,
    pub reachable: bool,
    pub behind_cloudflare: bool,
    pub checks: Vec<ProbeCheck>,
    /// The first failing check's hint.
    pub hint: Option<&'static str>,
    /// English explanation of `hint` (CLI, MCP, error messages).
    pub message: Option<String>,
}

impl ProbeResult {
    /// Whether no certificate must be ordered: a name's file did not come back. A name this
    /// server only resolves locally is left to Let's Encrypt, which resolves it publicly.
    pub(super) fn blocks_order(&self) -> bool {
        self.checks.is_empty() || self.checks.iter().any(|c| !c.ok && !c.local_only)
    }
}

/// Explanation of a hint code (the web UI translates the code itself).
pub fn hint_message(hint: &str) -> &'static str {
    match hint {
        "unreachable" => {
            "the name could not be reached over HTTP (port 80): check the DNS record and the firewall"
        }
        "cloudflare_challenge" => {
            "Cloudflare answered with a security challenge (WAF, Bot Fight Mode or Under Attack Mode): skip security for /.well-known/acme-challenge/ with a WAF custom rule"
        }
        "cloudflare_origin_tls" => {
            "Cloudflare redirected to HTTPS (Always Use HTTPS or a redirect rule) and could not use this server's certificate (SSL mode Full (strict)): add a Configuration Rule that turns off Always Use HTTPS for /.well-known/acme-challenge/*, or set the SSL mode to Full until the certificate is issued"
        }
        "cloudflare_origin_down" => {
            "Cloudflare could not reach this server (520-524): check that the record in Cloudflare points to this server and that ports 80/443 are open"
        }
        "redirect_rule" => {
            "a redirect sends /.well-known/acme-challenge/ to another host: exclude that path from Cloudflare redirect rules / Page Rules"
        }
        "always_https" => {
            "the request was redirected to HTTPS and the file did not come back: turn off Always Use HTTPS for /.well-known/acme-challenge/* (Configuration Rule) or remove the redirect"
        }
        "other_origin" => {
            "this server serves the file, but the public request for the name was answered by another server: point the name's A/AAAA record (in Cloudflare: the proxied record) to this server"
        }
        "other_server" => {
            "the file did not come back: the name is answered by another server (check the A/AAAA record in Cloudflare) or a cache/rule rewrites the path"
        }
        _ => "unexpected answer",
    }
}

/// Why one check failed.
fn classify(c: &ProbeCheck, domain_hosts: &[String]) -> Option<&'static str> {
    if c.ok {
        return None;
    }
    if c.error.is_some() && c.status.is_none() {
        return Some("unreachable");
    }
    let status = c.status.unwrap_or(0);
    let to_https = c.redirects.iter().any(|r| r.starts_with("https://"));
    let elsewhere = c.redirects.iter().any(|r| {
        reqwest::Url::parse(r)
            .ok()
            .and_then(|u| u.host_str().map(str::to_ascii_lowercase))
            .is_some_and(|h| !domain_hosts.contains(&h))
    });
    Some(match status {
        525 | 526 => "cloudflare_origin_tls",
        520..=524 => "cloudflare_origin_down",
        403 | 503 | 429 if c.via_cloudflare => "cloudflare_challenge",
        _ if elsewhere => "redirect_rule",
        // Served here when asked directly: whatever answered publicly is not this server (a
        // redirect to HTTPS is then not the reason).
        _ if c.served_here == Some(true) => "other_origin",
        _ if to_https => "always_https",
        0 if c.error.is_some() => "unreachable",
        _ => "other_server",
    })
}

/// The ranges of [`TEST_RANGES_ENV`] (`value`) that count with this ACME directory.
fn test_ranges(directory_url: &str, value: &str) -> Vec<String> {
    use crate::hosting::{
        security,
        tls::{LE_PRODUCTION, LE_STAGING},
    };
    if [LE_PRODUCTION, LE_STAGING].contains(&directory_url) {
        return Vec::new();
    }
    value
        .split([',', ' '])
        .filter(|s| !s.is_empty() && security::cidr(s).is_ok())
        .map(String::from)
        .collect()
}

/// The addresses of `url`'s host and whether the probe may connect to them: there is at least
/// one and `allowed` passes every one.
async fn resolve(
    url: &reqwest::Url,
    allowed: &(dyn Fn(IpAddr) -> bool + Sync),
) -> (Vec<SocketAddr>, bool) {
    let host = url.host_str().unwrap_or_default();
    let port = url.port_or_known_default().unwrap_or(80);
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    let addresses: Vec<SocketAddr> = tokio::time::timeout(
        Duration::from_secs(10),
        tokio::net::lookup_host((bare, port)),
    )
    .await
    .ok()
    .and_then(Result::ok)
    .map(Iterator::collect)
    .unwrap_or_default();
    let ok = !addresses.is_empty() && addresses.iter().all(|a| allowed(a.ip()));
    (addresses, ok)
}

/// A client that reaches `url`'s host at `addresses` only: no second lookup, no proxy, no
/// redirects of its own.
fn pinned(url: &reqwest::Url, addresses: &[SocketAddr]) -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        // Like Let's Encrypt: a redirect to HTTPS does not need a valid certificate yet.
        .danger_accept_invalid_certs(true)
        .user_agent(concat!(
            "metrial/",
            env!("CARGO_PKG_VERSION"),
            " (acme probe)"
        ))
        .resolve_to_addrs(url.host_str().unwrap_or_default(), addresses)
        .build()
}

/// At most `MAX_BODY` bytes of the body; the rest is never read.
async fn body_start(mut resp: reqwest::Response) -> String {
    let mut body = Vec::new();
    while body.len() < MAX_BODY {
        let Ok(Some(chunk)) = resp.chunk().await else {
            break;
        };
        body.extend_from_slice(&chunk[..chunk.len().min(MAX_BODY - body.len())]);
    }
    String::from_utf8_lossy(&body).into_owned()
}

/// Fetches the probe file through `name`, following redirects. `allowed` decides which addresses
/// may be connected to (production: [`crate::hosting::net::is_public`]).
async fn fetch_one(
    name: &str,
    token: &str,
    content: &str,
    allowed: &(dyn Fn(IpAddr) -> bool + Sync),
) -> ProbeCheck {
    let url = format!("http://{name}/.well-known/acme-challenge/{token}");
    let mut check = ProbeCheck {
        name: name.to_string(),
        url: url.clone(),
        ..Default::default()
    };
    let mut next = url;
    for hop in 0..=MAX_REDIRECTS {
        let Ok(target) = reqwest::Url::parse(&next) else {
            check.error = Some("invalid address".into());
            return check;
        };
        let (addresses, ok) = resolve(&target, allowed).await;
        if !ok {
            check.local_only = hop == 0 && !addresses.is_empty();
            check.error = Some(NOT_PUBLIC.into());
            return check;
        }
        let client = match pinned(&target, &addresses) {
            Ok(c) => c,
            Err(e) => {
                check.error = Some(e.to_string());
                return check;
            }
        };
        let resp = match client.get(target).send().await {
            Ok(r) => r,
            Err(e) => {
                // The innermost cause says what happened (DNS, refused, timeout).
                let mut msg = String::from(if e.is_timeout() {
                    "timeout"
                } else if e.is_connect() {
                    "connection failed"
                } else {
                    "request failed"
                });
                let mut source = std::error::Error::source(&e);
                while let Some(s) = source {
                    let text = s.to_string();
                    if !msg.ends_with(&text) {
                        msg = format!("{msg}: {text}");
                    }
                    source = s.source();
                }
                check.error = Some(msg);
                return check;
            }
        };
        check.status = Some(resp.status().as_u16());
        let h = resp.headers();
        check.via_cloudflare = h.contains_key("cf-ray")
            || h.get("server")
                .and_then(|v| v.to_str().ok())
                .is_some_and(|s| s.eq_ignore_ascii_case("cloudflare"));
        if h.contains_key("cf-mitigated") {
            check.status = Some(403);
            check.via_cloudflare = true;
            return check;
        }
        if resp.status().is_redirection() {
            let Some(target) = h
                .get("location")
                .and_then(|v| v.to_str().ok())
                .and_then(|l| resp.url().join(l).ok())
            else {
                check.error = Some("redirect without a location".into());
                return check;
            };
            // Let's Encrypt only follows redirects to http/https on the default ports.
            if !matches!(target.scheme(), "http" | "https")
                || target.port().is_some_and(|p| p != 80 && p != 443)
            {
                check.redirects.push(target.to_string());
                check.error =
                    Some("redirect to a scheme or port Let's Encrypt does not follow".into());
                return check;
            }
            check.redirects.push(target.to_string());
            next = target.to_string();
            continue;
        }
        if resp.status().is_success() {
            check.ok = body_start(resp).await.trim() == content;
        }
        return check;
    }
    check.error = Some("too many redirects".into());
    check
}

/// Whether this server's nginx serves the probe for `name` when asked directly (loopback, SNI
/// `name`, certificate not verified) over HTTPS or plain HTTP.
async fn served_here(name: &str, https: bool, token: &str, content: &str) -> bool {
    let (scheme, port) = if https { ("https", 443) } else { ("http", 80) };
    let Ok(client) = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .danger_accept_invalid_certs(true)
        .resolve(name, SocketAddr::from(([127, 0, 0, 1], port)))
        .build()
    else {
        return false;
    };
    let url = format!("{scheme}://{name}/.well-known/acme-challenge/{token}");
    match client.get(&url).send().await {
        Ok(r) if r.status().is_success() => body_start(r).await.trim() == content,
        _ => false,
    }
}

/// The names among `hosts` that have a DNS record now.
pub(super) async fn resolving_hosts(hosts: &[String]) -> Vec<String> {
    let mut ok = Vec::new();
    for h in hosts {
        if super::dns::resolves(h).await {
            ok.push(h.clone());
        }
    }
    ok
}

/// Puts a probe, fetches it through every public name of the domain and removes it again.
pub(super) async fn reachable(core: &Core, id: i64) -> CoreResult<ProbeResult> {
    let d = get(core, id).await?.domain;
    let behind = check_dns(core, id)
        .await
        .map(|c| c.behind_cloudflare)
        .unwrap_or(d.behind_cloudflare);
    let mut names = vec![d.name.clone()];
    // Like the order: `www.` only when it resolves (see `ssl::www_in_order`).
    let www = format!("www.{}", d.name);
    if d.www && super::dns::resolves(&www).await {
        names.push(www);
    }
    for h in resolving_hosts(&d.hosts).await {
        names.push(h);
    }
    let checks = probe_names(core, &names).await?;
    let hint = checks.iter().find_map(|c| c.hint);
    Ok(ProbeResult {
        domain: d.name,
        reachable: hint.is_none(),
        behind_cloudflare: behind,
        message: hint.map(|h| hint_message(h).to_string()),
        hint,
        checks,
    })
}

/// Puts a probe file, fetches it through each of `names` (hints classified against them) and
/// removes it again.
async fn probe_names(core: &Core, names: &[String]) -> CoreResult<Vec<ProbeCheck>> {
    let host = core.host();
    let probe = tls_blocking(move || host.tls_probe_put()).await?;
    let extra = test_ranges(
        &core.hosting.acme_directory_url,
        &std::env::var(TEST_RANGES_ENV).unwrap_or_default(),
    );
    let allowed = |ip: IpAddr| {
        crate::hosting::net::is_public(ip)
            || extra
                .iter()
                .any(|r| crate::hosting::security::contains(r, ip))
    };
    let mut checks = Vec::new();
    for n in names {
        let mut c = fetch_one(n, &probe.token, &probe.content, &allowed).await;
        if !c.ok && c.status.is_some() {
            let https = c
                .redirects
                .last()
                .is_some_and(|r| r.starts_with("https://"));
            c.served_here = Some(served_here(n, https, &probe.token, &probe.content).await);
        }
        c.hint = classify(&c, names);
        checks.push(c);
    }
    let host = core.host();
    let token = probe.token.clone();
    if let Err(e) = tls_run(move || host.tls_probe_remove(&token)).await {
        eprintln!("tls: cannot remove probe {}: {e}", probe.token);
    }
    Ok(checks)
}

/// Whether Let's Encrypt's HTTP-01 request for `name` alone reaches this server's challenge
/// folder (directly or through Cloudflare): the probe for one name, e.g. `webmail.<domain>`.
pub(crate) async fn name_reachable(core: &Core, name: &str) -> CoreResult<ProbeResult> {
    let checks = probe_names(core, &[name.to_string()]).await?;
    let hint = checks.iter().find_map(|c| c.hint);
    Ok(ProbeResult {
        domain: name.to_string(),
        reachable: hint.is_none() && !checks.is_empty(),
        behind_cloudflare: checks.iter().any(|c| c.via_cloudflare),
        message: hint.map(|h| hint_message(h).to_string()),
        hint,
        checks,
    })
}

/// The error an order gets when the probe failed.
pub(super) fn unreachable_error(r: &ProbeResult) -> CoreError {
    let failing = r
        .checks
        .iter()
        .find(|c| !c.ok)
        .map(|c| match (c.status, &c.error) {
            (Some(s), _) => format!("{} (HTTP {s})", c.name),
            (None, Some(e)) => format!("{} ({e})", c.name),
            _ => c.name.clone(),
        })
        .unwrap_or_default();
    CoreError::invalid(format!(
        "Let's Encrypt cannot reach the challenge file through {failing}: {}",
        r.message.as_deref().unwrap_or("unexpected answer")
    ))
}

/// Checks that Let's Encrypt's HTTP-01 request will reach this server (`ssl.probe`).
pub async fn probe(core: &Core, actor: &Actor, id: i64) -> CoreResult<ProbeResult> {
    crate::core::access::domain(core, actor, id).await?;
    let mut log = Entry::new("ssl.probe");
    log.set_target("domain", id);
    let result = async {
        let d = get(core, id).await?.domain;
        log.label(&d.name);
        log.set_subscription(d.subscription_id);
        if d.tailnet_only {
            return Err(CoreError::conflict(format!(
                "{} is private: no request from outside reaches it, so there is nothing to check",
                d.name
            )));
        }
        let r = reachable(core, id).await?;
        log.detail("reachable", r.reachable);
        log.detail("behind_cloudflare", r.behind_cloudflare);
        if let Some(h) = r.hint {
            log.detail("hint", h);
        }
        Ok(r)
    }
    .await;
    log.finish(core, actor, result).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// An HTTP server on loopback that answers every request with `head`, then `body`, then up to
    /// `padding` MiB of spaces, and leaves the connection open. Returns its `ip:port`.
    async fn serve(head: &'static str, body: &'static str, padding: usize) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut request = [0; 2048];
                let _ = socket.read(&mut request).await;
                let _ = socket.write_all(head.as_bytes()).await;
                let _ = socket.write_all(body.as_bytes()).await;
                let spaces = vec![b' '; 1 << 20];
                for _ in 0..padding {
                    if socket.write_all(&spaces).await.is_err() {
                        break;
                    }
                }
                tokio::time::sleep(Duration::from_secs(60)).await;
            }
        });
        addr
    }

    /// Stands in for "public" in the tests: only 127.0.0.1.
    fn only_test_server(ip: IpAddr) -> bool {
        ip == IpAddr::from([127, 0, 0, 1])
    }

    #[test]
    fn test_ranges_never_count_with_lets_encrypt() {
        use crate::hosting::tls::{LE_PRODUCTION, LE_STAGING};
        let value = "172.27.0.2/32, 172.27.0.3 nonsense 10.0.0.0/99";
        assert_eq!(
            test_ranges("https://pebble:14000/dir", value),
            ["172.27.0.2/32", "172.27.0.3"]
        );
        assert!(test_ranges("https://pebble:14000/dir", "").is_empty());
        assert!(test_ranges(LE_PRODUCTION, value).is_empty());
        assert!(test_ranges(LE_STAGING, value).is_empty());
    }

    #[tokio::test]
    async fn a_name_resolving_to_a_local_address_is_never_connected_to() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        for name in [format!("127.0.0.1:{port}"), format!("localhost:{port}")] {
            let c = fetch_one(&name, "t", "c", &crate::hosting::net::is_public).await;
            assert_eq!(c.error.as_deref(), Some(NOT_PUBLIC), "{name}");
            assert!(c.local_only && c.status.is_none() && !c.ok, "{name}: {c:?}");
        }
        assert!(listener.accept().is_err(), "the probe connected");
    }

    #[tokio::test]
    async fn every_redirect_hop_is_checked() {
        for head in [
            "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.2/x\r\nContent-Length: 0\r\n\r\n",
            "HTTP/1.1 302 Found\r\nLocation: http://169.254.169.254/latest/\r\nContent-Length: 0\r\n\r\n",
            "HTTP/1.1 302 Found\r\nLocation: https://[::1]/\r\nContent-Length: 0\r\n\r\n",
        ] {
            let name = serve(head, "", 0).await;
            let c = fetch_one(&name, "t", "c", &only_test_server).await;
            assert_eq!(c.error.as_deref(), Some(NOT_PUBLIC), "{head}");
            assert_eq!((c.status, c.redirects.len()), (Some(302), 1), "{head}");
            // A redirect into the local network is a failure, not "cannot be checked".
            assert!(!c.local_only, "{head}");
        }
    }

    #[tokio::test]
    async fn only_the_start_of_an_answer_is_read() {
        let name = serve(
            "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n",
            "content",
            64,
        )
        .await;
        let started = std::time::Instant::now();
        let c = fetch_one(&name, "t", "content", &only_test_server).await;
        assert!(c.ok, "{c:?}");
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_name_only_resolved_locally_is_left_to_lets_encrypt() {
        let result = |checks| ProbeResult {
            domain: "a.test".into(),
            reachable: false,
            behind_cloudflare: false,
            checks,
            hint: Some("unreachable"),
            message: None,
        };
        let local = ProbeCheck {
            local_only: true,
            ..check(None, &[], false)
        };
        let down = check(None, &[], false);
        assert!(!result(vec![local.clone()]).blocks_order());
        assert!(result(vec![local, down]).blocks_order());
        assert!(result(Vec::new()).blocks_order());
    }

    fn check(status: Option<u16>, redirects: &[&str], cf: bool) -> ProbeCheck {
        ProbeCheck {
            name: "a.test".into(),
            status,
            redirects: redirects.iter().map(|s| s.to_string()).collect(),
            via_cloudflare: cf,
            ..Default::default()
        }
    }

    #[test]
    fn failures_are_explained() {
        let hosts = vec!["a.test".to_string(), "www.a.test".to_string()];
        let ok = ProbeCheck {
            ok: true,
            ..check(Some(200), &[], true)
        };
        assert_eq!(classify(&ok, &hosts), None);
        let down = ProbeCheck {
            error: Some("timeout".into()),
            ..check(None, &[], false)
        };
        assert_eq!(classify(&down, &hosts), Some("unreachable"));
        let https = ["https://a.test/.well-known/acme-challenge/x"];
        assert_eq!(
            classify(&check(Some(526), &https, true), &hosts),
            Some("cloudflare_origin_tls")
        );
        assert_eq!(
            classify(&check(Some(522), &[], true), &hosts),
            Some("cloudflare_origin_down")
        );
        assert_eq!(
            classify(&check(Some(403), &[], true), &hosts),
            Some("cloudflare_challenge")
        );
        assert_eq!(
            classify(&check(Some(404), &https, true), &hosts),
            Some("always_https")
        );
        assert_eq!(
            classify(&check(Some(200), &["https://other.test/"], true), &hosts),
            Some("redirect_rule")
        );
        assert_eq!(
            classify(&check(Some(404), &[], false), &hosts),
            Some("other_server")
        );
        // Redirected to HTTPS and 404 publicly, but this server serves the file over HTTPS:
        // Cloudflare sends the name to another origin (not "Always Use HTTPS").
        let elsewhere = ProbeCheck {
            served_here: Some(true),
            ..check(Some(404), &https, true)
        };
        assert_eq!(classify(&elsewhere, &hosts), Some("other_origin"));
        let not_here = ProbeCheck {
            served_here: Some(false),
            ..check(Some(404), &https, true)
        };
        assert_eq!(classify(&not_here, &hosts), Some("always_https"));
        for h in [
            "other_origin",
            "unreachable",
            "cloudflare_challenge",
            "cloudflare_origin_tls",
            "cloudflare_origin_down",
            "redirect_rule",
            "always_https",
            "other_server",
        ] {
            assert_ne!(hint_message(h), "unexpected answer", "{h}");
        }
    }
}
