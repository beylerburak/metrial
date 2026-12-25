//! Downloads for updates: HTTPS only (redirects included), size and time limits, and nothing
//! that identifies the server: a `metrial/<version>` User-Agent, no cookies, no Referer, no query.

use std::{path::Path, time::Duration};

use reqwest::{Client, Url, redirect};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use super::manifest::{
    self, Asset, MAX_MANIFEST_BYTES, MAX_SIGNATURE_BYTES, Manifest, Source, Version,
};

const USER_AGENT: &str = concat!("metrial/", env!("CARGO_PKG_VERSION"));
const LIST_TIMEOUT: Duration = Duration::from_secs(15);
const ASSET_TIMEOUT: Duration = Duration::from_secs(600);
/// The release binary is a few tens of megabytes.
const MAX_ASSET_BYTES: u64 = 256 * 1024 * 1024;

/// A verified manifest with the bytes it was read from (kept, so a cached copy is verified again).
pub struct Fetched {
    pub bytes: Vec<u8>,
    pub signature: String,
    pub manifest: Manifest,
}

fn client(source: &Source, timeout: Duration) -> Result<Client, String> {
    let policy = source.clone();
    Client::builder()
        .user_agent(USER_AGENT)
        .referer(false)
        .redirect(redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() >= 8 {
                attempt.error("too many redirects")
            } else if !policy.allows(attempt.url()) {
                attempt.error("redirected to an address that is not HTTPS")
            } else {
                attempt.follow()
            }
        }))
        .connect_timeout(Duration::from_secs(10))
        .timeout(timeout)
        .build()
        .map_err(|e| describe(&e))
}

/// The error and its causes, without the URL (a redirect target may carry a download token).
fn describe(e: &reqwest::Error) -> String {
    let mut out = if e.is_timeout() {
        "timed out".to_string()
    } else if let Some(status) = e.status() {
        format!("HTTP {status}")
    } else {
        "request failed".to_string()
    };
    let mut cause = std::error::Error::source(e);
    while let Some(inner) = cause {
        out.push_str(&format!(": {inner}"));
        cause = inner.source();
    }
    out
}

async fn get(client: &Client, source: &Source, url: &str) -> Result<reqwest::Response, String> {
    let url = Url::parse(url)
        .ok()
        .filter(|url| source.allows(url))
        .ok_or("the address is not HTTPS")?;
    client
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| describe(&e))
}

async fn small(client: &Client, source: &Source, url: &str, max: usize) -> Result<Vec<u8>, String> {
    let mut response = get(client, source, url).await?;
    let mut out = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| describe(&e))? {
        if out.len() + chunk.len() > max {
            return Err("the answer is too large".into());
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

async fn manifest_at(client: &Client, source: &Source, url: &str) -> Result<Fetched, String> {
    let bytes = small(client, source, url, MAX_MANIFEST_BYTES).await?;
    let signature = small(client, source, &format!("{url}.sig"), MAX_SIGNATURE_BYTES).await?;
    let signature = String::from_utf8(signature)
        .map_err(|_| "the signature is not text".to_string())?
        .trim()
        .to_string();
    let manifest = manifest::verify(&bytes, &signature, source)?;
    Ok(Fetched {
        bytes,
        signature,
        manifest,
    })
}

/// The first address that gives a validly signed list whose newest release is not below
/// `at_least` (the newest one seen before: an older list never replaces a newer one).
pub async fn manifest(source: &Source, at_least: Option<Version>) -> Result<Fetched, String> {
    let client = client(source, LIST_TIMEOUT)?;
    let mut errors = Vec::new();
    for url in &source.urls {
        let host = Url::parse(url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .unwrap_or_else(|| "update server".into());
        match manifest_at(&client, source, url).await {
            Ok(found) => match at_least {
                Some(seen) if found.manifest.newest().version < seen => errors.push(format!(
                    "{host}: offered an older release list (newest {}, already seen {seen})",
                    found.manifest.newest().version
                )),
                _ => return Ok(found),
            },
            Err(e) => errors.push(format!("{host}: {e}")),
        }
    }
    Err(errors.join("; "))
}

/// Downloads `asset` into the new file `to` and checks its SHA-256.
pub async fn asset(source: &Source, asset: &Asset, to: &Path) -> Result<(), String> {
    let client = client(source, ASSET_TIMEOUT)?;
    let mut response = get(&client, source, &asset.url)
        .await
        .map_err(|e| format!("download: {e}"))?;
    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o700)
        .open(to)
        .await
        .map_err(|e| format!("download: {e}"))?;
    let mut sha256 = Sha256::new();
    let mut size = 0u64;
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| format!("download: {}", describe(&e)))?
    {
        size += chunk.len() as u64;
        if size > MAX_ASSET_BYTES {
            return Err("download: the file is too large".into());
        }
        sha256.update(&chunk);
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("download: {e}"))?;
    }
    file.flush().await.map_err(|e| format!("download: {e}"))?;
    let actual: String = sha256
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if !actual.eq_ignore_ascii_case(&asset.sha256) {
        return Err("SHA-256 checksum does not match the signed release list".into());
    }
    Ok(())
}
