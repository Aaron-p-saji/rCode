//! Authentic VS Code Settings Editor 2 (`Ctrl+,`) & Keyboard Shortcuts Editor modeled on
//! `microsoft/vscode/src/vs/workbench/contrib/preferences/browser/settingsEditor2.ts`,
//! `settingsLayout.ts`, and `keybindingsEditor.ts`.
//!
//! Backed by dedicated persistent User (`%APPDATA%/OxideCode/User/settings.json`) and Workspace
//! (`.vscode/settings.json`) files via [`SettingsStore`], dynamically rendering every installed
//! `.rvx` extension's `contributes.configuration` properties so themes, icon themes, and plugins
//! work seamlessly just like VS Code!

use crate::ui::icons::{icon_button, Codicon};
use crate::ui::keybindings_store::{
    capture_pressed_stroke, consume_captured_key_events, filter_keybinding_rows, KeybindingsStore,
};
use crate::ui::settings_store::{extract_extension_settings, ExtensionSettingKind, SettingsStore};
use crate::ui::theme_bridge::ResolvedUiPalette;
use crate::OxideWorkbench;
use egui::{
    pos2, vec2, Align, Color32, CornerRadius, Layout, Margin, Rect, RichText, ScrollArea, Stroke,
};
use oxide_platform::format_chord_display;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;

/// Live user preferences synchronized with persistent User/Workspace `settings.json` & `workbench.config`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EditorPreferences {
    pub font_size: f32,
    pub font_family: String,
    pub tab_size: u8,
    pub insert_spaces: bool,
    pub minimap_enabled: bool,
    pub word_wrap: bool,
    pub line_numbers: bool,
    pub format_on_save: bool,
    pub bracket_pair_colorization: bool,
    pub render_whitespace: String,
    pub git_gutter: bool,
    pub breadcrumbs_enabled: bool,
    pub auto_save: bool,
    pub eol: String,
    pub encoding: String,
    pub trim_trailing_whitespace: bool,
    pub insert_final_newline: bool,
    pub status_bar_visible: bool,
    pub compact_density: bool,
    pub icon_theme: String,
    pub terminal_font_size: f32,
    pub auto_update_extensions: bool,
    pub gallery_source: String,
    pub gitlens_current_line_blame: bool,
    pub gitlens_heatmap_gutter: bool,
}

impl Default for EditorPreferences {
    fn default() -> Self {
        Self {
            font_size: 14.0,
            font_family: "Cascadia Mono, Consolas, monospace".into(),
            tab_size: 4,
            insert_spaces: true,
            minimap_enabled: true,
            word_wrap: false,
            line_numbers: true,
            format_on_save: false,
            bracket_pair_colorization: true,
            render_whitespace: "selection".into(),
            git_gutter: true,
            breadcrumbs_enabled: true,
            auto_save: false,
            eol: "auto".into(),
            encoding: "utf8".into(),
            trim_trailing_whitespace: false,
            insert_final_newline: false,
            status_bar_visible: true,
            compact_density: false,
            icon_theme: "vs-seti".into(),
            terminal_font_size: 12.5,
            auto_update_extensions: true,
            gallery_source: "all".into(),
            gitlens_current_line_blame: true,
            gitlens_heatmap_gutter: false,
        }
    }
}

impl EditorPreferences {
    pub fn is_modified(&self, key: &str) -> bool {
        let d = Self::default();
        match key {
            "editor.fontSize" => (self.font_size - d.font_size).abs() > 0.01,
            "editor.fontFamily" => self.font_family != d.font_family,
            "editor.tabSize" => self.tab_size != d.tab_size,
            "editor.insertSpaces" => self.insert_spaces != d.insert_spaces,
            "editor.minimap.enabled" => self.minimap_enabled != d.minimap_enabled,
            "editor.wordWrap" => self.word_wrap != d.word_wrap,
            "editor.lineNumbers" => self.line_numbers != d.line_numbers,
            "editor.formatOnSave" => self.format_on_save != d.format_on_save,
            "editor.bracketPairColorization.enabled" => {
                self.bracket_pair_colorization != d.bracket_pair_colorization
            }
            "editor.renderWhitespace" => self.render_whitespace != d.render_whitespace,
            "scm.diffDecorations" => self.git_gutter != d.git_gutter,
            "breadcrumbs.enabled" => self.breadcrumbs_enabled != d.breadcrumbs_enabled,
            "files.autoSave" => self.auto_save != d.auto_save,
            "files.eol" => self.eol != d.eol,
            "files.encoding" => self.encoding != d.encoding,
            "files.trimTrailingWhitespace" => {
                self.trim_trailing_whitespace != d.trim_trailing_whitespace
            }
            "files.insertFinalNewline" => self.insert_final_newline != d.insert_final_newline,
            "workbench.statusBar.visible" => self.status_bar_visible != d.status_bar_visible,
            "workbench.layoutDensity" => self.compact_density != d.compact_density,
            "workbench.iconTheme" => self.icon_theme != d.icon_theme,
            "terminal.integrated.fontSize" => {
                (self.terminal_font_size - d.terminal_font_size).abs() > 0.01
            }
            "extensions.autoUpdate" => self.auto_update_extensions != d.auto_update_extensions,
            "extensions.gallery.source" => self.gallery_source != d.gallery_source,
            "oxideGit.currentLineBlame.enabled" | "gitlens.currentLine.enabled" => {
                self.gitlens_current_line_blame != d.gitlens_current_line_blame
            }
            "oxideGit.blameHeatmap.enabled" | "gitlens.heatmap.enabled" => {
                self.gitlens_heatmap_gutter != d.gitlens_heatmap_gutter
            }
            _ => false,
        }
    }

    pub fn reset_key(&mut self, key: &str) {
        let d = Self::default();
        match key {
            "editor.fontSize" => self.font_size = d.font_size,
            "editor.fontFamily" => self.font_family = d.font_family,
            "editor.tabSize" => self.tab_size = d.tab_size,
            "editor.insertSpaces" => self.insert_spaces = d.insert_spaces,
            "editor.minimap.enabled" => self.minimap_enabled = d.minimap_enabled,
            "editor.wordWrap" => self.word_wrap = d.word_wrap,
            "editor.lineNumbers" => self.line_numbers = d.line_numbers,
            "editor.formatOnSave" => self.format_on_save = d.format_on_save,
            "editor.bracketPairColorization.enabled" => {
                self.bracket_pair_colorization = d.bracket_pair_colorization
            }
            "editor.renderWhitespace" => self.render_whitespace = d.render_whitespace,
            "scm.diffDecorations" => self.git_gutter = d.git_gutter,
            "breadcrumbs.enabled" => self.breadcrumbs_enabled = d.breadcrumbs_enabled,
            "files.autoSave" => self.auto_save = d.auto_save,
            "files.eol" => self.eol = d.eol,
            "files.encoding" => self.encoding = d.encoding,
            "files.trimTrailingWhitespace" => {
                self.trim_trailing_whitespace = d.trim_trailing_whitespace
            }
            "files.insertFinalNewline" => self.insert_final_newline = d.insert_final_newline,
            "workbench.statusBar.visible" => self.status_bar_visible = d.status_bar_visible,
            "workbench.layoutDensity" => self.compact_density = d.compact_density,
            "workbench.iconTheme" => self.icon_theme = d.icon_theme,
            "terminal.integrated.fontSize" => self.terminal_font_size = d.terminal_font_size,
            "extensions.autoUpdate" => self.auto_update_extensions = d.auto_update_extensions,
            "extensions.gallery.source" => self.gallery_source = d.gallery_source,
            "oxideGit.currentLineBlame.enabled" | "gitlens.currentLine.enabled" => {
                self.gitlens_current_line_blame = d.gitlens_current_line_blame
            }
            "oxideGit.blameHeatmap.enabled" | "gitlens.heatmap.enabled" => {
                self.gitlens_heatmap_gutter = d.gitlens_heatmap_gutter
            }
            _ => {}
        }
    }

    /// Serializes preferences into authentic VS Code `settings.json` format.
    pub fn to_settings_json(&self, active_theme_id: &str) -> String {
        let obj = serde_json::json!({
            "workbench.colorTheme": active_theme_id,
            "workbench.iconTheme": self.icon_theme,
            "workbench.statusBar.visible": self.status_bar_visible,
            "workbench.layoutDensity": if self.compact_density { "compact" } else { "default" },
            "editor.fontSize": self.font_size,
            "editor.fontFamily": self.font_family,
            "editor.tabSize": self.tab_size,
            "editor.insertSpaces": self.insert_spaces,
            "editor.minimap.enabled": self.minimap_enabled,
            "editor.wordWrap": if self.word_wrap { "on" } else { "off" },
            "editor.lineNumbers": if self.line_numbers { "on" } else { "off" },
            "editor.formatOnSave": self.format_on_save,
            "editor.bracketPairColorization.enabled": self.bracket_pair_colorization,
            "editor.renderWhitespace": self.render_whitespace,
            "scm.diffDecorations": if self.git_gutter { "all" } else { "none" },
            "breadcrumbs.enabled": self.breadcrumbs_enabled,
            "files.autoSave": if self.auto_save { "afterDelay" } else { "off" },
            "files.eol": self.eol,
            "files.encoding": self.encoding,
            "files.trimTrailingWhitespace": self.trim_trailing_whitespace,
            "files.insertFinalNewline": self.insert_final_newline,
            "terminal.integrated.fontSize": self.terminal_font_size,
            "extensions.autoUpdate": self.auto_update_extensions,
            "extensions.gallery.source": self.gallery_source,
            "oxideGit.currentLineBlame.enabled": self.gitlens_current_line_blame,
            "oxideGit.blameHeatmap.enabled": self.gitlens_heatmap_gutter,
        });
        serde_json::to_string_pretty(&obj).unwrap_or_else(|_| "{}".into())
    }

