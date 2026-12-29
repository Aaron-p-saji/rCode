//! Encrypted `SecretStorageService` mirroring `microsoft/vscode/src/vs/platform/secrets/` (T052 / ADR-0015).
//!
//! Uses `ring::aead::CHACHA20_POLY1305` (already linked via `rustls` — zero binary bloat) with
//! CSPRNG 96-bit nonces per write, AAD bound to `(namespace, key)`, and ACID `redb` persistence
//! under `#![forbid(unsafe_code)]`.

use oxide_base::{Emitter, Event};
use redb::{Database, ReadableTable, TableDefinition};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, CHACHA20_POLY1305};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, RwLock};
use thiserror::Error;

const SECRETS_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("secrets_v1");
const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 12;

#[derive(Debug, Error)]
pub enum SecretError {
    #[error("secret storage I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("secret database error: {0}")]
    Database(String),
    #[error("secret encryption/authentication failure: {0}")]
    Crypto(String),
    #[error("secret UTF-8 decoding error: {0}")]
    Utf8(#[from] std::string::FromUtf8Error),
}

/// Emitted whenever a secret is stored or deleted (`ExtensionContext.secrets.onDidChange`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecretChangeEvent {
    pub namespace: String,
    pub key: String,
}

/// Pluggable persistence backend for encrypted secret blobs.
pub trait SecretBackend: Send + Sync {
    fn get_blob(&self, composite_key: &str) -> Result<Option<Vec<u8>>, SecretError>;
    fn put_blob(&self, composite_key: &str, blob: &[u8]) -> Result<(), SecretError>;
    fn delete_blob(&self, composite_key: &str) -> Result<bool, SecretError>;
    fn list_prefix(&self, prefix: &str) -> Result<Vec<(String, Vec<u8>)>, SecretError>;
}

struct InMemorySecretBackend {
    map: RwLock<HashMap<String, Vec<u8>>>,
}

impl InMemorySecretBackend {
    fn new() -> Self {
        Self {
            map: RwLock::new(HashMap::new()),
        }
    }
}

impl SecretBackend for InMemorySecretBackend {
    fn get_blob(&self, composite_key: &str) -> Result<Option<Vec<u8>>, SecretError> {
        let guard = self
            .map
            .read()
            .map_err(|_| SecretError::Database("lock poisoned".into()))?;
        Ok(guard.get(composite_key).cloned())
    }

    fn put_blob(&self, composite_key: &str, blob: &[u8]) -> Result<(), SecretError> {
        let mut guard = self
            .map
            .write()
            .map_err(|_| SecretError::Database("lock poisoned".into()))?;
        guard.insert(composite_key.to_string(), blob.to_vec());
        Ok(())
    }

    fn delete_blob(&self, composite_key: &str) -> Result<bool, SecretError> {
        let mut guard = self
            .map
            .write()
            .map_err(|_| SecretError::Database("lock poisoned".into()))?;
        Ok(guard.remove(composite_key).is_some())
    }

    fn list_prefix(&self, prefix: &str) -> Result<Vec<(String, Vec<u8>)>, SecretError> {
        let guard = self
            .map
            .read()
            .map_err(|_| SecretError::Database("lock poisoned".into()))?;
        let mut out: Vec<(String, Vec<u8>)> = guard
            .iter()
            .filter(|(k, _)| k.starts_with(prefix))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(out)
    }
}

struct RedbSecretBackend {
    db: Database,
}

impl RedbSecretBackend {
    fn open(path: &Path) -> Result<Self, SecretError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let db = Database::create(path).map_err(|e| SecretError::Database(e.to_string()))?;
        let write_txn = db
            .begin_write()
            .map_err(|e| SecretError::Database(e.to_string()))?;
        {
            let _ = write_txn
                .open_table(SECRETS_TABLE)
                .map_err(|e| SecretError::Database(e.to_string()))?;
        }
        write_txn
            .commit()
            .map_err(|e| SecretError::Database(e.to_string()))?;
        Ok(Self { db })
    }
}

