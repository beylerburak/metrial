mod account;
#[cfg(test)]
pub(crate) mod admin_only_tests;
pub mod client_ip;
pub mod limiter;
#[cfg(test)]
pub(crate) mod matrix_tests;
pub mod origin;
#[cfg(test)]
pub(crate) mod ownership_tests;
mod password;
pub mod policy;
mod routes;
pub mod session;
#[cfg(test)]
pub(crate) mod trusted_tests;

use axum::{
    Router,
    extract::{Request, State},
    middleware::Next,
    response::Response,
};
use sqlx::PgPool;

use crate::{api, error::ApiError, state::AppState};

pub use account::router as account_router;
pub use policy::authorize;
pub use routes::router;

/// What the server mounts under `/api`: the public auth routes and the session-protected API,
/// all of it behind the same-origin check.
pub fn api_routes(state: &AppState) -> Router<AppState> {
    // Session first, then the customer scope check (deny by default, see auth::policy).
    let protected = api::router()
        .merge(account_router())
        .layer(axum::middleware::from_fn_with_state(
            state.core.clone(),
            authorize,
        ))
        .layer(axum::middleware::from_fn_with_state(
            state.db.clone(),
            require_auth,
        ));
    router()
        .merge(protected)
        .layer(axum::middleware::from_fn(origin::same_origin))
}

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
