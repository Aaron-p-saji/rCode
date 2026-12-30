//! Keybinding resolution mirroring `microsoft/vscode/src/vs/platform/keybinding`.
//!
//! Supports:
//! - Canonical single-stroke & two-key chord normalization (`Ctrl+K Ctrl+S`, `Ctrl+Shift+P`)
//! - Exact VS Code `when`-clause evaluation via [`ContextKeyService`]
//! - Last-registered-wins override precedence (`Default < Extension < User keybindings.json`)
//! - VS Code `-command` removal rules (`{ "key": "...", "command": "-..." }`)
//! - Chord prefix detection (`has_chord_prefix`) for live multi-chord dispatch

use crate::ContextKeyService;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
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

/// Resolved winning keybinding match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedKeybinding {
    pub command: String,
    pub source: String,
    pub key: String,
    pub when: Option<String>,
}

/// Resolves normalized key chords against active [`ContextKeyService`] state
/// (last-registered wins + `-command` user removal rules, matching VS Code).
#[derive(Default)]
pub struct KeybindingResolver {
    entries: RwLock<Vec<KeybindingEntry>>,
}

impl KeybindingResolver {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a single keybinding rule, normalizing its chord canonically.
    pub fn register(&self, mut entry: KeybindingEntry) {
        entry.key = normalize_chord(&entry.key);
        if entry.key.is_empty() || entry.command.trim().is_empty() {
            return;
        }
        if let Ok(mut list) = self.entries.write() {
            list.push(entry);
        }
    }

    /// Replaces all entries matching `source` (used for hot-reloading User `keybindings.json`
    /// or refreshing extension/default bindings without duplicates).
    pub fn replace_source(&self, source: &str, new_entries: Vec<KeybindingEntry>) {
        if let Ok(mut list) = self.entries.write() {
            list.retain(|e| e.source != source);
            for mut entry in new_entries {
                entry.key = normalize_chord(&entry.key);
                if !entry.key.is_empty() && !entry.command.trim().is_empty() {
                    list.push(entry);
                }
            }
        }
    }

    /// Removes all keybindings previously registered by `source` (e.g. when uninstalling an extension).
    pub fn remove_source(&self, source: &str) {
        if let Ok(mut list) = self.entries.write() {
            list.retain(|e| e.source != source);
        }
    }

    /// Returns a snapshot of all registered keybinding rules in registration order.
    pub fn list_entries(&self) -> Vec<KeybindingEntry> {
        self.entries.read().map(|l| l.clone()).unwrap_or_default()
    }

    /// Returns `true` if any active (non-removed) two-key chord starts with `first_stroke`
    /// under the active [`ContextKeyService`] state (e.g. `ctrl+k` for `ctrl+k ctrl+s`).
    pub fn has_chord_prefix(&self, first_stroke: &str, context: &ContextKeyService) -> bool {
        let prefix = normalize_stroke(first_stroke);
        if prefix.is_empty() {
            return false;
        }
        let Ok(list) = self.entries.read() else {
            return false;
        };
        let mut removed: HashSet<(String, String)> = HashSet::new();
        for entry in list.iter().rev() {
            if let Some(target_cmd) = entry.command.strip_prefix('-') {
                removed.insert((entry.key.clone(), target_cmd.to_string()));
                continue;
            }
            let Some((first, _second)) = entry.key.split_once(' ') else {
                continue;
            };
            if first != prefix {
                continue;
            }
            if removed.contains(&(entry.key.clone(), entry.command.clone())) {
                continue;
            }
            let allowed = entry
                .when
                .as_deref()
                .map(|w| context.matches_when(w))
                .unwrap_or(true);
            if allowed {
                return true;
            }
        }
        false
    }

    /// Resolves the winning command ID for `chord` under the active `context`.
    pub fn resolve(&self, chord: &str, context: &ContextKeyService) -> Option<String> {
        self.resolve_detailed(chord, context).map(|r| r.command)
    }

    /// Resolves the winning [`ResolvedKeybinding`] (command + source) for `chord`, honoring
    /// VS Code `-command` removal rules and `when`-clause precedence.
    pub fn resolve_detailed(
        &self,
        chord: &str,
        context: &ContextKeyService,
    ) -> Option<ResolvedKeybinding> {
        let normalized = normalize_chord(chord);
        if normalized.is_empty() {
            return None;
        }
        let list = self.entries.read().ok()?;
        let mut removed: HashSet<String> = HashSet::new();

        for entry in list.iter().rev() {
            if entry.key != normalized {
                continue;
            }
            let allowed = entry
                .when
                .as_deref()
                .map(|w| context.matches_when(w))
                .unwrap_or(true);
            if !allowed {
                continue;
            }
            if let Some(target_cmd) = entry.command.strip_prefix('-') {
                removed.insert(target_cmd.to_string());
                continue;
            }
            if removed.contains(&entry.command) {
                continue;
            }
            return Some(ResolvedKeybinding {
                command: entry.command.clone(),
                source: entry.source.clone(),
                key: entry.key.clone(),
                when: entry.when.clone(),
            });
        }
        None
    }
}

