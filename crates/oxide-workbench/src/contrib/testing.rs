//! Extension-contributed SCM Providers, Test Controllers, and Review Comment Threads (T054).
//!
//! Backs `vscode.scm` (`MainThreadSCM`), `vscode.tests` (`MainThreadTesting`), and
//! `vscode.comments` (`MainThreadComments`) inside [`crate::OxideWorkbench`].

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// --- 1. Extension SCM Providers (`vscode.scm`) ---

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScmResourceGroup {
    pub id: String,
    pub label: String,
    pub resource_uris: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScmProviderRecord {
    pub id: String,
    pub label: String,
    pub root_uri: Option<String>,
    pub groups: HashMap<String, ScmResourceGroup>,
}

#[derive(Debug, Default, Clone)]
pub struct ScmProviderStore {
    providers: HashMap<String, ScmProviderRecord>,
}

impl ScmProviderStore {
    pub fn register_provider(&mut self, id: String, label: String, root_uri: Option<String>) {
        self.providers.insert(
            id.clone(),
            ScmProviderRecord {
                id,
                label,
                root_uri,
                groups: HashMap::new(),
            },
        );
    }

    pub fn unregister_provider(&mut self, id: &str) {
        self.providers.remove(id);
    }

    pub fn register_group(&mut self, provider_id: &str, group_id: String, label: String) {
        if let Some(p) = self.providers.get_mut(provider_id) {
            p.groups.insert(
                group_id.clone(),
                ScmResourceGroup {
                    id: group_id,
                    label,
                    resource_uris: Vec::new(),
                },
            );
        }
    }

    pub fn update_group_states(&mut self, provider_id: &str, group_id: &str, uris: Vec<String>) {
        if let Some(p) = self.providers.get_mut(provider_id) {
            if let Some(g) = p.groups.get_mut(group_id) {
                g.resource_uris = uris;
            }
        }
    }

    pub fn list_providers(&self) -> Vec<ScmProviderRecord> {
        let mut out: Vec<_> = self.providers.values().cloned().collect();
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }
}

// --- 2. Extension Test Controllers (`vscode.tests`) ---

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TestRunState {
    #[default]
    Idle,
    Running,
    Passed,
    Failed(String),
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestItemRecord {
    pub id: String,
    pub label: String,
    pub uri: Option<String>,
    pub state: TestRunState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestControllerRecord {
    pub id: String,
    pub label: String,
    pub items: HashMap<String, TestItemRecord>,
}

#[derive(Debug, Default, Clone)]
pub struct TestControllerStore {
    controllers: HashMap<String, TestControllerRecord>,
}

impl TestControllerStore {
    pub fn register_controller(&mut self, id: String, label: String) {
        self.controllers.insert(
            id.clone(),
            TestControllerRecord {
                id,
                label,
                items: HashMap::new(),
            },
        );
    }

    pub fn unregister_controller(&mut self, id: &str) {
        self.controllers.remove(id);
    }

    pub fn sync_items(
        &mut self,
        controller_id: &str,
        items: Vec<(String, String, Option<String>)>,
    ) {
        if let Some(ctrl) = self.controllers.get_mut(controller_id) {
            let mut next = HashMap::new();
            for (id, label, uri) in items {
                let prev_state = ctrl
                    .items
                    .get(&id)
                    .map(|it| it.state.clone())
                    .unwrap_or_default();
                next.insert(
                    id.clone(),
                    TestItemRecord {
                        id,
                        label,
                        uri,
                        state: prev_state,
                    },
                );
            }
            ctrl.items = next;
        }
    }

    pub fn report_state(&mut self, controller_id: &str, item_id: &str, state: TestRunState) {
        if let Some(ctrl) = self.controllers.get_mut(controller_id) {
            if let Some(item) = ctrl.items.get_mut(item_id) {
                item.state = state;
            }
        }
    }

    /// Returns `(total, passed, failed, running)` counts across all registered controllers.
    pub fn summary(&self) -> (usize, usize, usize, usize) {
        let mut total = 0;
        let mut passed = 0;
        let mut failed = 0;
        let mut running = 0;
        for ctrl in self.controllers.values() {
            for item in ctrl.items.values() {
                total += 1;
                match item.state {
                    TestRunState::Passed => passed += 1,
                    TestRunState::Failed(_) => failed += 1,
                    TestRunState::Running => running += 1,
                    _ => {}
                }
            }
        }
        (total, passed, failed, running)
    }

    pub fn list_controllers(&self) -> Vec<TestControllerRecord> {
        let mut out: Vec<_> = self.controllers.values().cloned().collect();
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }
}

// --- 3. Inline Review Comment Threads (`vscode.comments`) ---

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewComment {
    pub author: String,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentThreadRecord {
    pub controller_id: String,
    pub thread_id: String,
    pub uri: String,
    pub line: u32,
    pub comments: Vec<ReviewComment>,
}

#[derive(Debug, Default, Clone)]
pub struct CommentThreadStore {
    controllers: HashMap<String, String>,
    threads: HashMap<String, CommentThreadRecord>,
}

impl CommentThreadStore {
    pub fn register_controller(&mut self, id: String, label: String) {
        self.controllers.insert(id, label);
    }

    pub fn create_thread(&mut self, thread: CommentThreadRecord) {
        self.threads.insert(thread.thread_id.clone(), thread);
    }

    pub fn dispose_thread(&mut self, thread_id: &str) {
        self.threads.remove(thread_id);
    }

    pub fn list_threads(&self) -> Vec<CommentThreadRecord> {
        let mut out: Vec<_> = self.threads.values().cloned().collect();
        out.sort_by(|a, b| a.uri.cmp(&b.uri).then_with(|| a.line.cmp(&b.line)));
        out
    }
}
