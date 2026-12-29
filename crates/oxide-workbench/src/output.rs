//! Output Channels, Extension Status Bar Items, and Language Provider Registry (T043).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Manages named output channels (`MainThreadOutputService`).
#[derive(Debug, Default, Clone)]
pub struct OutputChannelStore {
    channels: HashMap<String, String>,
    pub active_channel: Option<String>,
}

impl OutputChannelStore {
    pub fn register(&mut self, name: impl Into<String>) {
        let name = name.into();
        self.channels.entry(name.clone()).or_default();
        if self.active_channel.is_none() {
            self.active_channel = Some(name);
        }
    }

    pub fn append(&mut self, name: &str, text: &str) {
        let buf = self.channels.entry(name.to_string()).or_default();
        buf.push_str(text);
        if self.active_channel.is_none() {
            self.active_channel = Some(name.to_string());
        }
    }

    pub fn clear(&mut self, name: &str) {
        if let Some(buf) = self.channels.get_mut(name) {
            buf.clear();
        }
    }

    pub fn reveal(&mut self, name: &str) {
        self.channels.entry(name.to_string()).or_default();
        self.active_channel = Some(name.to_string());
    }

    pub fn channel_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.channels.keys().cloned().collect();
        names.sort();
        names
    }

    pub fn content(&self, name: &str) -> &str {
        self.channels.get(name).map(String::as_str).unwrap_or("")
    }
}

/// Status bar item contributed by an extension (`MainThreadStatusBar`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusBarEntry {
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub tooltip: String,
    #[serde(default)]
    pub alignment: i32,
    #[serde(default)]
    pub priority: i32,
    #[serde(default)]
    pub command: Option<String>,
}

#[derive(Debug, Default, Clone)]
pub struct StatusBarStore {
    entries: HashMap<String, StatusBarEntry>,
}

impl StatusBarStore {
    pub fn set_entry(&mut self, entry: StatusBarEntry) {
        self.entries.insert(entry.id.clone(), entry);
    }

    pub fn remove(&mut self, id: &str) {
        self.entries.remove(id);
    }

    pub fn list(&self) -> Vec<StatusBarEntry> {
        let mut out: Vec<StatusBarEntry> = self.entries.values().cloned().collect();
        out.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| a.id.cmp(&b.id)));
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LanguageFeatureKind {
    Hover,
    Completion,
    Definition,
    Formatting,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageProviderRegistration {
    pub handle: u32,
    pub kind: LanguageFeatureKind,
    pub selector: String,
}

/// Tracks language feature providers registered by active extensions (`MainThreadLanguageFeatures`).
#[derive(Debug, Default, Clone)]
pub struct LanguageFeatureRegistry {
    providers: HashMap<u32, LanguageProviderRegistration>,
}

impl LanguageFeatureRegistry {
    pub fn register(&mut self, handle: u32, kind: LanguageFeatureKind, selector: String) {
        self.providers.insert(
            handle,
            LanguageProviderRegistration {
                handle,
                kind,
                selector,
            },
        );
    }

    pub fn unregister(&mut self, handle: u32) {
        self.providers.remove(&handle);
    }

    pub fn handles_for(&self, kind: LanguageFeatureKind, language_id: &str) -> Vec<u32> {
        self.providers
            .values()
            .filter(|p| {
                p.kind == kind
                    && (p.selector == "*" || p.selector == language_id || p.selector.is_empty())
            })
            .map(|p| p.handle)
            .collect()
    }
}
