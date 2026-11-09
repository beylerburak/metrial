//! Area `tls`: certificates in the TLS store (`<tls_dir>/<domain>/<generation>/`) and the ACME
//! orders that fill it. The store and the ACME account key belong to the helper; the panel never
//! reads them. DNS-01 is split so the DNS provider's credentials stay in the panel: the helper
//! only starts an order (`dns01_begin`, returns the TXT records) and finishes it
//! (`dns01_complete`); the panel publishes and removes the records in between.
//!
//! The ACME directory, the CA root and the store location come from the helper's own
//! configuration. A request that names a different CA root, or an order URL on another host than
//! the directory, is refused.

use std::{
    fmt, io,
    os::fd::OwnedFd,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::{Ctx, Done, block_on, no_fds};
use crate::hosting::{
    HostingConfig,
    tls::{
        self, IssueRequest, StoredCertificate, TlsError,
        dns01::{self, PendingOrder},
    },
};
use crate::privsep::{Fault, Host, Kind, account::check_domain};

/// Largest key and chain accepted for upload.
const MAX_KEY: usize = 64 * 1024;
const MAX_CHAIN: usize = 256 * 1024;
const MAX_ORDER_URL: usize = 2048;
/// Most certificates looked up by one `Names` request.
const MAX_NAMES: usize = 10_000;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Req {
    /// HTTP-01 order for the request's names (nginx serves the challenge folder).
    Issue {
        request: IssueRequest,
        contact: Option<String>,
    },
    /// Starts a DNS-01 order; answers the TXT records to publish.
    Dns01Begin {
        request: IssueRequest,
        contact: Option<String>,
    },
    /// Validates a started order (records published) and stores the certificate.
    Dns01Complete {
        request: IssueRequest,
        order_url: String,
        contact: Option<String>,
    },
    /// Stores an uploaded key and chain (one bundle is fine: CSRs, unrelated certificates and
    /// text are dropped, the chain is ordered). The answer's names are the certificate's SANs.
    Upload {
        domain: String,
        include_www: bool,
        key_pem: String,
        chain_pem: String,
    },
    /// The SAN names of stored certificates (`<tls_dir>/<name>/<generation>/fullchain.pem`), in
    /// order; `null` for a file that is missing or unreadable.
    Names {
        fullchains: Vec<PathBuf>,
    },
    /// Deletes every generation of `domain` except `keep` (none kept when `None`).
    Retire {
        domain: String,
        keep: Option<String>,
    },
    Remove {
        domain: String,
    },
    /// Puts a random file into the HTTP-01 challenge folder (a reachability probe before an order
    /// for a domain behind a proxy); answers its name and content.
    ProbePut,
    /// Deletes a probe file (`metrial-probe-<32 hex>`).
    ProbeRemove {
        token: String,
    },
}

/// A reachability probe served at `/.well-known/acme-challenge/<token>`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Probe {
    pub token: String,
    pub content: String,
}

/// `TlsError` on the wire: it holds `io::Error` and ACME errors, which have no serde form.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TlsWire {
    pub kind: TlsKind,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TlsKind {
    Invalid,
    Acme,
    Dns,
    Io,
    Json,
}

