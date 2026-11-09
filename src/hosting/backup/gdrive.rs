//! Google Drive v3 for backups: OAuth 2.0 (authorization code + PKCE, scope `drive.file`, so
//! metrial sees only what it created), folders by path, resumable uploads streamed from disk in
//! 8 MiB chunks with retries, streaming downloads. A refused refresh token (`invalid_grant`) is
//! [`super::Revoked`]; a full Drive is `ErrorKind::StorageFull`.
use reqwest::{Client, Method, RequestBuilder, Response, StatusCode, Url};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

pub const SCOPE: &str = "https://www.googleapis.com/auth/drive.file";
const FOLDER: &str = "application/vnd.google-apps.folder";
/// Upload chunk: a multiple of 256 KiB as Google requires.
const CHUNK: usize = 8 * 1024 * 1024;
const ATTEMPTS: u32 = 6;

fn err(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

/// Google's endpoints. The `METRIAL_GOOGLE_*`/`METRIAL_GDRIVE_*` variables exist for the test
/// suite's fake server only.
#[derive(Clone, Debug)]
pub struct Endpoints {
    pub auth: String,
    pub token: String,
    pub api: String,
    pub upload: String,
    backoff: Duration,
}
impl Endpoints {
    pub fn from_env() -> Self {
        let var = |k: &str, d: &str| {
            std::env::var(k)
                .ok()
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| d.to_string())
                .trim_end_matches('/')
                .to_string()
        };
        Self {
            auth: var(
                "METRIAL_GOOGLE_AUTH_URL",
                "https://accounts.google.com/o/oauth2/v2/auth",
            ),
            token: var(
                "METRIAL_GOOGLE_TOKEN_URL",
                "https://oauth2.googleapis.com/token",
            ),
            api: var("METRIAL_GDRIVE_API", "https://www.googleapis.com/drive/v3"),
            upload: var(
                "METRIAL_GDRIVE_UPLOAD_API",
                "https://www.googleapis.com/upload/drive/v3",
            ),
            backoff: Duration::from_millis(
                std::env::var("METRIAL_GDRIVE_BACKOFF_MS")
                    .ok()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(1000),
            ),
        }
    }
}

/// The install's own OAuth client (Settings: `google_client_id`, `google_client_secret`).
#[derive(Clone, Debug)]
pub struct OAuthClient {
    pub id: String,
    pub secret: String,
}

fn http() -> io::Result<Client> {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(120))
        .build()
        .map_err(|_| err("HTTP client"))
}

/// base64url without padding (RFC 7636 appendix A).
pub fn b64url(bytes: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 3);
    for c in bytes.chunks(3) {
        let v = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for k in 0..=c.len() {
            out.push(A[((v >> (18 - 6 * k)) & 63) as usize] as char);
        }
    }
    out
}

/// The S256 code challenge of a PKCE verifier.
pub fn pkce_challenge(verifier: &str) -> String {
    b64url(&Sha256::digest(verifier.as_bytes()))
}

/// Google's consent page for `drive.file`, offline access (a refresh token) and PKCE.
pub fn auth_url(
    ep: &Endpoints,
    client_id: &str,
    redirect_uri: &str,
    state: &str,
    verifier: &str,
) -> io::Result<String> {
    let url = Url::parse_with_params(
        &ep.auth,
        &[
            ("client_id", client_id),
            ("redirect_uri", redirect_uri),
            ("response_type", "code"),
            ("scope", SCOPE),
            ("state", state),
            ("code_challenge", &pkce_challenge(verifier)),
            ("code_challenge_method", "S256"),
            ("access_type", "offline"),
            ("prompt", "consent"),
            ("include_granted_scopes", "false"),
        ],
    )
    .map_err(|_| err("invalid Google authorization URL"))?;
    Ok(url.into())
}

fn form(pairs: &[(&str, &str)]) -> String {
    Url::parse_with_params("http://x/", pairs)
        .ok()
        .and_then(|u| u.query().map(str::to_string))
        .unwrap_or_default()
}

