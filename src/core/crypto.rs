//! Secrets at rest: XChaCha20-Poly1305 under a master key.
//!
//! The key is 32 random bytes as 64 hex characters, from `METRIAL_SECRET_KEY` or from a key
//! file (`METRIAL_SECRET_KEY_FILE`, default `/etc/metrial/secret.key` in system mode and
//! `var/secret.key` otherwise). A missing key file is generated (mode 0600) on first start.
//! Whoever holds the database but not the key cannot read stored secrets, so **back the key
//! up separately** (`docs/install.md`).
//!
//! Stored form: `enc:v1:<hex(nonce || ciphertext)>`. Other modules use [`encrypt`] and
//! [`decrypt`]; [`open_env`] / [`seal_env`] handle the `[{"key","value","secret"}]` JSON lists
//! of git build variables and runtime variables.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use chacha20poly1305::{
    XChaCha20Poly1305,
    aead::{Aead, KeyInit},
};
use serde_json::Value;
use sqlx::PgPool;

use super::{CoreError, CoreResult};

const PREFIX: &str = "enc:v1:";
const NONCE_LEN: usize = 24;
/// Encrypted into `secret_check` to prove that the key is the one the data was written with.
const CHECK_PLAINTEXT: &str = "metrial secret check";

/// The master key.
#[derive(Clone)]
pub struct Key([u8; 32]);

impl Key {
    /// 64 hex characters (surrounding whitespace is ignored).
    pub fn from_hex(text: &str) -> Result<Self, String> {
        let text = text.trim();
        if text.len() != 64 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("the key must be 64 hex characters (32 bytes)".into());
        }
        let mut key = [0u8; 32];
        for (i, byte) in key.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).map_err(|e| e.to_string())?;
        }
        Ok(Self(key))
    }

    pub fn generate() -> CoreResult<Self> {
        let mut key = [0u8; 32];
        getrandom::fill(&mut key).map_err(|e| CoreError::Internal(e.to_string()))?;
        Ok(Self(key))
    }

    pub fn to_hex(&self) -> String {
        hex(&self.0)
    }

    fn cipher(&self) -> XChaCha20Poly1305 {
        XChaCha20Poly1305::new((&self.0).into())
    }

    pub fn encrypt(&self, plaintext: &str) -> CoreResult<String> {
        let mut nonce = [0u8; NONCE_LEN];
        getrandom::fill(&mut nonce).map_err(|e| CoreError::Internal(e.to_string()))?;
        let ct = self
            .cipher()
            .encrypt((&nonce).into(), plaintext.as_bytes())
            .map_err(|_| CoreError::Internal("encryption failed".into()))?;
        Ok(format!("{PREFIX}{}{}", hex(&nonce), hex(&ct)))
    }

    pub fn decrypt(&self, stored: &str) -> CoreResult<String> {
        let bad = || CoreError::Internal("cannot decrypt a stored secret (wrong key?)".into());
        let raw = unhex(stored.strip_prefix(PREFIX).ok_or_else(bad)?).ok_or_else(bad)?;
        if raw.len() < NONCE_LEN + 16 {
            return Err(bad());
        }
        let (nonce, ct) = raw.split_at(NONCE_LEN);
        let nonce: [u8; NONCE_LEN] = nonce.try_into().map_err(|_| bad())?;
        let pt = self
            .cipher()
            .decrypt((&nonce).into(), ct)
            .map_err(|_| bad())?;
        String::from_utf8(pt).map_err(|_| bad())
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

/// True for a value written by [`encrypt`].
pub fn is_encrypted(value: &str) -> bool {
    value.starts_with(PREFIX)
}

/// Where the key comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Env,
    File(PathBuf),
}

pub fn source() -> Source {
    if std::env::var("METRIAL_SECRET_KEY").is_ok_and(|v| !v.trim().is_empty()) {
        return Source::Env;
    }
    let path = std::env::var("METRIAL_SECRET_KEY_FILE")
        .ok()
        .filter(|p| !p.trim().is_empty())
        .unwrap_or_else(|| {
            if std::env::var("METRIAL_SYSTEM").is_ok_and(|v| v == "1") {
                "/etc/metrial/secret.key".into()
            } else {
                "var/secret.key".into()
            }
        });
    Source::File(PathBuf::from(path))
}

/// Loads the key without creating anything; `Ok(None)` when there is no key yet.
pub fn load_existing(source: &Source) -> Result<Option<Key>, String> {
    match source {
        Source::Env => {
            let v = std::env::var("METRIAL_SECRET_KEY").unwrap_or_default();
            Key::from_hex(&v)
                .map(Some)
                .map_err(|e| format!("METRIAL_SECRET_KEY: {e}"))
        }
        Source::File(path) => match std::fs::read_to_string(path) {
            Ok(text) => Key::from_hex(&text)
                .map(Some)
                .map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{}: {e}", path.display())),
        },
    }
}

