use std::io;

#[derive(Debug)]
pub enum PhpError {
    /// A setting is outside its allowed range or malformed.
    InvalidValue {
        key: String,
        reason: String,
    },
    /// The directive is not on the allowlist (security-relevant keys never are).
    ForbiddenDirective(String),
    /// A line of the additional-directives box is not `key = value`.
    BadLine(String),
    TooManyDirectives,
    /// Requested PHP version is not installed.
    VersionNotInstalled(String),
    Io(io::Error),
}

impl PhpError {
    pub fn invalid(key: &str, reason: impl Into<String>) -> Self {
        PhpError::InvalidValue {
            key: key.into(),
            reason: reason.into(),
        }
    }
}

impl std::fmt::Display for PhpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PhpError::InvalidValue { key, reason } => write!(f, "invalid {key}: {reason}"),
            PhpError::ForbiddenDirective(k) => write!(f, "directive not allowed: {k}"),
            PhpError::BadLine(l) => write!(f, "expected `key = value`: {l}"),
            PhpError::TooManyDirectives => write!(f, "too many additional directives"),
            PhpError::VersionNotInstalled(v) => write!(f, "PHP {v} is not installed"),
            PhpError::Io(e) => write!(f, "io error: {e}"),
        }
    }
}

impl std::error::Error for PhpError {}

impl From<io::Error> for PhpError {
    fn from(e: io::Error) -> Self {
        PhpError::Io(e)
    }
}