async fn read_json(response: Response, max: usize) -> io::Result<Value> {
    let mut response = response;
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| err("Google response interrupted"))?
    {
        if bytes.len() + chunk.len() > max {
            return Err(err("Google response too large"));
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| err("invalid Google response"))
}

struct Token {
    access: String,
    expires: Instant,
}

async fn token_request(ep: &Endpoints, body: String) -> io::Result<Value> {
    let response = http()?
        .post(&ep.token)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .map_err(|_| err("Google token request failed"))?;
    let status = response.status();
    let v = read_json(response, 64 * 1024).await.unwrap_or(Value::Null);
    if status.is_success() {
        return Ok(v);
    }
    match v["error"].as_str() {
        Some("invalid_grant") => Err(io::Error::other(super::Revoked)),
        Some("invalid_client") | Some("unauthorized_client") => Err(err(
            "Google rejected the OAuth client: check the client ID and secret in Settings",
        )),
        _ => Err(err(format!(
            "Google token request: HTTP {}",
            status.as_u16()
        ))),
    }
}

/// Exchanges an authorization code (with its PKCE verifier) for a refresh token.
pub async fn exchange_code(
    ep: &Endpoints,
    client: &OAuthClient,
    code: &str,
    verifier: &str,
    redirect_uri: &str,
) -> io::Result<String> {
    let v = token_request(
        ep,
        form(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("client_id", &client.id),
            ("client_secret", &client.secret),
            ("redirect_uri", redirect_uri),
            ("code_verifier", verifier),
        ]),
    )
    .await?;
    if let Some(scope) = v["scope"].as_str()
        && !scope.split(' ').any(|s| s == SCOPE)
    {
        return Err(err("Google did not grant access to Drive files"));
    }
    v["refresh_token"]
        .as_str()
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .ok_or_else(|| err("Google returned no refresh token"))
}

