//! Small path-style S3 client. Settings come from a destination (credentials stored encrypted)
//! or the service environment; response errors deliberately omit request URLs, headers and server
//! response bodies.
use reqwest::{Client, Method};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io;
use std::net::{IpAddr, SocketAddr};
use tokio::io::AsyncReadExt;
fn err(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}
fn hex(bytes: impl AsRef<[u8]>) -> String {
    bytes.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}
fn hash(bytes: &[u8]) -> String {
    hex(Sha256::digest(bytes))
}
fn hmac(key: &[u8], message: &[u8]) -> Vec<u8> {
    let mut k = [0; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    inner.update(k.map(|b| b ^ 0x36));
    inner.update(message);
    let mut outer = Sha256::new();
    outer.update(k.map(|b| b ^ 0x5c));
    outer.update(inner.finalize());
    outer.finalize().to_vec()
}
fn signature(secret: &str, date: &str, region: &str, canonical: &str) -> String {
    let day = &date[..8];
    let scope = format!("{day}/{region}/s3/aws4_request");
    let key = hmac(format!("AWS4{secret}").as_bytes(), day.as_bytes());
    let key = hmac(&key, region.as_bytes());
    let key = hmac(&key, b"s3");
    let key = hmac(&key, b"aws4_request");
    hex(hmac(
        &key,
        format!(
            "AWS4-HMAC-SHA256\n{date}\n{scope}\n{}",
            hash(canonical.as_bytes())
        )
        .as_bytes(),
    ))
}
fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
fn xml_tag(xml: &str, tag: &str) -> io::Result<String> {
    let a = format!("<{tag}>");
    let b = format!("</{tag}>");
    let text = xml
        .split_once(&a)
        .and_then(|(_, s)| s.split_once(&b).map(|(v, _)| v))
        .ok_or_else(|| err("invalid S3 XML response"))?;
    Ok(text
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&"))
}
/// Who vouches for an endpoint. `Trusted` (the admin, the service environment) may point at a
/// LAN MinIO or any other private address. `Customer` endpoints are customer input and must be
/// public HTTPS hosts: the panel's network position (loopback, cloud metadata, RFC 1918 services)
/// is never reachable through them, and upstream errors are not echoed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trust {
    Trusted,
    Customer,
}
impl Trust {
    /// The rule for a destination: owned by a customer (`customer_id` set) means `Customer`.
    pub fn of_owner(customer_id: Option<i64>) -> Self {
        if customer_id.is_some() {
            Self::Customer
        } else {
            Self::Trusted
        }
    }
}
/// The endpoint's host as an IP literal, if it is one (`[::1]` brackets removed).
fn ip_literal(host: &str) -> Option<IpAddr> {
    host.trim_start_matches('[')
        .trim_end_matches(']')
        .parse()
        .ok()
}
/// True when there is at least one address and every one is public.
fn all_public(addresses: &[SocketAddr]) -> bool {
    !addresses.is_empty()
        && addresses
            .iter()
            .all(|a| crate::hosting::net::is_public(a.ip()))
}
/// Resolves the endpoint now and returns its addresses, refusing the endpoint when any of them
/// is not public. Callers pin the connection to the returned addresses.
async fn public_addresses(endpoint: &str) -> io::Result<Vec<SocketAddr>> {
    let url = reqwest::Url::parse(endpoint).map_err(|_| err("invalid S3 endpoint"))?;
    let host = url.host_str().ok_or_else(|| err("invalid S3 endpoint"))?;
    let port = url.port_or_known_default().unwrap_or(443);
    let addresses: Vec<SocketAddr> = match ip_literal(host) {
        Some(ip) => vec![SocketAddr::new(ip, port)],
        None => tokio::time::timeout(
            std::time::Duration::from_secs(10),
            tokio::net::lookup_host((host, port)),
        )
        .await
        .map_err(|_| err("S3 endpoint host did not resolve"))?
        .map_err(|_| err("S3 endpoint host did not resolve"))?
        .collect(),
    };
    if addresses.is_empty() {
        return Err(err("S3 endpoint host did not resolve"));
    }
    if !all_public(&addresses) {
        return Err(err(
            "S3 endpoint must resolve to public addresses (private, loopback and link-local hosts are not allowed)",
        ));
    }
    Ok(addresses)
}
#[derive(Clone)]
pub struct S3 {
    client: Client,
    trust: Trust,
    endpoint: String,
    bucket: String,
    prefix: String,
    region: String,
    access: String,
    secret: String,
}
/// Connection settings of one bucket; `secret_key` never leaves the panel.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct S3Config {
    pub endpoint: String,
    pub bucket: String,
    #[serde(default)]
    pub prefix: String,
    #[serde(default)]
    pub region: String,
    pub access_key: String,
    #[serde(default)]
    pub secret_key: String,
}
impl S3Config {
    pub fn from_env() -> io::Result<Self> {
        let get = |k: &str| {
            std::env::var(format!("METRIAL_BACKUP_S3_{k}"))
                .map_err(|_| err(format!("missing backup S3 {k}")))
        };
        Ok(Self {
            endpoint: get("ENDPOINT")?,
            bucket: get("BUCKET")?,
            prefix: get("PREFIX").unwrap_or_default(),
            region: get("REGION").unwrap_or_default(),
            access_key: get("ACCESS_KEY")?,
            secret_key: get("SECRET_KEY")?,
        })
    }
    /// Checks and normalizes the settings (origin-only endpoint, bucket and prefix characters)
    /// and applies the rule of `trust`: customer endpoints must use https. (The address
    /// check needs DNS: `check_endpoint`.)
    pub fn validate_for(self, trust: Trust) -> io::Result<Self> {
        let cfg = self.validate_common()?;
        if trust == Trust::Customer
            && reqwest::Url::parse(&cfg.endpoint).is_ok_and(|u| u.scheme() != "https")
        {
            return Err(err("S3 endpoint must use https"));
        }
        Ok(cfg)
    }
    /// For a customer endpoint: resolves the host now and refuses non-public addresses. Does
    /// nothing for `Trusted` endpoints. Every use checks again (see `S3::request`).
    pub async fn check_endpoint(&self, trust: Trust) -> io::Result<()> {
        if trust == Trust::Customer {
            public_addresses(&self.endpoint).await?;
        }
        Ok(())
    }
    fn validate_common(mut self) -> io::Result<Self> {
        let u = reqwest::Url::parse(&self.endpoint).map_err(|_| err("invalid S3 endpoint"))?;
        if !["https", "http"].contains(&u.scheme())
            || !u.username().is_empty()
            || u.password().is_some()
            || u.query().is_some()
            || u.fragment().is_some()
            || u.path() != "/"
            || u.host_str().is_none()
        {
            return Err(err("S3 endpoint must be an HTTP(S) origin"));
        }
        self.endpoint = self.endpoint.trim_end_matches('/').to_string();
        if self.bucket.is_empty()
            || self.bucket.len() > 63
            || !self
                .bucket
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b".-".contains(&b))
        {
            return Err(err("invalid S3 bucket"));
        }
        self.prefix = self.prefix.trim_matches('/').to_string();
        if self.prefix.len() > 200
            || !self
                .prefix
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_./".contains(&b))
            || self.prefix.split('/').any(|p| p == ".." || p == ".")
            || self.prefix.contains("//")
        {
            return Err(err("invalid S3 prefix"));
        }
        if self.region.is_empty() {
            self.region = "us-east-1".into();
        }
        if self.region.len() > 40
            || !self
                .region
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(err("invalid S3 region"));
        }
        let key_ok =
            |k: &str| !k.is_empty() && k.len() <= 256 && k.bytes().all(|b| b.is_ascii_graphic());
        if !key_ok(&self.access_key) || !key_ok(&self.secret_key) {
            return Err(err("invalid S3 access or secret key"));
        }
        Ok(self)
    }
}
impl S3 {
    pub fn from_env() -> io::Result<Self> {
        Self::new(S3Config::from_env()?)
    }
    pub fn new(cfg: S3Config) -> io::Result<Self> {
        Self::with_trust(cfg, Trust::Trusted)
    }
    pub fn with_trust(cfg: S3Config, trust: Trust) -> io::Result<Self> {
        let cfg = cfg.validate_for(trust)?;
        Ok(Self {
            trust,
            client: Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(std::time::Duration::from_secs(3600))
                .build()
                .map_err(|_| err("S3 HTTP client"))?,
            endpoint: cfg.endpoint,
            bucket: cfg.bucket,
            prefix: cfg.prefix,
            region: cfg.region,
            access: cfg.access_key,
            secret: cfg.secret_key,
        })
    }
    /// A copy whose objects live below `sub` (inside the configured prefix).
    pub fn below(&self, sub: &str) -> Self {
        let mut s = self.clone();
        let sub = sub.trim_matches('/');
        s.prefix = match (s.prefix.is_empty(), sub.is_empty()) {
            (_, true) => s.prefix,
            (true, false) => sub.to_string(),
            (false, false) => format!("{}/{sub}", s.prefix),
        };
        s
    }
    fn object(&self, name: &str) -> String {
        if self.prefix.is_empty() {
            name.to_string()
        } else {
            format!("{}/{name}", self.prefix)
        }
    }
    fn key(&self, id: i64) -> String {
        format!(
            "{}{id}.tar.zst",
            if self.prefix.is_empty() {
                String::new()
            } else {
                format!("{}/", self.prefix)
            }
        )
    }
    async fn request(
        &self,
        method: Method,
        key: &str,
        query: &[(&str, String)],
        body: Vec<u8>,
    ) -> io::Result<reqwest::Response> {
        let uri = format!(
            "/{}/{}",
            encode(&self.bucket),
            key.split('/').map(encode).collect::<Vec<_>>().join("/")
        );
        let mut q: Vec<_> = query.iter().map(|(k, v)| (encode(k), encode(v))).collect();
        q.sort();
        let query = q
            .into_iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("&");
        let url = format!("{}{uri}?{query}", self.endpoint);
        let parsed = reqwest::Url::parse(&url).map_err(err)?;
        let host = match parsed.port() {
            Some(p) => format!(
                "{}:{p}",
                parsed.host_str().ok_or_else(|| err("missing S3 host"))?
            ),
            None => parsed
                .host_str()
                .ok_or_else(|| err("missing S3 host"))?
                .to_string(),
        };
        let date = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
        let payload = hash(&body);
        let headers = BTreeMap::from([
            ("host", host),
            ("x-amz-content-sha256", payload.clone()),
            ("x-amz-date", date.clone()),
        ]);
        let names = headers.keys().copied().collect::<Vec<_>>().join(";");
        let canonical_headers = headers
            .iter()
            .map(|(k, v)| format!("{k}:{v}\n"))
            .collect::<String>();
        let canonical =
            format!("{method}\n{uri}\n{query}\n{canonical_headers}\n{names}\n{payload}");
        let sig = signature(&self.secret, &date, &self.region, &canonical);
        let auth = format!(
            "AWS4-HMAC-SHA256 Credential={}/{}/{}/s3/aws4_request, SignedHeaders={}, Signature={}",
            self.access,
            &date[..8],
            self.region,
            names,
            sig
        );
        let client = match self.trust {
            Trust::Trusted => self.client.clone(),
            // Resolved and checked on every request, then pinned: a name that answers with a
            // public address at creation and a private one later (DNS rebinding) is refused.
            Trust::Customer => {
                let addresses = public_addresses(&self.endpoint).await?;
                let mut builder = Client::builder()
                    .no_proxy()
                    .redirect(reqwest::redirect::Policy::none())
                    .connect_timeout(std::time::Duration::from_secs(15))
                    .timeout(std::time::Duration::from_secs(3600));
                if ip_literal(parsed.host_str().unwrap_or_default()).is_none() {
                    builder = builder.resolve_to_addrs(
                        parsed.host_str().ok_or_else(|| err("missing S3 host"))?,
                        &addresses,
                    );
                }
                builder.build().map_err(|_| err("S3 HTTP client"))?
            }
        };
        let mut request = client
            .request(method, &url)
            .header("authorization", auth)
            .body(body);
        for (k, v) in headers {
            request = request.header(k, v);
        }
        let response = request.send().await.map_err(|_| err("S3 request failed"))?;
        if !response.status().is_success() {
            // A customer must not learn what another service answered: a status code is a
            // port and HTTP-service oracle when the endpoint is theirs to choose.
            return Err(match self.trust {
                Trust::Trusted => err(format!("S3 HTTP {}", response.status().as_u16())),
                Trust::Customer => {
                    err("the S3 endpoint rejected the request: check the endpoint, bucket and keys")
                }
            });
        }
        Ok(response)
    }
    async fn text(response: reqwest::Response) -> io::Result<String> {
        if response.content_length().is_some_and(|n| n > 1024 * 1024) {
            return Err(err("S3 XML response too large"));
        }
        let mut response = response;
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| err("S3 response failed"))?
        {
            if bytes.len() + chunk.len() > 1024 * 1024 {
                return Err(err("S3 XML response too large"));
            }
            bytes.extend_from_slice(&chunk);
        }
        String::from_utf8(bytes).map_err(err)
    }
    /// Bounded 8 MiB parts; aborts multipart upload on every error.
    /// Uploads `path` as object `name` (below the prefix).
    pub async fn put_object(&self, name: &str, path: &std::path::Path) -> io::Result<()> {
        self.put_key(self.object(name), path).await
    }
    async fn put_key(&self, key: String, path: &std::path::Path) -> io::Result<()> {
        let response = self
            .request(
                Method::POST,
                &key,
                &[("uploads", String::new())],
                Vec::new(),
            )
            .await?;
        let upload = xml_tag(&Self::text(response).await?, "UploadId")?;
        let result = async {
            let mut file = tokio::fs::File::open(path).await?;
            let mut parts = String::new();
            let mut index = 1;
            loop {
                let mut buffer = vec![0; 8 * 1024 * 1024];
                let mut n = 0;
                while n < buffer.len() {
                    let count = file.read(&mut buffer[n..]).await?;
                    if count == 0 {
                        break;
                    }
                    n += count;
                }
                if n == 0 {
                    break;
                }
                buffer.truncate(n);
                if index > 10000 {
                    return Err(err("S3 multipart part limit"));
                }
                let response = self
                    .request(
                        Method::PUT,
                        &key,
                        &[
                            ("partNumber", index.to_string()),
                            ("uploadId", upload.clone()),
                        ],
                        buffer,
                    )
                    .await?;
                let etag = response
                    .headers()
                    .get("etag")
                    .and_then(|v| v.to_str().ok())
                    .ok_or_else(|| err("S3 missing ETag"))?;
                let etag = etag
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;")
                    .replace('"', "&quot;");
                parts.push_str(&format!(
                    "<Part><PartNumber>{index}</PartNumber><ETag>{etag}</ETag></Part>"
                ));
                index += 1;
            }
            let response = self
                .request(
                    Method::POST,
                    &key,
                    &[("uploadId", upload.clone())],
                    format!("<CompleteMultipartUpload>{parts}</CompleteMultipartUpload>")
                        .into_bytes(),
                )
                .await?;
            let xml = Self::text(response).await?;
            if xml.contains("<Error>") {
                return Err(err("S3 multipart completion failed"));
            }
            Ok(())
        }
        .await;
        if result.is_err() {
            let _ = self
                .request(Method::DELETE, &key, &[("uploadId", upload)], Vec::new())
                .await;
        }
        result
    }
    /// Downloads to a new file of at most `max` bytes.
    pub async fn get(&self, id: i64, path: &std::path::Path, max: u64) -> io::Result<()> {
        self.get_key(&self.key(id), path, max).await
    }
    pub async fn get_object(&self, name: &str, path: &std::path::Path, max: u64) -> io::Result<()> {
        self.get_key(&self.object(name), path, max).await
    }
    async fn get_key(&self, key: &str, path: &std::path::Path, max: u64) -> io::Result<()> {
        let response = self.request(Method::GET, key, &[], Vec::new()).await?;
        super::save_download(response, path, max, "S3").await
    }
    pub async fn delete(&self, id: i64) -> io::Result<()> {
        self.request(Method::DELETE, &self.key(id), &[], Vec::new())
            .await?;
        Ok(())
    }
    pub async fn delete_object(&self, name: &str) -> io::Result<()> {
        self.request(Method::DELETE, &self.object(name), &[], Vec::new())
            .await?;
        Ok(())
    }
    /// One small object in a single PUT.
    pub async fn put_bytes(&self, name: &str, data: Vec<u8>) -> io::Result<()> {
        self.request(Method::PUT, &self.object(name), &[], data)
            .await?;
        Ok(())
    }
    /// One small object (at most `max` bytes).
    pub async fn get_bytes(&self, name: &str, max: usize) -> io::Result<Vec<u8>> {
        let mut response = self
            .request(Method::GET, &self.object(name), &[], Vec::new())
            .await?;
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| err("S3 download interrupted"))?
        {
            if bytes.len() + chunk.len() > max {
                return Err(err("S3 object too large"));
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    }
    /// Objects directly or deeper below `dir` (relative names and sizes), all pages.
    pub async fn list_objects(&self, dir: &str) -> io::Result<Vec<(String, u64)>> {
        let base = self.object(dir.trim_matches('/'));
        let prefix = if base.is_empty() {
            String::new()
        } else {
            format!("{base}/")
        };
        let mut out = Vec::new();
        let mut token: Option<String> = None;
        let mut pages = 0;
        loop {
            pages += 1;
            super::within_listing(out.len(), pages)?;
            let mut q = vec![("list-type", "2".to_string()), ("prefix", prefix.clone())];
            if let Some(t) = &token {
                q.push(("continuation-token", t.clone()));
            }
            let xml = Self::text(self.request(Method::GET, "", &q, Vec::new()).await?).await?;
            for block in xml.split("<Contents>").skip(1) {
                let key = xml_tag(block, "Key")?;
                let size = xml_tag(block, "Size")?.parse::<u64>().unwrap_or(0);
                if let Some(rel) = key.strip_prefix(&prefix) {
                    out.push((rel.to_string(), size));
                }
            }
            super::within_listing(out.len(), pages)?;
            if xml.contains("<IsTruncated>true</IsTruncated>") {
                token = Some(xml_tag(&xml, "NextContinuationToken")?);
            } else {
                return Ok(out);
            }
        }
    }
    pub async fn list(&self) -> io::Result<String> {
        Self::text(
            self.request(
                Method::GET,
                "",
                &[("list-type", "2".into()), ("prefix", self.prefix.clone())],
                Vec::new(),
            )
            .await?,
        )
        .await
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aws_get_object_vector() {
        // https://docs.aws.amazon.com/AmazonS3/latest/API/sig-v4-header-based-auth.html
        let canonical = "GET\n/test.txt\n\nhost:examplebucket.s3.amazonaws.com\nrange:bytes=0-9\nx-amz-content-sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855\nx-amz-date:20130524T000000Z\n\nhost;range;x-amz-content-sha256;x-amz-date\ne3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        assert_eq!(
            signature(
                "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
                "20130524T000000Z",
                "us-east-1",
                canonical
            ),
            "f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41"
        );
        assert_eq!(encode("a b/+é"), "a%20b%2F%2B%C3%A9");
    }
    fn cfg(endpoint: &str) -> S3Config {
        S3Config {
            endpoint: endpoint.into(),
            bucket: "backups".into(),
            access_key: "key".into(),
            secret_key: "secret".into(),
            ..S3Config::default()
        }
    }
    /// A bucket whose owner answers one download with `headers` and then `chunks` times 64 KiB
    /// (chunked when `headers` names no length).
    fn hostile_bucket(headers: &'static str, chunks: usize) -> S3 {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut c, _) = listener.accept().unwrap();
            let _ = c.read(&mut [0u8; 4096]);
            let head = format!("HTTP/1.1 200 OK\r\nConnection: close\r\n{headers}\r\n\r\n");
            let chunked = headers.contains("chunked");
            let data = vec![0u8; 64 * 1024];
            let _ = c.write_all(head.as_bytes());
            for _ in 0..chunks {
                let sent = if chunked {
                    c.write_all(b"10000\r\n")
                        .and_then(|()| c.write_all(&data))
                        .and_then(|()| c.write_all(b"\r\n"))
                } else {
                    c.write_all(&data)
                };
                if sent.is_err() {
                    return;
                }
            }
            if chunked {
                let _ = c.write_all(b"0\r\n\r\n");
            }
        });
        S3::new(cfg(&endpoint)).unwrap()
    }

    /// A bucket whose owner says every listing page is the first of more.
    #[tokio::test]
    async fn a_listing_that_never_ends_is_given_up() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for c in listener.incoming() {
                let Ok(mut c) = c else { return };
                let _ = c.read(&mut [0u8; 4096]);
                let body = "<ListBucketResult><IsTruncated>true</IsTruncated>\
                            <NextContinuationToken>again</NextContinuationToken></ListBucketResult>";
                let _ = c.write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                        body.len()
                    )
                    .as_bytes(),
                );
            }
        });
        let s3 = S3::new(cfg(&endpoint)).unwrap();
        let e = s3.list_objects("data").await.unwrap_err();
        assert!(e.to_string().contains("more objects"), "{e}");
    }

    #[tokio::test]
    async fn a_download_stops_at_its_limit_and_leaves_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("download");
        let max = 1 << 20;
        // A stream that never ends, and a length that says it is too large.
        for (headers, chunks) in [
            ("Transfer-Encoding: chunked", usize::MAX),
            ("Content-Length: 1099511627776", usize::MAX),
        ] {
            let got = hostile_bucket(headers, chunks)
                .get_object("a.tar.zst", &path, max)
                .await;
            let message = got.unwrap_err().to_string();
            assert!(message.contains("larger than expected"), "{message}");
            assert!(!path.exists());
        }
        // Exactly the limit is a whole download.
        hostile_bucket("Transfer-Encoding: chunked", 16)
            .get_object("a.tar.zst", &path, max)
            .await
            .unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().len(), max);
    }

    #[test]
    fn owner_decides_the_trust() {
        assert_eq!(Trust::of_owner(None), Trust::Trusted);
        assert_eq!(Trust::of_owner(Some(7)), Trust::Customer);
    }
    #[test]
    fn customers_need_https_admins_do_not() {
        for e in ["http://minio.lan:9000", "http://127.0.0.1:9000"] {
            assert!(cfg(e).validate_for(Trust::Trusted).is_ok(), "{e}");
            assert!(cfg(e).validate_for(Trust::Customer).is_err(), "{e}");
            assert!(S3::with_trust(cfg(e), Trust::Customer).is_err(), "{e}");
            assert!(S3::new(cfg(e)).is_ok(), "{e}");
        }
        assert!(
            cfg("https://s3.example.com")
                .validate_for(Trust::Customer)
                .is_ok()
        );
    }
    #[test]
    fn address_lists_need_every_address_public() {
        let a = |s: &str| s.parse::<SocketAddr>().unwrap();
        assert!(all_public(&[a("1.1.1.1:443"), a("[2606:4700::1111]:443")]));
        assert!(!all_public(&[]));
        // One private answer among public ones refuses the whole name.
        assert!(!all_public(&[a("1.1.1.1:443"), a("10.0.0.5:443")]));
        assert!(!all_public(&[a("127.0.0.1:9000")]));
        assert!(!all_public(&[a("169.254.169.254:80")]));
        assert!(!all_public(&[a("[::ffff:127.0.0.1]:443")]));
        assert!(!all_public(&[a("100.64.0.1:443")]));
        assert!(!all_public(&[a("[fd00::1]:443")]));
    }
    #[test]
    fn ip_literals() {
        assert_eq!(ip_literal("[::1]"), Some("::1".parse().unwrap()));
        assert_eq!(ip_literal("10.0.0.1"), Some("10.0.0.1".parse().unwrap()));
        assert_eq!(ip_literal("s3.example.com"), None);
    }
    #[tokio::test]
    async fn customer_endpoints_on_private_addresses_are_refused() {
        for e in [
            "https://127.0.0.1",
            "https://127.0.0.1:8080",
            "https://169.254.169.254",
            "https://10.0.0.5:9000",
            "https://192.168.1.10",
            "https://100.64.0.1",
            "https://[::1]",
            "https://[fd00::1]",
            "https://[::ffff:127.0.0.1]",
            "https://2130706433",
            "https://0x7f.1",
        ] {
            let c = cfg(e).validate_for(Trust::Customer).unwrap();
            assert!(c.check_endpoint(Trust::Customer).await.is_err(), "{e}");
            // The same endpoint is fine for the admin (LAN MinIO).
            assert!(c.check_endpoint(Trust::Trusted).await.is_ok(), "{e}");
        }
        let c = cfg("https://8.8.8.8")
            .validate_for(Trust::Customer)
            .unwrap();
        assert!(c.check_endpoint(Trust::Customer).await.is_ok());
    }
}
