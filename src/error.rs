use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;

use crate::core::{CoreError, ErrorCode};

pub enum ApiError {
    BadRequest(String),
    Unauthorized,
    InvalidCredentials,
    /// Password ok, but the login has 2FA and no code was given.
    TotpRequired,
    InvalidTotp,
    AccountDisabled,
    /// Login throttled; seconds until the next attempt.
    TooManyAttempts(u64),
    Internal(String),
    /// A core error: status by kind, body with its stable code.
    Core(CoreError),
}

/// `{ "error": "<english text>", "code": "<stable code>", "field"?: "...", "limit"?: n }`
#[derive(Serialize)]
struct Body {
    error: String,
    #[serde(flatten)]
    code: ErrorCode,
}

fn plain(code: &str) -> ErrorCode {
    ErrorCode {
        code: code.into(),
        field: None,
        limit: None,
        params: Default::default(),
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let core = match self {
            ApiError::BadRequest(m) => CoreError::Invalid(m),
            ApiError::Internal(m) => CoreError::Internal(m),
            ApiError::Core(e) => e,
            ApiError::Unauthorized => {
                return reply(
                    StatusCode::UNAUTHORIZED,
                    "unauthorized".into(),
                    plain("unauthorized"),
                );
            }
            ApiError::InvalidCredentials => {
                return reply(
                    StatusCode::UNAUTHORIZED,
                    "invalid credentials".into(),
                    plain("invalid_credentials"),
                );
            }
            ApiError::TotpRequired => {
                return reply(
                    StatusCode::UNAUTHORIZED,
                    "two-factor code required".into(),
                    plain("totp_required"),
                );
            }
            ApiError::InvalidTotp => {
                return reply(
                    StatusCode::UNAUTHORIZED,
                    "invalid two-factor code".into(),
                    plain("invalid_totp"),
                );
            }
            ApiError::AccountDisabled => {
                return reply(
                    StatusCode::FORBIDDEN,
                    "this login is disabled".into(),
                    plain("account_disabled"),
                );
            }
            ApiError::TooManyAttempts(secs) => {
                let mut res = (
                    StatusCode::TOO_MANY_REQUESTS,
                    Json(serde_json::json!({
                        "error": "too many attempts",
                        "code": "too_many_attempts",
                        "retry_after": secs,
                    })),
                )
                    .into_response();
                res.headers_mut()
                    .insert(axum::http::header::RETRY_AFTER, secs.into());
                return res;
            }
        };
        let status = match &core {
            CoreError::Invalid(_) => StatusCode::BAD_REQUEST,
            CoreError::NotFound(_) => StatusCode::NOT_FOUND,
            CoreError::Conflict(_) => StatusCode::CONFLICT,
            CoreError::Forbidden(_) => StatusCode::FORBIDDEN,
            CoreError::Internal(m) => {
                eprintln!("internal error: {m}");
                return reply(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal error".into(),
                    plain("internal"),
                );
            }
        };
        let code = core.code();
        reply(status, core.to_string(), code)
    }
}

fn reply(status: StatusCode, error: String, code: ErrorCode) -> Response {
    (status, Json(Body { error, code })).into_response()
}

impl From<sqlx::Error> for ApiError {
    fn from(e: sqlx::Error) -> Self {
        ApiError::Core(CoreError::from(e))
    }
}

impl From<CoreError> for ApiError {
    fn from(e: CoreError) -> Self {
        ApiError::Core(e)
    }
}

pub type ApiResult<T> = Result<T, ApiError>;

#[cfg(test)]
mod tests {
    use super::*;

    async fn body(e: ApiError) -> (StatusCode, serde_json::Value) {
        let res = e.into_response();
        let status = res.status();
        let bytes = axum::body::to_bytes(res.into_body(), 1 << 16)
            .await
            .unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    #[tokio::test]
    async fn bodies_carry_stable_codes() {
        let (s, b) = body(CoreError::invalid("invalid email").into()).await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
        assert_eq!(
            b,
            serde_json::json!({ "error": "invalid email", "code": "invalid_email", "field": "email" })
        );
        let (s, b) = body(CoreError::not_found("subscription").into()).await;
        assert_eq!(s, StatusCode::NOT_FOUND);
        assert_eq!(b["code"], "subscription_not_found");
        assert_eq!(b["error"], "subscription not found");
        let (s, b) = body(CoreError::Internal("secret detail".into()).into()).await;
        assert_eq!(s, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(
            b,
            serde_json::json!({ "error": "internal error", "code": "internal" })
        );
        let (_, b) = body(ApiError::InvalidCredentials).await;
        assert_eq!(b["code"], "invalid_credentials");
        let (s, b) = body(CoreError::forbidden().into()).await;
        assert_eq!(
            (s, &b["code"]),
            (StatusCode::FORBIDDEN, &serde_json::json!("forbidden"))
        );
        let (s, b) = body(ApiError::TooManyAttempts(30)).await;
        assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(b["retry_after"], 30);
    }
}
