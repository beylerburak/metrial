use std::collections::HashMap;
use std::io::Write;
use std::sync::Mutex;

use axum::{
    Json,
    body::Bytes,
    extract::Request,
    http::{HeaderMap, HeaderName, HeaderValue, StatusCode, Uri, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "web/dist"]
struct Assets;

/// Content-Security-Policy of the panel's own pages. The Vite build has one external module
/// script, self-hosted fonts and images, and React `style=` attributes (hence the inline styles);
/// `connect-src 'self'` covers the same-origin web terminal WebSocket in current browsers.
const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self'; frame-ancestors 'none'; \
base-uri 'self'; form-action 'self'; object-src 'none'";

const SECURITY_HEADERS: [(&str, &str); 5] = [
    ("content-security-policy", CSP),
    ("x-frame-options", "DENY"),
    ("x-content-type-options", "nosniff"),
    ("referrer-policy", "same-origin"),
    (
        "permissions-policy",
        "camera=(), microphone=(), geolocation=(), payment=(), usb=()",
    ),
];

/// Adds the security headers to every response the panel itself serves (UI and API). The
/// database web UIs (/phpmyadmin/, /pgweb/) are answered by nginx and never pass here.
pub async fn security_headers(req: Request, next: Next) -> Response {
    let mut res = next.run(req).await;
    let headers = res.headers_mut();
    for (name, value) in SECURITY_HEADERS {
        headers.insert(
            HeaderName::from_static(name),
            HeaderValue::from_static(value),
        );
    }
    res
}

/// Gzipped bundles by file name. Only hashed files get here, so an entry never goes stale and
/// each is compressed once.
static GZIPPED: Mutex<Option<HashMap<String, Bytes>>> = Mutex::new(None);

/// Whether the client takes gzip (`gzip;q=0` refuses it).
fn accepts_gzip(headers: &HeaderMap) -> bool {
    headers
        .get(header::ACCEPT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.split(',').any(|part| {
                let mut words = part.split(';').map(str::trim);
                words.next() == Some("gzip")
                    && !words.any(|q| matches!(q, "q=0" | "q=0.0" | "q=0.00" | "q=0.000"))
            })
        })
}

/// The gzipped form of a script, style or SVG under `assets/`; `None` for what does not shrink.
fn gzipped(rel: &str, data: &[u8]) -> Option<Bytes> {
    if !rel.starts_with("assets/") || ![".js", ".css", ".svg"].iter().any(|e| rel.ends_with(e)) {
        return None;
    }
    let mut cache = GZIPPED.lock().unwrap_or_else(|e| e.into_inner());
    let cache = cache.get_or_insert_default();
    if let Some(done) = cache.get(rel) {
        return Some(done.clone());
    }
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::new(6));
    encoder.write_all(data).ok()?;
    let done = Bytes::from(encoder.finish().ok()?);
    cache.insert(rel.to_string(), done.clone());
    Some(done)
}

pub async fn fallback(uri: Uri, headers: HeaderMap) -> Response {
    let path = uri.path();
    if path == "/api" || path.starts_with("/api/") {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "not found" })),
        )
            .into_response();
    }
    let rel = path.trim_start_matches('/');
    if !rel.is_empty()
        && rel != "index.html"
        && let Some(file) = Assets::get(rel)
    {
        let cache = if rel.starts_with("assets/") {
            "public, max-age=31536000, immutable"
        } else {
            "no-cache"
        };
        if accepts_gzip(&headers)
            && let Some(body) = gzipped(rel, &file.data)
        {
            return (
                [
                    (header::CONTENT_TYPE, file.metadata.mimetype().to_string()),
                    (header::CACHE_CONTROL, cache.to_string()),
                    (header::CONTENT_ENCODING, "gzip".to_string()),
                    (header::VARY, "Accept-Encoding".to_string()),
                ],
                body,
            )
                .into_response();
        }
        return (
            [
                (header::CONTENT_TYPE, file.metadata.mimetype().to_string()),
                (header::CACHE_CONTROL, cache.to_string()),
            ],
            file.data.into_owned(),
        )
            .into_response();
    }
    match Assets::get("index.html") {
        Some(index) => (
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            index.data.into_owned(),
        )
            .into_response(),
        None => (StatusCode::SERVICE_UNAVAILABLE, "ui not built").into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, body::Body, routing::get};
    use tower::ServiceExt;

    #[test]
    fn bundles_are_gzipped_once_and_only_when_asked() {
        let asks = |v: &str| {
            let mut h = HeaderMap::new();
            h.insert(header::ACCEPT_ENCODING, v.parse().unwrap());
            accepts_gzip(&h)
        };
        assert!(asks("gzip, deflate, br") && asks("br, gzip;q=0.8"));
        assert!(!asks("br") && !asks("gzip;q=0") && !accepts_gzip(&HeaderMap::new()));

        let text = "let a = 1;".repeat(500);
        let gz = gzipped("assets/test-1.js", text.as_bytes()).unwrap();
        assert!(gz.len() < text.len() / 10);
        let mut back = String::new();
        std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(&gz[..]), &mut back)
            .unwrap();
        assert_eq!(back, text);
        assert_eq!(gzipped("assets/test-1.js", b"cached").unwrap(), gz);
        assert!(gzipped("assets/font.woff2", b"x").is_none());
        assert!(gzipped("index.html", b"x").is_none());
    }

    #[tokio::test]
    async fn sets_the_security_headers() {
        let app = Router::new()
            .route("/x", get(|| async { "ok" }))
            .layer(axum::middleware::from_fn(security_headers));
        let res = app
            .oneshot(Request::get("/x").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let h = res.headers();
        assert_eq!(h["x-frame-options"], "DENY");
        assert_eq!(h["x-content-type-options"], "nosniff");
        assert_eq!(h["referrer-policy"], "same-origin");
        let csp = h["content-security-policy"].to_str().unwrap();
        assert!(csp.contains("frame-ancestors 'none'") && csp.contains("script-src 'self';"));
        assert!(!csp.contains("script-src 'self' 'unsafe"));
        assert!(h.contains_key("permissions-policy"));
    }
}
