//! Native Color Theme registry directly consuming Tier 0 `.rvx` VS Code theme JSONs.
//! Built-in defaults match official `microsoft/vscode/extensions/theme-defaults/themes/dark_modern.json`
//! and `light_modern.json`.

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

        // Exact `microsoft/vscode` Dark Modern palette
        let dark_modern = ColorTheme {
            id: "oxide.dark-modern".into(),
            label: "Dark Modern".into(),
            ui_theme: "vs-dark".into(),
            colors: HashMap::from([
                ("titleBar.activeBackground".into(), "#181818".into()),
                ("titleBar.border".into(), "#2B2B2B".into()),
                ("activityBar.background".into(), "#181818".into()),
                ("activityBar.foreground".into(), "#D7D7D7".into()),
                ("activityBar.inactiveForeground".into(), "#868686".into()),
                ("activityBar.border".into(), "#2B2B2B".into()),
                ("activityBarBadge.background".into(), "#0078D4".into()),
                ("activityBarBadge.foreground".into(), "#FFFFFF".into()),
                ("sideBar.background".into(), "#181818".into()),
                ("sideBar.foreground".into(), "#CCCCCC".into()),
                ("sideBar.border".into(), "#2B2B2B".into()),
                ("editor.background".into(), "#1F1F1F".into()),
                ("editor.foreground".into(), "#CCCCCC".into()),
                ("editorGutter.background".into(), "#1F1F1F".into()),
                ("tab.activeBackground".into(), "#1F1F1F".into()),
                ("tab.inactiveBackground".into(), "#181818".into()),
                ("tab.border".into(), "#2B2B2B".into()),
                ("panel.background".into(), "#181818".into()),
                ("panel.border".into(), "#2B2B2B".into()),
                ("statusBar.background".into(), "#181818".into()),
                ("statusBar.foreground".into(), "#CCCCCC".into()),
                ("statusBar.border".into(), "#2B2B2B".into()),
                ("statusBarItem.remoteBackground".into(), "#0078D4".into()),
                ("statusBarItem.remoteForeground".into(), "#FFFFFF".into()),
                ("editorLineNumber.foreground".into(), "#6E7681".into()),
                ("editorLineNumber.activeForeground".into(), "#CCCCCC".into()),
                ("editorGutter.addedBackground".into(), "#2EA043".into()),
                ("editorGutter.modifiedBackground".into(), "#0078D4".into()),
                ("editorGutter.deletedBackground".into(), "#F85149".into()),
                ("editor.findMatchBackground".into(), "#9E6A03".into()),
                ("editorWidget.background".into(), "#202020".into()),
                ("quickInput.background".into(), "#222222".into()),
                ("welcomePage.tileBackground".into(), "#2B2B2B".into()),
                ("focusBorder".into(), "#0078D4".into()),
                ("errorForeground".into(), "#F85149".into()),
                ("button.background".into(), "#0078D4".into()),
                ("button.hoverBackground".into(), "#026EC1".into()),
                ("input.background".into(), "#313131".into()),
                ("input.border".into(), "#3C3C3C".into()),
                ("inputOption.activeBackground".into(), "#2489DB82".into()),
                ("inputOption.activeBorder".into(), "#2488DB".into()),
                ("settings.modifiedItemIndicator".into(), "#BB800966".into()),
                ("list.hoverBackground".into(), "#2A2D2E".into()),
                ("list.activeSelectionBackground".into(), "#04395E".into()),
                ("textLink.foreground".into(), "#4DAAFC".into()),
            ]),
            token_colors: Vec::new(),
        };
        themes.insert(dark_modern.id.clone(), dark_modern);

        let light_modern = ColorTheme {
            id: "oxide.light-modern".into(),
            label: "Light Modern".into(),
            ui_theme: "vs".into(),
            colors: HashMap::from([
                ("titleBar.activeBackground".into(), "#F8F8F8".into()),
                ("activityBar.background".into(), "#F8F8F8".into()),
                ("sideBar.background".into(), "#F8F8F8".into()),
                ("editor.background".into(), "#FFFFFF".into()),
                ("editor.foreground".into(), "#3B3B3B".into()),
                ("editorLineNumber.foreground".into(), "#6E7681".into()),
                ("editorLineNumber.activeForeground".into(), "#171184".into()),
                ("editorGutter.addedBackground".into(), "#2EA043".into()),
                ("editorGutter.modifiedBackground".into(), "#005FB8".into()),
                ("editorGutter.deletedBackground".into(), "#F85149".into()),
                ("editor.findMatchBackground".into(), "#EA5C0055".into()),
                ("editorWidget.background".into(), "#F8F8F8".into()),
                ("quickInput.background".into(), "#F8F8F8".into()),
                ("welcomePage.tileBackground".into(), "#F3F3F3".into()),
                ("panel.background".into(), "#F8F8F8".into()),
                ("statusBar.background".into(), "#F8F8F8".into()),
                ("statusBar.foreground".into(), "#3B3B3B".into()),
                ("statusBarItem.remoteBackground".into(), "#005FB8".into()),
                ("statusBarItem.remoteForeground".into(), "#FFFFFF".into()),
                ("sideBar.border".into(), "#E5E5E5".into()),
                ("focusBorder".into(), "#005FB8".into()),
                ("errorForeground".into(), "#F85149".into()),
                ("input.background".into(), "#FFFFFF".into()),
                ("input.border".into(), "#CECECE".into()),
                ("inputOption.activeBackground".into(), "#BED6ED".into()),
                ("inputOption.activeBorder".into(), "#005FB8".into()),
                ("settings.modifiedItemIndicator".into(), "#BB800966".into()),
                ("textLink.foreground".into(), "#005FB8".into()),
            ]),
            token_colors: Vec::new(),
        };
        themes.insert(light_modern.id.clone(), light_modern);

        Self {
            themes,
            active_theme_id: "oxide.dark-modern".into(),
        }
    }
}

impl ThemeRegistry {
    pub fn register(&mut self, theme: ColorTheme) {
        self.themes.insert(theme.id.clone(), theme);
    }

    pub fn set_active(&mut self, theme_id: &str) -> bool {
        let normalized = match theme_id {
            "oxide.dark-plus" => "oxide.dark-modern",
            "oxide.light-plus" => "oxide.light-modern",
            other => other,
        };
        if self.themes.contains_key(normalized) {
            self.active_theme_id = normalized.to_string();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_modern_default_and_legacy_alias_resolve() {
        let mut reg = ThemeRegistry::default();
        let active = reg.active().expect("default active theme");
        assert_eq!(active.id, "oxide.dark-modern");
        assert_eq!(
            active.colors.get("editor.background").map(String::as_str),
            Some("#1F1F1F")
        );
        assert_eq!(
            active.colors.get("sideBar.background").map(String::as_str),
            Some("#181818")
        );

        assert!(reg.set_active("oxide.light-plus"));
        assert_eq!(
            reg.active().map(|t| t.id.as_str()),
            Some("oxide.light-modern")
        );
        assert!(reg.set_active("oxide.dark-plus"));
        assert_eq!(
            reg.active().map(|t| t.id.as_str()),
            Some("oxide.dark-modern")
        );
    }
}
