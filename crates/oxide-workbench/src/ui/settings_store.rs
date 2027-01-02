//! Dedicated Persistent VS Code `settings.json` Engine (`T121`).
//!
//! Manages cascading User (`%APPDATA%/OxideCode/User/settings.json` / `~/.config/OxideCode/User/settings.json`)
//! and Workspace (`<workspace>/.vscode/settings.json`) JSON configuration files, strips JSONC comments &
//! trailing commas like VS Code, preserves arbitrary extension-contributed settings losslessly, resolves
//! `workbench.colorCustomizations`, and keeps `OxideWorkbench::config` synchronized live so every `.rvx`
//! theme, icon theme, and JS/LSP extension reads exact settings via `vscode.workspace.getConfiguration()`.

use crate::ui::settings_view::{EditorPreferences, SettingsScope};
use crate::OxideWorkbench;
use oxide_ext_host::LoadedExtension;
use oxide_platform::ConfigScope;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Typed schema extracted from an installed `.rvx` extension's `contributes.configuration`.
#[derive(Debug, Clone)]
pub struct ExtensionSettingSchema {
    pub extension_id: String,
    pub extension_name: String,
    pub key: String,
    pub description: String,
    pub kind: ExtensionSettingKind,
    pub default_value: Value,
}

#[derive(Debug, Clone)]
pub enum ExtensionSettingKind {
    Boolean,
    Enum(Vec<String>),
    Number,
    Text,
}

/// Persistent User + Workspace `settings.json` store with live `ConfigurationService` sync.
#[derive(Debug, Clone)]
pub struct SettingsStore {
    pub user_path: PathBuf,
    pub workspace_path: PathBuf,
    pub user_map: Map<String, Value>,
    pub workspace_map: Map<String, Value>,
    revision: u64,
}

