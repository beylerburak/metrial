//! Panel-owned TLS engine. Callers serialize mutations per state directory and apply
//! rendered nginx config separately; issuance never reloads nginx or changes DB state.
mod acme;
pub mod dns01;
pub mod dnsprov;
pub mod dnsq;
mod pem;
mod probe;
mod store;
#[cfg(test)]
mod tests;

pub use super::nginx::Vhost;
#[cfg(test)]
pub use super::nginx::render_tls as render_vhost;
pub use acme::issue;
#[cfg(test)]
pub use pem::validate_pem;
pub use pem::{leaf_der, leaf_info, name_covered};
pub use probe::{probe_put, probe_remove, valid_probe_token};
use serde::{Deserialize, Serialize};
use std::{fmt, io, path::PathBuf};
pub use store::{remove_domain, retire, upload};

pub const LE_PRODUCTION: &str = "https://acme-v02.api.letsencrypt.org/directory";
pub const LE_STAGING: &str = "https://acme-staging-v02.api.letsencrypt.org/directory";

#[derive(Debug)]
pub enum TlsError {
    Io(io::Error),
    Acme(instant_acme::Error),
    Invalid(String),
    Json(serde_json::Error),
    /// DNS-01: provider or propagation problem (never contains credentials).
    Dns(String),
}
impl fmt::Display for TlsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "TLS storage: {e}"),
            Self::Acme(e) => write!(f, "ACME: {e}"),
            Self::Invalid(e) => write!(f, "invalid TLS input: {e}"),
            Self::Json(e) => write!(f, "TLS state: {e}"),
            Self::Dns(e) => write!(f, "DNS: {e}"),
        }
    }
}
impl std::error::Error for TlsError {}
impl From<io::Error> for TlsError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
impl From<instant_acme::Error> for TlsError {
    fn from(e: instant_acme::Error) -> Self {
        Self::Acme(e)
    }
}
impl From<serde_json::Error> for TlsError {
    fn from(e: serde_json::Error) -> Self {
        Self::Json(e)
    }
}
fn invalid(message: &str) -> TlsError {
    TlsError::Invalid(message.into())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CertificateInfo {
    pub domains: Vec<String>,
    /// Unix seconds; earliest expiry in the supplied chain.
    pub expires_at: i64,
    /// Issuer of the leaf certificate, for display.
    #[serde(default)]
    pub issuer: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StoredCertificate {
    pub private_key: PathBuf,
    pub fullchain: PathBuf,
    pub info: CertificateInfo,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TlsOptions {
    pub force_https: bool,
    pub hsts: bool,
    /// nginx must be built with http_v3_module. No reuseport is emitted: it is a
    /// socket-wide option and must not be repeated across generated vhosts.
    pub http3: bool,
    pub include_www: bool,
    /// Extra host names of the vhost: in `server_name` always, in the HTTPS block only when the
    /// certificate covers them.
    pub hosts: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IssueRequest {
    pub domain: String,
    pub include_www: bool,
    /// Optional PEM trust anchor for private ACME services (never skips verification).
    pub ca_root: Option<PathBuf>,
    /// Wildcard certificate (`*.domain` + `domain`, DNS-01); `include_www` is then covered.
    #[serde(default)]
    pub wildcard: bool,
    /// Also name `webmail.<domain>` (a mail domain with Roundcube); only when that name resolves
    /// to this server, or the whole order fails.
    #[serde(default)]
    pub include_webmail: bool,
    /// Extra host names of the domain to put on the certificate (the caller passes only names
    /// that resolve, or the whole order fails). Ignored for a wildcard.
    #[serde(default)]
    pub extra_hosts: Vec<String>,
}
impl IssueRequest {
    /// The certificate's names: `*.domain` + `domain` for a wildcard, else [`domains`](Self::domains).
    pub fn acme_names(&self) -> Result<Vec<String>, TlsError> {
        if !self.wildcard {
            return self.domains();
        }
        if !super::valid_domain(&self.domain) {
            return Err(invalid("domain"));
        }
        Ok(vec![format!("*.{}", self.domain), self.domain.clone()])
    }
    pub fn domains(&self) -> Result<Vec<String>, TlsError> {
        if !super::valid_domain(&self.domain) {
            return Err(invalid("domain"));
        }
        let mut names = vec![self.domain.clone()];
        if self.include_www {
            let www = format!("www.{}", self.domain);
            if !super::valid_domain(&www) {
                return Err(invalid("www domain"));
            }
            names.push(www);
        }
        if self.include_webmail {
            let webmail = super::nginx::webmail_host(&self.domain);
            if !super::valid_domain(&webmail) {
                return Err(invalid("webmail domain"));
            }
            names.push(webmail);
        }
        for h in &self.extra_hosts {
            if !super::valid_domain(h) {
                return Err(invalid("extra host name"));
            }
            if !names.contains(h) {
                names.push(h.clone());
            }
        }
        Ok(names)
    }
}
/// ACME contact email: `local@domain`, printable ASCII without spaces, `<>`, quotes or `,`.
pub fn valid_contact(email: &str) -> bool {
    email.len() <= 254
        && email.split_once('@').is_some_and(|(local, domain)| {
            !local.is_empty()
                && local
                    .bytes()
                    .all(|b| b.is_ascii_graphic() && !b"<>\"',;@\\".contains(&b))
                && super::valid_domain(&domain.to_ascii_lowercase())
        })
}

/// Expired certificates also need renewal; exactly 30 days remaining does not.
pub fn needs_renewal(info: &CertificateInfo, now: i64) -> bool {
    info.expires_at.saturating_sub(now) < 30 * 24 * 60 * 60
}
