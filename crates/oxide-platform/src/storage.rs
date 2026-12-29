//! Persistent ACID Key-Value `StorageService` backed by pure-Rust `redb` (ADR-0013, T036),
//! mirroring `microsoft/vscode/src/vs/platform/storage/common/storage.ts`.

use redb::{Database, ReadableTable, TableDefinition};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::RwLock;
use thiserror::Error;

const GLOBAL_TABLE: TableDefinition<&str, &str> = TableDefinition::new("global_storage");
const WORKSPACE_TABLE: TableDefinition<&str, &str> = TableDefinition::new("workspace_storage");

/// Storage isolation scope matching VS Code `StorageScope`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StorageScope {
    Global,
    Workspace,
}

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("storage backend error: {0}")]
    Backend(String),
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

enum StorageBackend {
    Redb(Database),
    InMemory {
        global: RwLock<HashMap<String, String>>,
        workspace: RwLock<HashMap<String, String>>,
    },
}

/// Thread-safe persistent key-value storage backing workbench layout, themes, MRU, and extension state.
pub struct StorageService {
    backend: StorageBackend,
}

impl StorageService {
    /// Opens or creates an ACID `redb` storage database file at `db_path`.
    pub fn open(db_path: &Path) -> Result<Self, StorageError> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let db = Database::create(db_path).map_err(|e| StorageError::Backend(e.to_string()))?;

        // Ensure both tables exist immediately so read transactions never fail with TableDoesNotExist.
        let write_txn = db
            .begin_write()
            .map_err(|e| StorageError::Backend(e.to_string()))?;
        {
            let _ = write_txn
                .open_table(GLOBAL_TABLE)
                .map_err(|e| StorageError::Backend(e.to_string()))?;
            let _ = write_txn
                .open_table(WORKSPACE_TABLE)
                .map_err(|e| StorageError::Backend(e.to_string()))?;
        }
        write_txn
            .commit()
            .map_err(|e| StorageError::Backend(e.to_string()))?;