/// Writes a new key file (mode 0600, never overwrites). Created by root on a server (the CLI on
/// the shell), it is handed to `root:metrial 0640` so the unprivileged panel can read it.
fn create_key_file(path: &Path, key: &Key) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    writeln!(file, "{}", key.to_hex())?;
    let system = std::env::var("METRIAL_SYSTEM").is_ok_and(|v| v == "1");
    if system
        && unsafe { libc::geteuid() } == 0
        && let Ok((_, gid)) = crate::privsep::account::ids(crate::privsep::check::PANEL_USER)
    {
        std::os::unix::fs::fchown(&file, Some(0), Some(gid))?;
        file.set_permissions(std::fs::Permissions::from_mode(0o640))?;
    }
    Ok(())
}

static KEY: OnceLock<Key> = OnceLock::new();

fn key() -> CoreResult<&'static Key> {
    KEY.get()
        .ok_or_else(|| CoreError::Internal("secret key is not loaded".into()))
}

/// The loaded master key as hex: only for the panel's disaster-recovery snapshot, which goes
/// into an encrypted backup repository (docs/backup-plans.md).
pub fn current_hex() -> CoreResult<String> {
    Ok(key()?.to_hex())
}

/// Replaces the key file with `hex` (`metrial restore-panel`, as root): written beside it and
/// renamed, `root:metrial 0640` on a server like the installer's.
pub fn install_key_file(path: &Path, hex: &str) -> Result<(), String> {
    let key = Key::from_hex(hex)?;
    let tmp = path.with_extension("restore-tmp");
    let _ = std::fs::remove_file(&tmp);
    create_key_file(&tmp, &key).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Encrypts with the master key (for other modules, e.g. backup credentials).
pub fn encrypt(plaintext: &str) -> CoreResult<String> {
    key()?.encrypt(plaintext)
}

/// Decrypts a value from [`encrypt`].
pub fn decrypt(stored: &str) -> CoreResult<String> {
    key()?.decrypt(stored)
}

/// Loads (or creates) the key, checks it against the database and encrypts secrets that are
/// still stored in plaintext. Call once at start, after the migrations.
pub async fn init(db: &PgPool) -> Result<(), String> {
    let src = source();
    let key = match load_existing(&src)? {
        Some(k) => k,
        None => {
            let Source::File(path) = &src else {
                return Err("METRIAL_SECRET_KEY is empty".into());
            };
            let k = Key::generate().map_err(|e| e.to_string())?;
            create_key_file(path, &k)
                .map_err(|e| format!("cannot create the key file {}: {e}", path.display()))?;
            eprintln!(
                "created the secret key {}: back it up separately from the database",
                path.display()
            );
            k
        }
    };
    verify(db, &key).await?;
    let _ = KEY.set(key);
    reencrypt_plaintext(db).await.map_err(|e| e.to_string())
}

async fn marker(db: &PgPool) -> Result<Option<String>, String> {
    sqlx::query_scalar("SELECT token FROM secret_check WHERE id = 1")
        .fetch_optional(db)
        .await
        .map_err(|e| e.to_string())
}

/// The first start stores an encrypted marker; later starts must decrypt it, so a lost or
/// replaced key stops the panel instead of silently producing garbage.
async fn verify(db: &PgPool, key: &Key) -> Result<(), String> {
    match marker(db).await? {
        Some(token) => match key.decrypt(&token) {
            Ok(p) if p == CHECK_PLAINTEXT => Ok(()),
            _ => Err(
                "the secret key does not match the stored data: restore the key that \
                      was used before (METRIAL_SECRET_KEY or the key file)"
                    .into(),
            ),
        },
        None => {
            let token = key.encrypt(CHECK_PLAINTEXT).map_err(|e| e.to_string())?;
            sqlx::query(
                "INSERT INTO secret_check (id, token) VALUES (1, $1) ON CONFLICT DO NOTHING",
            )
            .bind(token)
            .execute(db)
            .await
            .map_err(|e| e.to_string())?;
            Ok(())
        }
    }
}

/// Whether the key opens the database's marker (`true` when there is no marker yet); for
/// `metrial doctor`.
pub async fn check_database(db: &PgPool, key: &Key) -> Result<bool, String> {
    Ok(match marker(db).await? {
        Some(token) => key.decrypt(&token).is_ok_and(|p| p == CHECK_PLAINTEXT),
        None => true,
    })
}

/// One-time migration of rows written before secrets were encrypted.
async fn reencrypt_plaintext(db: &PgPool) -> CoreResult<()> {
    const TABLES: [(&str, &str); 3] = [
        (
            "SELECT domain_id, build_env FROM site_git",
            "UPDATE site_git SET build_env = $2 WHERE domain_id = $1",
        ),
        (
            "SELECT id, shared_env FROM subscriptions",
            "UPDATE subscriptions SET shared_env = $2 WHERE id = $1",
        ),
        (
            "SELECT domain_id, env FROM site_runtimes",
            "UPDATE site_runtimes SET env = $2 WHERE domain_id = $1",
        ),
    ];
    for (select, update) in TABLES {
        let rows: Vec<(i64, Value)> = sqlx::query_as(select).fetch_all(db).await?;
        for (row_id, mut value) in rows {
            if seal_env(&mut value, true)? {
                sqlx::query(update)
                    .bind(row_id)
                    .bind(value)
                    .execute(db)
                    .await?;
            }
        }
    }
    Ok(())
}

/// Encrypts the secret values of a `[{"key","value","secret"}]` list in place. With
/// `only_plain`, values that are already encrypted stay as they are (the startup migration);
/// otherwise every secret value is plaintext and gets encrypted. True when anything changed.
pub fn seal_env(list: &mut Value, only_plain: bool) -> CoreResult<bool> {
    seal_env_with(key()?, list, only_plain)
}

/// Decrypts the secret values of such a list in place. A value that cannot be decrypted
/// becomes empty (the key was verified at start, so this means a damaged row).
pub fn open_env(list: &mut Value) {
    match key() {
        Ok(k) => open_env_with(k, list),
        Err(e) => eprintln!("{e}"),
    }
}

fn secret_values(list: &mut Value) -> impl Iterator<Item = &mut Value> {
    list.as_array_mut()
        .into_iter()
        .flatten()
        .filter(|v| v.get("secret") == Some(&Value::Bool(true)))
        .filter_map(|v| v.get_mut("value"))
}

fn seal_env_with(key: &Key, list: &mut Value, only_plain: bool) -> CoreResult<bool> {
    let mut changed = false;
    for slot in secret_values(list) {
        let Some(text) = slot.as_str() else { continue };
        if only_plain && is_encrypted(text) {
            continue;
        }
        *slot = Value::String(key.encrypt(text)?);
        changed = true;
    }
    Ok(changed)
}

fn open_env_with(key: &Key, list: &mut Value) {
    for slot in secret_values(list) {
        let Some(text) = slot.as_str().filter(|t| is_encrypted(t)) else {
            continue;
        };
        *slot = Value::String(key.decrypt(text).unwrap_or_else(|e| {
            eprintln!("{e}");
            String::new()
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn key() -> Key {
        Key::from_hex(&"ab".repeat(32)).unwrap()
    }

    #[test]
    fn round_trip_and_fresh_nonce() {
        let k = key();
        let (a, b) = (k.encrypt("hunter2").unwrap(), k.encrypt("hunter2").unwrap());
        assert!(is_encrypted(&a) && !a.contains("hunter2"));
        assert_ne!(a, b);
        assert_eq!(k.decrypt(&a).unwrap(), "hunter2");
        assert_eq!(k.decrypt(&k.encrypt("").unwrap()).unwrap(), "");
        assert_eq!(
            k.decrypt(&k.encrypt("çğş ı\n").unwrap()).unwrap(),
            "çğş ı\n"
        );
    }

    #[test]
    fn wrong_key_tampering_and_garbage_fail() {
        let k = key();
        let sealed = k.encrypt("x").unwrap();
        assert!(Key::generate().unwrap().decrypt(&sealed).is_err());
        let mut tampered = sealed.clone();
        let last = tampered.pop().unwrap();
        tampered.push(if last == '0' { '1' } else { '0' });
        assert!(k.decrypt(&tampered).is_err());
        assert!(k.decrypt("plain").is_err());
        assert!(k.decrypt("enc:v1:zz").is_err());
        assert!(k.decrypt("enc:v1:00").is_err());
    }

    #[test]
    fn key_parsing() {
        assert!(Key::from_hex(&format!("  {}\n", "0f".repeat(32))).is_ok());
        assert!(Key::from_hex("abc").is_err());
        assert!(Key::from_hex(&"g".repeat(64)).is_err());
        assert!(Key::from_hex(&"é".repeat(32)).is_err());
    }

    #[test]
    fn key_file_is_private_and_never_overwritten() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("etc/secret.key");
        let k = Key::generate().unwrap();
        create_key_file(&path, &k).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert!(create_key_file(&path, &Key::generate().unwrap()).is_err());
        let loaded = load_existing(&Source::File(path)).unwrap().unwrap();
        assert_eq!(loaded.to_hex(), k.to_hex());
        let missing = Source::File(dir.path().join("none"));
        assert!(load_existing(&missing).unwrap().is_none());
    }

    #[test]
    fn env_lists_seal_only_secrets_and_open_again() {
        let k = key();
        let original = json!([
            {"key": "A", "value": "plain", "secret": false},
            {"key": "B", "value": "s3cret", "secret": true},
            {"key": "C", "value": "legacy"},
        ]);
        let mut list = original.clone();
        assert!(seal_env_with(&k, &mut list, false).unwrap());
        assert_eq!(list[0]["value"], "plain");
        assert_eq!(list[2]["value"], "legacy");
        let sealed = list[1]["value"].as_str().unwrap().to_string();
        assert!(is_encrypted(&sealed));
        // The startup migration leaves encrypted values alone.
        assert!(!seal_env_with(&k, &mut list, true).unwrap());
        assert_eq!(list[1]["value"], sealed.as_str());
        open_env_with(&k, &mut list);
        assert_eq!(list, original);
        // Legacy plaintext is encrypted once by the migration.
        let mut legacy = original.clone();
        assert!(seal_env_with(&k, &mut legacy, true).unwrap());
        assert!(is_encrypted(legacy[1]["value"].as_str().unwrap()));
    }
}