impl SettingsStore {
    /// Monotonically incremented whenever settings are mutated or reloaded from disk.
    pub fn revision(&self) -> u64 {
        self.revision
    }
    /// Resolves the canonical User `settings.json` path (matching VS Code platform conventions).
    pub fn default_user_settings_path(workspace_root: &Path) -> PathBuf {
        #[cfg(target_os = "windows")]
        if let Ok(appdata) = std::env::var("APPDATA") {
            if !appdata.trim().is_empty() {
                return PathBuf::from(appdata)
                    .join("OxideCode")
                    .join("User")
                    .join("settings.json");
            }
        }
        #[cfg(target_os = "macos")]
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home)
                    .join("Library")
                    .join("Application Support")
                    .join("OxideCode")
                    .join("User")
                    .join("settings.json");
            }
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            if !xdg.trim().is_empty() {
                return PathBuf::from(xdg)
                    .join("OxideCode")
                    .join("User")
                    .join("settings.json");
            }
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        if let Ok(home) = std::env::var("HOME") {
            if !home.trim().is_empty() {
                return PathBuf::from(home)
                    .join(".config")
                    .join("OxideCode")
                    .join("User")
                    .join("settings.json");
            }
        }
        workspace_root
            .join(".oxide-store")
            .join("User")
            .join("settings.json")
    }

    /// Loads User and Workspace `settings.json` from disk, bootstrapping User `settings.json`
    /// on first launch if it does not yet exist.
    pub fn load(workspace_root: &Path) -> Self {
        let user_path = Self::default_user_settings_path(workspace_root);
        let workspace_path = workspace_root.join(".vscode").join("settings.json");
        Self::load_from_paths(user_path, workspace_path)
    }

    /// Loads User and Workspace `settings.json` from explicit paths (ideal for unit tests too).
    pub fn load_from_paths(user_path: PathBuf, workspace_path: PathBuf) -> Self {
        let user_map = if user_path.is_file() {
            read_jsonc_object(&user_path).unwrap_or_default()
        } else {
            let defaults = default_user_settings_map();
            let _ = write_json_object(&user_path, &defaults);
            defaults
        };

        let workspace_map = if workspace_path.is_file() {
            read_jsonc_object(&workspace_path).unwrap_or_default()
        } else {
            Map::new()
        };

        Self {
            user_path,
            workspace_path,
            user_map,
            workspace_map,
            revision: 1,
        }
    }

    /// Reloads both `settings.json` files from disk (e.g. after editing and saving `settings.json` in editor).
    pub fn reload_from_disk(&mut self) {
        if self.user_path.is_file() {
            if let Ok(m) = read_jsonc_object(&self.user_path) {
                self.user_map = m;
            }
        }
        if self.workspace_path.is_file() {
            if let Ok(m) = read_jsonc_object(&self.workspace_path) {
                self.workspace_map = m;
            }
        }
        self.revision = self.revision.wrapping_add(1);
    }

    /// Returns true if `path` matches either the User or Workspace `settings.json` file.
    pub fn is_settings_file(&self, path: &Path) -> bool {
        let norm = |p: &Path| p.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
        let target = norm(path);
        target == norm(&self.user_path) || target == norm(&self.workspace_path)
    }

    /// Returns the filesystem path for the requested scope, ensuring parent dirs & file exist if needed.
    pub fn ensure_scope_file(&self, scope: SettingsScope) -> PathBuf {
        let (path, map) = match scope {
            SettingsScope::User => (&self.user_path, &self.user_map),
            SettingsScope::Workspace => (&self.workspace_path, &self.workspace_map),
        };
        if !path.is_file() {
            let _ = write_json_object(path, map);
        }
        path.clone()
    }

    /// Returns the effective merged value (`Workspace` overrides `User`).
    pub fn get_effective(&self, key: &str) -> Option<&Value> {
        self.workspace_map
            .get(key)
            .or_else(|| self.user_map.get(key))
    }

    /// Returns the raw JSON map for a specific scope.
    pub fn map_for_scope(&self, scope: SettingsScope) -> &Map<String, Value> {
        match scope {
            SettingsScope::User => &self.user_map,
            SettingsScope::Workspace => &self.workspace_map,
        }
    }

    /// Returns formatted `settings.json` text for the selected scope.
    pub fn format_scope_json(&self, scope: SettingsScope) -> String {
        serde_json::to_string_pretty(&Value::Object(self.map_for_scope(scope).clone()))
            .unwrap_or_else(|_| "{}".into())
    }

    /// Replaces the entire JSON map for `scope` from edited JSONC text, saves to disk, and syncs workbench.
    pub fn apply_scope_json(
        &mut self,
        scope: SettingsScope,
        raw_jsonc: &str,
        workbench: &OxideWorkbench,
    ) -> Result<(), String> {
        let parsed = parse_jsonc_object(raw_jsonc)?;
        match scope {
            SettingsScope::User => self.user_map = parsed,
            SettingsScope::Workspace => self.workspace_map = parsed,
        }
        self.revision = self.revision.wrapping_add(1);
        self.save_scope(scope)?;
        self.sync_to_workbench(workbench);
        Ok(())
    }

    /// Sets a single setting key in `scope`, writes `settings.json` to disk, and updates `workbench.config`.
    pub fn set_key(
        &mut self,
        scope: SettingsScope,
        key: impl Into<String>,
        value: Value,
        workbench: &OxideWorkbench,
    ) {
        let key_str = key.into();
        match scope {
            SettingsScope::User => {
                self.user_map.insert(key_str.clone(), value.clone());
                workbench.config.set(ConfigScope::User, key_str, value);
            }
            SettingsScope::Workspace => {
                self.workspace_map.insert(key_str.clone(), value.clone());
                workbench.config.set(ConfigScope::Workspace, key_str, value);
            }
        }
        self.revision = self.revision.wrapping_add(1);
        let _ = self.save_scope(scope);
    }

    /// Removes a key from `scope` (resetting to default or parent scope) and persists.
    pub fn remove_key(&mut self, scope: SettingsScope, key: &str, workbench: &OxideWorkbench) {
        match scope {
            SettingsScope::User => {
                self.user_map.remove(key);
            }
            SettingsScope::Workspace => {
                self.workspace_map.remove(key);
            }
        }
        self.revision = self.revision.wrapping_add(1);
        let _ = self.save_scope(scope);
        self.sync_to_workbench(workbench);
    }

    /// Persists the requested scope's map cleanly to its dedicated `settings.json` file.
    pub fn save_scope(&self, scope: SettingsScope) -> Result<(), String> {
        match scope {
            SettingsScope::User => write_json_object(&self.user_path, &self.user_map),
            SettingsScope::Workspace => {
                write_json_object(&self.workspace_path, &self.workspace_map)
            }
        }
    }

    /// Pushes all extension schema defaults + User + Workspace settings into `OxideWorkbench::config`
    /// so every JS/LSP extension calling `vscode.workspace.getConfiguration()` reads live values.
    pub fn sync_to_workbench(&self, workbench: &OxideWorkbench) {
        for ext in workbench.ext_host.list_extensions() {
            for schema in extract_extension_settings(&ext) {
                workbench
                    .config
                    .set(ConfigScope::Default, schema.key, schema.default_value);
            }
        }
        for (k, v) in &self.user_map {
            workbench
                .config
                .set(ConfigScope::User, k.clone(), v.clone());
        }
        for (k, v) in &self.workspace_map {
            workbench
                .config
                .set(ConfigScope::Workspace, k.clone(), v.clone());
        }
    }

    /// Hydrates [`EditorPreferences`] from the effective merged settings (`Workspace > User`).
    pub fn hydrate_preferences(&self, prefs: &mut EditorPreferences) {
        if let Some(fs) = self
            .get_effective("editor.fontSize")
            .and_then(|v| v.as_f64())
        {
            prefs.font_size = (fs as f32).clamp(10.0, 26.0);
        }
        if let Some(ff) = self
            .get_effective("editor.fontFamily")
            .and_then(|v| v.as_str())
        {
            prefs.font_family = ff.to_string();
        }
        if let Some(ts) = self
            .get_effective("editor.tabSize")
            .and_then(|v| v.as_u64())
        {
            prefs.tab_size = (ts as u8).clamp(2, 8);
        }
        if let Some(is) = self
            .get_effective("editor.insertSpaces")
            .and_then(|v| v.as_bool())
        {
            prefs.insert_spaces = is;
        }
        if let Some(mm) = self
            .get_effective("editor.minimap.enabled")
            .and_then(|v| v.as_bool())
        {
            prefs.minimap_enabled = mm;
        }
        if let Some(ww) = self.get_effective("editor.wordWrap") {
            prefs.word_wrap = ww.as_bool().unwrap_or_else(|| ww.as_str() == Some("on"));
        }
        if let Some(ln) = self.get_effective("editor.lineNumbers") {
            prefs.line_numbers = ln.as_bool().unwrap_or_else(|| ln.as_str() != Some("off"));
        }
        if let Some(fos) = self
            .get_effective("editor.formatOnSave")
            .and_then(|v| v.as_bool())
        {
            prefs.format_on_save = fos;
        }
        if let Some(bpc) = self
            .get_effective("editor.bracketPairColorization.enabled")
            .and_then(|v| v.as_bool())
        {
            prefs.bracket_pair_colorization = bpc;
        }
        if let Some(rw) = self
            .get_effective("editor.renderWhitespace")
            .and_then(|v| v.as_str())
        {
            prefs.render_whitespace = rw.to_string();
        }
        if let Some(gg) = self.get_effective("scm.diffDecorations") {
            prefs.git_gutter = gg.as_bool().unwrap_or_else(|| gg.as_str() != Some("none"));
        }
        if let Some(bc) = self
            .get_effective("breadcrumbs.enabled")
            .and_then(|v| v.as_bool())
        {
            prefs.breadcrumbs_enabled = bc;
        }
        if let Some(asv) = self.get_effective("files.autoSave") {
            prefs.auto_save = asv.as_bool().unwrap_or_else(|| asv.as_str() != Some("off"));
        }
        if let Some(eol) = self.get_effective("files.eol").and_then(|v| v.as_str()) {
            prefs.eol = eol.to_string();
        }
        if let Some(enc) = self
            .get_effective("files.encoding")
            .and_then(|v| v.as_str())
        {
            prefs.encoding = enc.to_string();
        }
        if let Some(tw) = self
            .get_effective("files.trimTrailingWhitespace")
            .and_then(|v| v.as_bool())
        {
            prefs.trim_trailing_whitespace = tw;
        }
        if let Some(nl) = self
            .get_effective("files.insertFinalNewline")
            .and_then(|v| v.as_bool())
        {
            prefs.insert_final_newline = nl;
        }
        if let Some(sbv) = self
            .get_effective("workbench.statusBar.visible")
            .and_then(|v| v.as_bool())
        {
            prefs.status_bar_visible = sbv;
        }
        if let Some(den) = self
            .get_effective("workbench.layoutDensity")
            .and_then(|v| v.as_str())
        {
            prefs.compact_density = den.eq_ignore_ascii_case("compact");
        }
        if let Some(it) = self
            .get_effective("workbench.iconTheme")
            .and_then(|v| v.as_str())
        {
            prefs.icon_theme = it.to_string();
        }
        if let Some(tfs) = self
            .get_effective("terminal.integrated.fontSize")
            .and_then(|v| v.as_f64())
        {
            prefs.terminal_font_size = (tfs as f32).clamp(9.0, 22.0);
        }
        if let Some(au) = self
            .get_effective("extensions.autoUpdate")
            .and_then(|v| v.as_bool())
        {
            prefs.auto_update_extensions = au;
        }
        if let Some(gs) = self
            .get_effective("extensions.gallery.source")
            .and_then(|v| v.as_str())
        {
            prefs.gallery_source = gs.to_string();
        }
        if let Some(gl) = self
            .get_effective("oxideGit.currentLineBlame.enabled")
            .or_else(|| self.get_effective("gitlens.currentLine.enabled"))
            .and_then(|v| v.as_bool())
        {
            prefs.gitlens_current_line_blame = gl;
        }
        if let Some(gh) = self
            .get_effective("oxideGit.blameHeatmap.enabled")
            .or_else(|| self.get_effective("gitlens.heatmap.enabled"))
            .and_then(|v| v.as_bool())
        {
            prefs.gitlens_heatmap_gutter = gh;
        }
    }

    /// Writes all fields of [`EditorPreferences`] into the active scope's `settings.json` and syncs.
    pub fn persist_preferences(
        &mut self,
        scope: SettingsScope,
        prefs: &EditorPreferences,
        active_theme_id: &str,
        workbench: &OxideWorkbench,
    ) {
        let map = match scope {
            SettingsScope::User => &mut self.user_map,
            SettingsScope::Workspace => &mut self.workspace_map,
        };
        map.insert(
            "workbench.colorTheme".into(),
            Value::String(active_theme_id.to_string()),
        );
        map.insert(
            "workbench.iconTheme".into(),
            Value::String(prefs.icon_theme.clone()),
        );
        map.insert(
            "workbench.layoutDensity".into(),
            Value::String(if prefs.compact_density {
                "compact".into()
            } else {
                "default".into()
            }),
        );
        map.insert(
            "workbench.statusBar.visible".into(),
            Value::Bool(prefs.status_bar_visible),
        );
        map.insert("editor.fontSize".into(), serde_json::json!(prefs.font_size));
        map.insert(
            "editor.fontFamily".into(),
            Value::String(prefs.font_family.clone()),
        );
        map.insert("editor.tabSize".into(), serde_json::json!(prefs.tab_size));
        map.insert(
            "editor.insertSpaces".into(),
            Value::Bool(prefs.insert_spaces),
        );
        map.insert(
            "editor.minimap.enabled".into(),
            Value::Bool(prefs.minimap_enabled),
        );
        map.insert(
            "editor.wordWrap".into(),
            Value::String(if prefs.word_wrap { "on" } else { "off" }.into()),
        );
        map.insert(
            "editor.lineNumbers".into(),
            Value::String(if prefs.line_numbers { "on" } else { "off" }.into()),
        );
        map.insert(
            "editor.formatOnSave".into(),
            Value::Bool(prefs.format_on_save),
        );
        map.insert(
            "editor.bracketPairColorization.enabled".into(),
            Value::Bool(prefs.bracket_pair_colorization),
        );
        map.insert(
            "editor.renderWhitespace".into(),
            Value::String(prefs.render_whitespace.clone()),
        );
        map.insert(
            "scm.diffDecorations".into(),
            Value::String(if prefs.git_gutter { "all" } else { "none" }.into()),
        );
        map.insert(
            "breadcrumbs.enabled".into(),
            Value::Bool(prefs.breadcrumbs_enabled),
        );
        map.insert(
            "files.autoSave".into(),
            Value::String(if prefs.auto_save { "afterDelay" } else { "off" }.into()),
        );
        map.insert("files.eol".into(), Value::String(prefs.eol.clone()));
        map.insert(
            "files.encoding".into(),
            Value::String(prefs.encoding.clone()),
        );
        map.insert(
            "files.trimTrailingWhitespace".into(),
            Value::Bool(prefs.trim_trailing_whitespace),
        );
        map.insert(
            "files.insertFinalNewline".into(),
            Value::Bool(prefs.insert_final_newline),
        );
        map.insert(
            "terminal.integrated.fontSize".into(),
            serde_json::json!(prefs.terminal_font_size),
        );
        map.insert(
            "extensions.autoUpdate".into(),
            Value::Bool(prefs.auto_update_extensions),
        );
        map.insert(
            "extensions.gallery.source".into(),
            Value::String(prefs.gallery_source.clone()),
        );
        map.insert(
            "oxideGit.currentLineBlame.enabled".into(),
            Value::Bool(prefs.gitlens_current_line_blame),
        );
        map.insert(
            "oxideGit.blameHeatmap.enabled".into(),
            Value::Bool(prefs.gitlens_heatmap_gutter),
        );

        self.revision = self.revision.wrapping_add(1);
        let _ = self.save_scope(scope);
        self.sync_to_workbench(workbench);
    }

    /// Returns the saved `workbench.colorTheme` if present in Workspace or User `settings.json`.
    pub fn configured_color_theme(&self) -> Option<String> {
        self.get_effective("workbench.colorTheme")
            .and_then(|v| v.as_str())
            .map(ToString::to_string)
    }

    /// Resolves `workbench.colorCustomizations` across User + Workspace (including `[Theme Label]` blocks!).
    pub fn color_customizations_for_theme(&self, theme_label: &str) -> HashMap<String, String> {
        let mut out = HashMap::new();
        let scoped_key = format!("[{theme_label}]");
        for layer in [&self.user_map, &self.workspace_map] {
            if let Some(obj) = layer
                .get("workbench.colorCustomizations")
                .and_then(|v| v.as_object())
            {
                for (k, v) in obj {
                    if !k.starts_with('[') {
                        if let Some(hex) = v.as_str() {
                            out.insert(k.clone(), hex.to_string());
                        }
                    }
                }
                if let Some(scoped) = obj.get(&scoped_key).and_then(|v| v.as_object()) {
                    for (k, v) in scoped {
                        if let Some(hex) = v.as_str() {
                            out.insert(k.clone(), hex.to_string());
                        }
                    }
                }
            }
        }
        out
    }

    /// Checks whether an extension is disabled in either User or Workspace `settings.json`.
    pub fn is_extension_disabled(&self, ext_id: &str) -> bool {
        let lower = ext_id.to_ascii_lowercase();
        for layer in [&self.user_map, &self.workspace_map] {
            if let Some(arr) = layer.get("extensions.disabled").and_then(|v| v.as_array()) {
                if arr
                    .iter()
                    .any(|x| x.as_str().is_some_and(|s| s.eq_ignore_ascii_case(&lower)))
                {
                    return true;
                }
            }
        }
        false
    }

    /// Enables or disables an extension in the requested scope (`User` or `Workspace`) and persists.
    pub fn set_extension_disabled(
        &mut self,
        ext_id: &str,
        scope: SettingsScope,
        disabled: bool,
        workbench: &OxideWorkbench,
    ) {
        let map = match scope {
            SettingsScope::User => &mut self.user_map,
            SettingsScope::Workspace => &mut self.workspace_map,
        };
        let mut list: Vec<String> = map
            .get("extensions.disabled")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(ToString::to_string))
                    .collect()
            })
            .unwrap_or_default();
        if disabled {
            if !list.iter().any(|id| id.eq_ignore_ascii_case(ext_id)) {
                list.push(ext_id.to_string());
            }
        } else {
            list.retain(|id| !id.eq_ignore_ascii_case(ext_id));
        }
        map.insert(
            "extensions.disabled".into(),
            Value::Array(list.into_iter().map(Value::String).collect()),
        );
        let _ = self.save_scope(scope);
        self.sync_to_workbench(workbench);
    }

    /// Appends an extension ID to `<workspace>/.vscode/extensions.json` (`recommendations` array).
    pub fn add_workspace_recommendation(
        workspace_root: &Path,
        ext_id: &str,
    ) -> Result<PathBuf, String> {
        let path = workspace_root.join(".vscode").join("extensions.json");
        let mut obj = if path.is_file() {
            read_jsonc_object(&path).unwrap_or_default()
        } else {
            Map::new()
        };
        let mut recs: Vec<String> = obj
            .get("recommendations")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(ToString::to_string))
                    .collect()
            })
            .unwrap_or_default();
        if !recs.iter().any(|r| r.eq_ignore_ascii_case(ext_id)) {
            recs.push(ext_id.to_string());
        }
        obj.insert(
            "recommendations".into(),
            Value::Array(recs.into_iter().map(Value::String).collect()),
        );
        write_json_object(&path, &obj)?;
        Ok(path)
    }
}