    /// Parses VS Code `settings.json` keys and applies them live, optionally returning a new theme ID.
    pub fn apply_settings_json(&mut self, raw: &str) -> Result<Option<String>, String> {
        let v: serde_json::Value =
            serde_json::from_str(raw).map_err(|e| format!("Invalid settings.json: {e}"))?;
        let Some(map) = v.as_object() else {
            return Err("settings.json root must be a JSON object".into());
        };
        if let Some(fs) = map.get("editor.fontSize").and_then(|x| x.as_f64()) {
            self.font_size = (fs as f32).clamp(10.0, 26.0);
        }
        if let Some(ff) = map.get("editor.fontFamily").and_then(|x| x.as_str()) {
            self.font_family = ff.to_string();
        }
        if let Some(ts) = map.get("editor.tabSize").and_then(|x| x.as_u64()) {
            self.tab_size = (ts as u8).clamp(2, 8);
        }
        if let Some(is) = map.get("editor.insertSpaces").and_then(|x| x.as_bool()) {
            self.insert_spaces = is;
        }
        if let Some(mm) = map.get("editor.minimap.enabled").and_then(|x| x.as_bool()) {
            self.minimap_enabled = mm;
        }
        if let Some(ww) = map.get("editor.wordWrap") {
            self.word_wrap = ww.as_bool().unwrap_or_else(|| ww.as_str() == Some("on"));
        }
        if let Some(ln) = map.get("editor.lineNumbers") {
            self.line_numbers = ln.as_bool().unwrap_or_else(|| ln.as_str() != Some("off"));
        }
        if let Some(fos) = map.get("editor.formatOnSave").and_then(|x| x.as_bool()) {
            self.format_on_save = fos;
        }
        if let Some(bpc) = map
            .get("editor.bracketPairColorization.enabled")
            .and_then(|x| x.as_bool())
        {
            self.bracket_pair_colorization = bpc;
        }
        if let Some(rw) = map.get("editor.renderWhitespace").and_then(|x| x.as_str()) {
            self.render_whitespace = rw.to_string();
        }
        if let Some(gg) = map.get("scm.diffDecorations") {
            self.git_gutter = gg.as_bool().unwrap_or_else(|| gg.as_str() != Some("none"));
        }
        if let Some(bc) = map.get("breadcrumbs.enabled").and_then(|x| x.as_bool()) {
            self.breadcrumbs_enabled = bc;
        }
        if let Some(asv) = map.get("files.autoSave") {
            self.auto_save = asv.as_bool().unwrap_or_else(|| asv.as_str() != Some("off"));
        }
        if let Some(eol) = map.get("files.eol").and_then(|x| x.as_str()) {
            self.eol = eol.to_string();
        }
        if let Some(enc) = map.get("files.encoding").and_then(|x| x.as_str()) {
            self.encoding = enc.to_string();
        }
        if let Some(tw) = map
            .get("files.trimTrailingWhitespace")
            .and_then(|x| x.as_bool())
        {
            self.trim_trailing_whitespace = tw;
        }
        if let Some(nl) = map
            .get("files.insertFinalNewline")
            .and_then(|x| x.as_bool())
        {
            self.insert_final_newline = nl;
        }
        if let Some(sbv) = map
            .get("workbench.statusBar.visible")
            .and_then(|x| x.as_bool())
        {
            self.status_bar_visible = sbv;
        }
        if let Some(den) = map.get("workbench.layoutDensity").and_then(|x| x.as_str()) {
            self.compact_density = den.eq_ignore_ascii_case("compact");
        }
        if let Some(it) = map.get("workbench.iconTheme").and_then(|x| x.as_str()) {
            self.icon_theme = it.to_string();
        }
        if let Some(tfs) = map
            .get("terminal.integrated.fontSize")
            .and_then(|x| x.as_f64())
        {
            self.terminal_font_size = (tfs as f32).clamp(9.0, 22.0);
        }
        if let Some(au) = map.get("extensions.autoUpdate").and_then(|x| x.as_bool()) {
            self.auto_update_extensions = au;
        }
        if let Some(gs) = map
            .get("extensions.gallery.source")
            .and_then(|x| x.as_str())
        {
            self.gallery_source = gs.to_string();
        }
        if let Some(gl) = map
            .get("oxideGit.currentLineBlame.enabled")
            .or_else(|| map.get("gitlens.currentLine.enabled"))
            .and_then(|x| x.as_bool())
        {
            self.gitlens_current_line_blame = gl;
        }
        if let Some(gh) = map
            .get("oxideGit.blameHeatmap.enabled")
            .or_else(|| map.get("gitlens.heatmap.enabled"))
            .and_then(|x| x.as_bool())
        {
            self.gitlens_heatmap_gutter = gh;
        }
        let new_theme = map
            .get("workbench.colorTheme")
            .and_then(|x| x.as_str())
            .map(ToString::to_string);
        Ok(new_theme)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsScope {
    #[default]
    User,
    Workspace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsCategory {
    #[default]
    CommonlyUsed,
    TextEditor,
    Workbench,
    Files,
    Terminal,
    Features,
    Extensions,
}

impl SettingsCategory {
    pub const ALL: [Self; 7] = [
        Self::CommonlyUsed,
        Self::TextEditor,
        Self::Workbench,
        Self::Files,
        Self::Terminal,
        Self::Features,
        Self::Extensions,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::CommonlyUsed => "Commonly Used",
            Self::TextEditor => "Text Editor",
            Self::Workbench => "Workbench",
            Self::Files => "Files",
            Self::Terminal => "Terminal",
            Self::Features => "Features",
            Self::Extensions => "Extensions",
        }
    }
}

/// Action returned from [`SettingsViewState::render_settings`] back to `OxideDesktopApp`.
#[derive(Debug, Default)]
pub struct SettingsRenderOutcome {
    pub open_json_file: Option<PathBuf>,
    pub changed: bool,
}

/// Action returned from [`SettingsViewState::render_keybindings`] back to `OxideDesktopApp`.
#[derive(Debug, Default)]
pub struct KeybindingsEditorOutcome {
    pub run_command: Option<String>,
    pub open_json_file: Option<PathBuf>,
}

/// Active key-recording modal state inside the Keyboard Shortcuts Editor.
#[derive(Debug, Clone)]
pub struct KeybindingRecorderState {
    pub command_id: String,
    pub label: String,
    pub previous_key: Option<String>,
    pub when: Option<String>,
    pub captured_strokes: Vec<String>,
}

/// Interactive state for both Settings Editor 2 and Keyboard Shortcuts Editor.
#[derive(Debug, Default)]
pub struct SettingsViewState {
    pub search_query: String,
    pub scope: SettingsScope,
    pub category: SettingsCategory,
    pub json_mode: bool,
    pub json_buffer: String,
    pub json_status: Option<(bool, String)>,
    pub keybindings_query: String,
    pub keybinding_recorder: Option<KeybindingRecorderState>,
}

impl SettingsViewState {
    pub fn is_recording_keybinding(&self) -> bool {
        self.keybinding_recorder.is_some()
    }
}

/// A single row displayed in the VS Code Keyboard Shortcuts Editor (`keybindingsEditor.ts`).
#[derive(Debug, Clone, Copy)]
pub struct KeybindingRow {
    pub command_id: &'static str,
    pub label: &'static str,
    pub keys: &'static str,
    pub source: &'static str,
}

pub const BUILTIN_KEYBINDINGS: &[KeybindingRow] = &[
    KeybindingRow {
        command_id: "view.commandPalette",
        label: "Show All Commands (Command Palette)",
        keys: "Ctrl+Shift+P",
        source: "Default",
    },
    KeybindingRow {
        command_id: "file.quickOpen",
        label: "Go to File...",
        keys: "Ctrl+P",
        source: "Default",
    },
    KeybindingRow {
        command_id: "go.line",
        label: "Go to Line/Column...",
        keys: "Ctrl+G",
        source: "Default",
    },
    KeybindingRow {
        command_id: "go.symbol",
        label: "Go to Symbol in Editor...",
        keys: "Ctrl+Shift+O",
        source: "Default",
    },
    KeybindingRow {
        command_id: "go.workspaceSymbol",
        label: "Go to Symbol in Workspace...",
        keys: "Ctrl+T",
        source: "Default",
    },
    KeybindingRow {
        command_id: "go.back",
        label: "Go Back",
        keys: "Alt+Left",
        source: "Default",
    },
    KeybindingRow {
        command_id: "go.forward",
        label: "Go Forward",
        keys: "Alt+Right",
        source: "Default",
    },
    KeybindingRow {
        command_id: "edit.find",
        label: "Find in Editor",
        keys: "Ctrl+F",
        source: "Default",
    },
    KeybindingRow {
        command_id: "edit.replace",
        label: "Replace in Editor",
        keys: "Ctrl+H",
        source: "Default",
    },
    KeybindingRow {
        command_id: "file.new",
        label: "File: New Untitled Text File",
        keys: "Ctrl+N",
        source: "Default",
    },
    KeybindingRow {
        command_id: "file.save",
        label: "File: Save",
        keys: "Ctrl+S",
        source: "Default",
    },
    KeybindingRow {
        command_id: "file.close",
        label: "View: Close Editor",
        keys: "Ctrl+W",
        source: "Default",
    },
    KeybindingRow {
        command_id: "view.splitEditor",
        label: "View: Split Editor Right",
        keys: "Ctrl+\\",
        source: "Default",
    },
    KeybindingRow {
        command_id: "view.toggleSidebar",
        label: "View: Toggle Primary Side Bar Visibility",
        keys: "Ctrl+B",
        source: "Default",
    },
    KeybindingRow {
        command_id: "view.toggleSecondary",
        label: "View: Toggle Secondary Side Bar Visibility",
        keys: "Ctrl+Alt+B",
        source: "Default",
    },
    KeybindingRow {
        command_id: "view.togglePanel",
        label: "View: Toggle Panel Visibility",
        keys: "Ctrl+J",
        source: "Default",
    },
    KeybindingRow {
        command_id: "view.toggleTerminal",
        label: "View: Toggle Integrated Terminal",
        keys: "Ctrl+`",
        source: "Default",
    },
    KeybindingRow {
        command_id: "view.explorer",
        label: "View: Show Explorer",
        keys: "Ctrl+Shift+E",
        source: "Default",
    },
    KeybindingRow {
        command_id: "view.search",
        label: "View: Show Search",
        keys: "Ctrl+Shift+F",
        source: "Default",
    },
    KeybindingRow {
        command_id: "view.scm",
        label: "View: Show Source Control",
        keys: "Ctrl+Shift+G",
        source: "Default",
    },
    KeybindingRow {
        command_id: "view.debug",
        label: "View: Show Run and Debug",
        keys: "Ctrl+Shift+D",
        source: "Default",
    },
    KeybindingRow {
        command_id: "view.extensions",
        label: "View: Show Extensions Marketplace",
        keys: "Ctrl+Shift+X",
        source: "Default",
    },
    KeybindingRow {
        command_id: "preferences.settings",
        label: "Preferences: Open Settings (UI)",
        keys: "Ctrl+,",
        source: "Default",
    },
    KeybindingRow {
        command_id: "preferences.settingsJson",
        label: "Preferences: Open User Settings (JSON)",
        keys: "",
        source: "Default",
    },
    KeybindingRow {
        command_id: "edit.toggleComment",
        label: "Toggle Line Comment",
        keys: "Ctrl+/",
        source: "Default",
    },
    KeybindingRow {
        command_id: "edit.autocomplete",
        label: "Trigger Suggest (Autocomplete)",
        keys: "Ctrl+Space",
        source: "Default",
    },
];

/// Matches a setting key/title/description against VS Code's search box (including `@modified` & `@ext:`).
pub fn setting_matches_query(
    key: &str,
    title: &str,
    desc: &str,
    query: &str,
    is_modified: bool,
) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    if q.starts_with("@ext:") {
        let target = q.trim_start_matches("@ext:").trim();
        return key.to_lowercase().contains(target) || title.to_lowercase().contains(target);
    }
    if q.contains("@modified") {
        if !is_modified {
            return false;
        }
        let rest = q.replace("@modified", "").trim().to_string();
        if rest.is_empty() {
            return true;
        }
        return key.to_lowercase().contains(&rest)
            || title.to_lowercase().contains(&rest)
            || desc.to_lowercase().contains(&rest);
    }
    key.to_lowercase().contains(&q)
        || title.to_lowercase().contains(&q)
        || desc.to_lowercase().contains(&q)
}

/// Filters built-in keybindings by command ID, label, or shortcut text.
pub fn filter_keybindings(query: &str) -> Vec<&'static KeybindingRow> {
    let q = query.trim().to_lowercase();
    BUILTIN_KEYBINDINGS
        .iter()
        .filter(|row| {
            q.is_empty()
                || row.label.to_lowercase().contains(&q)
                || row.command_id.to_lowercase().contains(&q)
                || row.keys.to_lowercase().contains(&q)
        })
        .collect()
}

