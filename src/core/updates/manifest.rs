//! The signed release manifest (`releases.json`): where it comes from, which keys sign it and
//! what it may contain. The signature is checked over the exact bytes **before** they are parsed.
//! Shared by the panel (to show what is new) and by the root side of an upgrade (to decide what
//! may be installed), which verifies it again on its own.

use std::{collections::BTreeMap, fmt, str::FromStr};

use base64::{Engine, engine::general_purpose::STANDARD};
use ring::signature::{ED25519, UnparsedPublicKey};
use serde::{Deserialize, Serialize};

/// The release signing keys (raw Ed25519 public keys, base64). Either may sign: one signs the
/// releases, the other is kept offline so a lost or leaked key can be replaced.
/// `scripts/release-manifest.py verify` reads this list from this file.
pub const PUBLIC_KEYS: [&str; 2] = [
    "g2QLW0Bex2WxMTwGV3fscx5Y/+/ZJ0yFItSYy/zCmvo=",
    "yDuVraML7w4V0NBASXWGdPAGIRyv6f9/uRxawlMtLbA=",
];

pub const PRIMARY_URL: &str = "https://metrial.dev/releases.json";
pub const FALLBACK_URL: &str =
    "https://github.com/beylerburak/metrial/releases/latest/download/releases.json";

/// Test overrides. Read from the process environment only, which on a server comes from the
/// root-owned `/etc/metrial/metrial.env`; no request can set them.
pub const URL_OVERRIDE: &str = "METRIAL_UPDATE_MANIFEST_URL";
pub const KEY_OVERRIDE: &str = "METRIAL_UPDATE_PUBLIC_KEY";

pub const MAX_MANIFEST_BYTES: usize = 1024 * 1024;
pub const MAX_SIGNATURE_BYTES: usize = 1024;
pub const MAX_RELEASES: usize = 30;
const MAX_NOTES_BYTES: usize = 64 * 1024;

/// A stable release number, `MAJOR.MINOR.PATCH`. Pre-releases and build suffixes do not parse:
/// they are never offered and never installed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u64, pub u64, pub u64);

impl FromStr for Version {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, ()> {
        let mut parts = s.split('.').map(|p| {
            let canonical = !p.is_empty()
                && p.len() <= 9
                && p.bytes().all(|b| b.is_ascii_digit())
                && (p.len() == 1 || !p.starts_with('0'));
            if canonical {
                p.parse().map_err(drop)
            } else {
                Err(())
            }
        });
        let version = Version(
            parts.next().ok_or(())??,
            parts.next().ok_or(())??,
            parts.next().ok_or(())??,
        );
        match parts.next() {
            None => Ok(version),
            Some(_) => Err(()),
        }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// The version this binary was built as.
pub fn current_version() -> Version {
    env!("CARGO_PKG_VERSION")
        .split(['-', '+'])
        .next()
        .and_then(|v| v.parse().ok())
        .unwrap_or(Version(0, 0, 0))
}

/// Where manifests come from and which keys are trusted.
#[derive(Clone, Debug)]
pub struct Source {
    /// Tried in this order.
    pub urls: Vec<String>,
    pub keys: Vec<String>,
    /// Plain HTTP to a loopback address: only with a test URL override.
    pub loopback_http: bool,
}

impl Source {
    pub fn built_in() -> Self {
        Self {
            urls: vec![PRIMARY_URL.into(), FALLBACK_URL.into()],
            keys: PUBLIC_KEYS.map(String::from).to_vec(),
            loopback_http: false,
        }
    }

    pub fn from_env() -> Self {
        let var = |name| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
        let mut source = Self::built_in();
        if let Some(url) = var(URL_OVERRIDE) {
            eprintln!("updates: TEST OVERRIDE {URL_OVERRIDE} is set, using {url}");
            source.urls = vec![url.trim().to_string()];
            source.loopback_http = true;
        }
        if let Some(key) = var(KEY_OVERRIDE) {
            eprintln!("updates: TEST OVERRIDE {KEY_OVERRIDE} is set, built-in keys are not used");
            source.keys = vec![key.trim().to_string()];
        }
        source
    }

