//! Native Color Theme registry directly consuming Tier 0 `.rvx` VS Code theme JSONs.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

/// Normalized Color Theme matching VS Code `colors` and `tokenColors`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorTheme {
    pub id: String,
    pub label: String,
    pub ui_theme: String,
    #[serde(default)]
    pub colors: HashMap<String, String>,
    #[serde(default)]
    pub token_colors: Vec<Value>,
}

/// Manages built-in and extension-contributed themes.
pub struct ThemeRegistry {
    themes: HashMap<String, ColorTheme>,
    active_theme_id: String,
}

impl Default for ThemeRegistry {
    fn default() -> Self {
        let mut themes = HashMap::new();
        let dark_plus = ColorTheme {
            id: "oxide.dark-plus".into(),
            label: "Oxide Dark+".into(),
            ui_theme: "vs-dark".into(),
            colors: HashMap::from([
                ("editor.background".into(), "#1E1E1E".into()),
                ("editor.foreground".into(), "#D4D4D4".into()),
                ("sideBar.background".into(), "#252526".into()),
                ("statusBar.background".into(), "#007ACC".into()),
            ]),
            token_colors: Vec::new(),
        };
        themes.insert(dark_plus.id.clone(), dark_plus);

        Self {
            themes,
            active_theme_id: "oxide.dark-plus".into(),
        }
    }
}

impl ThemeRegistry {
    pub fn register(&mut self, theme: ColorTheme) {
        self.themes.insert(theme.id.clone(), theme);
    }

    pub fn set_active(&mut self, theme_id: &str) -> bool {
        if self.themes.contains_key(theme_id) {
            self.active_theme_id = theme_id.to_string();
            true
        } else {
            false
        }
    }

    pub fn active(&self) -> Option<&ColorTheme> {
        self.themes.get(&self.active_theme_id)
    }

    pub fn list(&self) -> Vec<&ColorTheme> {
        let mut all: Vec<&ColorTheme> = self.themes.values().collect();
        all.sort_by(|a, b| a.label.cmp(&b.label));
        all
    }
}
