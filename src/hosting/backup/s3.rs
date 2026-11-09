//! Small path-style S3 client. Settings come from a destination (credentials stored encrypted)
//! or the service environment; response errors deliberately omit request URLs, headers and server
//! response bodies.
use reqwest::{Client, Method};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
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
#[derive(Clone)]
pub struct S3 {
    client: Client,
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
    /// Checks and normalizes the settings (origin-only endpoint, bucket and prefix characters).
    pub fn validate(mut self) -> io::Result<Self> {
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
        let cfg = cfg.validate()?;
        Ok(Self {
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
        let mut request = self
            .client
            .request(method, &url)
            .header("authorization", auth)
            .body(body);
        for (k, v) in headers {
            request = request.header(k, v);
        }
        let response = request.send().await.map_err(|_| err("S3 request failed"))?;
        if !response.status().is_success() {
            return Err(err(format!("S3 HTTP {}", response.status().as_u16())));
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
    pub async fn get(&self, id: i64, path: &std::path::Path) -> io::Result<()> {
        self.get_key(&self.key(id), path).await
    }
    pub async fn get_object(&self, name: &str, path: &std::path::Path) -> io::Result<()> {
        self.get_key(&self.object(name), path).await
    }
    async fn get_key(&self, key: &str, path: &std::path::Path) -> io::Result<()> {
        let mut response = self.request(Method::GET, key, &[], Vec::new()).await?;
        let mut file = tokio::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)
            .await?;
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| err("S3 download interrupted"))?
        {
            file.write_all(&chunk).await?;
        }
        file.sync_all().await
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
        loop {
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
}
