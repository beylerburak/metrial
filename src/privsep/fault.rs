//! Errors on the wire. `io::Error` has no serde form, so the helper sends a kind and a message;
//! areas with their own error type (files, TLS, PHP, databases) put it in `typed` and get it back
//! unchanged on the client.

use std::io;

use serde::{Deserialize, Serialize, de::DeserializeOwned};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// The helper refused the request at the boundary (bad argument, foreign user, path
    /// outside the allowed roots). A correct panel never sends such a request.
    Refused,
    /// A well-formed request whose input the operation itself rejects.
    Invalid,
    NotFound,
    AlreadyExists,
    PermissionDenied,
    /// The helper could not be reached or broke the protocol.
    Unavailable,
    Other,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fault {
    pub kind: Kind,
    pub message: String,
    /// The area's own error value, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typed: Option<serde_json::Value>,
}

impl Fault {
    pub fn new(kind: Kind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            typed: None,
        }
    }

    /// Refusal at the boundary: `what` names the argument, `value` is shown truncated.
    pub fn refused(what: &str, value: &str) -> Self {
        let mut shown: String = value.chars().take(80).collect();
        if shown.len() < value.len() {
            shown.push('…');
        }
        Self::new(Kind::Refused, format!("refused {what}: {shown:?}"))
    }

    pub fn unavailable(message: impl Into<String>) -> Self {
        Self::new(Kind::Unavailable, message)
    }

    /// Carries an area error type across the socket.
    pub fn typed<E: Serialize + std::fmt::Display>(kind: Kind, err: &E) -> Self {
        Self {
            kind,
            message: err.to_string(),
            typed: serde_json::to_value(err).ok(),
        }
    }

    /// The area error type back, if the helper sent one.
    pub fn into_typed<E: DeserializeOwned>(self) -> Result<E, Fault> {
        match self.typed.clone().map(serde_json::from_value::<E>) {
            Some(Ok(e)) => Ok(e),
            _ => Err(self),
        }
    }
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Fault {}

impl From<io::Error> for Fault {
    fn from(e: io::Error) -> Self {
        let kind = match e.kind() {
            io::ErrorKind::InvalidInput | io::ErrorKind::InvalidData => Kind::Invalid,
            io::ErrorKind::NotFound => Kind::NotFound,
            io::ErrorKind::AlreadyExists => Kind::AlreadyExists,
            io::ErrorKind::PermissionDenied => Kind::PermissionDenied,
            _ => Kind::Other,
        };
        Self::new(kind, e.to_string())
    }
}

impl From<Fault> for io::Error {
    fn from(f: Fault) -> Self {
        let kind = match f.kind {
            Kind::Refused | Kind::Invalid => io::ErrorKind::InvalidInput,
            Kind::NotFound => io::ErrorKind::NotFound,
            Kind::AlreadyExists => io::ErrorKind::AlreadyExists,
            Kind::PermissionDenied => io::ErrorKind::PermissionDenied,
            Kind::Unavailable => io::ErrorKind::ConnectionRefused,
            Kind::Other => io::ErrorKind::Other,
        };
        io::Error::new(kind, f.message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn io_errors_keep_their_kind_both_ways() {
        for kind in [
            io::ErrorKind::NotFound,
            io::ErrorKind::AlreadyExists,
            io::ErrorKind::PermissionDenied,
            io::ErrorKind::InvalidInput,
        ] {
            let back: io::Error = Fault::from(io::Error::new(kind, "x")).into();
            assert_eq!(back.kind(), kind);
        }
        let refused: io::Error = Fault::refused("domain", "a;b").into();
        assert_eq!(refused.kind(), io::ErrorKind::InvalidInput);
        assert!(refused.to_string().contains("refused domain"));
    }

    #[test]
    fn long_values_are_truncated_in_refusals() {
        let f = Fault::refused("path", &"x".repeat(500));
        assert!(f.message.len() < 120);
    }
}
