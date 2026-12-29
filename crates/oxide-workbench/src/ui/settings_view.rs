//! Authentic VS Code Settings Editor 2 (`Ctrl+,`) & Keyboard Shortcuts Editor modeled on
//! `microsoft/vscode/src/vs/workbench/contrib/preferences/browser/settingsEditor2.ts`,
//! `settingsLayout.ts`, and `keybindingsEditor.ts`.

use crate::ui::theme_bridge::ResolvedUiPalette;
use crate::OxideWorkbench;
use egui::{
    pos2, vec2, Align, Color32, CornerRadius, Layout, Margin, Rect, RichText, ScrollArea, Stroke,
};
use serde::{Deserialize, Serialize};

/// Live user preferences synchronized across Editor, Workbench, and Settings JSON mode.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EditorPreferences {
    pub font_size: f32,
    pub tab_size: u8,
    pub minimap_enabled: bool,
    pub word_wrap: bool,
    pub line_numbers: bool,
    pub git_gutter: bool,
    pub breadcrumbs_enabled: bool,
    pub auto_save: bool,
    pub terminal_font_size: f32,
}

impl Default for EditorPreferences {
    fn default() -> Self {
        Self {
            font_size: 14.0,
            tab_size: 4,
            minimap_enabled: true,
            word_wrap: false,
            line_numbers: true,
            git_gutter: true,
            breadcrumbs_enabled: true,
            auto_save: false,
            terminal_font_size: 12.5,
        }
    }
}

impl EditorPreferences {
    pub fn is_modified(&self, key: &str) -> bool {
        let d = Self::default();
        match key {
            "editor.fontSize" => (self.font_size - d.font_size).abs() > 0.01,
            "editor.tabSize" => self.tab_size != d.tab_size,
            "editor.minimap.enabled" => self.minimap_enabled != d.minimap_enabled,
            "editor.wordWrap" => self.word_wrap != d.word_wrap,
            "editor.lineNumbers" => self.line_numbers != d.line_numbers,
            "scm.diffDecorations" => self.git_gutter != d.git_gutter,
            "breadcrumbs.enabled" => self.breadcrumbs_enabled != d.breadcrumbs_enabled,
            "files.autoSave" => self.auto_save != d.auto_save,
            "terminal.integrated.fontSize" => {
                (self.terminal_font_size - d.terminal_font_size).abs() > 0.01
            }
            _ => false,
        }
    }

    pub fn reset_key(&mut self, key: &str) {
        let d = Self::default();
        match key {
            "editor.fontSize" => self.font_size = d.font_size,
            "editor.tabSize" => self.tab_size = d.tab_size,
            "editor.minimap.enabled" => self.minimap_enabled = d.minimap_enabled,
            "editor.wordWrap" => self.word_wrap = d.word_wrap,
            "editor.lineNumbers" => self.line_numbers = d.line_numbers,
            "scm.diffDecorations" => self.git_gutter = d.git_gutter,
            "breadcrumbs.enabled" => self.breadcrumbs_enabled = d.breadcrumbs_enabled,
            "files.autoSave" => self.auto_save = d.auto_save,
            "terminal.integrated.fontSize" => self.terminal_font_size = d.terminal_font_size,
            _ => {}
        }
    }