impl SecretBackend for RedbSecretBackend {
    fn get_blob(&self, composite_key: &str) -> Result<Option<Vec<u8>>, SecretError> {
        let read_txn = self
            .db
            .begin_read()
            .map_err(|e| SecretError::Database(e.to_string()))?;
        let table = read_txn
            .open_table(SECRETS_TABLE)
            .map_err(|e| SecretError::Database(e.to_string()))?;
        let val = table
            .get(composite_key)
            .map_err(|e| SecretError::Database(e.to_string()))?;
        Ok(val.map(|v| v.value().to_vec()))
    }

    fn put_blob(&self, composite_key: &str, blob: &[u8]) -> Result<(), SecretError> {
        let write_txn = self
            .db
            .begin_write()
            .map_err(|e| SecretError::Database(e.to_string()))?;
        {
            let mut table = write_txn
                .open_table(SECRETS_TABLE)
                .map_err(|e| SecretError::Database(e.to_string()))?;
            table
                .insert(composite_key, blob)
                .map_err(|e| SecretError::Database(e.to_string()))?;
        }
        write_txn
            .commit()
            .map_err(|e| SecretError::Database(e.to_string()))?;
        Ok(())
    }

    fn delete_blob(&self, composite_key: &str) -> Result<bool, SecretError> {
        let write_txn = self
            .db
            .begin_write()
            .map_err(|e| SecretError::Database(e.to_string()))?;
        let removed = {
            let mut table = write_txn
                .open_table(SECRETS_TABLE)
                .map_err(|e| SecretError::Database(e.to_string()))?;
            let existed = table
                .remove(composite_key)
                .map_err(|e| SecretError::Database(e.to_string()))?
                .is_some();
            existed
        };
        write_txn
            .commit()
            .map_err(|e| SecretError::Database(e.to_string()))?;
        Ok(removed)
    }

    fn list_prefix(&self, prefix: &str) -> Result<Vec<(String, Vec<u8>)>, SecretError> {
        let read_txn = self
            .db
            .begin_read()
            .map_err(|e| SecretError::Database(e.to_string()))?;
        let table = read_txn
            .open_table(SECRETS_TABLE)
            .map_err(|e| SecretError::Database(e.to_string()))?;
        let mut out = Vec::new();
        for entry in table
            .iter()
            .map_err(|e| SecretError::Database(e.to_string()))?
        {
            let (k, v) = entry.map_err(|e| SecretError::Database(e.to_string()))?;
            let ks = k.value();
            if ks.starts_with(prefix) {
                out.push((ks.to_string(), v.value().to_vec()));
            }
        }
        Ok(out)
    }
}

/// Authenticated encrypted secret store powering `ExtensionContext.secrets`, `AuthenticationService`,
/// and the native `keytar` replacement op (`T050` + `T052`).
pub struct SecretStorageService {
    backend: Arc<dyn SecretBackend>,
    key: LessSafeKey,
    rng: SystemRandom,
    on_change: Emitter<SecretChangeEvent>,
}

impl SecretStorageService {
    /// Opens an AEAD-encrypted `redb` secret vault using a 256-bit key stored at `key_path`.
    pub fn open(db_path: &Path, key_path: &Path) -> Result<Self, SecretError> {
        let rng = SystemRandom::new();
        let raw_key = load_or_create_master_key(key_path, &rng)?;
        let backend = Arc::new(RedbSecretBackend::open(db_path)?);
        Self::with_backend(backend, &raw_key, rng)
    }

    /// Creates an ephemeral in-memory AEAD-encrypted secret store (for tests & headless sessions).
    pub fn in_memory() -> Result<Self, SecretError> {
        let rng = SystemRandom::new();
        let mut raw_key = [0u8; KEY_LEN];
        rng.fill(&mut raw_key)
            .map_err(|_| SecretError::Crypto("CSPRNG failure generating ephemeral key".into()))?;
        let backend = Arc::new(InMemorySecretBackend::new());
        Self::with_backend(backend, &raw_key, rng)
    }