/// Extracts typed UI setting schemas from an extension's `package.json` `contributes.configuration`.
pub fn extract_extension_settings(ext: &LoadedExtension) -> Vec<ExtensionSettingSchema> {
    let mut out = Vec::new();
    let Some(cfg) = &ext.contributes.raw_configuration else {
        return out;
    };

    let sections: Vec<&Value> = match cfg {
        Value::Array(arr) => arr.iter().collect(),
        Value::Object(_) => vec![cfg],
        _ => Vec::new(),
    };

    for section in sections {
        let Some(props) = section.get("properties").and_then(|p| p.as_object()) else {
            continue;
        };
        for (key, prop) in props {
            let Some(pobj) = prop.as_object() else {
                continue;
            };
            let description = pobj
                .get("markdownDescription")
                .or_else(|| pobj.get("description"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let default_value = pobj.get("default").cloned().unwrap_or(Value::Null);
            let kind = if let Some(enums) = pobj.get("enum").and_then(|e| e.as_array()) {
                let opts: Vec<String> = enums
                    .iter()
                    .filter_map(|v| {
                        v.as_str()
                            .map(ToString::to_string)
                            .or_else(|| Some(v.to_string()))
                    })
                    .collect();
                if opts.is_empty() {
                    ExtensionSettingKind::Text
                } else {
                    ExtensionSettingKind::Enum(opts)
                }
            } else {
                let ty = pobj.get("type").and_then(|v| v.as_str()).unwrap_or("");
                match ty {
                    "boolean" => ExtensionSettingKind::Boolean,
                    "number" | "integer" => ExtensionSettingKind::Number,
                    _ if default_value.is_boolean() => ExtensionSettingKind::Boolean,
                    _ if default_value.is_number() => ExtensionSettingKind::Number,
                    _ => ExtensionSettingKind::Text,
                }
            };
            out.push(ExtensionSettingSchema {
                extension_id: ext.manifest.extension_id.clone(),
                extension_name: ext.manifest.display_name.clone(),
                key: key.clone(),
                description,
                kind,
                default_value,
            });
        }
    }

    out.sort_by(|a, b| a.key.cmp(&b.key));
    out
}

fn default_user_settings_map() -> Map<String, Value> {
    let mut m = Map::new();
    m.insert(
        "workbench.colorTheme".into(),
        Value::String("oxide.dark-modern".into()),
    );
    m.insert(
        "workbench.iconTheme".into(),
        Value::String("vs-seti".into()),
    );
    m.insert("editor.fontSize".into(), serde_json::json!(14.0));
    m.insert("editor.tabSize".into(), serde_json::json!(4));
    m.insert("editor.insertSpaces".into(), Value::Bool(true));
    m.insert("editor.minimap.enabled".into(), Value::Bool(true));
    m.insert("editor.wordWrap".into(), Value::String("off".into()));
    m.insert("editor.lineNumbers".into(), Value::String("on".into()));
    m.insert("files.autoSave".into(), Value::String("off".into()));
    m.insert(
        "terminal.integrated.fontSize".into(),
        serde_json::json!(12.5),
    );
    m.insert("extensions.autoUpdate".into(), Value::Bool(true));
    m.insert(
        "extensions.gallery.source".into(),
        Value::String("all".into()),
    );
    m
}

fn read_jsonc_object(path: &Path) -> Result<Map<String, Value>, String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| format!("Failed reading {}: {e}", path.display()))?;
    parse_jsonc_object(&raw)
}

