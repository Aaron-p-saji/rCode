//! Workspace `DiagnosticStore` backing Problems Panel, LSP diagnostics, and `MainThreadDiagnostics` (T043).

use oxide_base::Uri;
use oxide_editor::DiagnosticSeverity;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Single diagnostic reported by an extension (`vscode.languages.createDiagnosticCollection`) or LSP server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceDiagnostic {
    pub uri: Uri,
    pub line: u32,
    pub start_char: u32,
    pub end_line: u32,
    pub end_char: u32,
    pub message: String,
    pub severity: DiagnosticSeverity,
    pub source: String,
    pub code: Option<String>,
}

/// Central store of diagnostics keyed by `(owner, uri_string)`.
#[derive(Debug, Default, Clone)]
pub struct DiagnosticStore {
    entries: HashMap<(String, String), Vec<WorkspaceDiagnostic>>,
}

impl DiagnosticStore {
    pub fn set_for_owner(
        &mut self,
        owner: impl Into<String>,
        uri: &Uri,
        diagnostics: Vec<WorkspaceDiagnostic>,
    ) {
        let key = (owner.into(), uri.to_string());
        if diagnostics.is_empty() {
            self.entries.remove(&key);
        } else {
            self.entries.insert(key, diagnostics);
        }
    }

    pub fn clear_owner(&mut self, owner: &str) {
        self.entries.retain(|(o, _), _| o != owner);
    }

    pub fn all(&self) -> Vec<WorkspaceDiagnostic> {
        let mut out: Vec<WorkspaceDiagnostic> = self
            .entries
            .values()
            .flat_map(|v| v.iter().cloned())
            .collect();
        out.sort_by_key(|d| {
            let sev_rank = match d.severity {
                DiagnosticSeverity::Error => 0u8,
                DiagnosticSeverity::Warning => 1,
                DiagnosticSeverity::Information => 2,
                DiagnosticSeverity::Hint => 3,
            };
            (sev_rank, d.uri.to_string(), d.line, d.start_char)
        });
        out
    }

    pub fn for_uri(&self, uri: &Uri) -> Vec<WorkspaceDiagnostic> {
        let target = uri.to_string();
        let mut out = Vec::new();
        for ((_, u), list) in &self.entries {
            if *u == target {
                out.extend(list.iter().cloned());
            }
        }
        out.sort_by_key(|d| (d.line, d.start_char));
        out
    }

    /// Returns `(error_count, warning_count)` for the Workbench Status Bar badge.
    pub fn counts(&self) -> (usize, usize) {
        let mut errors = 0usize;
        let mut warnings = 0usize;
        for list in self.entries.values() {
            for d in list {
                match d.severity {
                    DiagnosticSeverity::Error => errors += 1,
                    DiagnosticSeverity::Warning => warnings += 1,
                    _ => {}
                }
            }
        }
        (errors, warnings)
    }
}