fn quote(name: &str) -> String {
    format!("'{}'", name.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// A Drive "folder path" handle: `base` is the folder (created on demand) all names are below.
#[derive(Clone)]
pub struct Drive {
    http: Client,
    ep: Endpoints,
    client: OAuthClient,
    refresh: String,
    base: Vec<String>,
    /// The folder `base` starts in: one the user picked (Google Picker), else My Drive's root.
    root: String,
    token: Arc<tokio::sync::Mutex<Option<Token>>>,
    /// Folder and file ids by full path ("" = My Drive's root).
    ids: Arc<Mutex<HashMap<String, String>>>,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub size: u64,
    pub folder: bool,
}

/// One validated path segment (Drive allows almost anything; we keep it plain).
fn segment(s: &str) -> io::Result<String> {
    if s.is_empty()
        || s.len() > 200
        || s == "."
        || s == ".."
        || s.chars().any(|c| c.is_control() || c == '/' || c == '\\')
    {
        return Err(err("invalid Drive folder or file name"));
    }
    Ok(s.to_string())
}

pub fn split_path(path: &str) -> io::Result<Vec<String>> {
    path.split('/')
        .filter(|s| !s.is_empty())
        .map(segment)
        .collect()
}

impl Drive {
    pub fn new(
        ep: Endpoints,
        client: OAuthClient,
        refresh: String,
        base: &str,
    ) -> io::Result<Self> {
        Ok(Self {
            http: http()?,
            ep,
            client,
            refresh,
            base: split_path(base)?,
            root: "root".into(),
            token: Arc::new(tokio::sync::Mutex::new(None)),
            ids: Arc::new(Mutex::new(HashMap::new())),
        })
    }
    /// Starts paths in the folder `id` (a picked folder) instead of My Drive's root.
    pub fn with_root(mut self, id: Option<String>) -> Self {
        self.root = id.unwrap_or_else(|| "root".into());
        self.ids = Arc::new(Mutex::new(HashMap::new()));
        self
    }

    /// A new access token (for the Google Picker in the browser; scope drive.file).
    pub async fn fresh_access_token(&self) -> io::Result<String> {
        self.access_token(true).await
    }

    /// The name of folder `id`, when this app may use it (picked with the Picker or created by
    /// it) and it is a folder that is not in the trash.
    pub async fn folder_name(&self, id: &str) -> io::Result<String> {
        if !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err(err("invalid Drive folder id"));
        }
        let url = format!("{}/files/{id}?fields=id,name,mimeType,trashed", self.ep.api);
        let v = match self.send(|c, t| c.get(&url).bearer_auth(t), &[]).await {
            Ok(r) => read_json(r, 64 * 1024).await?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(err(
                    "Google Drive does not show this folder to metrial: choose it with the folder picker",
                ));
            }
            Err(e) => return Err(e),
        };
        if v["mimeType"] != FOLDER {
            return Err(err("not a folder"));
        }
        if v["trashed"] == true {
            return Err(err("the folder is in the trash"));
        }
        Ok(v["name"].as_str().unwrap_or_default().to_string())
    }

    /// The same account, below `sub`.
    pub fn below(&self, sub: &str) -> io::Result<Self> {
        let mut d = self.clone();
        d.base.extend(split_path(sub)?);
        Ok(d)
    }

    async fn access_token(&self, renew: bool) -> io::Result<String> {
        let mut t = self.token.lock().await;
        if !renew
            && let Some(t) = t.as_ref()
            && t.expires > Instant::now()
        {
            return Ok(t.access.clone());
        }
        let v = token_request(
            &self.ep,
            form(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", &self.refresh),
                ("client_id", &self.client.id),
                ("client_secret", &self.client.secret),
            ]),
        )
        .await?;
        let access = v["access_token"]
            .as_str()
            .ok_or_else(|| err("Google returned no access token"))?
            .to_string();
        let ttl = v["expires_in"].as_u64().unwrap_or(3600).saturating_sub(120);
        *t = Some(Token {
            access: access.clone(),
            expires: Instant::now() + Duration::from_secs(ttl.max(30)),
        });
        Ok(access)
    }

    /// Sends a request with the access token; refreshes once on 401 and retries transient
    /// failures (network, 429, 5xx, rate limits) with exponential backoff.
    async fn send(
        &self,
        build: impl Fn(&Client, &str) -> RequestBuilder,
        ok: &[StatusCode],
    ) -> io::Result<Response> {
        let mut renew = false;
        let mut attempt = 0;
        loop {
            attempt += 1;
            let token = self.access_token(renew).await?;
            renew = false;
            let outcome = build(&self.http, &token).send().await;
            let retry = match outcome {
                Ok(r) if r.status().is_success() || ok.contains(&r.status()) => return Ok(r),
                Ok(r) if r.status() == StatusCode::UNAUTHORIZED && attempt <= 2 => {
                    renew = true;
                    continue;
                }
                Ok(r) => {
                    let status = r.status();
                    let reason = read_json(r, 64 * 1024).await.ok().and_then(|v| {
                        v["error"]["errors"][0]["reason"]
                            .as_str()
                            .map(str::to_string)
                    });
                    match (status.as_u16(), reason.as_deref()) {
                        (403, Some("storageQuotaExceeded")) => {
                            return Err(io::Error::new(
                                io::ErrorKind::StorageFull,
                                "Google Drive is full",
                            ));
                        }
                        (404, _) => {
                            return Err(io::Error::new(
                                io::ErrorKind::NotFound,
                                "Drive file not found",
                            ));
                        }
                        (403, Some("rateLimitExceeded" | "userRateLimitExceeded"))
                        | (429, _)
                        | (500..=599, _) => format!("Google Drive HTTP {}", status.as_u16()),
                        _ => {
                            return Err(err(format!(
                                "Google Drive HTTP {}{}",
                                status.as_u16(),
                                reason.map(|r| format!(" ({r})")).unwrap_or_default()
                            )));
                        }
                    }
                }
                Err(_) => "Google Drive request failed".to_string(),
            };
            if attempt >= ATTEMPTS {
                return Err(err(retry));
            }
            tokio::time::sleep(self.ep.backoff * 2u32.pow(attempt - 1)).await;
        }
    }

    /// The signed-in account's email and free bytes (`None` = unlimited).
    pub async fn about(&self) -> io::Result<(String, Option<u64>)> {
        let url = format!(
            "{}/about?fields=user(emailAddress),storageQuota",
            self.ep.api
        );
        let v = read_json(
            self.send(|c, t| c.get(&url).bearer_auth(t), &[]).await?,
            64 * 1024,
        )
        .await?;
        let email = v["user"]["emailAddress"].as_str().unwrap_or("").to_string();
        let num = |k: &str| {
            v["storageQuota"][k]
                .as_str()
                .and_then(|s| s.parse::<u64>().ok())
        };
        let free = num("limit").map(|l| l.saturating_sub(num("usage").unwrap_or(0)));
        Ok((email, free))
    }

    async fn query(&self, q: &str) -> io::Result<Vec<Entry>> {
        let mut out = Vec::new();
        let mut page: Option<String> = None;
        loop {
            let mut params = vec![
                ("q", q.to_string()),
                ("spaces", "drive".to_string()),
                ("pageSize", "1000".to_string()),
                (
                    "fields",
                    "nextPageToken,files(id,name,size,mimeType)".to_string(),
                ),
            ];
            if let Some(p) = &page {
                params.push(("pageToken", p.clone()));
            }
            let url = Url::parse_with_params(&format!("{}/files", self.ep.api), &params)
                .map_err(|_| err("invalid Drive URL"))?;
            let v = read_json(
                self.send(|c, t| c.get(url.clone()).bearer_auth(t), &[])
                    .await?,
                16 * 1024 * 1024,
            )
            .await?;
            for f in v["files"].as_array().into_iter().flatten() {
                out.push(Entry {
                    id: f["id"].as_str().unwrap_or_default().to_string(),
                    name: f["name"].as_str().unwrap_or_default().to_string(),
                    size: f["size"].as_str().and_then(|s| s.parse().ok()).unwrap_or(0),
                    folder: f["mimeType"] == FOLDER,
                });
            }
            match v["nextPageToken"].as_str() {
                Some(p) if !p.is_empty() => page = Some(p.to_string()),
                _ => return Ok(out),
            }
        }
    }

    async fn children(&self, parent: &str, name: Option<&str>) -> io::Result<Vec<Entry>> {
        let mut q = format!("{} in parents and trashed = false", quote(parent));
        if let Some(n) = name {
            q.push_str(&format!(" and name = {}", quote(n)));
        }
        self.query(&q).await
    }

    fn cached(&self, key: &str) -> Option<String> {
        if key.is_empty() {
            return Some(self.root.clone());
        }
        self.ids.lock().ok()?.get(key).cloned()
    }
    fn remember(&self, key: String, id: String) {
        if let Ok(mut m) = self.ids.lock() {
            m.insert(key, id);
        }
    }
    fn forget(&self, key: &str) {
        if let Ok(mut m) = self.ids.lock() {
            m.remove(key);
        }
    }

    /// The id of the folder `segments` (below My Drive), created when `create`.
    async fn folder(&self, segments: &[String], create: bool) -> io::Result<Option<String>> {
        let mut parent = self.root.clone();
        let mut key = String::new();
        for s in segments {
            key = if key.is_empty() {
                s.clone()
            } else {
                format!("{key}/{s}")
            };
            if let Some(id) = self.cached(&key) {
                parent = id;
                continue;
            }
            let found = self
                .children(&parent, Some(s))
                .await?
                .into_iter()
                .find(|e| e.folder);
            let id = match found {
                Some(e) => e.id,
                None if create => {
                    let url = format!("{}/files?fields=id", self.ep.api);
                    let body = serde_json::to_vec(
                        &json!({"name": s, "mimeType": FOLDER, "parents": [parent]}),
                    )
                    .map_err(err)?;
                    let v = read_json(
                        self.send(
                            |c, t| {
                                c.post(&url)
                                    .bearer_auth(t)
                                    .header("content-type", "application/json")
                                    .body(body.clone())
                            },
                            &[],
                        )
                        .await?,
                        64 * 1024,
                    )
                    .await?;
                    v["id"]
                        .as_str()
                        .ok_or_else(|| err("Drive created no folder"))?
                        .to_string()
                }
                None => return Ok(None),
            };
            self.remember(key.clone(), id.clone());
            parent = id;
        }
        Ok(Some(parent))
    }

    fn split(&self, name: &str) -> io::Result<(Vec<String>, String)> {
        let mut parts = self.base.clone();
        parts.extend(split_path(name)?);
        let file = parts.pop().ok_or_else(|| err("empty Drive file name"))?;
        Ok((parts, file))
    }

    async fn file_id(&self, name: &str) -> io::Result<Option<String>> {
        let (dir, file) = self.split(name)?;
        let key = format!("{}/{file}", dir.join("/"));
        if let Some(id) = self.cached(&key) {
            return Ok(Some(id));
        }
        let Some(parent) = self.folder(&dir, false).await? else {
            return Ok(None);
        };
        let found = self
            .children(&parent, Some(&file))
            .await?
            .into_iter()
            .find(|e| !e.folder);
        Ok(found.map(|e| {
            self.remember(key, e.id.clone());
            e.id
        }))
    }

    /// Files directly in `dir` (below the base), with sizes.
    pub async fn list(&self, dir: &str) -> io::Result<Vec<(String, u64)>> {
        let mut segments = self.base.clone();
        segments.extend(split_path(dir)?);
        let Some(parent) = self.folder(&segments, false).await? else {
            return Ok(Vec::new());
        };
        let prefix = segments.join("/");
        Ok(self
            .children(&parent, None)
            .await?
            .into_iter()
            .filter(|e| !e.folder)
            .map(|e| {
                self.remember(format!("{prefix}/{}", e.name), e.id.clone());
                (e.name, e.size)
            })
            .collect())
    }

    /// Uploads a file in resumable 8 MiB chunks (only one chunk in memory); replaces a file of
    /// the same name.
    pub async fn put_file(&self, name: &str, path: &Path) -> io::Result<()> {
        let total = tokio::fs::metadata(path).await?.len();
        let mut file = tokio::fs::File::open(path).await?;
        self.upload(name, total, Source::File(&mut file)).await
    }

    pub async fn put_bytes(&self, name: &str, data: Vec<u8>) -> io::Result<()> {
        let total = data.len() as u64;
        self.upload(name, total, Source::Bytes(&data)).await
    }

    async fn upload(&self, name: &str, total: u64, mut source: Source<'_>) -> io::Result<()> {
        let (dir, file) = self.split(name)?;
        let parent = self
            .folder(&dir, true)
            .await?
            .ok_or_else(|| err("Drive folder"))?;
        let old = self.file_id(name).await?;
        let mut restarts = 0;
        let id = loop {
            let session = self.start_upload(&parent, &file, total).await?;
            match self.send_chunks(&session, total, &mut source).await {
                Ok(id) => break id,
                Err(e) if e.kind() == io::ErrorKind::NotFound && restarts < 2 => {
                    // The upload session expired: start over.
                    restarts += 1;
                }
                Err(e) => return Err(e),
            }
        };
        let key = format!("{}/{file}", dir.join("/"));
        if let Some(old) = old
            && old != id
        {
            self.delete_id(&old).await?;
        }
        self.remember(key, id);
        Ok(())
    }

    async fn start_upload(&self, parent: &str, name: &str, total: u64) -> io::Result<String> {
        let url = format!(
            "{}/files?uploadType=resumable&fields=id,name,size",
            self.ep.upload
        );
        let body = serde_json::to_vec(&json!({"name": name, "parents": [parent]})).map_err(err)?;
        let response = self
            .send(
                |c, t| {
                    c.post(&url)
                        .bearer_auth(t)
                        .header("content-type", "application/json; charset=UTF-8")
                        .header("x-upload-content-type", "application/octet-stream")
                        .header("x-upload-content-length", total.to_string())
                        .body(body.clone())
                },
                &[],
            )
            .await?;
        response
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
            .ok_or_else(|| err("Drive returned no upload session"))
    }

    /// The offset the session has received (from a status query).
    async fn received(&self, session: &str, total: u64) -> io::Result<Result<u64, String>> {
        let r = self
            .send(
                |c, t| {
                    c.request(Method::PUT, session)
                        .bearer_auth(t)
                        .header("content-range", format!("bytes */{total}"))
                        .header("content-length", "0")
                },
                &[StatusCode::PERMANENT_REDIRECT],
            )
            .await?;
        if r.status() == StatusCode::PERMANENT_REDIRECT {
            return Ok(Ok(range_end(&r)));
        }
        let v = read_json(r, 64 * 1024).await?;
        Ok(Err(v["id"].as_str().unwrap_or_default().to_string()))
    }

    async fn send_chunks(
        &self,
        session: &str,
        total: u64,
        source: &mut Source<'_>,
    ) -> io::Result<String> {
        let mut offset = 0u64;
        let mut failures = 0;
        loop {
            let len = (total - offset).min(CHUNK as u64) as usize;
            let chunk = source.read_at(offset, len).await?;
            let range = if total == 0 {
                "bytes */0".to_string()
            } else {
                format!("bytes {offset}-{}/{total}", offset + len as u64 - 1)
            };
            let token = self.access_token(false).await?;
            let outcome = self
                .http
                .request(Method::PUT, session)
                .bearer_auth(&token)
                .header("content-range", range)
                .header("content-length", len.to_string())
                .body(chunk)
                .send()
                .await;
            match outcome {
                Ok(r) if r.status() == StatusCode::PERMANENT_REDIRECT => {
                    offset = range_end(&r);
                    failures = 0;
                }
                Ok(r) if r.status().is_success() => {
                    let v = read_json(r, 64 * 1024).await?;
                    return v["id"]
                        .as_str()
                        .map(str::to_string)
                        .ok_or_else(|| err("Drive upload returned no file id"));
                }
                Ok(r) if r.status() == StatusCode::NOT_FOUND || r.status() == StatusCode::GONE => {
                    return Err(io::Error::new(io::ErrorKind::NotFound, "upload session"));
                }
                Ok(r) if r.status() == StatusCode::FORBIDDEN => {
                    let v = read_json(r, 64 * 1024).await.unwrap_or(Value::Null);
                    if v["error"]["errors"][0]["reason"] == "storageQuotaExceeded" {
                        return Err(io::Error::new(
                            io::ErrorKind::StorageFull,
                            "Google Drive is full",
                        ));
                    }
                    return Err(err("Google Drive refused the upload (HTTP 403)"));
                }
                Ok(r)
                    if r.status().is_server_error()
                        || r.status() == StatusCode::TOO_MANY_REQUESTS
                        || r.status() == StatusCode::UNAUTHORIZED =>
                {
                    if r.status() == StatusCode::UNAUTHORIZED {
                        self.access_token(true).await?;
                    }
                    failures += 1;
                    if failures >= ATTEMPTS {
                        return Err(err(format!(
                            "Google Drive upload: HTTP {}",
                            r.status().as_u16()
                        )));
                    }
                    tokio::time::sleep(self.ep.backoff * 2u32.pow(failures - 1)).await;
                    match self.received(session, total).await? {
                        Ok(o) => offset = o,
                        Err(id) if !id.is_empty() => return Ok(id),
                        Err(_) => return Err(err("Drive upload status")),
                    }
                }
                Ok(r) => {
                    return Err(err(format!(
                        "Google Drive upload: HTTP {}",
                        r.status().as_u16()
                    )));
                }
                Err(_) => {
                    failures += 1;
                    if failures >= ATTEMPTS {
                        return Err(err("Google Drive upload failed"));
                    }
                    tokio::time::sleep(self.ep.backoff * 2u32.pow(failures - 1)).await;
                    match self.received(session, total).await? {
                        Ok(o) => offset = o,
                        Err(id) if !id.is_empty() => return Ok(id),
                        Err(_) => return Err(err("Drive upload status")),
                    }
                }
            }
        }
    }

    async fn media(&self, name: &str) -> io::Result<Response> {
        let id = self
            .file_id(name)
            .await?
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Drive file not found"))?;
        let url = format!("{}/files/{id}?alt=media", self.ep.api);
        self.send(|c, t| c.get(&url).bearer_auth(t), &[]).await
    }

    /// Downloads to a new file, streaming.
    pub async fn get_file(&self, name: &str, path: &Path) -> io::Result<()> {
        let mut r = self.media(name).await?;
        let mut out = tokio::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)
            .await?;
        while let Some(chunk) = r
            .chunk()
            .await
            .map_err(|_| err("Drive download interrupted"))?
        {
            out.write_all(&chunk).await?;
        }
        out.sync_all().await
    }

    pub async fn get_bytes(&self, name: &str, max: usize) -> io::Result<Vec<u8>> {
        let mut r = self.media(name).await?;
        let mut bytes = Vec::new();
        while let Some(chunk) = r
            .chunk()
            .await
            .map_err(|_| err("Drive download interrupted"))?
        {
            if bytes.len() + chunk.len() > max {
                return Err(err("Drive file too large"));
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    }

    async fn delete_id(&self, id: &str) -> io::Result<()> {
        let url = format!("{}/files/{id}", self.ep.api);
        match self.send(|c, t| c.delete(&url).bearer_auth(t), &[]).await {
            Ok(_) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// Deletes a file (a missing file is fine).
    pub async fn delete(&self, name: &str) -> io::Result<()> {
        let (dir, file) = self.split(name)?;
        if let Some(id) = self.file_id(name).await? {
            self.delete_id(&id).await?;
        }
        self.forget(&format!("{}/{file}", dir.join("/")));
        Ok(())
    }
}

fn range_end(r: &Response) -> u64 {
    r.headers()
        .get("range")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.rsplit('-').next())
        .and_then(|n| n.parse::<u64>().ok())
        .map(|n| n + 1)
        .unwrap_or(0)
}

enum Source<'a> {
    File(&'a mut tokio::fs::File),
    Bytes(&'a [u8]),
}
impl Source<'_> {
    async fn read_at(&mut self, offset: u64, len: usize) -> io::Result<Vec<u8>> {
        match self {
            Source::Bytes(b) => Ok(b[offset as usize..offset as usize + len].to_vec()),
            Source::File(f) => {
                f.seek(io::SeekFrom::Start(offset)).await?;
                let mut buf = vec![0; len];
                f.read_exact(&mut buf).await?;
                Ok(buf)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pkce_rfc7636_vector() {
        // RFC 7636 appendix B.
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert_eq!(b64url(b"f"), "Zg");
        assert_eq!(b64url(b"fo"), "Zm8");
        assert_eq!(b64url(b"foo"), "Zm9v");
    }
    #[test]
    fn auth_url_has_drive_file_scope_and_pkce() {
        let ep = Endpoints::from_env();
        let u = auth_url(&ep, "cid", "https://p.example/cb", "st", "verifier").unwrap();
        assert!(u.contains("scope=https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fdrive.file"));
        assert!(u.contains("code_challenge_method=S256"));
        assert!(u.contains("access_type=offline"));
        assert!(u.contains("state=st"));
    }
    #[test]
    fn names_and_quotes() {
        assert!(split_path("a/../b").is_err());
        assert_eq!(split_path("/a//b/").unwrap(), vec!["a", "b"]);
        assert_eq!(quote("it's\\"), "'it\\'s\\\\'");
    }
}
