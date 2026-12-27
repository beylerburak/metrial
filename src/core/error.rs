use std::fmt;

/// Errors of core operations. Adapters map them to HTTP statuses, exit codes or MCP errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreError {
    /// The input is invalid (HTTP 400).
    Invalid(String),
    /// The addressed record does not exist (HTTP 404); the text names what was missing.
    NotFound(String),
    /// The operation conflicts with the current state (HTTP 409).
    Conflict(String),
    /// The actor may not do this (HTTP 403), e.g. a customer calling an admin operation.
    Forbidden(String),
    /// Anything else (HTTP 500); the text is for logs, not for end users.
    Internal(String),
}

pub type CoreResult<T> = Result<T, CoreError>;

impl CoreError {
    pub fn invalid(msg: impl Into<String>) -> Self {
        Self::Invalid(msg.into())
    }

    /// `what` names the missing record, e.g. `"subscription"`.
    pub fn not_found(what: impl Into<String>) -> Self {
        Self::NotFound(what.into())
    }

    pub fn conflict(msg: impl Into<String>) -> Self {
        Self::Conflict(msg.into())
    }

    /// Admin-only operation, or a resource outside the actor's scope.
    pub fn forbidden() -> Self {
        Self::Forbidden("forbidden".into())
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CoreError::Invalid(m)
            | CoreError::Conflict(m)
            | CoreError::Forbidden(m)
            | CoreError::Internal(m) => f.write_str(m),
            // The code stays `subscription_not_found`, see names.rs.
            CoreError::NotFound(what) if what == "subscription" => f.write_str("project not found"),
            CoreError::NotFound(what) => write!(f, "{what} not found"),
        }
    }
}

impl std::error::Error for CoreError {}

impl From<sqlx::Error> for CoreError {
    fn from(e: sqlx::Error) -> Self {
        if let sqlx::Error::Database(db) = &e {
            match db.code().as_deref() {
                Some("23505") => return CoreError::conflict("already exists"),
                Some("23503") => return CoreError::invalid("referenced record not found"),
                Some("23514") => return CoreError::invalid("value out of range"),
                _ => {}
            }
        }
        CoreError::Internal(e.to_string())
    }
}
