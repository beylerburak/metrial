//! Incremental snapshot repositories (format version 1, docs/backup-destinations.md): encrypted,
//! deduplicated, content-defined chunks in packs on any [`Store`]. Everything here works on
//! plain `io::Result`; the async store calls are bridged with the runtime handle in the
//! blocking workers (one per run).
pub mod chunker;
#[cfg(test)]
mod depth_tests;
mod pack;
mod prune;
pub mod tree;

pub use pack::{CHECKPOINT_BYTES, Reader, Writer};
pub use prune::{PruneStats, prune};
pub use tree::{Selection, extract_to_dir, materialize, tar_tree, write_tar};

use super::store::Store;
use chacha20poly1305::{
    XChaCha20Poly1305,
    aead::{Aead, KeyInit},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::HashMap;
use std::io;

pub type BlobId = [u8; 32];
const NONCE: usize = 24;
pub const VERSION: u32 = 1;
/// Largest metadata object read in one piece (index, snapshot, config, key).
const MAX_OBJECT: usize = 256 * 1024 * 1024;

pub fn err(m: impl std::fmt::Display) -> io::Error {
    io::Error::other(m.to_string())
}
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
pub fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}
pub fn blob_id(s: &str) -> io::Result<BlobId> {
    unhex(s)
        .and_then(|v| v.try_into().ok())
        .ok_or_else(|| err("invalid blob id"))
}
fn random<const N: usize>() -> io::Result<[u8; N]> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).map_err(|_| err("random"))?;
    Ok(b)
}

/// The repository's master key: encryption + blob id (HMAC) keys.
#[derive(Clone)]
pub struct Keys {
    enc: [u8; 32],
    id: [u8; 32],
}

impl Keys {
    fn cipher(&self) -> XChaCha20Poly1305 {
        XChaCha20Poly1305::new((&self.enc).into())
    }
    /// `nonce || ciphertext`.
    pub fn seal(&self, plain: &[u8]) -> io::Result<Vec<u8>> {
        let nonce = random::<NONCE>()?;
        let ct = self
            .cipher()
            .encrypt((&nonce).into(), plain)
            .map_err(|_| err("encryption failed"))?;
        let mut out = Vec::with_capacity(NONCE + ct.len());
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&ct);
        Ok(out)
    }
    pub fn open(&self, data: &[u8]) -> io::Result<Vec<u8>> {
        if data.len() < NONCE + 16 {
            return Err(err("corrupt backup object"));
        }
        let (nonce, ct) = data.split_at(NONCE);
        let nonce: [u8; NONCE] = nonce.try_into().map_err(|_| err("nonce"))?;
        self.cipher()
            .decrypt((&nonce).into(), ct)
            .map_err(|_| err("backup object does not decrypt (wrong key or corrupt)"))
    }
    pub fn blob_id(&self, plain: &[u8]) -> BlobId {
        let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &self.id);
        ring::hmac::sign(&key, plain)
            .as_ref()
            .try_into()
            .expect("32-byte tag")
    }
}

/// Argon2id cost of the password key.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct Kdf {
    pub m: u32,
    pub t: u32,
    pub p: u32,
}
impl Kdf {
    /// OWASP's Argon2id minimum (19 MiB, 2 passes): a short spike per run, not a resident cost.
    pub const STANDARD: Kdf = Kdf {
        m: 19 * 1024,
        t: 2,
        p: 1,
    };
    /// Most cost a key file may ask for. The file is read from the repository, which may be the
    /// customer's; metrial has only ever written [`Kdf::STANDARD`].
    const MAX: Kdf = Kdf {
        m: 64 * 1024,
        t: 4,
        p: 4,
    };
    fn key(&self, password: &str, salt: &[u8]) -> io::Result<[u8; 32]> {
        if self.m > Self::MAX.m || self.t > Self::MAX.t || self.p > Self::MAX.p {
            return Err(err("key derivation cost out of range"));
        }
        let params =
            argon2::Params::new(self.m, self.t, self.p, Some(32)).map_err(|_| err("kdf params"))?;
        let a = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
        let mut out = [0u8; 32];
        a.hash_password_into(password.as_bytes(), salt, &mut out)
            .map_err(|_| err("key derivation failed"))?;
        Ok(out)
    }
}

#[derive(Serialize, Deserialize)]
struct KeyFile {
    kdf: String,
    #[serde(flatten)]
    cost: Kdf,
    salt: String,
    data: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub version: u32,
    pub id: String,
    pub chunker: chunker::Params,
    pub created: DateTime<Utc>,
}

/// One snapshot (a full restore point).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub time: DateTime<Utc>,
    pub tree: String,
    pub subscription_id: i64,
    pub domain: String,
    pub content: serde_json::Value,
    pub stats: serde_json::Value,
}