    fn with_backend(
        backend: Arc<dyn SecretBackend>,
        raw_key: &[u8; KEY_LEN],
        rng: SystemRandom,
    ) -> Result<Self, SecretError> {
        let unbound = UnboundKey::new(&CHACHA20_POLY1305, raw_key)
            .map_err(|_| SecretError::Crypto("invalid AEAD key length".into()))?;
        Ok(Self {
            backend,
            key: LessSafeKey::new(unbound),
            rng,
            on_change: Emitter::new(),
        })
    }

    pub fn on_did_change(&self) -> Event<SecretChangeEvent> {
        self.on_change.event()
    }

    /// Encrypts and persists `secret` under `(namespace, key)`.
    pub fn store(&self, namespace: &str, key: &str, secret: &str) -> Result<(), SecretError> {
        let composite = composite_key(namespace, key);
        let mut nonce_bytes = [0u8; NONCE_LEN];
        self.rng
            .fill(&mut nonce_bytes)
            .map_err(|_| SecretError::Crypto("CSPRNG failure generating nonce".into()))?;

        let nonce = Nonce::assume_unique_for_key(nonce_bytes);
        let mut in_out = secret.as_bytes().to_vec();
        self.key
            .seal_in_place_append_tag(nonce, Aad::from(composite.as_bytes()), &mut in_out)
            .map_err(|_| SecretError::Crypto("AEAD seal failed".into()))?;

        let mut blob = Vec::with_capacity(NONCE_LEN + in_out.len());
        blob.extend_from_slice(&nonce_bytes);
        blob.extend_from_slice(&in_out);
        self.backend.put_blob(&composite, &blob)?;

        self.on_change.fire(&SecretChangeEvent {
            namespace: namespace.to_string(),
            key: key.to_string(),
        });
        Ok(())
    }

    /// Decrypts and authenticates the secret at `(namespace, key)`.
    pub fn get(&self, namespace: &str, key: &str) -> Result<Option<String>, SecretError> {
        let composite = composite_key(namespace, key);
        let Some(blob) = self.backend.get_blob(&composite)? else {
            return Ok(None);
        };
        let plaintext = self.decrypt_blob(&composite, &blob)?;
        Ok(Some(String::from_utf8(plaintext)?))
    }

    /// Deletes the secret at `(namespace, key)` and fires `on_did_change` if it existed.
    pub fn delete(&self, namespace: &str, key: &str) -> Result<bool, SecretError> {
        let composite = composite_key(namespace, key);
        let removed = self.backend.delete_blob(&composite)?;
        if removed {
            self.on_change.fire(&SecretChangeEvent {
                namespace: namespace.to_string(),
                key: key.to_string(),
            });
        }
        Ok(removed)
    }

    /// Lists and decrypts all `(key, secret)` pairs stored inside `namespace` (e.g. `keytar.findCredentials`).
    pub fn list_namespace(&self, namespace: &str) -> Result<Vec<(String, String)>, SecretError> {
        let prefix = format!("{namespace}\0");
        let entries = self.backend.list_prefix(&prefix)?;
        let mut out = Vec::with_capacity(entries.len());
        for (composite, blob) in entries {
            if let Some(subkey) = composite.strip_prefix(&prefix) {
                let pt = self.decrypt_blob(&composite, &blob)?;
                out.push((subkey.to_string(), String::from_utf8(pt)?));
            }
        }
        Ok(out)
    }