impl fmt::Display for TlsWire {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl From<&TlsError> for TlsWire {
    fn from(e: &TlsError) -> Self {
        // The inner message only: `TlsError`'s own Display adds the prefix again on the way back.
        let (kind, message) = match e {
            TlsError::Invalid(m) => (TlsKind::Invalid, m.clone()),
            TlsError::Acme(e) => (TlsKind::Acme, e.to_string()),
            TlsError::Dns(m) => (TlsKind::Dns, m.clone()),
            TlsError::Io(e) => (TlsKind::Io, e.to_string()),
            TlsError::Json(e) => (TlsKind::Json, e.to_string()),
        };
        Self { kind, message }
    }
}

impl From<TlsWire> for TlsError {
    fn from(w: TlsWire) -> Self {
        match w.kind {
            TlsKind::Invalid => TlsError::Invalid(w.message),
            TlsKind::Acme => TlsError::Acme(instant_acme::Error::Other(w.message.into())),
            TlsKind::Dns => TlsError::Dns(w.message),
            TlsKind::Io => TlsError::Io(io::Error::other(w.message)),
            TlsKind::Json => {
                TlsError::Json(<serde_json::Error as serde::de::Error>::custom(w.message))
            }
        }
    }
}

fn fault(e: TlsError) -> Fault {
    let wire = TlsWire::from(&e);
    let kind = match wire.kind {
        TlsKind::Invalid | TlsKind::Acme | TlsKind::Dns => Kind::Invalid,
        TlsKind::Io | TlsKind::Json => Kind::Other,
    };
    Fault {
        kind,
        message: e.to_string(),
        typed: serde_json::to_value(&wire).ok(),
    }
}

/// A fault back into the engine's error: its own value when the helper sent one, else an
/// `Io` error carrying the fault's message (boundary refusals, an unreachable helper).
fn error(f: Fault) -> TlsError {
    match f.into_typed::<TlsWire>() {
        Ok(w) => w.into(),
        Err(f) => TlsError::Io(io::Error::from(f)),
    }
}

/// A generation folder: 32 lowercase hex digits (`store::save`).
pub fn valid_generation(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The helper's configuration with the panel's ACME contact applied (the panel overlays its
/// database setting; the helper checks it).
pub(super) fn config(ctx: &Ctx, contact: Option<&str>) -> Result<HostingConfig, Fault> {
    let mut cfg = ctx.hosting.clone();
    if let Some(c) = contact {
        if !tls::valid_contact(c) {
            return Err(Fault::refused("ACME contact", c));
        }
        cfg.acme_contact = Some(c.to_string());
    }
    Ok(cfg)
}

/// The order names must be valid. The CA root is always the helper's own: whatever the request
/// names is replaced (a path from the client is never read), so a panel whose environment differs
/// from the helper's still gets the helper's trust anchor.
fn check_request(ctx: &Ctx, mut r: IssueRequest) -> Result<IssueRequest, Fault> {
    check_domain(&r.domain)?;
    r.acme_names()
        .map_err(|_| Fault::refused("certificate names", &r.domain))?;
    r.ca_root = ctx.hosting.acme_ca_root.clone();
    Ok(r)
}

/// `host[:port]` of an `https://` (or, for the configured directory, `http://`) URL.
fn authority(url: &str, http_ok: bool) -> Option<String> {
    if url.len() > MAX_ORDER_URL || url.bytes().any(|b| b.is_ascii_control() || b == b' ') {
        return None;
    }
    let rest = url
        .strip_prefix("https://")
        .or_else(|| http_ok.then(|| url.strip_prefix("http://")).flatten())?;
    let auth = rest.split(['/', '?', '#']).next()?;
    if auth.is_empty() || auth.contains(['@', '\\']) {
        return None;
    }
    Some(auth.to_ascii_lowercase())
}

/// The order URL must be https on the host of the configured ACME directory.
fn check_order_url(ctx: &Ctx, url: &str) -> Result<(), Fault> {
    let ours = authority(&ctx.hosting.acme_directory_url, true);
    match (authority(url, false), ours) {
        (Some(a), Some(b)) if a == b => Ok(()),
        _ => Err(Fault::refused("order URL", url)),
    }
}

pub fn handle(ctx: &Ctx, req: Req, fds: Vec<OwnedFd>) -> Result<Done, Fault> {
    no_fds(&fds)?;
    match req {
        Req::Issue { request, contact } => {
            let request = check_request(ctx, request)?;
            if request.wildcard {
                return Err(Fault::refused("wildcard (HTTP-01)", &request.domain));
            }
            let cfg = config(ctx, contact.as_deref())?;
            Done::value(&block_on(tls::issue(&cfg, &request)).map_err(fault)?)
        }
        Req::Dns01Begin { request, contact } => {
            let request = check_request(ctx, request)?;
            let cfg = config(ctx, contact.as_deref())?;
            Done::value(&block_on(dns01::begin(&cfg, &request)).map_err(fault)?)
        }
        Req::Dns01Complete {
            request,
            order_url,
            contact,
        } => {
            let request = check_request(ctx, request)?;
            check_order_url(ctx, &order_url)?;
            let cfg = config(ctx, contact.as_deref())?;
            Done::value(&block_on(dns01::complete(&cfg, &request, &order_url)).map_err(fault)?)
        }
        Req::Upload {
            domain,
            include_www,
            key_pem,
            chain_pem,
        } => {
            check_domain(&domain)?;
            if key_pem.len() > MAX_KEY || chain_pem.len() > MAX_CHAIN {
                return Err(Fault::refused("certificate size", &domain));
            }
            let now = chrono::Utc::now().timestamp();
            let stored = tls::upload(
                &ctx.hosting,
                &domain,
                include_www,
                &key_pem,
                &chain_pem,
                now,
            )
            .map_err(fault)?;
            Done::value(&stored)
        }
        Req::Names { fullchains } => {
            if fullchains.len() > MAX_NAMES {
                return Err(Fault::refused(
                    "certificate count",
                    &fullchains.len().to_string(),
                ));
            }
            Done::value(&stored_names(&ctx.hosting, &fullchains))
        }
        Req::Retire { domain, keep } => {
            check_domain(&domain)?;
            if let Some(k) = &keep
                && !valid_generation(k)
            {
                return Err(Fault::refused("generation", k));
            }
            tls::retire(&ctx.hosting, &domain, keep.as_deref()).map_err(fault)?;
            Done::unit()
        }
        Req::Remove { domain } => {
            check_domain(&domain)?;
            tls::remove_domain(&ctx.hosting, &domain).map_err(fault)?;
            Done::unit()
        }
        Req::ProbePut => {
            let (token, content) = tls::probe_put(&ctx.hosting).map_err(fault)?;
            Done::value(&Probe { token, content })
        }
        Req::ProbeRemove { token } => {
            if !tls::valid_probe_token(&token) {
                return Err(Fault::refused("probe", &token));
            }
            tls::probe_remove(&ctx.hosting, &token).map_err(fault)?;
            Done::unit()
        }
    }
}

/// The SAN names of each stored full chain; `None` for a path outside the store, a missing file
/// or one that does not parse.
fn stored_names(cfg: &HostingConfig, fullchains: &[PathBuf]) -> Vec<Option<Vec<String>>> {
    let root = std::fs::canonicalize(&cfg.tls_dir).ok();
    fullchains
        .iter()
        .map(|p| {
            let root = root.as_deref()?;
            let real = super::site::in_tls_store(root, p, "fullchain.pem").ok()?;
            let pem = std::fs::read_to_string(real).ok()?;
            tls::leaf_info(&pem).map(|(names, _, _)| names)
        })
        .collect()
}

/// The generation folder a stored file lives in (`<tls_dir>/<domain>/<generation>/x.pem`).
fn generation_of(path: &Path) -> Option<String> {
    let name = path.parent()?.file_name()?.to_str()?;
    valid_generation(name).then(|| name.to_string())
}

impl Host {
    /// HTTP-01 certificate for the request's names.
    pub fn tls_issue(
        &self,
        request: &IssueRequest,
        contact: Option<&str>,
    ) -> Result<StoredCertificate, TlsError> {
        self.call(super::Request::Tls(Req::Issue {
            request: request.clone(),
            contact: contact.map(str::to_string),
        }))
        .map_err(error)
    }

    pub fn tls_dns01_begin(
        &self,
        request: &IssueRequest,
        contact: Option<&str>,
    ) -> Result<PendingOrder, TlsError> {
        self.call(super::Request::Tls(Req::Dns01Begin {
            request: request.clone(),
            contact: contact.map(str::to_string),
        }))
        .map_err(error)
    }

    pub fn tls_dns01_complete(
        &self,
        request: &IssueRequest,
        order_url: &str,
        contact: Option<&str>,
    ) -> Result<StoredCertificate, TlsError> {
        self.call(super::Request::Tls(Req::Dns01Complete {
            request: request.clone(),
            order_url: order_url.to_string(),
            contact: contact.map(str::to_string),
        }))
        .map_err(error)
    }

    /// Stores an uploaded key and chain for `domain` (`www.` must be covered when
    /// `include_www`); the stored certificate's names are its SANs.
    pub fn tls_upload(
        &self,
        domain: &str,
        include_www: bool,
        key_pem: &str,
        chain_pem: &str,
    ) -> Result<StoredCertificate, TlsError> {
        self.call(super::Request::Tls(Req::Upload {
            domain: domain.to_string(),
            include_www,
            key_pem: key_pem.to_string(),
            chain_pem: chain_pem.to_string(),
        }))
        .map_err(error)
    }

    /// The actual SAN names of stored certificates, by full-chain path (`None` per file that is
    /// missing or not a stored generation).
    pub fn tls_names(&self, fullchains: &[PathBuf]) -> Result<Vec<Option<Vec<String>>>, TlsError> {
        self.call(super::Request::Tls(Req::Names {
            fullchains: fullchains.to_vec(),
        }))
        .map_err(error)
    }

    /// Deletes the other generations of `domain`; `keep` is a file of the generation to keep
    /// (its fullchain). An empty or unrecognised path keeps nothing.
    pub fn tls_retire(&self, domain: &str, keep: &Path) -> Result<(), TlsError> {
        self.call(super::Request::Tls(Req::Retire {
            domain: domain.to_string(),
            keep: generation_of(keep),
        }))
        .map_err(error)
    }

    pub fn tls_probe_put(&self) -> Result<Probe, TlsError> {
        self.call(super::Request::Tls(Req::ProbePut)).map_err(error)
    }

    pub fn tls_probe_remove(&self, token: &str) -> Result<(), TlsError> {
        self.call(super::Request::Tls(Req::ProbeRemove {
            token: token.to_string(),
        }))
        .map_err(error)
    }

    pub fn tls_remove(&self, domain: &str) -> Result<(), TlsError> {
        self.call(super::Request::Tls(Req::Remove {
            domain: domain.to_string(),
        }))
        .map_err(error)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::super::{Request, dispatch};
    use super::*;
    use crate::hosting::{mail::MailConfig, systemd::SystemdConfig};
    use crate::privsep::Kind;

    fn ctx(dir: &Path) -> Ctx {
        Ctx {
            hosting: HostingConfig {
                tls_dir: dir.join("tls"),
                vhosts_root: dir.join("vhosts"),
                acme_directory_url: "https://acme.test/directory".into(),
                ..HostingConfig::dev()
            },
            systemd: SystemdConfig::dev(),
            mail: MailConfig::dev(),
        }
    }

    fn run(ctx: &Ctx, req: Req) -> Result<Done, Fault> {
        dispatch(ctx, Request::Tls(req), vec![])
    }

    fn issue_request(domain: &str) -> IssueRequest {
        IssueRequest {
            domain: domain.into(),
            include_www: false,
            ca_root: None,
            wildcard: false,
            include_webmail: false,
            extra_hosts: Vec::new(),
        }
    }

    fn refused(r: Result<Done, Fault>, what: &str) {
        match r {
            Err(f) => {
                assert_eq!(f.kind, Kind::Refused, "{what}: {f}");
            }
            Ok(_) => panic!("{what}: was accepted"),
        }
    }

    #[test]
    fn bad_domains_are_refused_everywhere() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ctx(tmp.path());
        for bad in [
            "a.test;id",
            "../etc",
            "a.test/../b.test",
            "",
            "A.TEST",
            "nodot",
        ] {
            let req = || issue_request(bad);
            refused(
                run(
                    &ctx,
                    Req::Issue {
                        request: req(),
                        contact: None,
                    },
                ),
                bad,
            );
            refused(
                run(
                    &ctx,
                    Req::Dns01Begin {
                        request: req(),
                        contact: None,
                    },
                ),
                bad,
            );
            refused(
                run(
                    &ctx,
                    Req::Dns01Complete {
                        request: req(),
                        order_url: "https://acme.test/order/1".into(),
                        contact: None,
                    },
                ),
                bad,
            );
            refused(
                run(
                    &ctx,
                    Req::Upload {
                        domain: bad.into(),
                        include_www: false,
                        key_pem: String::new(),
                        chain_pem: String::new(),
                    },
                ),
                bad,
            );
            refused(
                run(
                    &ctx,
                    Req::Retire {
                        domain: bad.into(),
                        keep: None,
                    },
                ),
                bad,
            );
            refused(run(&ctx, Req::Remove { domain: bad.into() }), bad);
        }
        // Nothing was created in the store.
        assert!(!tmp.path().join("tls").exists());
    }

    #[test]
    fn foreign_ca_root_is_replaced_wildcard_and_contact_are_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ctx(tmp.path());
        let mut foreign = issue_request("a.test");
        foreign.ca_root = Some(PathBuf::from("/etc/shadow"));
        // A client-supplied trust anchor is never read: the helper's own replaces it.
        let checked = check_request(&ctx, foreign).unwrap();
        assert_eq!(checked.ca_root, ctx.hosting.acme_ca_root);
        let mut wildcard = issue_request("a.test");
        wildcard.wildcard = true;
        refused(
            run(
                &ctx,
                Req::Issue {
                    request: wildcard,
                    contact: None,
                },
            ),
            "wildcard over HTTP-01",
        );
        for contact in [
            "x",
            "a b@c.test",
            "a@b.test\nBcc: x",
            "<a>@b.test",
            "a@../x",
        ] {
            refused(
                run(
                    &ctx,
                    Req::Issue {
                        request: issue_request("a.test"),
                        contact: Some(contact.into()),
                    },
                ),
                contact,
            );
        }
    }

    #[test]
    fn order_urls_must_be_https_on_the_directory_host() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ctx(tmp.path());
        for url in [
            "https://evil.test/order/1",
            "http://acme.test/order/1",
            "https://acme.test@evil.test/order/1",
            "https://acme.test.evil.test/order/1",
            "https://acme.test:8443/order/1",
            "https://acme.test\\@evil.test/",
            "https://acme.test/o r",
            "file:///etc/passwd",
            "acme.test/order/1",
            "",
        ] {
            refused(
                run(
                    &ctx,
                    Req::Dns01Complete {
                        request: issue_request("a.test"),
                        order_url: url.into(),
                        contact: None,
                    },
                ),
                url,
            );
        }
        assert!(check_order_url(&ctx, "https://ACME.test/acme/order/1").is_ok());
        assert!(check_order_url(&ctx, "https://acme.test/acme/order/1?x=1").is_ok());
    }

    #[test]
    fn retire_keep_must_be_a_generation_id() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ctx(tmp.path());
        for keep in [
            "../b.test/00000000000000000000000000000000",
            "/etc",
            "..",
            "abc",
            "0123456789ABCDEF0123456789ABCDEF",
            "0123456789abcdef0123456789abcdef/x",
        ] {
            refused(
                run(
                    &ctx,
                    Req::Retire {
                        domain: "a.test".into(),
                        keep: Some(keep.into()),
                    },
                ),
                keep,
            );
        }
        assert_eq!(
            generation_of(Path::new(
                "/s/a.test/0123456789abcdef0123456789abcdef/fullchain.pem"
            ))
            .as_deref(),
            Some("0123456789abcdef0123456789abcdef")
        );
        assert_eq!(generation_of(Path::new("")), None);
        assert_eq!(generation_of(Path::new("/etc/passwd")), None);
    }

