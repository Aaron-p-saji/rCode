//! Keybinding resolution mirroring `vs/platform/keybinding`.

use crate::ContextKeyService;
use serde::{Deserialize, Serialize};
use std::sync::RwLock;

/// A single keybinding rule contributed by core defaults, extensions, or user overrides.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeybindingEntry {
    pub key: String,
    pub command: String,
    #[serde(default)]
    pub when: Option<String>,
    #[serde(default)]
    pub source: String,
}

/// Resolves normalized key chords against active [`ContextKeyService`] state (last-registered wins, matching VS Code).
#[derive(Default)]
pub struct KeybindingResolver {
    entries: RwLock<Vec<KeybindingEntry>>,
}

impl KeybindingResolver {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&self, mut entry: KeybindingEntry) {
        entry.key = normalize_chord(&entry.key);
        if let Ok(mut list) = self.entries.write() {
            list.push(entry);
        }
    }

    /// Resolves the winning command ID for `chord` under the active `context`.
    pub fn resolve(&self, chord: &str, context: &ContextKeyService) -> Option<String> {
        let normalized = normalize_chord(chord);
        let list = self.entries.read().ok()?;
        for entry in list.iter().rev() {
            if entry.key != normalized {
                continue;
            }
            let allowed = entry
                .when
                .as_deref()
                .map(|w| context.matches_when(w))
                .unwrap_or(true);
            if allowed {
                return Some(entry.command.clone());
            }
        }
        None
    }
}

pub fn normalize_chord(chord: &str) -> String {
    chord
        .split_whitespace()
        .map(|part| part.to_ascii_lowercase())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ContextValue;

    #[test]
    fn keybinding_respects_when_clause_and_override_order() {
        let resolver = KeybindingResolver::new();
        let ctx = ContextKeyService::new();
        ctx.set("editorTextFocus", ContextValue::Bool(true));

        resolver.register(KeybindingEntry {
            key: "Ctrl+Shift+P".into(),
            command: "workbench.action.showCommands".into(),
            when: None,
            source: "default".into(),
        });
        resolver.register(KeybindingEntry {
            key: "ctrl+shift+p".into(),
            command: "custom.palette".into(),
            when: Some("editorTextFocus".into()),
            source: "user".into(),
        });

        assert_eq!(
            resolver.resolve("CTRL+SHIFT+P", &ctx).as_deref(),
            Some("custom.palette")
        );
    }
}