impl SettingsViewState {
    /// Opens Settings filtered directly to an extension's settings (`@ext:<id>`).
    pub fn filter_for_extension(&mut self, ext_id: &str) {
        self.json_mode = false;
        self.category = SettingsCategory::Extensions;
        self.search_query = format!("@ext:{ext_id}");
    }

    /// Renders VS Code's full Settings Editor 2 (`User | Workspace`, `@modified` / `@ext:` search,
    /// 185px TOC, persistent `settings.json` live sync, and dynamic `.rvx` extension settings).
    pub fn render_settings(
        &mut self,
        ui: &mut egui::Ui,
        prefs: &mut EditorPreferences,
        store: &mut SettingsStore,
        workbench: &OxideWorkbench,
        palette: &ResolvedUiPalette,
    ) -> SettingsRenderOutcome {
        let mut outcome = SettingsRenderOutcome::default();
        let before_prefs = prefs.clone();

        let (mut active_theme_id, active_theme_label, all_themes) = workbench
            .themes
            .read()
            .map(|t| {
                let act = t.active();
                (
                    act.map(|a| a.id.clone())
                        .unwrap_or_else(|| "oxide.dark-modern".into()),
                    act.map(|a| a.label.clone())
                        .unwrap_or_else(|| "Dark Modern".into()),
                    t.list()
                        .into_iter()
                        .map(|th| (th.id.clone(), th.label.clone()))
                        .collect::<Vec<_>>(),
                )
            })
            .unwrap_or_default();
        let initial_theme_id = active_theme_id.clone();

        let mut all_icon_themes = vec![
            (
                "vs-seti".to_string(),
                "Seti (Visual Studio Code)".to_string(),
            ),
            (
                "vs-minimal".to_string(),
                "Minimal (Visual Studio Code)".to_string(),
            ),
            ("none".to_string(), "None".to_string()),
        ];
        let installed_exts = workbench.ext_host.list_extensions();
        for ext in &installed_exts {
            for it in &ext.contributes.icon_themes {
                let id = if it.id.is_empty() {
                    it.label.clone()
                } else {
                    it.id.clone()
                };
                if !all_icon_themes.iter().any(|(tid, _)| tid == &id) {
                    all_icon_themes.push((id, it.label.clone()));
                }
            }
        }

        egui::Frame::new()
            .inner_margin(Margin::symmetric(24, 14))
            .show(ui, |ui| {
                // Top Search Bar + Open real settings.json file + Inline JSON toggle
                ui.horizontal(|ui| {
                    egui::Frame::new()
                        .fill(palette.input_bg)
                        .stroke(Stroke::new(1.0_f32, palette.input_border))
                        .corner_radius(CornerRadius::same(2))
                        .inner_margin(Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.search_query)
                                    .frame(false)
                                    .desired_width((ui.available_width() - 220.0).max(180.0))
                                    .hint_text(
                                        "Search settings (try @modified, @ext:, font, theme, icon...)",
                                    ),
                            );
                        });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                        if icon_button(
                            ui,
                            Codicon::GoToFile,
                            24.0,
                            14.0,
                            "Open settings.json File in Editor",
                            palette.editor_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            outcome.open_json_file = Some(store.ensure_scope_file(self.scope));
                        }
                        let toggle_lbl = if self.json_mode {
                            "Open Settings (UI)"
                        } else {
                            "Edit JSON"
                        };
                        if ui.button(toggle_lbl).clicked() {
                            self.json_mode = !self.json_mode;
                            if self.json_mode {
                                self.json_buffer = store.format_scope_json(self.scope);
                                self.json_status = None;
                            }
                        }
                    });
                });

                ui.add_space(10.0);

                // Scope Tabs (`User | Workspace`) + Dedicated File Path indicator
                ui.horizontal(|ui| {
                    for (scope, lbl) in [
                        (SettingsScope::User, "User"),
                        (SettingsScope::Workspace, "Workspace"),
                    ] {
                        let active = self.scope == scope;
                        let r = ui.selectable_label(
                            false,
                            RichText::new(lbl).size(12.5).color(if active {
                                Color32::WHITE
                            } else {
                                palette.muted_fg
                            }),
                        );
                        if active {
                            ui.painter().line_segment(
                                [
                                    pos2(r.rect.min.x, r.rect.max.y + 3.0),
                                    pos2(r.rect.max.x, r.rect.max.y + 3.0),
                                ],
                                Stroke::new(1.5_f32, palette.accent),
                            );
                        }
                        if r.clicked() {
                            self.scope = scope;
                            if self.json_mode {
                                self.json_buffer = store.format_scope_json(scope);
                            }
                        }
                        ui.add_space(12.0);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let active_path = match self.scope {
                            SettingsScope::User => &store.user_path,
                            SettingsScope::Workspace => &store.workspace_path,
                        };
                        ui.label(
                            RichText::new(active_path.display().to_string())
                                .monospace()
                                .size(10.5)
                                .color(palette.muted_fg),
                        );
                    });
                });
                ui.separator();

                if self.json_mode {
                    ui.label(
                        RichText::new(
                            "Dedicated settings.json — Supports JSONC comments, workbench.colorCustomizations, and all extension settings",
                        )
                        .size(11.5)
                        .color(palette.muted_fg),
                    );
                    ui.add_space(6.0);
                    ScrollArea::vertical()
                        .id_salt("oxide_settings_json_scroll")
                        .max_height((ui.available_height() - 48.0).max(160.0))
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::multiline(&mut self.json_buffer)
                                    .font(egui::TextStyle::Monospace)
                                    .code_editor()
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(18),
                            );
                        });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let apply_btn =
                            egui::Button::new(RichText::new("Save & Apply settings.json").color(Color32::WHITE))
                                .fill(palette.button_bg)
                                .stroke(Stroke::NONE);
                        if ui.add(apply_btn).clicked() {
                            match store.apply_scope_json(self.scope, &self.json_buffer, workbench) {
                                Ok(()) => {
                                    store.hydrate_preferences(prefs);
                                    if let Some(tid) = store.configured_color_theme() {
                                        workbench.set_active_theme(&tid);
                                    }
                                    outcome.changed = true;
                                    self.json_status = Some((
                                        true,
                                        "Saved to settings.json and applied live.".into(),
                                    ));
                                }
                                Err(err) => {
                                    self.json_status = Some((false, err));
                                }
                            }
                        }
                        if let Some((ok, msg)) = &self.json_status {
                            let col = if *ok {
                                palette.gutter_added
                            } else {
                                palette.error_fg
                            };
                            ui.label(RichText::new(msg).size(11.5).color(col));
                        }
                    });
                    return;
                }

                // Two-column Settings Editor 2 layout: 195px TOC on left + scrollable settings on right
                let avail_w = ui.available_width();
                let show_toc = avail_w >= 580.0;
                let toc_w = if show_toc { 195.0 } else { 0.0 };

                ui.horizontal_top(|ui| {
                    if show_toc {
                        ui.allocate_ui_with_layout(
                            vec2(toc_w, ui.available_height()),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                                for cat in SettingsCategory::ALL {
                                    let sel = self.category == cat && self.search_query.is_empty();
                                    let r = ui.selectable_label(
                                        sel,
                                        RichText::new(cat.label()).size(12.5).color(if sel {
                                            Color32::WHITE
                                        } else {
                                            palette.editor_fg
                                        }),
                                    );
                                    if r.clicked() {
                                        self.category = cat;
                                        self.search_query.clear();
                                    }
                                }
                                if !installed_exts.is_empty() {
                                    ui.add_space(6.0);
                                    for ext in &installed_exts {
                                        let schemas = extract_extension_settings(ext);
                                        if !schemas.is_empty() {
                                            let tag = format!("@ext:{}", ext.manifest.extension_id);
                                            let sel = self.search_query.eq_ignore_ascii_case(&tag);
                                            if ui
                                                .selectable_label(
                                                    sel,
                                                    RichText::new(format!(
                                                        "   {}",
                                                        ext.manifest.display_name
                                                    ))
                                                    .size(11.5)
                                                    .color(if sel {
                                                        Color32::WHITE
                                                    } else {
                                                        palette.muted_fg
                                                    }),
                                                )
                                                .clicked()
                                            {
                                                self.category = SettingsCategory::Extensions;
                                                self.search_query = tag;
                                            }
                                        }
                                    }
                                }
                            },
                        );
                        let sx = ui.cursor().min.x;
                        let sh = ui.available_height();
                        ui.painter().line_segment(
                            [pos2(sx, ui.cursor().min.y), pos2(sx, ui.cursor().min.y + sh)],
                            Stroke::new(1.0_f32, palette.border),
                        );
                        ui.add_space(14.0);
                    }

                    ScrollArea::vertical()
                        .id_salt("oxide_settings_rows_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let searching = !self.search_query.trim().is_empty();
                            let ext_filter = self.search_query.trim().to_lowercase().starts_with("@ext:");
                            let in_cat = |c: SettingsCategory| {
                                if ext_filter {
                                    return c == SettingsCategory::Extensions;
                                }
                                searching
                                    || self.category == SettingsCategory::CommonlyUsed
                                    || self.category == c
                            };

                            // --- WORKBENCH SETTINGS ---
                            let theme_mod = active_theme_id != "oxide.dark-modern";
                            if in_cat(SettingsCategory::Workbench)
                                && setting_matches_query(
                                    "workbench.colorTheme",
                                    "Workbench: Color Theme",
                                    "Specifies the color theme used in the workbench.",
                                    &self.search_query,
                                    theme_mod,
                                )
                            {
                                let mut reset = false;
                                render_setting_card(
                                    ui,
                                    "Workbench:",
                                    "Color Theme",
                                    "Specifies the color theme used in the workbench (built-in Dark/Light Modern and converted .rvx themes).",
                                    theme_mod,
                                    &mut reset,
                                    palette,
                                    |ui| {
                                        let mut chosen = active_theme_id.clone();
                                        egui::ComboBox::from_id_salt("settings2_theme_combo")
                                            .width(260.0)
                                            .selected_text(&active_theme_label)
                                            .show_ui(ui, |ui| {
                                                for (id, label) in &all_themes {
                                                    ui.selectable_value(&mut chosen, id.clone(), label);
                                                }
                                            });
                                        if chosen != active_theme_id {
                                            active_theme_id = chosen.clone();
                                            workbench.set_active_theme(&chosen);
                                        }
                                    },
                                );
                                if reset {
                                    active_theme_id = "oxide.dark-modern".into();
                                    workbench.set_active_theme("oxide.dark-modern");
                                }
                            }

                            let it_mod = prefs.is_modified("workbench.iconTheme");
                            if in_cat(SettingsCategory::Workbench)
                                && setting_matches_query(
                                    "workbench.iconTheme",
                                    "Workbench: Icon Theme",
                                    "Specifies the file icon theme used in the workbench.",
                                    &self.search_query,
                                    it_mod,
                                )
                            {
                                let mut reset = false;
                                let cur_it_label = all_icon_themes
                                    .iter()
                                    .find(|(id, _)| id == &prefs.icon_theme)
                                    .map(|(_, l)| l.clone())
                                    .unwrap_or_else(|| prefs.icon_theme.clone());
                                render_setting_card(
                                    ui,
                                    "Workbench:",
                                    "Icon Theme",
                                    "Specifies the file icon theme used in Explorer, Tabs, Search, and Quick Open (supports installed .rvx icon packs).",
                                    it_mod,
                                    &mut reset,
                                    palette,
                                    |ui| {
                                        egui::ComboBox::from_id_salt("settings2_icon_theme_combo")
                                            .width(260.0)
                                            .selected_text(cur_it_label)
                                            .show_ui(ui, |ui| {
                                                for (id, label) in &all_icon_themes {
                                                    ui.selectable_value(
                                                        &mut prefs.icon_theme,
                                                        id.clone(),
                                                        label,
                                                    );
                                                }
                                            });
                                    },
                                );
                                if reset {
                                    prefs.reset_key("workbench.iconTheme");
                                }
                            }

                            let sb_mod = prefs.is_modified("workbench.statusBar.visible");
                            if in_cat(SettingsCategory::Workbench)
                                && setting_matches_query(
                                    "workbench.statusBar.visible",
                                    "Workbench > Status Bar: Visible",
                                    "Controls the visibility of the status bar at the bottom of the workbench.",
                                    &self.search_query,
                                    sb_mod,
                                )
                            {
                                let mut reset = false;
                                render_setting_card(
                                    ui,
                                    "Workbench > Status Bar:",
                                    "Visible",
                                    "Controls the visibility of the status bar at the bottom of the workbench.",
                                    sb_mod,
                                    &mut reset,
                                    palette,
                                    |ui| {
                                        ui.checkbox(
                                            &mut prefs.status_bar_visible,
                                            "Show bottom status bar",
                                        );
                                    },
                                );
                                if reset {
                                    prefs.reset_key("workbench.statusBar.visible");
                                }
                            }

                            let bc_mod = prefs.is_modified("breadcrumbs.enabled");
                            if in_cat(SettingsCategory::Workbench)
                                && setting_matches_query(
                                    "breadcrumbs.enabled",
                                    "Breadcrumbs: Enabled",
                                    "Enable/disable navigation breadcrumbs above the editor.",
                                    &self.search_query,
                                    bc_mod,
                                )
                            {
                                let mut reset = false;
                                render_setting_card(
                                    ui,
                                    "Breadcrumbs:",
                                    "Enabled",
                                    "Enable or disable file & symbol navigation breadcrumbs above the editor.",
                                    bc_mod,
                                    &mut reset,
                                    palette,
                                    |ui| {
                                        ui.checkbox(
                                            &mut prefs.breadcrumbs_enabled,
                                            "Show navigation breadcrumbs",
                                        );
                                    },
                                );
                                if reset {
                                    prefs.reset_key("breadcrumbs.enabled");
                                }
                            }

                            // --- TEXT EDITOR SETTINGS ---
                            let fs_mod = prefs.is_modified("editor.fontSize");
                            if in_cat(SettingsCategory::TextEditor)
                                && setting_matches_query(
                                    "editor.fontSize",
                                    "Editor: Font Size",
                                    "Controls the font size in pixels.",
                                    &self.search_query,
                                    fs_mod,
                                )
                            {
                                let mut reset = false;
                                render_setting_card(
                                    ui,
                                    "Editor:",
                                    "Font Size",
                                    "Controls the editor font size in pixels.",
                                    fs_mod,
                                    &mut reset,
                                    palette,
                                    |ui| {
                                        ui.add(
                                            egui::Slider::new(&mut prefs.font_size, 11.0..=24.0)
                                                .suffix(" px"),
                                        );
                                    },
                                );
                                if reset {
                                    prefs.reset_key("editor.fontSize");
                                }
                            }

                            let ff_mod = prefs.is_modified("editor.fontFamily");
                            if in_cat(SettingsCategory::TextEditor)
                                && setting_matches_query(
                                    "editor.fontFamily",
                                    "Editor: Font Family",
                                    "Controls the font family used in the code editor.",
                                    &self.search_query,
                                    ff_mod,
                                )
                            {
                                let mut reset = false;
                                render_setting_card(
                                    ui,
                                    "Editor:",
                                    "Font Family",
                                    "Controls the font family used in the code editor.",
                                    ff_mod,
                                    &mut reset,
                                    palette,
                                    |ui| {
                                        ui.add(
                                            egui::TextEdit::singleline(&mut prefs.font_family)
                                                .desired_width(320.0),
                                        );
                                    },
                                );
                                if reset {
                                    prefs.reset_key("editor.fontFamily");
                                }
                            }

                            let ts_mod = prefs.is_modified("editor.tabSize");
                            if in_cat(SettingsCategory::TextEditor)
                                && setting_matches_query(
                                    "editor.tabSize",
                                    "Editor: Tab Size",
                                    "The number of spaces a tab is equal to.",
                                    &self.search_query,
                                    ts_mod,
                                )
                            {
                                let mut reset = false;
                                render_setting_card(
                                    ui,
                                    "Editor:",
                                    "Tab Size",
                                    "The number of spaces a tab is equal to.",
                                    ts_mod,
                                    &mut reset,
                                    palette,
                                    |ui| {
                                        ui.horizontal(|ui| {
                                            for sz in [2u8, 4, 8] {
                                                ui.selectable_value(
                                                    &mut prefs.tab_size,
                                                    sz,
                                                    format!("{sz} spaces"),
                                                );
                                            }
                                        });
                                    },
                                );
                                if reset {
                                    prefs.reset_key("editor.tabSize");
                                }
                            }

                            let is_mod = prefs.is_modified("editor.insertSpaces");
                            if in_cat(SettingsCategory::TextEditor)
                                && setting_matches_query(
                                    "editor.insertSpaces",
                                    "Editor: Insert Spaces",
                                    "Insert spaces when pressing Tab.",
                                    &self.search_query,
                                    is_mod,
                                )
                            {
                                let mut reset = false;
                                render_setting_card(
                                    ui,
                                    "Editor:",
                                    "Insert Spaces",
                                    "Insert spaces when pressing Tab.",
                                    is_mod,
                                    &mut reset,
                                    palette,
                                    |ui| {
                                        ui.checkbox(
                                            &mut prefs.insert_spaces,
                                            "Insert spaces when pressing Tab",
                                        );
                                    },
                                );
                                if reset {
                                    prefs.reset_key("editor.insertSpaces");
                                }
                            }

                            let mm_mod = prefs.is_modified("editor.minimap.enabled");
                            if in_cat(SettingsCategory::TextEditor)
                                && setting_matches_query(
                                    "editor.minimap.enabled",
                                    "Editor > Minimap: Enabled",
                                    "Controls whether the code minimap is shown.",
                                    &self.search_query,
                                    mm_mod,
                                )
                            {
                                let mut reset = false;
                                render_setting_card(
                                    ui,
                                    "Editor > Minimap:",
                                    "Enabled",
                                    "Controls whether the code minimap is shown on the right of the editor.",
                                    mm_mod,
                                    &mut reset,
                                    palette,
                                    |ui| {
                                        ui.checkbox(
                                            &mut prefs.minimap_enabled,
                                            "Show code overview minimap",
                                        );
                                    },
                                );
                                if reset {
                                    prefs.reset_key("editor.minimap.enabled");
                                }
                            }

                            let ww_mod = prefs.is_modified("editor.wordWrap");
                            if in_cat(SettingsCategory::TextEditor)
                                && setting_matches_query(
                                    "editor.wordWrap",
                                    "Editor: Word Wrap",
                                    "Controls how lines should wrap.",
                                    &self.search_query,
                                    ww_mod,
                                )
                            {
                                let mut reset = false;
                                render_setting_card(
                                    ui,
                                    "Editor:",
                                    "Word Wrap",
                                    "Controls whether long lines wrap at the editor viewport boundary.",
                                    ww_mod,
                                    &mut reset,
                                    palette,
                                    |ui| {
                                        ui.checkbox(&mut prefs.word_wrap, "Wrap long lines");
                                    },
                                );
                                if reset {
                                    prefs.reset_key("editor.wordWrap");
                                }
                            }

                            let ln_mod = prefs.is_modified("editor.lineNumbers");
                            if in_cat(SettingsCategory::TextEditor)
                                && setting_matches_query(
                                    "editor.lineNumbers",
                                    "Editor: Line Numbers",
                                    "Controls the display of line numbers in the gutter.",
                                    &self.search_query,
                                    ln_mod,
                                )
                            {
                                let mut reset = false;
                                render_setting_card(
                                    ui,
                                    "Editor:",
                                    "Line Numbers",
                                    "Controls whether line numbers are displayed in the editor gutter.",
                                    ln_mod,
                                    &mut reset,
                                    palette,
                                    |ui| {
                                        ui.checkbox(&mut prefs.line_numbers, "Show line numbers");
                                    },
                                );
                                if reset {
                                    prefs.reset_key("editor.lineNumbers");
                                }
                            }

                            let fos_mod = prefs.is_modified("editor.formatOnSave");
                            if in_cat(SettingsCategory::TextEditor)
                                && setting_matches_query(
                                    "editor.formatOnSave",
                                    "Editor: Format On Save",
                                    "Format a file on save via active LSP or formatter extension.",
                                    &self.search_query,
                                    fos_mod,
                                )
                            {
                                let mut reset = false;
                                render_setting_card(
                                    ui,
                                    "Editor:",
                                    "Format On Save",
                                    "Format a file on save when an LSP or formatter extension (e.g. Prettier) is active.",
                                    fos_mod,
                                    &mut reset,
                                    palette,
                                    |ui| {
                                        ui.checkbox(&mut prefs.format_on_save, "Format file on save");
                                    },
                                );
                                if reset {
                                    prefs.reset_key("editor.formatOnSave");
                                }
                            }

                            let bpc_mod =
                                prefs.is_modified("editor.bracketPairColorization.enabled");
                            if in_cat(SettingsCategory::TextEditor)
                                && setting_matches_query(
                                    "editor.bracketPairColorization.enabled",
                                    "Editor > Bracket Pair Colorization: Enabled",
                                    "Controls whether bracket pair colorization is enabled.",
                                    &self.search_query,
                                    bpc_mod,
                                )
                            {
                                let mut reset = false;
                                render_setting_card(
                                    ui,
                                    "Editor > Bracket Pair Colorization:",
                                    "Enabled",
                                    "Controls whether bracket pair colorization is enabled.",
                                    bpc_mod,
                                    &mut reset,
                                    palette,
                                    |ui| {
                                        ui.checkbox(
                                            &mut prefs.bracket_pair_colorization,
                                            "Colorize matching bracket pairs",
                                        );
                                    },
                                );
                                if reset {
                                    prefs.reset_key("editor.bracketPairColorization.enabled");
                                }
                            }

                            // --- FILES SETTINGS ---
                            let as_mod = prefs.is_modified("files.autoSave");
                            if in_cat(SettingsCategory::Files)
                                && setting_matches_query(
                                    "files.autoSave",
                                    "Files: Auto Save",
                                    "Automatically save dirty files when edited.",
                                    &self.search_query,
                                    as_mod,
                                )
                            {
                                let mut reset = false;
                                render_setting_card(
                                    ui,
                                    "Files:",
                                    "Auto Save",
                                    "Automatically write edits to disk when modifying open workspace files.",
                                    as_mod,
                                    &mut reset,
                                    palette,
                                    |ui| {
                                        ui.checkbox(&mut prefs.auto_save, "Auto Save on edit");
                                    },
                                );
                                if reset {
                                    prefs.reset_key("files.autoSave");
                                }
                            }

                            let eol_mod = prefs.is_modified("files.eol");
                            if in_cat(SettingsCategory::Files)
                                && setting_matches_query(
                                    "files.eol",
                                    "Files: Eol",
                                    "The default end of line character.",
                                    &self.search_query,
                                    eol_mod,
                                )
                            {
                                let mut reset = false;
                                render_setting_card(
                                    ui,
                                    "Files:",
                                    "Eol",
                                    "The default end of line character (`auto`, `\\n`, or `\\r\\n`).",
                                    eol_mod,
                                    &mut reset,
                                    palette,
                                    |ui| {
                                        egui::ComboBox::from_id_salt("settings2_eol_combo")
                                            .width(160.0)
                                            .selected_text(&prefs.eol)
                                            .show_ui(ui, |ui| {
                                                for opt in ["auto", "\n", "\r\n"] {
                                                    let lbl = match opt {
                                                        "\n" => "\\n (LF)",
                                                        "\r\n" => "\\r\\n (CRLF)",
                                                        _ => "auto",
                                                    };
                                                    ui.selectable_value(
                                                        &mut prefs.eol,
                                                        opt.to_string(),
                                                        lbl,
                                                    );
                                                }
                                            });
                                    },
                                );
                                if reset {
                                    prefs.reset_key("files.eol");
                                }
                            }

                            let tw_mod = prefs.is_modified("files.trimTrailingWhitespace");
                            if in_cat(SettingsCategory::Files)
                                && setting_matches_query(
                                    "files.trimTrailingWhitespace",
                                    "Files: Trim Trailing Whitespace",
                                    "When enabled, will trim trailing whitespace when saving a file.",
                                    &self.search_query,
                                    tw_mod,
                                )
                            {
                                let mut reset = false;
                                render_setting_card(
                                    ui,
                                    "Files:",
                                    "Trim Trailing Whitespace",
                                    "When enabled, trims trailing whitespace when saving a file.",
                                    tw_mod,
                                    &mut reset,
                                    palette,
                                    |ui| {
                                        ui.checkbox(
                                            &mut prefs.trim_trailing_whitespace,
                                            "Trim trailing whitespace on save",
                                        );
                                    },
                                );
                                if reset {
                                    prefs.reset_key("files.trimTrailingWhitespace");
                                }
                            }

                            let nl_mod = prefs.is_modified("files.insertFinalNewline");
                            if in_cat(SettingsCategory::Files)
                                && setting_matches_query(
                                    "files.insertFinalNewline",
                                    "Files: Insert Final Newline",
                                    "When enabled, insert a final newline at the end of the file when saving.",
                                    &self.search_query,
                                    nl_mod,
                                )
                            {
                                let mut reset = false;
                                render_setting_card(
                                    ui,
                                    "Files:",
                                    "Insert Final Newline",
                                    "When enabled, insert a final newline at the end of the file when saving.",
                                    nl_mod,
                                    &mut reset,
                                    palette,
                                    |ui| {
                                        ui.checkbox(
                                            &mut prefs.insert_final_newline,
                                            "Insert final newline on save",
                                        );
                                    },
                                );
                                if reset {
                                    prefs.reset_key("files.insertFinalNewline");
                                }
                            }

                            // --- FEATURES & SCM ---
                            let gg_mod = prefs.is_modified("scm.diffDecorations");
                            if in_cat(SettingsCategory::Features)
                                && setting_matches_query(
                                    "scm.diffDecorations",
                                    "SCM: Diff Decorations",
                                    "Controls Git added/modified/deleted bars in the editor gutter.",
                                    &self.search_query,
                                    gg_mod,
                                )
                            {
                                let mut reset = false;
                                render_setting_card(
                                    ui,
                                    "SCM:",
                                    "Diff Decorations",
                                    "Controls Git added/modified/deleted indicator bars in the editor gutter.",
                                    gg_mod,
                                    &mut reset,
                                    palette,
                                    |ui| {
                                        ui.checkbox(
                                            &mut prefs.git_gutter,
                                            "Show Git diff bars in gutter",
                                        );
                                    },
                                );
                                if reset {
                                    prefs.reset_key("scm.diffDecorations");
                                }
                            }

                            let gl_blame_mod =
                                prefs.is_modified("oxideGit.currentLineBlame.enabled");
                            if in_cat(SettingsCategory::Features)
                                && setting_matches_query(
                                    "oxideGit.currentLineBlame.enabled",
                                    "Git: Current Line Blame",
                                    "Show inline Git blame annotation on the active editor line and status bar.",
                                    &self.search_query,
                                    gl_blame_mod,
                                )
                            {
                                let mut reset = false;
                                render_setting_card(
                                    ui,
                                    "Git Graph:",
                                    "Current Line Blame",
                                    "Shows author, relative age, and commit summary inline for the active line and in the Status Bar.",
                                    gl_blame_mod,
                                    &mut reset,
                                    palette,
                                    |ui| {
                                        ui.checkbox(
                                            &mut prefs.gitlens_current_line_blame,
                                            "Enable inline current-line blame annotation",
                                        );
                                    },
                                );
                                if reset {
                                    prefs.reset_key("oxideGit.currentLineBlame.enabled");
                                }
                            }

                            let gl_heat_mod = prefs.is_modified("oxideGit.blameHeatmap.enabled");
                            if in_cat(SettingsCategory::Features)
                                && setting_matches_query(
                                    "oxideGit.blameHeatmap.enabled",
                                    "Git: Blame Heatmap Gutter",
                                    "Show per-line commit age heatmap bars and author annotations in the editor gutter.",
                                    &self.search_query,
                                    gl_heat_mod,
                                )
                            {
                                let mut reset = false;
                                render_setting_card(
                                    ui,
                                    "Git Graph:",
                                    "Blame Heatmap Gutter",
                                    "Displays a color-coded commit age heatmap bar and compact blame column alongside editor line numbers.",
                                    gl_heat_mod,
                                    &mut reset,
                                    palette,
                                    |ui| {
                                        ui.checkbox(
                                            &mut prefs.gitlens_heatmap_gutter,
                                            "Show commit-age blame heatmap gutter",
                                        );
                                    },
                                );
                                if reset {
                                    prefs.reset_key("oxideGit.blameHeatmap.enabled");
                                }
                            }

                            // --- TERMINAL SETTINGS ---
                            let tfs_mod = prefs.is_modified("terminal.integrated.fontSize");
                            if in_cat(SettingsCategory::Terminal)
                                && setting_matches_query(
                                    "terminal.integrated.fontSize",
                                    "Terminal > Integrated: Font Size",
                                    "Controls the font size in pixels of the integrated ConPTY terminal.",
                                    &self.search_query,
                                    tfs_mod,
                                )
                            {
                                let mut reset = false;
                                render_setting_card(
                                    ui,
                                    "Terminal > Integrated:",
                                    "Font Size",
                                    "Controls the font size in pixels of the integrated ConPTY/POSIX terminal.",
                                    tfs_mod,
                                    &mut reset,
                                    palette,
                                    |ui| {
                                        ui.add(
                                            egui::Slider::new(
                                                &mut prefs.terminal_font_size,
                                                10.0..=20.0,
                                            )
                                            .suffix(" px"),
                                        );
                                    },
                                );
                                if reset {
                                    prefs.reset_key("terminal.integrated.fontSize");
                                }
                            }

                            // --- EXTENSIONS SETTINGS (Global + Dynamic `.rvx` `contributes.configuration`) ---
                            let au_mod = prefs.is_modified("extensions.autoUpdate");
                            if in_cat(SettingsCategory::Extensions)
                                && setting_matches_query(
                                    "extensions.autoUpdate",
                                    "Extensions: Auto Update",
                                    "Automatically update installed .rvx extensions.",
                                    &self.search_query,
                                    au_mod,
                                )
                            {
                                let mut reset = false;
                                render_setting_card(
                                    ui,
                                    "Extensions:",
                                    "Auto Update",
                                    "Controls automatic updating of installed VS Code / Open VSX extensions.",
                                    au_mod,
                                    &mut reset,
                                    palette,
                                    |ui| {
                                        ui.checkbox(
                                            &mut prefs.auto_update_extensions,
                                            "Automatically update extensions",
                                        );
                                    },
                                );
                                if reset {
                                    prefs.reset_key("extensions.autoUpdate");
                                }
                            }

                            let gs_mod = prefs.is_modified("extensions.gallery.source");
                            if in_cat(SettingsCategory::Extensions)
                                && setting_matches_query(
                                    "extensions.gallery.source",
                                    "Extensions: Gallery Source",
                                    "Choose extension marketplace registry: All (VS Code + Open VSX), VS Code Marketplace, or Open VSX.",
                                    &self.search_query,
                                    gs_mod,
                                )
                            {
                                let mut reset = false;
                                render_setting_card(
                                    ui,
                                    "Extensions:",
                                    "Gallery Source",
                                    "Controls which extension registries power Marketplace search & 1-click installs.",
                                    gs_mod,
                                    &mut reset,
                                    palette,
                                    |ui| {
                                        let label = match prefs.gallery_source.as_str() {
                                            "vscode" => "VS Code Marketplace",
                                            "openvsx" => "Open VSX Registry",
                                            _ => "All (VS Code + Open VSX)",
                                        };
                                        egui::ComboBox::from_id_salt("oxide_setting_gallery_source")
                                            .selected_text(label)
                                            .show_ui(ui, |ui| {
                                                ui.selectable_value(
                                                    &mut prefs.gallery_source,
                                                    "all".to_string(),
                                                    "All (VS Code + Open VSX)",
                                                );
                                                ui.selectable_value(
                                                    &mut prefs.gallery_source,
                                                    "vscode".to_string(),
                                                    "VS Code Marketplace",
                                                );
                                                ui.selectable_value(
                                                    &mut prefs.gallery_source,
                                                    "openvsx".to_string(),
                                                    "Open VSX Registry",
                                                );
                                            });
                                    },
                                );
                                if reset {
                                    prefs.reset_key("extensions.gallery.source");
                                }
                            }

                            if in_cat(SettingsCategory::Extensions) {
                                let mut pending_set: Vec<(String, Value)> = Vec::new();
                                let mut pending_reset: Vec<String> = Vec::new();

                                for ext in &installed_exts {
                                    let schemas = extract_extension_settings(ext);
                                    for s in schemas {
                                        let current = store
                                            .get_effective(&s.key)
                                            .cloned()
                                            .unwrap_or_else(|| s.default_value.clone());
                                        let is_mod = store
                                            .map_for_scope(self.scope)
                                            .contains_key(&s.key);
                                        let matches = if ext_filter {
                                            let needle = self
                                                .search_query
                                                .trim()
                                                .to_lowercase()
                                                .trim_start_matches("@ext:")
                                                .trim()
                                                .to_string();
                                            s.extension_id.to_lowercase().contains(&needle)
                                                || s.key.to_lowercase().contains(&needle)
                                        } else {
                                            setting_matches_query(
                                                &s.key,
                                                &format!("{}: {}", s.extension_name, s.key),
                                                &s.description,
                                                &self.search_query,
                                                is_mod,
                                            )
                                        };
                                        if !matches {
                                            continue;
                                        }
                                        let mut reset = false;
                                        let prefix = format!("{}:", s.extension_name);
                                        render_setting_card(
                                            ui,
                                            &prefix,
                                            &s.key,
                                            &s.description,
                                            is_mod,
                                            &mut reset,
                                            palette,
                                            |ui| match &s.kind {
                                                ExtensionSettingKind::Boolean => {
                                                    let mut b = current.as_bool().unwrap_or(false);
                                                    if ui.checkbox(&mut b, "Enabled").changed() {
                                                        pending_set
                                                            .push((s.key.clone(), Value::Bool(b)));
                                                    }
                                                }
                                                ExtensionSettingKind::Enum(opts) => {
                                                    let mut cur_s = current
                                                        .as_str()
                                                        .map(ToString::to_string)
                                                        .unwrap_or_else(|| current.to_string());
                                                    let before = cur_s.clone();
                                                    egui::ComboBox::from_id_salt(("ext_cfg", &s.key))
                                                        .width(240.0)
                                                        .selected_text(&cur_s)
                                                        .show_ui(ui, |ui| {
                                                            for opt in opts {
                                                                ui.selectable_value(
                                                                    &mut cur_s,
                                                                    opt.clone(),
                                                                    opt,
                                                                );
                                                            }
                                                        });
                                                    if cur_s != before {
                                                        pending_set.push((
                                                            s.key.clone(),
                                                            Value::String(cur_s),
                                                        ));
                                                    }
                                                }
                                                ExtensionSettingKind::Number => {
                                                    let mut num =
                                                        current.as_f64().unwrap_or(0.0);
                                                    if ui
                                                        .add(egui::DragValue::new(&mut num).speed(1.0))
                                                        .changed()
                                                    {
                                                        pending_set.push((
                                                            s.key.clone(),
                                                            serde_json::json!(num),
                                                        ));
                                                    }
                                                }
                                                ExtensionSettingKind::Text => {
                                                    let mut txt = current
                                                        .as_str()
                                                        .map(ToString::to_string)
                                                        .unwrap_or_else(|| {
                                                            if current.is_null() {
                                                                String::new()
                                                            } else {
                                                                current.to_string()
                                                            }
                                                        });
                                                    if ui
                                                        .add(
                                                            egui::TextEdit::singleline(&mut txt)
                                                                .desired_width(300.0),
                                                        )
                                                        .changed()
                                                    {
                                                        pending_set.push((
                                                            s.key.clone(),
                                                            Value::String(txt),
                                                        ));
                                                    }
                                                }
                                            },
                                        );
                                        if reset {
                                            pending_reset.push(s.key.clone());
                                        }
                                    }
                                }

                                for (k, v) in pending_set {
                                    store.set_key(self.scope, k, v, workbench);
                                    outcome.changed = true;
                                }
                                for k in pending_reset {
                                    store.remove_key(self.scope, &k, workbench);
                                    outcome.changed = true;
                                }
                            }
                        });
                });
            });

        // Auto-persist to dedicated `settings.json` + sync `workbench.config` whenever any setting changes!
        if *prefs != before_prefs || active_theme_id != initial_theme_id {
            store.persist_preferences(self.scope, prefs, &active_theme_id, workbench);
            outcome.changed = true;
        }

        outcome
    }

    /// Renders the full VS Code Keyboard Shortcuts Editor (`keybindingsEditor.ts`) combining all
    /// 130+ built-in defaults, all mounted `.rvx` extension keybindings (`contributes.keybindings`),
    /// and persistent User `keybindings.json` overrides with a live single/two-chord Key Recorder!
    pub fn render_keybindings(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        store: &mut KeybindingsStore,
        workbench: &OxideWorkbench,
        palette: &ResolvedUiPalette,
    ) -> KeybindingsEditorOutcome {
        let mut outcome = KeybindingsEditorOutcome::default();
        let all_rows = store.build_display_rows(workbench);
        let ext_count = all_rows.iter().filter(|r| r.is_extension).count();
        let user_count = all_rows.iter().filter(|r| r.is_user_modified).count();

        let mut pending_reset: Option<String> = None;
        let mut pending_remove: Option<(String, String, Option<String>)> = None;

        egui::Frame::new()
            .inner_margin(Margin::symmetric(20, 12))
            .show(ui, |ui| {
                // Top Search Bar + Open `keybindings.json` button
                ui.horizontal(|ui| {
                    let search_w = (ui.available_width() - 170.0).max(180.0);
                    egui::Frame::new()
                        .fill(palette.input_bg)
                        .stroke(Stroke::new(1.0_f32, palette.input_border))
                        .corner_radius(CornerRadius::same(2))
                        .inner_margin(Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.keybindings_query)
                                    .frame(false)
                                    .desired_width(search_w)
                                    .hint_text("Type to search keybindings (supports @source:user, @source:extension, @ext:<id>, \"ctrl+k\")..."),
                            );
                        });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let json_btn = egui::Button::new(
                            RichText::new("Open keybindings.json")
                                .size(11.5)
                                .color(palette.editor_fg),
                        )
                        .fill(palette.card_bg)
                        .stroke(Stroke::new(1.0_f32, palette.input_border))
                        .corner_radius(CornerRadius::same(3));
                        if ui
                            .add(json_btn)
                            .on_hover_text(format!(
                                "Open User keybindings.json ({})",
                                store.user_path.display()
                            ))
                            .clicked()
                        {
                            outcome.open_json_file = Some(store.ensure_file());
                        }
                    });
                });

                ui.add_space(6.0);

                // Quick filter chips (`All`, `Default`, `Extensions`, `User`)
                let rows = filter_keybinding_rows(&all_rows, &self.keybindings_query);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                    let chips: [(&str, String); 4] = [
                        ("", format!("All ({})", all_rows.len())),
                        ("@source:default", "Default".to_string()),
                        ("@source:extension", format!("Extensions ({ext_count})")),
                        ("@source:user", format!("User ({user_count})")),
                    ];
                    for (filter_str, label) in chips {
                        let active = self.keybindings_query.trim().eq_ignore_ascii_case(filter_str);
                        let chip = egui::Button::new(
                            RichText::new(label)
                                .size(11.0)
                                .color(if active { Color32::WHITE } else { palette.muted_fg }),
                        )
                        .fill(if active { palette.accent } else { palette.card_bg })
                        .stroke(Stroke::new(
                            1.0_f32,
                            if active { palette.accent } else { palette.border },
                        ))
                        .corner_radius(CornerRadius::same(10));
                        if ui.add(chip).clicked() {
                            self.keybindings_query = filter_str.to_string();
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("Showing {} shortcuts", rows.len()))
                                .size(11.0)
                                .color(palette.muted_fg),
                        );
                    });
                });

                ui.add_space(8.0);

                // Column Header Strip
                egui::Frame::new()
                    .fill(palette.card_bg)
                    .inner_margin(Margin::symmetric(10, 5))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                vec2(300.0, 16.0),
                                egui::Label::new(
                                    RichText::new("COMMAND")
                                        .size(10.5)
                                        .strong()
                                        .color(palette.muted_fg),
                                ),
                            );
                            ui.add_sized(
                                vec2(175.0, 16.0),
                                egui::Label::new(
                                    RichText::new("KEYBINDING")
                                        .size(10.5)
                                        .strong()
                                        .color(palette.muted_fg),
                                ),
                            );
                            ui.add_sized(
                                vec2(140.0, 16.0),
                                egui::Label::new(
                                    RichText::new("WHEN")
                                        .size(10.5)
                                        .strong()
                                        .color(palette.muted_fg),
                                ),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new("SOURCE & ACTIONS")
                                        .size(10.5)
                                        .strong()
                                        .color(palette.muted_fg),
                                );
                            });
                        });
                    });

                ScrollArea::vertical()
                    .id_salt("oxide_keybindings_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (idx, row) in rows.into_iter().enumerate() {
                            let bg = if idx % 2 == 0 {
                                palette.editor_bg
                            } else {
                                palette.sidebar_bg
                            };
                            egui::Frame::new()
                                .fill(bg)
                                .inner_margin(Margin::symmetric(10, 5))
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        // Column 1: Command label + command_id
                                        ui.allocate_ui_with_layout(
                                            vec2(300.0, 26.0),
                                            Layout::top_down(Align::Min),
                                            |ui| {
                                                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                                                ui.label(
                                                    RichText::new(&row.label)
                                                        .size(12.0)
                                                        .color(palette.editor_fg),
                                                );
                                                ui.label(
                                                    RichText::new(&row.command_id)
                                                        .monospace()
                                                        .size(10.0)
                                                        .color(palette.muted_fg),
                                                );
                                            },
                                        );

                                        // Column 2: Multi-chord Keycap badges (`Ctrl+K`  `Ctrl+S`)
                                        ui.allocate_ui_with_layout(
                                            vec2(175.0, 24.0),
                                            Layout::left_to_right(Align::Center),
                                            |ui| {
                                                ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                                                if row.keys.is_empty() {
                                                    ui.label(
                                                        RichText::new("—")
                                                            .size(11.0)
                                                            .color(palette.muted_fg),
                                                    );
                                                } else {
                                                    for (si, stroke) in
                                                        row.keys.split_whitespace().enumerate()
                                                    {
                                                        if si > 0 {
                                                            ui.add_space(6.0);
                                                        }
                                                        for (pi, part) in
                                                            stroke.split('+').enumerate()
                                                        {
                                                            if pi > 0 {
                                                                ui.label(
                                                                    RichText::new("+")
                                                                        .size(10.0)
                                                                        .color(palette.muted_fg),
                                                                );
                                                            }
                                                            egui::Frame::new()
                                                                .fill(palette.card_bg)
                                                                .stroke(Stroke::new(
                                                                    1.0_f32,
                                                                    if row.is_user_modified {
                                                                        palette.accent
                                                                    } else {
                                                                        palette.input_border
                                                                    },
                                                                ))
                                                                .corner_radius(CornerRadius::same(3))
                                                                .inner_margin(Margin::symmetric(
                                                                    4, 1,
                                                                ))
                                                                .show(ui, |ui| {
                                                                    ui.label(
                                                                        RichText::new(part)
                                                                            .monospace()
                                                                            .size(10.5)
                                                                            .color(
                                                                                palette.editor_fg,
                                                                            ),
                                                                    );
                                                                });
                                                        }
                                                    }
                                                }
                                            },
                                        );

                                        // Column 3: When clause
                                        ui.allocate_ui_with_layout(
                                            vec2(140.0, 24.0),
                                            Layout::left_to_right(Align::Center),
                                            |ui| {
                                                if let Some(w) = &row.when {
                                                    ui.label(
                                                        RichText::new(w)
                                                            .monospace()
                                                            .size(10.0)
                                                            .color(palette.muted_fg),
                                                    );
                                                }
                                            },
                                        );

                                        // Column 4: Actions (`Run`, `Edit`, `Unbind`, `Reset`, Source)
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                ui.spacing_mut().item_spacing = vec2(3.0, 0.0);
                                                if ui.small_button("Run").clicked() {
                                                    outcome.run_command =
                                                        Some(row.command_id.clone());
                                                }
                                                if icon_button(
                                                    ui,
                                                    Codicon::Edit,
                                                    20.0,
                                                    12.0,
                                                    "Change Keybinding (Record 1- or 2-key chord)",
                                                    palette.link_fg,
                                                    palette.hover_bg,
                                                )
                                                .clicked()
                                                {
                                                    self.keybinding_recorder =
                                                        Some(KeybindingRecorderState {
                                                            command_id: row.command_id.clone(),
                                                            label: row.label.clone(),
                                                            previous_key: if row.keys.is_empty() {
                                                                None
                                                            } else {
                                                                Some(row.keys.clone())
                                                            },
                                                            when: row.when.clone(),
                                                            captured_strokes: Vec::new(),
                                                        });
                                                }
                                                if !row.keys.is_empty()
                                                    && icon_button(
                                                        ui,
                                                        Codicon::Trash,
                                                        20.0,
                                                        12.0,
                                                        "Remove Keybinding",
                                                        palette.muted_fg,
                                                        palette.hover_bg,
                                                    )
                                                    .clicked()
                                                {
                                                    pending_remove = Some((
                                                        row.command_id.clone(),
                                                        row.keys.clone(),
                                                        row.when.clone(),
                                                    ));
                                                }
                                                if row.is_user_modified
                                                    && icon_button(
                                                        ui,
                                                        Codicon::Discard,
                                                        20.0,
                                                        12.0,
                                                        "Reset Keybinding to Default",
                                                        palette.muted_fg,
                                                        palette.hover_bg,
                                                    )
                                                    .clicked()
                                                {
                                                    pending_reset = Some(row.command_id.clone());
                                                }
                                                let src_col = if row.is_user_modified {
                                                    palette.link_fg
                                                } else if row.is_extension {
                                                    Color32::from_rgb(0x40, 0xB0, 0xA6)
                                                } else {
                                                    palette.muted_fg
                                                };
                                                ui.label(
                                                    RichText::new(&row.source)
                                                        .size(10.5)
                                                        .color(src_col),
                                                );
                                            },
                                        );
                                    });
                                });
                        }
                    });
            });

        if let Some(cmd) = pending_reset {
            store.reset_command(&cmd, workbench);
        }
        if let Some((cmd, key, when)) = pending_remove {
            store.remove_keybinding(&cmd, &key, when, workbench);
        }

        // Live Interactive Keybinding Recorder Modal (supports single keys & 2-key chords!)
        if let Some(mut rec) = self.keybinding_recorder.take() {
            let mut keep_open = true;
            let mut save_chord: Option<String> = None;

            if let Some(stroke) = capture_pressed_stroke(ctx, true) {
                consume_captured_key_events(ctx, true);
                if stroke == "escape" {
                    keep_open = false;
                } else if stroke == "enter" && !rec.captured_strokes.is_empty() {
                    save_chord = Some(rec.captured_strokes.join(" "));
                    keep_open = false;
                } else if stroke == "backspace" {
                    rec.captured_strokes.pop();
                } else if rec.captured_strokes.len() < 2 {
                    rec.captured_strokes.push(stroke);
                } else {
                    rec.captured_strokes = vec![stroke];
                }
            }

            egui::Window::new("Change Keybinding")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, -40.0))
                .fixed_size(vec2(440.0, 145.0))
                .frame(
                    egui::Frame::new()
                        .fill(palette.quick_input_bg)
                        .stroke(Stroke::new(1.0_f32, palette.accent))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(16)),
                )
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(
                            "Press desired key combination (1 or 2 chords) and press ENTER",
                        )
                        .size(12.5)
                        .strong()
                        .color(Color32::WHITE),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("{} ({})", rec.label, rec.command_id))
                            .size(11.0)
                            .color(palette.muted_fg),
                    );
                    ui.add_space(10.0);
                    let preview = if rec.captured_strokes.is_empty() {
                        "Waiting for keystrokes...".to_string()
                    } else {
                        format_chord_display(&rec.captured_strokes.join(" "))
                    };
                    egui::Frame::new()
                        .fill(palette.input_bg)
                        .stroke(Stroke::new(1.0_f32, palette.accent))
                        .corner_radius(CornerRadius::same(3))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.centered_and_justified(|ui| {
                                ui.label(
                                    RichText::new(&preview)
                                        .monospace()
                                        .size(13.5)
                                        .strong()
                                        .color(Color32::WHITE),
                                );
                            });
                        });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Backspace clears · Esc cancels")
                                .size(10.5)
                                .color(palette.muted_fg),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Cancel").clicked() {
                                keep_open = false;
                            }
                            if !rec.captured_strokes.is_empty()
                                && ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Save").color(Color32::WHITE),
                                        )
                                        .fill(palette.button_bg),
                                    )
                                    .clicked()
                            {
                                save_chord = Some(rec.captured_strokes.join(" "));
                                keep_open = false;
                            }
                        });
                    });
                });

            if let Some(chord) = save_chord {
                store.rebind_command(
                    &rec.command_id,
                    &chord,
                    rec.when.clone(),
                    rec.previous_key.as_deref(),
                    workbench,
                );
            } else if keep_open {
                self.keybinding_recorder = Some(rec);
            }
        }

        outcome
    }
}