    fn decrypt_blob(&self, composite: &str, blob: &[u8]) -> Result<Vec<u8>, SecretError> {
        if blob.len() < NONCE_LEN + CHACHA20_POLY1305.tag_len() {
            return Err(SecretError::Crypto("truncated ciphertext blob".into()));
        }
        let mut nonce_bytes = [0u8; NONCE_LEN];
        nonce_bytes.copy_from_slice(&blob[..NONCE_LEN]);
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);
        let mut buf = blob[NONCE_LEN..].to_vec();
        let plain = self
            .key
            .open_in_place(nonce, Aad::from(composite.as_bytes()), &mut buf)
            .map_err(|_| SecretError::Crypto("AEAD authentication tag mismatch".into()))?;
        Ok(plain.to_vec())
    }
}

fn composite_key(namespace: &str, key: &str) -> String {
    format!("{namespace}\0{key}")
}

fn load_or_create_master_key(
    key_path: &Path,
    rng: &SystemRandom,
) -> Result<[u8; KEY_LEN], SecretError> {
    if key_path.is_file() {
        let bytes = fs::read(key_path)?;
        if bytes.len() == KEY_LEN {
            let mut key = [0u8; KEY_LEN];
            key.copy_from_slice(&bytes);
            return Ok(key);
        }
    }
    if let Some(parent) = key_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut key = [0u8; KEY_LEN];
    rng.fill(&mut key)
        .map_err(|_| SecretError::Crypto("CSPRNG failure generating master key".into()))?;
    fs::write(key_path, key)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(key_path, fs::Permissions::from_mode(0o600));
    }

    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn aead_secrets_encrypt_at_rest_and_persist_across_reopen() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db = tmp.path().join("secrets.redb");
        let key = tmp.path().join("secret.key");

        {
            let svc = SecretStorageService::open(&db, &key).expect("open vault");
            let events = Arc::new(AtomicUsize::new(0));
            let ev_clone = Arc::clone(&events);
            let _sub = svc.on_did_change().subscribe(move |_| {
                ev_clone.fetch_add(1, Ordering::Relaxed);
            });

            svc.store("acme.ext", "apiToken", "super-secret-token-99")
                .expect("store");
            svc.store("acme.ext", "refresh", "refresh-value-42")
                .expect("store 2");
            assert_eq!(events.load(Ordering::Relaxed), 2);
            assert_eq!(
                svc.get("acme.ext", "apiToken").expect("get").as_deref(),
                Some("super-secret-token-99")
            );
        }

        // Verify raw database file does NOT leak plaintext secret bytes.
        let raw_db = fs::read(&db).expect("read raw db");
        assert!(
            !raw_db
                .windows("super-secret-token-99".len())
                .any(|w| w == b"super-secret-token-99"),
            "plaintext secret must never appear unencrypted on disk"
        );

        // Reopen and verify decryption & namespace listing.
        let reopened = SecretStorageService::open(&db, &key).expect("reopen");
        assert_eq!(
            reopened
                .get("acme.ext", "apiToken")
                .expect("get")
                .as_deref(),
            Some("super-secret-token-99")
        );
        let creds = reopened.list_namespace("acme.ext").expect("list");
        assert_eq!(creds.len(), 2);
        assert!(reopened.delete("acme.ext", "apiToken").expect("delete"));
        assert_eq!(reopened.get("acme.ext", "apiToken").expect("deleted"), None);
    }

    #[test]
    fn tampered_ciphertext_is_rejected_by_aead_tag() {
        let backend = Arc::new(InMemorySecretBackend::new());
        let svc = SecretStorageService::with_backend(
            Arc::clone(&backend) as Arc<dyn SecretBackend>,
            &[7u8; KEY_LEN],
            SystemRandom::new(),
        )
        .expect("svc");

        svc.store("ns", "k", "sensitive").expect("store");
        let comp = composite_key("ns", "k");
        let mut blob = backend.get_blob(&comp).expect("get").expect("present");
        let last = blob.len() - 1;
        blob[last] ^= 0xFF;
        backend.put_blob(&comp, &blob).expect("tamper");

        assert!(matches!(svc.get("ns", "k"), Err(SecretError::Crypto(_))));
    }
}