#[derive(Debug, Clone, Copy)]
pub struct Loc {
    pub pack: u32,
    pub offset: u32,
    pub length: u32,
    pub raw: u32,
    pub tree: bool,
}

/// All blobs the repository's indexes know, by id.
#[derive(Default)]
pub struct Index {
    pub packs: Vec<String>,
    pub blobs: HashMap<BlobId, Loc>,
    /// Index objects these entries came from.
    pub files: Vec<String>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct IndexFile {
    pub packs: Vec<IndexPack>,
}
#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct IndexPack {
    pub id: String,
    pub blobs: Vec<IndexBlob>,
}
#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct IndexBlob {
    pub id: String,
    /// `d` data, `t` tree.
    pub t: String,
    pub o: u32,
    pub l: u32,
    pub r: u32,
}

pub struct Repo {
    pub store: Store,
    pub keys: Keys,
    pub config: Config,
}

fn object_name(dir: &str, name: &str) -> io::Result<String> {
    if name.is_empty()
        || name.len() > 100
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(err("invalid repository object name"));
    }
    Ok(format!("{dir}/{name}"))
}

impl Repo {
    /// Creates a repository in an empty location.
    pub async fn init(store: Store, password: &str, kdf: Kdf) -> io::Result<Repo> {
        if !store.list("keys").await?.is_empty() {
            return Err(err("a repository already exists there"));
        }
        let master = random::<64>()?;
        let keys = Keys {
            enc: master[..32].try_into().expect("32"),
            id: master[32..].try_into().expect("32"),
        };
        let salt = random::<16>()?;
        let wrap = Keys {
            enc: kdf.key(password, &salt)?,
            id: [0; 32],
        };
        let kf = KeyFile {
            kdf: "argon2id".into(),
            cost: kdf,
            salt: hex(&salt),
            data: hex(&wrap.seal(&master)?),
        };
        let seed = u64::from_le_bytes(random::<8>()?);
        let config = Config {
            version: VERSION,
            id: hex(&random::<16>()?),
            chunker: chunker::Params::standard(seed),
            created: Utc::now(),
        };
        let repo = Repo {
            store,
            keys,
            config,
        };
        repo.put_json("config", &repo.config).await?;
        repo.store
            .put_bytes(
                &object_name("keys", &hex(&random::<16>()?))?,
                serde_json::to_vec(&kf).map_err(err)?,
            )
            .await?;
        Ok(repo)
    }