    /// Serializes preferences into authentic VS Code `settings.json` format.
    pub fn to_settings_json(&self, active_theme_id: &str) -> String {
        let obj = serde_json::json!({
            "workbench.colorTheme": active_theme_id,
            "editor.fontSize": self.font_size,
            "editor.tabSize": self.tab_size,
            "editor.minimap.enabled": self.minimap_enabled,
            "editor.wordWrap": if self.word_wrap { "on" } else { "off" },
            "editor.lineNumbers": if self.line_numbers { "on" } else { "off" },
            "scm.diffDecorations": if self.git_gutter { "all" } else { "none" },
            "breadcrumbs.enabled": self.breadcrumbs_enabled,
            "files.autoSave": if self.auto_save { "afterDelay" } else { "off" },
            "terminal.integrated.fontSize": self.terminal_font_size,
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
        if let Some(ts) = map.get("editor.tabSize").and_then(|x| x.as_u64()) {
            self.tab_size = (ts as u8).clamp(2, 8);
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
        if let Some(gg) = map.get("scm.diffDecorations") {
            self.git_gutter = gg.as_bool().unwrap_or_else(|| gg.as_str() != Some("none"));
        }
        if let Some(bc) = map.get("breadcrumbs.enabled").and_then(|x| x.as_bool()) {
            self.breadcrumbs_enabled = bc;
        }
        if let Some(asv) = map.get("files.autoSave") {
            self.auto_save = asv.as_bool().unwrap_or_else(|| asv.as_str() != Some("off"));
        }
        if let Some(tfs) = map
            .get("terminal.integrated.fontSize")
            .and_then(|x| x.as_f64())
        {
            self.terminal_font_size = (tfs as f32).clamp(9.0, 22.0);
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
    Terminal,
    Features,
    Extensions,
}

impl SettingsCategory {
    pub const ALL: [Self; 6] = [
        Self::CommonlyUsed,
        Self::TextEditor,
        Self::Workbench,
        Self::Terminal,
        Self::Features,
        Self::Extensions,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::CommonlyUsed => "Commonly Used",
            Self::TextEditor => "Text Editor",
            Self::Workbench => "Workbench",
            Self::Terminal => "Terminal",
            Self::Features => "Features",
            Self::Extensions => "Extensions",
        }
    }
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

/// Matches a setting key/title/description against VS Code's search box (including `@modified`).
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
    /// Renders VS Code's full Settings Editor 2 (`User | Workspace`, search bar, 185px TOC,
    /// modified left stripe, Reset buttons, and live `Open Settings (JSON)` toggle).
    pub fn render_settings(
        &mut self,
        ui: &mut egui::Ui,
        prefs: &mut EditorPreferences,
        workbench: &OxideWorkbench,
        palette: &ResolvedUiPalette,
    ) {
        let (active_theme_id, active_theme_label, all_themes) = workbench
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

        egui::Frame::new()
            .inner_margin(Margin::symmetric(24, 14))
            .show(ui, |ui| {
                // Top Search Bar + Open Settings (JSON) button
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
                                    .desired_width((ui.available_width() - 165.0).max(200.0))
                                    .hint_text(
                                        "Search settings (try @modified, font, minimap, theme...)",
                                    ),
                            );
                        });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let toggle_lbl = if self.json_mode {
                            "Open Settings (UI)"
                        } else {
                            "Open Settings (JSON)"
                        };
                        if ui.button(toggle_lbl).clicked() {
                            self.json_mode = !self.json_mode;
                            if self.json_mode {
                                self.json_buffer = prefs.to_settings_json(&active_theme_id);
                                self.json_status = None;
                            }
                        }
                    });
                });

                ui.add_space(10.0);

