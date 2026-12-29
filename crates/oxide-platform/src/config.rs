//! Cascading configuration service mirroring `vs/platform/configuration`.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::RwLock;

/// Configuration precedence scope (lowest to highest).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ConfigScope {
    Default,
    User,
    Workspace,
    Folder,
}

/// Manages cascading VS Code settings (`Default < User < Workspace < Folder`).
#[derive(Default)]
pub struct ConfigurationService {
    defaults: RwLock<HashMap<String, Value>>,
    user: RwLock<HashMap<String, Value>>,
    workspace: RwLock<HashMap<String, Value>>,
    folder: RwLock<HashMap<String, Value>>,
}

impl ConfigurationService {
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets a configuration key in the specified scope.
    pub fn set(&self, scope: ConfigScope, key: impl Into<String>, value: Value) {
        let target = match scope {
            ConfigScope::Default => &self.defaults,
            ConfigScope::User => &self.user,
            ConfigScope::Workspace => &self.workspace,
            ConfigScope::Folder => &self.folder,
        };
        if let Ok(mut map) = target.write() {
            map.insert(key.into(), value);
        }
    }

    /// Resolves a key across scopes (`Folder -> Workspace -> User -> Default`).
    pub fn get(&self, key: &str) -> Option<Value> {
        for layer in [&self.folder, &self.workspace, &self.user, &self.defaults] {
            if let Ok(map) = layer.read() {
                if let Some(v) = map.get(key) {
                    return Some(v.clone());
                }
            }
        }
        None
    }

    /// Returns a merged snapshot of all settings using scope precedence.
    pub fn merged_snapshot(&self) -> HashMap<String, Value> {
        let mut out = HashMap::new();
        for layer in [&self.defaults, &self.user, &self.workspace, &self.folder] {
            if let Ok(map) = layer.read() {
                for (k, v) in map.iter() {
                    out.insert(k.clone(), v.clone());
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn scope_precedence_overrides_correctly() {
        let cfg = ConfigurationService::new();
        cfg.set(ConfigScope::Default, "editor.tabSize", json!(4));
        cfg.set(ConfigScope::User, "editor.tabSize", json!(2));
        assert_eq!(cfg.get("editor.tabSize"), Some(json!(2)));

        cfg.set(ConfigScope::Workspace, "editor.tabSize", json!(8));
        assert_eq!(cfg.get("editor.tabSize"), Some(json!(8)));
    }
}
