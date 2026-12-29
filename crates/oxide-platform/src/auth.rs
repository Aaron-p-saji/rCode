//! `AuthenticationService` mirroring `microsoft/vscode/src/vs/workbench/services/authentication/` (T052).
//!
//! Manages VS Code authentication provider registrations and encrypted sessions backed by
//! [`SecretStorageService`].

use crate::SecretStorageService;
use oxide_base::{Emitter, Event};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

const AUTH_SECRET_NAMESPACE: &str = "oxide.auth.sessions";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthenticationProviderInfo {
    pub id: String,
    pub label: String,
    pub supports_multiple_accounts: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthenticationAccount {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthenticationSession {
    pub id: String,
    pub access_token: String,
    pub account: AuthenticationAccount,
    pub scopes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthenticationSessionsChangeEvent {
    pub provider_id: String,
}

/// Central authentication provider & session coordinator.
pub struct AuthenticationService {
    providers: RwLock<HashMap<String, AuthenticationProviderInfo>>,
    sessions: RwLock<HashMap<String, Vec<AuthenticationSession>>>,
    secrets: Option<Arc<SecretStorageService>>,
    on_change: Emitter<AuthenticationSessionsChangeEvent>,
}

impl Default for AuthenticationService {
    fn default() -> Self {
        Self::new(None)
    }
}

impl AuthenticationService {
    pub fn new(secrets: Option<Arc<SecretStorageService>>) -> Self {
        let svc = Self {
            providers: RwLock::new(HashMap::new()),
            sessions: RwLock::new(HashMap::new()),
            secrets,
            on_change: Emitter::new(),
        };
        svc.hydrate_from_secrets();
        svc
    }

    pub fn on_did_change_sessions(&self) -> Event<AuthenticationSessionsChangeEvent> {
        self.on_change.event()
    }

    pub fn register_provider(&self, info: AuthenticationProviderInfo) {
        if let Ok(mut map) = self.providers.write() {
            map.insert(info.id.clone(), info);
        }
    }

    pub fn unregister_provider(&self, provider_id: &str) {
        if let Ok(mut map) = self.providers.write() {
            map.remove(provider_id);
        }
    }

    pub fn list_providers(&self) -> Vec<AuthenticationProviderInfo> {
        let mut out: Vec<_> = self
            .providers
            .read()
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default();
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }

    /// Creates or replaces a session for `provider_id` and persists it encrypted via [`SecretStorageService`].
    pub fn create_session(&self, provider_id: &str, session: AuthenticationSession) {
        if let Ok(mut map) = self.sessions.write() {
            let list = map.entry(provider_id.to_string()).or_default();
            list.retain(|s| s.id != session.id);
            list.push(session);
            self.persist_provider_sessions(provider_id, list);
        }
        self.on_change.fire(&AuthenticationSessionsChangeEvent {
            provider_id: provider_id.to_string(),
        });
    }

    /// Returns the first session for `provider_id` containing all requested `scopes`.
    pub fn get_session(
        &self,
        provider_id: &str,
        required_scopes: &[String],
    ) -> Option<AuthenticationSession> {
        let map = self.sessions.read().ok()?;
        let list = map.get(provider_id)?;
        list.iter()
            .find(|s| {
                required_scopes
                    .iter()
                    .all(|req| s.scopes.iter().any(|have| have == req))
            })
            .cloned()
    }

    pub fn list_sessions(&self, provider_id: &str) -> Vec<AuthenticationSession> {
        self.sessions
            .read()
            .ok()
            .and_then(|m| m.get(provider_id).cloned())
            .unwrap_or_default()
    }

    pub fn remove_session(&self, provider_id: &str, session_id: &str) -> bool {
        let mut removed = false;
        if let Ok(mut map) = self.sessions.write() {
            if let Some(list) = map.get_mut(provider_id) {
                let before = list.len();
                list.retain(|s| s.id != session_id);
                removed = list.len() != before;
                if removed {
                    self.persist_provider_sessions(provider_id, list);
                }
            }
        }
        if removed {
            self.on_change.fire(&AuthenticationSessionsChangeEvent {
                provider_id: provider_id.to_string(),
            });
        }
        removed
    }

    fn persist_provider_sessions(&self, provider_id: &str, list: &[AuthenticationSession]) {
        if let Some(secrets) = &self.secrets {
            if let Ok(json_str) = serde_json::to_string(list) {
                let _ = secrets.store(AUTH_SECRET_NAMESPACE, provider_id, &json_str);
            }
        }
    }

    fn hydrate_from_secrets(&self) {
        let Some(secrets) = &self.secrets else {
            return;
        };
        let Ok(entries) = secrets.list_namespace(AUTH_SECRET_NAMESPACE) else {
            return;
        };
        if let Ok(mut map) = self.sessions.write() {
            for (provider_id, json_str) in entries {
                if let Ok(list) = serde_json::from_str::<Vec<AuthenticationSession>>(&json_str) {
                    map.insert(provider_id, list);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_sessions_match_scopes_and_persist_encrypted() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let db = tmp.path().join("auth.redb");
        let key = tmp.path().join("auth.key");

        {
            let secrets = Arc::new(SecretStorageService::open(&db, &key).expect("open"));
            let auth = AuthenticationService::new(Some(secrets));
            auth.register_provider(AuthenticationProviderInfo {
                id: "github".into(),
                label: "GitHub".into(),
                supports_multiple_accounts: true,
            });
            auth.create_session(
                "github",
                AuthenticationSession {
                    id: "sess-1".into(),
                    access_token: "gho_secret_token".into(),
                    account: AuthenticationAccount {
                        id: "42".into(),
                        label: "oxide-dev".into(),
                    },
                    scopes: vec!["repo".into(), "read:user".into()],
                },
            );
            assert!(auth.get_session("github", &["repo".into()]).is_some());
            assert!(auth.get_session("github", &["admin:org".into()]).is_none());
        }

        // Reopen with fresh AuthenticationService and verify session hydrated from encrypted vault.
        let secrets2 = Arc::new(SecretStorageService::open(&db, &key).expect("reopen"));
        let auth2 = AuthenticationService::new(Some(secrets2));
        let restored = auth2
            .get_session("github", &["read:user".into()])
            .expect("restored session");
        assert_eq!(restored.access_token, "gho_secret_token");
        assert_eq!(restored.account.label, "oxide-dev");
    }
}