fn write_json_object(path: &Path, map: &Map<String, Value>) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed creating {}: {e}", parent.display()))?;
    }
    let pretty = serde_json::to_string_pretty(&Value::Object(map.clone()))
        .map_err(|e| format!("Failed serializing settings.json: {e}"))?;
    std::fs::write(path, format!("{pretty}\n"))
        .map_err(|e| format!("Failed writing {}: {e}", path.display()))
}

/// Parses standard VS Code JSONC (`//` comments, `/* */` block comments, trailing commas) into a JSON object.
pub fn parse_jsonc_object(raw: &str) -> Result<Map<String, Value>, String> {
    let cleaned = strip_jsonc_comments_and_trailing_commas(raw);
    let val: Value =
        serde_json::from_str(&cleaned).map_err(|e| format!("Invalid settings.json: {e}"))?;
    val.as_object()
        .cloned()
        .ok_or_else(|| "settings.json root must be a JSON object".to_string())
}

pub(crate) fn strip_jsonc_comments_and_trailing_commas(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut no_comments = String::with_capacity(input.len());
    let mut i = 0;
    let mut in_str = false;
    let mut escape = false;

    while i < bytes.len() {
        let ch = bytes[i] as char;
        if in_str {
            no_comments.push(ch);
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if ch == '"' {
            in_str = true;
            no_comments.push(ch);
            i += 1;
            continue;
        }
        if ch == '/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if ch == '/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        no_comments.push(ch);
        i += 1;
    }

    // Strip trailing commas before `}` or `]` outside strings
    let nb = no_comments.as_bytes();
    let mut out = String::with_capacity(no_comments.len());
    let mut j = 0;
    in_str = false;
    escape = false;
    while j < nb.len() {
        let ch = nb[j] as char;
        if in_str {
            out.push(ch);
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_str = false;
            }
            j += 1;
            continue;
        }
        if ch == '"' {
            in_str = true;
            out.push(ch);
            j += 1;
            continue;
        }
        if ch == ',' {
            let mut k = j + 1;
            while k < nb.len() && (nb[k] as char).is_ascii_whitespace() {
                k += 1;
            }
            if k < nb.len() && (nb[k] == b'}' || nb[k] == b']') {
                j += 1;
                continue;
            }
        }
        out.push(ch);
        j += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxide_platform::WorkspaceTrustState;

    #[test]
    fn settings_store_persists_user_and_workspace_jsonc_and_color_customizations() {
        let dir = tempfile::tempdir().expect("tempdir");
        let user_path = dir.path().join("User").join("settings.json");
        let ws_path = dir.path().join(".vscode").join("settings.json");
        std::fs::create_dir_all(ws_path.parent().expect("parent")).expect("mkdir");
        std::fs::write(
            &ws_path,
            r##"{
                // Workspace override with JSONC comment & trailing comma!
                "editor.tabSize": 2,
                "workbench.colorCustomizations": {
                    "editor.background": "#101010",
                    "[Dark Modern]": {
                        "sideBar.background": "#050505"
                    },
                },
                "prettier.semi": false,
            }"##,
        )
        .expect("write ws settings");

        let mut store = SettingsStore::load_from_paths(user_path.clone(), ws_path);
        assert!(
            user_path.is_file(),
            "User settings.json must bootstrap on disk"
        );
        assert_eq!(
            store.get_effective("editor.tabSize"),
            Some(&serde_json::json!(2))
        );
        assert_eq!(
            store.get_effective("prettier.semi"),
            Some(&Value::Bool(false))
        );

        let custom = store.color_customizations_for_theme("Dark Modern");
        assert_eq!(
            custom.get("editor.background").map(String::as_str),
            Some("#101010")
        );
        assert_eq!(
            custom.get("sideBar.background").map(String::as_str),
            Some("#050505")
        );

        let wb = OxideWorkbench::new(WorkspaceTrustState::Trusted);
        store.sync_to_workbench(&wb);
        assert_eq!(wb.config.get("prettier.semi"), Some(Value::Bool(false)));

        store.set_extension_disabled(
            "esbenp.prettier-vscode",
            SettingsScope::Workspace,
            true,
            &wb,
        );
        assert!(store.is_extension_disabled("esbenp.prettier-vscode"));
        store.set_extension_disabled(
            "esbenp.prettier-vscode",
            SettingsScope::Workspace,
            false,
            &wb,
        );
        assert!(!store.is_extension_disabled("esbenp.prettier-vscode"));
    }
}
