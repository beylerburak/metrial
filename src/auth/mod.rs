mod account;
pub mod client_ip;
pub mod limiter;
#[cfg(test)]
mod matrix_tests;
mod password;
pub mod policy;
mod routes;
pub mod session;

use axum::{
    extract::{Request, State},
    middleware::Next,
    response::Response,
};
use sqlx::PgPool;

use crate::error::ApiError;

pub use account::router as account_router;
pub use policy::authorize;
pub use routes::router;

/// Middleware for protected routes: requires a valid, non-expired session of an enabled
/// login. Handlers take the actor as `Extension<Actor>`: `Actor::User` for admins,
/// `Actor::Customer` for customer logins and admins logged in as a customer.
pub async fn require_auth(
    State(db): State<PgPool>,
    mut req: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let token = session::token_from_headers(req.headers()).ok_or(ApiError::Unauthorized)?;
    let user = session::lookup(&db, &token)
        .await?
        .ok_or(ApiError::Unauthorized)?;
    req.extensions_mut().insert(user.actor());
    Ok(next.run(req).await)
}

/// Hash a password for storage (used by the CLI).
pub fn hash_password(password: &str) -> Result<String, String> {
    password::hash(password)
}

pub fn verify_password(password: &str, stored_hash: &str) -> bool {
    password::verify(password, stored_hash)
}