                // Scope Tabs (`User | Workspace`)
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
                        }
                        ui.add_space(12.0);
                    }
                });
                ui.separator();

                if self.json_mode {
                    ui.label(
                        RichText::new("settings.json — Edit directly and click Apply JSON")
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
                                    .desired_rows(16),
                            );
                        });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let apply_btn = egui::Button::new(
                            RichText::new("Apply JSON").color(Color32::WHITE),
                        )
                        .fill(palette.button_bg)
                        .stroke(Stroke::NONE);
                        if ui.add(apply_btn).clicked() {
                            match prefs.apply_settings_json(&self.json_buffer) {
                                Ok(new_theme) => {
                                    if let Some(tid) = new_theme {
                                        workbench.set_active_theme(&tid);
                                    }
                                    self.json_status =
                                        Some((true, "Applied settings.json live.".into()));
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

                // Two-column Settings Editor 2 layout: 185px TOC on left + scrollable settings on right
                let avail_w = ui.available_width();
                let show_toc = avail_w >= 580.0;
                let toc_w = if show_toc { 185.0 } else { 0.0 };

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
                            let in_cat = |c: SettingsCategory| {
                                searching
                                    || self.category == SettingsCategory::CommonlyUsed
                                    || self.category == c
                            };

                            // 1. Workbench: Color Theme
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
                                let mut reset_theme = false;
                                render_setting_card(
                                    ui,
                                    "Workbench:",
                                    "Color Theme",
                                    "Specifies the color theme used in the workbench (supports built-in Dark/Light Modern and converted .rvx themes).",
                                    theme_mod,
                                    &mut reset_theme,
                                    palette,
                                    |ui| {
                                        let mut chosen = active_theme_id.clone();
                                        egui::ComboBox::from_id_salt("settings2_theme_combo")
                                            .width(260.0)
                                            .selected_text(&active_theme_label)
                                            .show_ui(ui, |ui| {
                                                for (id, label) in &all_themes {
                                                    ui.selectable_value(
                                                        &mut chosen,
                                                        id.clone(),
                                                        label,
                                                    );
                                                }
                                            });
                                        if chosen != active_theme_id {
                                            workbench.set_active_theme(&chosen);
                                        }
                                    },
                                );
                                if reset_theme {
                                    workbench.set_active_theme("oxide.dark-modern");
                                }
                            }

                            // 2. Editor: Font Size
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

                            // 3. Editor: Tab Size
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

                            // 4. Editor: Minimap Enabled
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

                            // 5. Editor: Word Wrap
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

                            // 6. Editor: Line Numbers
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

                            // 7. SCM: Diff Decorations (Git Gutter)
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

                            // 8. Breadcrumbs: Enabled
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

                            // 9. Files: Auto Save
                            let as_mod = prefs.is_modified("files.autoSave");
                            if in_cat(SettingsCategory::Features)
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

                            // 10. Terminal: Font Size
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

                            // 11. Extensions summary (when Extensions category selected)
                            if self.category == SettingsCategory::Extensions && !searching {
                                let exts = workbench.ext_host.list_extensions();
                                ui.label(
                                    RichText::new(format!(
                                        "Installed .rvx Extensions ({})",
                                        exts.len()
                                    ))
                                    .size(13.5)
                                    .strong(),
                                );
                                ui.add_space(6.0);
                                for ext in exts {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} v{} ({:?})",
                                            ext.manifest.extension_id,
                                            ext.manifest.version,
                                            ext.manifest.execution_tier
                                        ))
                                        .size(12.0)
                                        .color(palette.muted_fg),
                                    );
                                }
                            }
                        });
                });
            });
    }

    /// Renders the VS Code Keyboard Shortcuts Editor (`keybindingsEditor.ts`), returning an
    /// optional command ID if the user clicks "Run" on a shortcut row.
    pub fn render_keybindings(
        &mut self,
        ui: &mut egui::Ui,
        palette: &ResolvedUiPalette,
    ) -> Option<&'static str> {
        let mut run_cmd: Option<&'static str> = None;
        egui::Frame::new()
            .inner_margin(Margin::symmetric(24, 14))
            .show(ui, |ui| {
                egui::Frame::new()
                    .fill(palette.input_bg)
                    .stroke(Stroke::new(1.0_f32, palette.input_border))
                    .corner_radius(CornerRadius::same(2))
                    .inner_margin(Margin::symmetric(8, 5))
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.keybindings_query)
                                .frame(false)
                                .desired_width(f32::INFINITY)
                                .hint_text("Type to search in keybindings (e.g. find, split, terminal, Ctrl+P)..."),
                        );
                    });

                ui.add_space(10.0);

                let rows = filter_keybindings(&self.keybindings_query);
                ui.label(
                    RichText::new(format!("{} Keyboard Shortcuts", rows.len()))
                        .size(11.5)
                        .color(palette.muted_fg),
                );
                ui.add_space(6.0);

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
                                .inner_margin(Margin::symmetric(10, 6))
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.add_sized(
                                            vec2(310.0, 18.0),
                                            egui::Label::new(
                                                RichText::new(row.label)
                                                    .size(12.5)
                                                    .color(palette.editor_fg),
                                            ),
                                        );
                                        // Keycap badges (`Ctrl` `+` `Shift` `+` `P`)
                                        for (pi, part) in row.keys.split('+').enumerate() {
                                            if pi > 0 {
                                                ui.label(
                                                    RichText::new("+")
                                                        .size(10.5)
                                                        .color(palette.muted_fg),
                                                );
                                            }
                                            egui::Frame::new()
                                                .fill(palette.card_bg)
                                                .stroke(Stroke::new(1.0_f32, palette.input_border))
                                                .corner_radius(CornerRadius::same(3))
                                                .inner_margin(Margin::symmetric(5, 1))
                                                .show(ui, |ui| {
                                                    ui.label(
                                                        RichText::new(part)
                                                            .monospace()
                                                            .size(10.5)
                                                            .color(palette.editor_fg),
                                                    );
                                                });
                                        }
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if ui.small_button("Run").clicked() {
                                                    run_cmd = Some(row.command_id);
                                                }
                                                ui.label(
                                                    RichText::new(row.source)
                                                        .size(11.0)
                                                        .color(palette.muted_fg),
                                                );
                                            },
                                        );
                                    });
                                });
                        }
                    });
            });
        run_cmd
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
            ui.label(
                RichText::new(description)
                    .size(11.5)
                    .color(palette.muted_fg),
            );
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