/// Normalizes a single or multi-stroke VS Code chord (`"Shift+Ctrl+P"` -> `"ctrl+shift+p"`,
/// `"Ctrl+K Ctrl+S"` -> `"ctrl+k ctrl+s"`).
pub fn normalize_chord(chord: &str) -> String {
    chord
        .split_whitespace()
        .map(normalize_stroke)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Normalizes a single keystroke into canonical modifier order: `ctrl+shift+alt+meta+<key>`.
pub fn normalize_stroke(stroke: &str) -> String {
    let mut ctrl = false;
    let mut shift = false;
    let mut alt = false;
    let mut meta = false;
    let mut key_part: Option<String> = None;

    for raw in stroke.split('+') {
        let token = raw.trim().to_ascii_lowercase();
        if token.is_empty() {
            continue;
        }
        match token.as_str() {
            "ctrl" | "control" => ctrl = true,
            "shift" => shift = true,
            "alt" | "option" => alt = true,
            "cmd" | "meta" | "win" | "super" => meta = true,
            "cmdorctrl" => {
                if cfg!(target_os = "macos") {
                    meta = true;
                } else {
                    ctrl = true;
                }
            }
            other => {
                key_part = Some(canonical_key_token(other).to_string());
            }
        }
    }

    let Some(key) = key_part else {
        return String::new();
    };
    let mut out = Vec::with_capacity(5);
    if ctrl {
        out.push("ctrl".to_string());
    }
    if shift {
        out.push("shift".to_string());
    }
    if alt {
        out.push("alt".to_string());
    }
    if meta {
        out.push("meta".to_string());
    }
    out.push(key);
    out.join("+")
}

fn canonical_key_token(token: &str) -> &str {
    match token {
        "return" => "enter",
        "esc" => "escape",
        "del" => "delete",
        "spacebar" | " " => "space",
        "up" | "arrowup" => "up",
        "down" | "arrowdown" => "down",
        "left" | "arrowleft" => "left",
        "right" | "arrowright" => "right",
        "pgup" | "pageup" => "pageup",
        "pgdn" | "pagedown" => "pagedown",
        "oem_3" | "backquote" | "backtick" | "`" => "`",
        "oem_minus" | "minus" | "-" => "-",
        "oem_plus" | "equal" | "equals" | "=" | "plus" => "=",
        "oem_4" | "openbracket" | "[" => "[",
        "oem_6" | "closebracket" | "]" => "]",
        "oem_5" | "backslash" | "\\" => "\\",
        "oem_1" | "semicolon" | ";" => ";",
        "oem_7" | "quote" | "'" => "'",
        "oem_comma" | "comma" | "," => ",",
        "oem_period" | "period" | "." => ".",
        "oem_2" | "slash" | "/" => "/",
        "numpad0" => "0",
        "numpad_add" => "=",
        "numpad_subtract" => "-",
        other => other,
    }
}

/// Formats a normalized chord cleanly for UI keycaps (`"ctrl+k ctrl+s"` -> `"Ctrl+K Ctrl+S"`).
pub fn format_chord_display(chord: &str) -> String {
    normalize_chord(chord)
        .split_whitespace()
        .map(|stroke| {
            stroke
                .split('+')
                .map(|part| match part {
                    "ctrl" => "Ctrl".to_string(),
                    "shift" => "Shift".to_string(),
                    "alt" => "Alt".to_string(),
                    "meta" => "Win".to_string(),
                    "enter" => "Enter".to_string(),
                    "escape" => "Escape".to_string(),
                    "backspace" => "Backspace".to_string(),
                    "delete" => "Delete".to_string(),
                    "tab" => "Tab".to_string(),
                    "space" => "Space".to_string(),
                    "up" => "Up".to_string(),
                    "down" => "Down".to_string(),
                    "left" => "Left".to_string(),
                    "right" => "Right".to_string(),
                    "pageup" => "PageUp".to_string(),
                    "pagedown" => "PageDown".to_string(),
                    "home" => "Home".to_string(),
                    "end" => "End".to_string(),
                    "insert" => "Insert".to_string(),
                    other if other.len() == 1 => other.to_ascii_uppercase(),
                    other
                        if other.starts_with('f')
                            && other[1..].chars().all(|c| c.is_ascii_digit()) =>
                    {
                        other.to_ascii_uppercase()
                    }
                    other => other.to_string(),
                })
                .collect::<Vec<_>>()
                .join("+")
        })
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
            source: "Default".into(),
        });
        resolver.register(KeybindingEntry {
            key: "shift+ctrl+p".into(),
            command: "custom.palette".into(),
            when: Some("editorTextFocus".into()),
            source: "User".into(),
        });

        assert_eq!(
            resolver.resolve("CTRL+SHIFT+P", &ctx).as_deref(),
            Some("custom.palette")
        );
    }

    #[test]
    fn keybinding_supports_two_key_chords_and_removal_rules() {
        let resolver = KeybindingResolver::new();
        let ctx = ContextKeyService::new();

        resolver.register(KeybindingEntry {
            key: "Ctrl+K Ctrl+S".into(),
            command: "workbench.action.openGlobalKeybindings".into(),
            when: None,
            source: "Default".into(),
        });
        resolver.register(KeybindingEntry {
            key: "Ctrl+W".into(),
            command: "workbench.action.closeActiveEditor".into(),
            when: None,
            source: "Default".into(),
        });

        assert!(resolver.has_chord_prefix("Ctrl+K", &ctx));
        assert!(!resolver.has_chord_prefix("Ctrl+P", &ctx));
        assert_eq!(
            resolver.resolve("ctrl+k ctrl+s", &ctx).as_deref(),
            Some("workbench.action.openGlobalKeybindings")
        );

        // User removal rule (`-command`) disables `Ctrl+W`
        resolver.register(KeybindingEntry {
            key: "Ctrl+W".into(),
            command: "-workbench.action.closeActiveEditor".into(),
            when: None,
            source: "User".into(),
        });
        assert!(resolver.resolve("ctrl+w", &ctx).is_none());
        assert_eq!(
            format_chord_display("shift+ctrl+k ctrl+s"),
            "Ctrl+Shift+K Ctrl+S"
        );
    }
}