#[allow(clippy::too_many_arguments)]
fn render_setting_card(
    ui: &mut egui::Ui,
    category_prefix: &str,
    title: &str,
    description: &str,
    is_modified: bool,
    reset_clicked: &mut bool,
    palette: &ResolvedUiPalette,
    control: impl FnOnce(&mut egui::Ui),
) {
    let resp = egui::Frame::new()
        .inner_margin(Margin {
            left: 12,
            right: 8,
            top: 8,
            bottom: 10,
        })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(category_prefix)
                        .size(13.0)
                        .color(palette.muted_fg),
                );
                ui.label(
                    RichText::new(title)
                        .size(13.0)
                        .strong()
                        .color(Color32::WHITE),
                );
                if is_modified {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("Reset").clicked() {
                            *reset_clicked = true;
                        }
                    });
                }
            });
            if !description.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new(description)
                            .size(11.5)
                            .color(palette.muted_fg),
                    )
                    .wrap(),
                );
            }
            ui.add_space(4.0);
            control(ui);
        })
        .response;

    if is_modified {
        let bar = Rect::from_min_max(
            pos2(resp.rect.min.x + 2.0, resp.rect.min.y + 4.0),
            pos2(resp.rect.min.x + 4.5, resp.rect.max.y - 4.0),
        );
        ui.painter()
            .rect_filled(bar, CornerRadius::ZERO, palette.settings_modified_indicator);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_json_roundtrip_and_modified_tracking_work() {
        let mut prefs = EditorPreferences::default();
        assert!(!prefs.is_modified("editor.fontSize"));
        prefs.font_size = 16.0;
        prefs.word_wrap = true;
        assert!(prefs.is_modified("editor.fontSize"));
        assert!(prefs.is_modified("editor.wordWrap"));

        let json = prefs.to_settings_json("oxide.light-modern");
        let mut restored = EditorPreferences::default();
        let theme = restored
            .apply_settings_json(&json)
            .expect("valid settings.json");
        assert_eq!(theme.as_deref(), Some("oxide.light-modern"));
        assert_eq!(restored, prefs);

        restored.reset_key("editor.fontSize");
        assert!(!restored.is_modified("editor.fontSize"));
    }

    #[test]
    fn setting_search_handles_modified_filter_and_keybindings_search() {
        assert!(setting_matches_query(
            "editor.fontSize",
            "Editor: Font Size",
            "Controls font",
            "@modified",
            true
        ));
        assert!(!setting_matches_query(
            "editor.fontSize",
            "Editor: Font Size",
            "Controls font",
            "@modified",
            false
        ));
        let kb = filter_keybindings("split");
        assert_eq!(kb.len(), 1);
        assert_eq!(kb[0].keys, "Ctrl+\\");
    }
}
