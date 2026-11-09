//! `POST /mcp`: Streamable HTTP transport, answering every request with a single JSON body
//! (no SSE stream, no sessions). Authenticated by `Authorization: Bearer <api token>`; a
//! browser cannot send that header cross-origin without a CORS preflight, which is never
//! granted.

use axum::{
    Json,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::Value;

use crate::core::{Core, tokens};

pub async fn handle(State(core): State<Core>, headers: HeaderMap, body: Bytes) -> Response {
    let Some(token) = bearer(&headers) else {
        return unauthorized();
    };
    let actor = match tokens::authenticate(&core, token).await {
        Ok(Some(actor)) => actor,
        Ok(None) => return unauthorized(),
        Err(e) => {
            eprintln!("mcp: token check failed: {e}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let msg: Value = match serde_json::from_slice(&body) {
        Ok(msg) => msg,
        Err(_) => return (StatusCode::BAD_REQUEST, Json(super::parse_error())).into_response(),
    };
    match super::handle(&core, &actor, msg).await {
        Some(reply) => Json(reply).into_response(),
        // Notifications and responses: accepted, no body.
        None => StatusCode::ACCEPTED.into_response(),
    }
}

/// `GET /mcp` would open a server-to-client SSE stream, which this server does not offer.
pub async fn no_stream() -> StatusCode {
    StatusCode::METHOD_NOT_ALLOWED
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.split_once(' ')?;
    scheme
        .eq_ignore_ascii_case("bearer")
        .then(|| token.trim())
        .filter(|t| !t.is_empty())
}

fn unauthorized() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        [(header::WWW_AUTHENTICATE, "Bearer")],
        Json(serde_json::json!({ "error": "unauthorized" })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn reads_bearer_tokens() {
        let mut h = HeaderMap::new();
        assert_eq!(bearer(&h), None);
        h.insert(
            header::AUTHORIZATION,
            HeaderValue::from_static("Bearer mt_abc"),
        );
        assert_eq!(bearer(&h), Some("mt_abc"));
        h.insert(
            header::AUTHORIZATION,
            HeaderValue::from_static("bearer  mt_abc "),
        );
        assert_eq!(bearer(&h), Some("mt_abc"));
        h.insert(
            header::AUTHORIZATION,
            HeaderValue::from_static("Basic eDp5"),
        );
        assert_eq!(bearer(&h), None);
        h.insert(header::AUTHORIZATION, HeaderValue::from_static("Bearer "));
        assert_eq!(bearer(&h), None);
    }
}