        Ok(Self {
            backend: StorageBackend::Redb(db),
        })
    }

    /// Creates a non-persistent in-memory store (ideal for headless tests and ephemeral sessions).
    pub fn in_memory() -> Self {
        Self {
            backend: StorageBackend::InMemory {
                global: RwLock::new(HashMap::new()),
                workspace: RwLock::new(HashMap::new()),
            },
        }
    }

    pub fn get(&self, scope: StorageScope, key: &str) -> Result<Option<String>, StorageError> {
        match &self.backend {
            StorageBackend::Redb(db) => {
                let read_txn = db
                    .begin_read()
                    .map_err(|e| StorageError::Backend(e.to_string()))?;
                let table = read_txn
                    .open_table(table_for(scope))
                    .map_err(|e| StorageError::Backend(e.to_string()))?;
                let val = table
                    .get(key)
                    .map_err(|e| StorageError::Backend(e.to_string()))?;
                Ok(val.map(|guard| guard.value().to_string()))
            }
            StorageBackend::InMemory { global, workspace } => {
                let map = match scope {
                    StorageScope::Global => global,
                    StorageScope::Workspace => workspace,
                };
                let guard = map
                    .read()
                    .map_err(|_| StorageError::Backend("storage lock poisoned".into()))?;
                Ok(guard.get(key).cloned())
            }
        }
    }

    pub fn set(&self, scope: StorageScope, key: &str, value: &str) -> Result<(), StorageError> {
        match &self.backend {
            StorageBackend::Redb(db) => {
                let write_txn = db
                    .begin_write()
                    .map_err(|e| StorageError::Backend(e.to_string()))?;
                {
                    let mut table = write_txn
                        .open_table(table_for(scope))
                        .map_err(|e| StorageError::Backend(e.to_string()))?;
                    table
                        .insert(key, value)
                        .map_err(|e| StorageError::Backend(e.to_string()))?;
                }
                write_txn
                    .commit()
                    .map_err(|e| StorageError::Backend(e.to_string()))?;
                Ok(())
            }
            StorageBackend::InMemory { global, workspace } => {
                let map = match scope {
                    StorageScope::Global => global,
                    StorageScope::Workspace => workspace,
                };
                let mut guard = map
                    .write()
                    .map_err(|_| StorageError::Backend("storage lock poisoned".into()))?;
                guard.insert(key.to_string(), value.to_string());
                Ok(())
            }
        }
    }

    pub fn remove(&self, scope: StorageScope, key: &str) -> Result<(), StorageError> {
        match &self.backend {
            StorageBackend::Redb(db) => {
                let write_txn = db
                    .begin_write()
                    .map_err(|e| StorageError::Backend(e.to_string()))?;
                {
                    let mut table = write_txn
                        .open_table(table_for(scope))
                        .map_err(|e| StorageError::Backend(e.to_string()))?;
                    let _ = table
                        .remove(key)
                        .map_err(|e| StorageError::Backend(e.to_string()))?;
                }
                write_txn
                    .commit()
                    .map_err(|e| StorageError::Backend(e.to_string()))?;
                Ok(())
            }
            StorageBackend::InMemory { global, workspace } => {
                let map = match scope {
                    StorageScope::Global => global,
                    StorageScope::Workspace => workspace,
                };
                let mut guard = map
                    .write()
                    .map_err(|_| StorageError::Backend("storage lock poisoned".into()))?;
                guard.remove(key);
                Ok(())
            }
        }
    }

    pub fn keys(&self, scope: StorageScope) -> Result<Vec<String>, StorageError> {
        match &self.backend {
            StorageBackend::Redb(db) => {
                let read_txn = db
                    .begin_read()
                    .map_err(|e| StorageError::Backend(e.to_string()))?;
                let table = read_txn
                    .open_table(table_for(scope))
                    .map_err(|e| StorageError::Backend(e.to_string()))?;
                let mut out = Vec::new();
                for entry in table
                    .iter()
                    .map_err(|e| StorageError::Backend(e.to_string()))?
                {
                    let (k, _) = entry.map_err(|e| StorageError::Backend(e.to_string()))?;
                    out.push(k.value().to_string());
                }
                out.sort();
                Ok(out)
            }
            StorageBackend::InMemory { global, workspace } => {
                let map = match scope {
                    StorageScope::Global => global,
                    StorageScope::Workspace => workspace,
                };
                let guard = map
                    .read()
                    .map_err(|_| StorageError::Backend("storage lock poisoned".into()))?;
                let mut out: Vec<String> = guard.keys().cloned().collect();
                out.sort();
                Ok(out)
            }
        }
    }

    pub fn get_json<T: DeserializeOwned>(
        &self,
        scope: StorageScope,
        key: &str,
    ) -> Result<Option<T>, StorageError> {
        match self.get(scope, key)? {
            Some(raw) => Ok(Some(serde_json::from_str(&raw)?)),
            None => Ok(None),
        }
    }

    pub fn set_json<T: Serialize>(
        &self,
        scope: StorageScope,
        key: &str,
        value: &T,
    ) -> Result<(), StorageError> {
        let raw = serde_json::to_string(value)?;
        self.set(scope, key, &raw)
    }
}

fn table_for(scope: StorageScope) -> TableDefinition<'static, &'static str, &'static str> {
    match scope {
        StorageScope::Global => GLOBAL_TABLE,
        StorageScope::Workspace => WORKSPACE_TABLE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redb_persists_across_reopen() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db_path = tmp.path().join("state.redb");

        {
            let store = StorageService::open(&db_path).expect("open");
            store
                .set(
                    StorageScope::Global,
                    "workbench.colorTheme",
                    "dracula-theme.theme-dracula:Dracula Theme",
                )
                .expect("set global");
            store
                .set_json(StorageScope::Workspace, "mru.files", &vec!["src/main.rs"])
                .expect("set workspace");
        }

        let reopened = StorageService::open(&db_path).expect("reopen");
        assert_eq!(
            reopened
                .get(StorageScope::Global, "workbench.colorTheme")
                .expect("get")
                .as_deref(),
            Some("dracula-theme.theme-dracula:Dracula Theme")
        );
        let mru: Vec<String> = reopened
            .get_json(StorageScope::Workspace, "mru.files")
            .expect("get_json")
            .expect("present");
        assert_eq!(mru, vec!["src/main.rs"]);
    }
}