    /// Opens with the password (any of the key files).
    pub async fn open(store: Store, password: &str) -> io::Result<Repo> {
        let keys = store.list("keys").await?;
        if keys.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "no repository there",
            ));
        }
        let mut master = None;
        for (name, _) in keys {
            let raw = store.get_bytes(&format!("keys/{name}"), 64 * 1024).await?;
            let Ok(kf) = serde_json::from_slice::<KeyFile>(&raw) else {
                continue;
            };
            if kf.kdf != "argon2id" {
                continue;
            }
            let salt = unhex(&kf.salt).ok_or_else(|| err("key salt"))?;
            let cost = kf.cost;
            let pw = password.to_string();
            let key = tokio::task::spawn_blocking(move || cost.key(&pw, &salt))
                .await
                .map_err(err)??;
            let wrap = Keys {
                enc: key,
                id: [0; 32],
            };
            if let Ok(m) = wrap.open(&unhex(&kf.data).ok_or_else(|| err("key data"))?)
                && m.len() == 64
            {
                master = Some(m);
                break;
            }
        }
        let master = master.ok_or_else(|| err("wrong recovery key for this repository"))?;
        let keys = Keys {
            enc: master[..32].try_into().expect("32"),
            id: master[32..].try_into().expect("32"),
        };
        let config: Config = {
            let raw = store.get_bytes("config", 64 * 1024).await?;
            serde_json::from_slice(&decompress(&keys.open(&raw)?, 64 * 1024)?).map_err(err)?
        };
        if config.version != VERSION || !config.chunker.valid() {
            return Err(err("unsupported repository version"));
        }
        Ok(Repo {
            store,
            keys,
            config,
        })
    }

    pub async fn open_or_init(store: Store, password: &str) -> io::Result<Repo> {
        match Repo::open(store.clone(), password).await {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                Repo::init(store, password, Kdf::STANDARD).await
            }
            other => other,
        }
    }

    pub async fn put_json<T: Serialize>(&self, name: &str, v: &T) -> io::Result<()> {
        let plain = serde_json::to_vec(v).map_err(err)?;
        let packed = zstd::encode_all(&plain[..], 3)?;
        self.store.put_bytes(name, self.keys.seal(&packed)?).await
    }

    pub async fn get_json<T: DeserializeOwned>(&self, name: &str) -> io::Result<T> {
        let raw = self.store.get_bytes(name, MAX_OBJECT).await?;
        let plain = self.keys.open(&raw)?;
        serde_json::from_slice(&decompress(&plain, MAX_OBJECT)?).map_err(err)
    }

    /// Snapshots by id, oldest first.
    pub async fn snapshots(&self) -> io::Result<Vec<(String, Snapshot)>> {
        let mut out = Vec::new();
        for (name, _) in self.store.list("snapshots").await? {
            let s: Snapshot = self.get_json(&format!("snapshots/{name}")).await?;
            out.push((name, s));
        }
        out.sort_by_key(|a| a.1.time);
        Ok(out)
    }

    pub async fn snapshot(&self, id: &str) -> io::Result<Snapshot> {
        self.get_json(&object_name("snapshots", id)?).await
    }

    pub async fn forget(&self, id: &str) -> io::Result<()> {
        self.store.delete(&object_name("snapshots", id)?).await
    }

    pub async fn save_snapshot(&self, s: &Snapshot) -> io::Result<String> {
        let id = format!(
            "{}-{}",
            s.time.format("%Y%m%dT%H%M%SZ"),
            hex(&random::<6>()?)
        );
        self.put_json(&object_name("snapshots", &id)?, s).await?;
        Ok(id)
    }

    pub async fn load_index(&self) -> io::Result<Index> {
        let mut index = Index::default();
        let mut pack_no: HashMap<String, u32> = HashMap::new();
        for (name, _) in self.store.list("index").await? {
            let f: IndexFile = self.get_json(&format!("index/{name}")).await?;
            for p in f.packs {
                let n = *pack_no.entry(p.id.clone()).or_insert_with(|| {
                    index.packs.push(p.id.clone());
                    (index.packs.len() - 1) as u32
                });
                for b in p.blobs {
                    index.blobs.insert(
                        blob_id(&b.id)?,
                        Loc {
                            pack: n,
                            offset: b.o,
                            length: b.l,
                            raw: b.r,
                            tree: b.t == "t",
                        },
                    );
                }
            }
            index.files.push(name);
        }
        Ok(index)
    }

    pub(crate) async fn write_index(&self, packs: Vec<IndexPack>) -> io::Result<Option<String>> {
        if packs.is_empty() {
            return Ok(None);
        }
        let name = hex(&random::<16>()?);
        self.put_json(&format!("index/{name}"), &IndexFile { packs })
            .await?;
        Ok(Some(name))
    }
}

pub fn decompress(data: &[u8], max: usize) -> io::Result<Vec<u8>> {
    use std::io::Read;
    let mut out = Vec::new();
    zstd::Decoder::new(data)?
        .take(max as u64 + 1)
        .read_to_end(&mut out)?;
    if out.len() > max {
        return Err(err("backup object too large"));
    }
    Ok(out)
}

/// A fresh random repository password (shown as the recovery key).
pub fn new_password() -> io::Result<String> {
    Ok(hex(&random::<32>()?))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub const TEST_KDF: Kdf = Kdf { m: 64, t: 1, p: 1 };

    #[test]
    fn seal_open_and_ids() {
        let k = Keys {
            enc: [1; 32],
            id: [2; 32],
        };
        let c = k.seal(b"hello").unwrap();
        assert_ne!(k.seal(b"hello").unwrap(), c, "random nonce");
        assert_eq!(k.open(&c).unwrap(), b"hello");
        let mut bad = c.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert!(k.open(&bad).is_err());
        assert_eq!(k.blob_id(b"x"), k.blob_id(b"x"));
        let other = Keys {
            enc: [1; 32],
            id: [3; 32],
        };
        assert_ne!(k.blob_id(b"x"), other.blob_id(b"x"), "keyed ids");
        assert_eq!(unhex(&hex(&[0, 255, 16])).unwrap(), vec![0, 255, 16]);
    }

    #[tokio::test]
    async fn init_open_wrong_password() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::Local(dir.path().to_path_buf());
        let r = Repo::init(store.clone(), "pw", TEST_KDF).await.unwrap();
        assert!(Repo::init(store.clone(), "pw", TEST_KDF).await.is_err());
        let o = Repo::open(store.clone(), "pw").await.unwrap();
        assert_eq!(o.config.id, r.config.id);
        assert!(
            Repo::open(store.clone(), "nope")
                .await
                .err()
                .unwrap()
                .to_string()
                .contains("wrong recovery key")
        );
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(
            Repo::open(Store::Local(empty.path().to_path_buf()), "pw")
                .await
                .err()
                .unwrap()
                .kind(),
            io::ErrorKind::NotFound
        );
    }
}

#[cfg(test)]
mod roundtrip;