    /// HTTPS only (and, under the test override, HTTP to loopback).
    pub fn allows(&self, url: &reqwest::Url) -> bool {
        match url.scheme() {
            "https" => url.has_host(),
            "http" if self.loopback_http => url.host_str().is_some_and(|host| {
                host == "localhost"
                    || host
                        .trim_matches(['[', ']'])
                        .parse::<std::net::IpAddr>()
                        .is_ok_and(|ip| ip.is_loopback())
            }),
            _ => false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Asset {
    pub url: String,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: Version,
    pub date: String,
    pub notes: String,
    /// By architecture (`x86_64`, `aarch64`).
    pub assets: BTreeMap<String, Asset>,
}

/// A verified manifest: stable releases, newest first, never empty.
#[derive(Clone, Debug, PartialEq)]
pub struct Manifest {
    pub releases: Vec<Release>,
}

impl Manifest {
    pub fn newest(&self) -> &Release {
        &self.releases[0]
    }
}

#[derive(Deserialize)]
struct WireManifest {
    schema: u32,
    releases: Vec<WireRelease>,
}

#[derive(Deserialize)]
struct WireRelease {
    version: String,
    date: String,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    assets: BTreeMap<String, Asset>,
}

/// Whether `signature` (base64) is a signature of exactly `bytes` by one of `keys`.
fn signed_by(bytes: &[u8], signature: &str, keys: &[String]) -> bool {
    let Ok(signature) = STANDARD.decode(signature.trim()) else {
        return false;
    };
    keys.iter().any(|key| {
        STANDARD.decode(key).is_ok_and(|key| {
            UnparsedPublicKey::new(&ED25519, key)
                .verify(bytes, &signature)
                .is_ok()
        })
    })
}

/// Verifies the signature, then parses and checks the manifest.
pub fn verify(bytes: &[u8], signature: &str, source: &Source) -> Result<Manifest, String> {
    if bytes.len() > MAX_MANIFEST_BYTES || signature.len() > MAX_SIGNATURE_BYTES {
        return Err("the release list is too large".into());
    }
    if !signed_by(bytes, signature, &source.keys) {
        return Err("the release list's signature is not valid".into());
    }
    let wire: WireManifest = serde_json::from_slice(bytes)
        .map_err(|e| format!("the release list cannot be read: {e}"))?;
    if wire.schema != 1 {
        return Err(format!(
            "the release list has schema {}, this version reads 1",
            wire.schema
        ));
    }
    if wire.releases.len() > MAX_RELEASES {
        return Err("the release list has too many releases".into());
    }
    let mut releases: Vec<Release> = Vec::new();
    for release in wire.releases {
        // Pre-releases (`1.2.0-rc.1`) are left out, anything else unreadable is an error.
        if release.version.contains(['-', '+']) {
            continue;
        }
        let version: Version = release
            .version
            .parse()
            .map_err(|()| "the release list has an invalid version".to_string())?;
        if chrono::NaiveDate::parse_from_str(&release.date, "%Y-%m-%d").is_err() {
            return Err(format!("release {version} has an invalid date"));
        }
        if release.notes.len() > MAX_NOTES_BYTES {
            return Err(format!("release {version} has too long notes"));
        }
        for asset in release.assets.values() {
            let url_ok = reqwest::Url::parse(&asset.url).is_ok_and(|url| source.allows(&url));
            let hash_ok =
                asset.sha256.len() == 64 && asset.sha256.bytes().all(|b| b.is_ascii_hexdigit());
            if !url_ok || !hash_ok {
                return Err(format!("release {version} has an invalid download entry"));
            }
        }
        if releases.iter().any(|r| r.version == version) {
            return Err(format!("release {version} is listed twice"));
        }
        releases.push(Release {
            version,
            date: release.date,
            notes: release.notes,
            assets: release.assets,
        });
    }
    if releases.is_empty() {
        return Err("the release list has no releases".into());
    }
    releases.sort_by_key(|r| std::cmp::Reverse(r.version));
    Ok(Manifest { releases })
}

#[cfg(test)]
pub(crate) mod test_keys {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    pub fn pair(seed: u8) -> (Ed25519KeyPair, String) {
        let pair = Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap();
        let public = STANDARD.encode(pair.public_key().as_ref());
        (pair, public)
    }

    pub fn sign(pair: &Ed25519KeyPair, bytes: &[u8]) -> String {
        STANDARD.encode(pair.sign(bytes).as_ref())
    }

    pub fn source(keys: Vec<String>) -> Source {
        Source {
            keys,
            ..Source::built_in()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_keys::{pair, sign, source};
    use super::*;
    use serde_json::json;

    fn release(version: &str) -> serde_json::Value {
        json!({"version": version, "date": "2027-01-10", "notes": "- x",
               "assets": {"x86_64": {"url": "https://example.test/m", "sha256": "a".repeat(64)}},
               "unknown": true})
    }

    fn signed(value: &serde_json::Value) -> (Vec<u8>, String, Source) {
        let (key, public) = pair(1);
        let bytes = serde_json::to_vec(value).unwrap();
        let signature = sign(&key, &bytes);
        (bytes, signature, source(vec![public]))
    }

    fn read(releases: Vec<serde_json::Value>) -> Result<Manifest, String> {
        let (bytes, signature, source) = signed(&json!({"schema": 1, "releases": releases}));
        verify(&bytes, &signature, &source)
    }

    #[test]
    fn versions_compare_by_number_and_exclude_prereleases() {
        let v = |s: &str| s.parse::<Version>().unwrap();
        assert!(v("0.10.0") > v("0.9.9"));
        assert!(v("1.0.0") > v("0.99.99"));
        assert!(v("0.1.1") > v("0.1.0"));
        for bad in [
            "1.0",
            "1.0.0.0",
            "1.0.0-rc.1",
            "1.0.0+b",
            "v1.0.0",
            "01.0.0",
            "1..0",
            "",
            "1.0.x",
            "-1.0.0",
            "1.0.99999999999",
        ] {
            assert!(bad.parse::<Version>().is_err(), "{bad}");
        }
    }

    #[test]
    fn accepts_either_key_and_refuses_wrong_key_or_altered_bytes() {
        let (first, first_public) = pair(1);
        let (spare, spare_public) = pair(2);
        let (stranger, _) = pair(3);
        let keys = source(vec![first_public, spare_public]);
        let bytes =
            serde_json::to_vec(&json!({"schema": 1, "releases": [release("0.2.0")]})).unwrap();
        for key in [&first, &spare] {
            assert!(verify(&bytes, &format!("{}\n", sign(key, &bytes)), &keys).is_ok());
        }
        let refused = |bytes: &[u8], signature: &str| {
            assert_eq!(
                verify(bytes, signature, &keys).unwrap_err(),
                "the release list's signature is not valid"
            );
        };
        refused(&bytes, &sign(&stranger, &bytes));
        refused(&bytes, "");
        refused(&bytes, "not base64 !");
        let signature = sign(&first, &bytes);
        let mut altered = bytes.clone();
        let at = altered.len() - 2;
        altered[at] ^= 1;
        refused(&altered, &signature);
        let mut longer = bytes.clone();
        longer.push(b'\n');
        refused(&longer, &signature);
        // Nothing is parsed before the signature is checked.
        refused(b"not json", &signature);
    }

    #[test]
    fn the_built_in_keys_are_two_valid_ed25519_keys() {
        for key in PUBLIC_KEYS {
            assert_eq!(STANDARD.decode(key).unwrap().len(), 32);
        }
        assert_ne!(PUBLIC_KEYS[0], PUBLIC_KEYS[1]);
    }

    #[test]
    fn sorts_newest_first_and_drops_prereleases() {
        let manifest = read(vec![
            release("0.2.0"),
            release("0.10.0"),
            release("1.0.0-rc.1"),
        ])
        .unwrap();
        assert_eq!(manifest.newest().version, Version(0, 10, 0));
        assert_eq!(manifest.releases.len(), 2);
    }

    #[test]
    fn enforces_the_limits() {
        assert!(read(vec![]).is_err());
        assert!(read((0..30).map(|i| release(&format!("0.{i}.0"))).collect()).is_ok());
        assert!(read((0..31).map(|i| release(&format!("0.{i}.0"))).collect()).is_err());
        assert!(read(vec![release("0.2.0"), release("0.2.0")]).is_err());
        assert!(read(vec![release("two")]).is_err());
        for (field, value) in [
            ("date", json!("yesterday")),
            ("notes", json!("x".repeat(MAX_NOTES_BYTES + 1))),
            (
                "assets",
                json!({"x86_64": {"url": "http://example.test/m", "sha256": "a".repeat(64)}}),
            ),
            (
                "assets",
                json!({"x86_64": {"url": "file:///bin/sh", "sha256": "a".repeat(64)}}),
            ),
            (
                "assets",
                json!({"x86_64": {"url": "http://127.0.0.1/m", "sha256": "a".repeat(64)}}),
            ),
            (
                "assets",
                json!({"x86_64": {"url": "https://example.test/m", "sha256": "abc"}}),
            ),
        ] {
            let mut bad = release("0.2.0");
            bad[field] = value;
            assert!(read(vec![bad.clone()]).is_err(), "{field}: {bad}");
        }
        let (bytes, signature, source) = signed(&json!({"schema": 2, "releases": []}));
        assert!(
            verify(&bytes, &signature, &source)
                .unwrap_err()
                .contains("schema")
        );
        let (bytes, signature, source) =
            signed(&json!({"pad": "x".repeat(MAX_MANIFEST_BYTES), "schema": 1}));
        assert!(
            verify(&bytes, &signature, &source)
                .unwrap_err()
                .contains("too large")
        );
    }

    #[test]
    fn plain_http_needs_the_test_override_and_loopback() {
        let url = |s: &str| reqwest::Url::parse(s).unwrap();
        let mut source = Source::built_in();
        assert!(source.allows(&url("https://metrial.dev/releases.json")));
        assert!(!source.allows(&url("http://127.0.0.1:1/releases.json")));
        source.loopback_http = true;
        assert!(source.allows(&url("http://127.0.0.1:1/releases.json")));
        assert!(source.allows(&url("http://[::1]:1/releases.json")));
        assert!(!source.allows(&url("http://10.0.0.1/releases.json")));
        assert!(!source.allows(&url("http://example.test/releases.json")));
    }
}