    #[test]
    fn upload_limits_and_pem_are_checked() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ctx(tmp.path());
        refused(
            run(
                &ctx,
                Req::Upload {
                    domain: "a.test".into(),
                    include_www: false,
                    key_pem: "x".repeat(MAX_KEY + 1),
                    chain_pem: String::new(),
                },
            ),
            "big key",
        );
        // Garbage PEM is the engine's own error (Invalid), not a panic or a stored file.
        let err = run(
            &ctx,
            Req::Upload {
                domain: "a.test".into(),
                include_www: false,
                key_pem: "nope".into(),
                chain_pem: "nope".into(),
            },
        )
        .err()
        .expect("garbage refused");
        assert_eq!(err.kind, Kind::Invalid);
        assert!(!tmp.path().join("tls/a.test").exists());
    }

    #[test]
    fn upload_retire_and_remove_in_dev() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ctx(tmp.path());
        let host = Host::Local(std::sync::Arc::new(ctx.clone()));
        let cert = rcgen::generate_simple_self_signed(vec!["a.test".to_string()]).unwrap();
        let (key, chain) = (cert.signing_key.serialize_pem(), cert.cert.pem());
        let first = host.tls_upload("a.test", false, &key, &chain).unwrap();
        let second = host.tls_upload("a.test", false, &key, &chain).unwrap();
        assert_ne!(first.fullchain, second.fullchain);
        assert!(
            first
                .fullchain
                .starts_with(tmp.path().join("tls").canonicalize().unwrap())
        );
        assert_eq!(first.info.domains, ["a.test"]);
        // The stored SANs read back; paths outside the store answer nothing.
        let names = host
            .tls_names(&[
                second.fullchain.clone(),
                tmp.path().join("elsewhere/fullchain.pem"),
                second.private_key.clone(),
            ])
            .unwrap();
        assert_eq!(names, [Some(vec!["a.test".to_string()]), None, None]);
        host.tls_retire("a.test", &second.fullchain).unwrap();
        assert!(!first.fullchain.exists());
        assert!(second.fullchain.exists());
        // Nothing recognisable to keep: everything goes (as before the split).
        host.tls_retire("a.test", Path::new("")).unwrap();
        assert!(!second.fullchain.exists());
        let third = host.tls_upload("a.test", false, &key, &chain).unwrap();
        host.tls_remove("a.test").unwrap();
        assert!(!third.fullchain.exists());
        host.tls_remove("a.test").unwrap();
    }

    #[test]
    fn engine_errors_survive_the_wire() {
        let tmp = tempfile::tempdir().unwrap();
        let host = Host::Local(std::sync::Arc::new(ctx(tmp.path())));
        let err = host.tls_upload("a.test", false, "k", "c").unwrap_err();
        assert!(matches!(err, TlsError::Invalid(_)), "{err}");
        for e in [
            TlsError::Invalid("bad".into()),
            TlsError::Dns("txt".into()),
            TlsError::Acme(instant_acme::Error::Other("rate limited".into())),
        ] {
            let before = e.to_string();
            let back = error(fault(e));
            assert_eq!(back.to_string(), before);
        }
        let io = error(fault(TlsError::Io(io::Error::other("disk"))));
        assert!(matches!(io, TlsError::Io(_)));
        // A boundary refusal arrives as a plain error (not Invalid: a correct panel never trips it).
        let refused = error(Fault::refused("domain", "x"));
        assert!(matches!(refused, TlsError::Io(_)));
    }

    #[test]
    fn requests_refuse_unknown_fields() {
        let ok = r#"{"remove":{"domain":"a.test"}}"#;
        assert!(serde_json::from_str::<Request>(&format!(r#"{{"tls":{ok}}}"#)).is_ok());
        for bad in [
            r#"{"tls":{"remove":{"domain":"a.test","path":"/etc"}}}"#,
            r#"{"tls":{"retire":{"domain":"a.test","keep":null,"dir":"/"}}}"#,
            r#"{"tls":{"issue":{"request":{"domain":"a.test","include_www":false,"ca_root":null,"cmd":"id"},"contact":null}}}"#,
            r#"{"tls":{"issue":{"request":{"domain":"a.test","include_www":false,"ca_root":null},"contact":null,"directory":"https://x"}}}"#,
            r#"{"tls":{"shell":{}}}"#,
        ] {
            assert!(serde_json::from_str::<Request>(bad).is_err(), "{bad}");
        }
    }
}
