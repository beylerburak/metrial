//! Same-origin checks: the second line of defence against cross-site requests, after the
//! `SameSite=Strict` session cookie. That cookie is still sent from a same-*site* page, and a
//! hosted customer site can be a sibling of the panel's host name.

use axum::{
    extract::Request,
    http::{HeaderMap, Method, header},
    middleware::Next,
    response::Response,
};

use crate::core::CoreError;
use crate::error::ApiError;

/// Whether `origin` (an `Origin` header) is the panel's own: the host the request was sent to
/// (the panel's name or one of its aliases; behind nginx the `Host` it passes on) or
/// `METRIAL_PUBLIC_URL`, for a proxy that rewrites `Host`.
pub fn is_own_origin(origin: &str, host: Option<&str>, public_url: Option<&str>) -> bool {
    let to_host = host.is_some_and(|host| {
        ["http://", "https://"].iter().any(|scheme| {
            origin
                .strip_prefix(scheme)
                .is_some_and(|rest| rest.eq_ignore_ascii_case(host))
        })
    });
    to_host
        || public_url
            .and_then(|url| reqwest::Url::parse(url).ok())
            .is_some_and(|url| url.origin().ascii_serialization() == origin)
}

/// [`is_own_origin`] for a request's headers; `false` without a readable `Origin`.
pub fn has_own_origin(headers: &HeaderMap) -> bool {
    let text = |name| headers.get(name).and_then(|v| v.to_str().ok());
    let public_url = std::env::var("METRIAL_PUBLIC_URL").ok();
    text(header::ORIGIN)
        .is_some_and(|origin| is_own_origin(origin, text(header::HOST), public_url.as_deref()))
}

/// What a browser says about where a request comes from must not contradict the panel:
/// `Sec-Fetch-Site` when it sends it (it does over HTTPS and to loopback), otherwise `Origin`.
/// A request with neither is not from a page (scripts, the CLI, the loopback redeem calls).
fn allowed(headers: &HeaderMap) -> bool {
    if let Some(site) = headers.get("sec-fetch-site") {
        return matches!(site.as_bytes(), b"same-origin" | b"none");
    }
    !headers.contains_key(header::ORIGIN) || has_own_origin(headers)
}

/// Middleware of `/api`: refuses an unsafe request another origin's page made, before the
/// session is looked at (login and set-password links included).
pub async fn same_origin(req: Request, next: Next) -> Result<Response, ApiError> {
    let safe = matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    if !safe && !allowed(req.headers()) {
        return Err(CoreError::forbidden().into());
    }
    Ok(next.run(req).await)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use axum::{Router, body::Body, http::StatusCode};
    use tower::ServiceExt;

    use super::*;
    use crate::{core::Core, state::AppState};

    #[test]
    fn own_origins() {
        let host = Some("panel.example.com");
        for origin in ["https://panel.example.com", "http://panel.example.com"] {
            assert!(is_own_origin(origin, host, None), "{origin}");
        }
        // An alias, with the public URL naming the main host.
        let public = Some("https://panel.example.com/");
        assert!(is_own_origin("http://server1", Some("server1"), public));
        // A proxy that rewrites Host: the public URL counts.
        assert!(is_own_origin(
            "https://panel.example.com",
            Some("127.0.0.1:8080"),
            Some("https://panel.example.com:443/"),
        ));
        assert!(is_own_origin(
            "http://10.0.0.5:8080",
            Some("10.0.0.5:8080"),
            None
        ));
        for origin in [
            "null",
            "",
            "https://shop.example.com",
            "https://panel.example.com.evil.test",
            "https://panel.example.com:8443",
            "ftp://panel.example.com",
        ] {
            assert!(!is_own_origin(origin, host, public), "{origin}");
        }
        assert!(!is_own_origin("https://panel.example.com", None, None));
    }

    /// The `/api` routes as the server mounts them, with a database that is never there.
    async fn status(method: &str, path: &str, headers: &[(&str, &str)]) -> StatusCode {
        let db = sqlx::postgres::PgPoolOptions::new()
            .acquire_timeout(std::time::Duration::from_millis(100))
            .connect_lazy("postgres://nobody@127.0.0.1:1/none")
            .unwrap();
        let state = AppState::new(Core::new(
            db,
            Arc::new(crate::hosting::HostingConfig::dev()),
        ));
        let app: Router = Router::new()
            .nest("/api", crate::auth::api_routes(&state))
            .with_state(state);
        let mut req = axum::http::Request::builder()
            .method(method)
            .uri(path)
            .header("host", "panel.example.com")
            .header("content-type", "application/json");
        for (name, value) in headers {
            req = req.header(*name, *value);
        }
        let res = app.oneshot(req.body(Body::from("{}")).unwrap()).await;
        res.unwrap().status()
    }

    #[tokio::test]
    async fn unsafe_requests_from_other_origins_are_refused() {
        let foreign: [&[(&str, &str)]; 5] = [
            &[("sec-fetch-site", "same-site")],
            &[("sec-fetch-site", "cross-site")],
            // Sec-Fetch-Site decides when present.
            &[
                ("sec-fetch-site", "same-site"),
                ("origin", "https://panel.example.com"),
            ],
            &[("origin", "https://shop.example.com")],
            &[("origin", "null")],
        ];
        // Body-less and public endpoints, and a protected one.
        for path in [
            "/api/auth/logout",
            "/api/auth/login",
            "/api/auth/invite/abc",
            "/api/account/sessions/revoke-others",
        ] {
            for headers in foreign {
                let s = status("POST", path, headers).await;
                assert_eq!(s, StatusCode::FORBIDDEN, "{path} {headers:?}");
            }
        }
        let own: [&[(&str, &str)]; 5] = [
            &[("sec-fetch-site", "same-origin")],
            &[("sec-fetch-site", "none")],
            &[("origin", "https://panel.example.com")],
            &[("origin", "http://panel.example.com")],
            &[],
        ];
        for headers in own {
            let s = status("POST", "/api/account/sessions/revoke-others", headers).await;
            // Through to the session check.
            assert_eq!(s, StatusCode::UNAUTHORIZED, "{headers:?}");
        }
        // Reads are not the middleware's business.
        let s = status("GET", "/api/auth/me", &[("sec-fetch-site", "cross-site")]).await;
        assert_eq!(s, StatusCode::UNAUTHORIZED);
    }
}
