//! Ahead-of-Time (AOT) Tier 0 Declarative Asset Compiler (T025 / ADR-0006).
//!
//! Compiles VS Code Color Themes (with `include` inheritance + JSONC support), File Icon Themes,
//! TextMate `.tmLanguage.json` grammars, Snippets, and Language Configurations into flat,
//! zero-JS native `.rvx` asset tables mounted directly by `oxide-workbench` and `oxide-editor`.

use crate::manifest::VsCodePackageJson;
use crate::ConverterError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

const MAX_THEME_INCLUDE_DEPTH: usize = 8;

/// Flattened, inheritance-resolved VS Code Color Theme ready for zero-JS GPU rendering.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledColorTheme {
    pub id: String,
    pub label: String,
    pub ui_theme: String,
    pub colors: HashMap<String, String>,
    pub token_colors: Vec<Value>,
    pub semantic_highlighting: bool,
    pub semantic_token_colors: HashMap<String, Value>,
}

/// Flattened VS Code File / Product Icon Theme index.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledIconTheme {
    pub id: String,
    pub label: String,
    pub file: Option<String>,
    pub folder: Option<String>,
    pub folder_expanded: Option<String>,
    pub file_extensions: HashMap<String, String>,
    pub file_names: HashMap<String, String>,
    pub folder_names: HashMap<String, String>,
    pub language_ids: HashMap<String, String>,
}

/// Single parsed VS Code snippet template.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledSnippetEntry {
    pub language: String,
    pub name: String,
    pub prefixes: Vec<String>,
    pub body: Vec<String>,
    pub description: Option<String>,
}

/// Normalized TextMate grammar asset bundled in `.rvx`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledGrammarAsset {
    pub language: Option<String>,
    pub scope_name: String,
    pub source_format: String,
    pub grammar_json: Option<Value>,
}

/// Normalized `language-configuration.json` asset attached to a contributed language ID.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledLanguageConfigAsset {
    pub language_id: String,
    pub config_json: Value,
}

/// Complete AOT-compiled Tier 0 asset bundle emitted to `assets/tier0.compiled.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledTier0Assets {
    pub color_themes: Vec<CompiledColorTheme>,
    pub icon_themes: Vec<CompiledIconTheme>,
    pub snippets: Vec<CompiledSnippetEntry>,
    pub grammars: Vec<CompiledGrammarAsset>,
    pub language_configs: Vec<CompiledLanguageConfigAsset>,
    pub warnings: Vec<String>,
}

/// Compiles all declarative Tier 0 assets referenced by `pkg` inside `ext_root`.
pub fn compile_tier0_assets(
    ext_root: &Path,
    pkg: &VsCodePackageJson,
) -> Result<CompiledTier0Assets, ConverterError> {
    let mut bundle = CompiledTier0Assets::default();

    // 1. Compile Color Themes (resolving `include` inheritance chains + JSONC comments).
    for theme_decl in &pkg.contributes.themes {
        let rel = theme_decl.path.trim_start_matches("./");
        let theme_path = ext_root.join(rel);
        let id = theme_decl
            .id
            .clone()
            .unwrap_or_else(|| format!("{}:{}", pkg.canonical_id(), theme_decl.label));

        let mut visited = HashSet::new();
        match load_theme_recursive(&theme_path, 0, &mut visited) {
            Ok(mut compiled) => {
                compiled.id = id;
                compiled.label = theme_decl.label.clone();
                compiled.ui_theme = theme_decl.ui_theme.clone();
                bundle.color_themes.push(compiled);
            }
            Err(msg) => {
                bundle
                    .warnings
                    .push(format!("Theme '{}' ({}): {msg}", theme_decl.label, rel));
            }
        }
    }

    // 2. Compile File Icon Themes.
    for icon_decl in &pkg.contributes.icon_themes {
        let rel = icon_decl.path.trim_start_matches("./");
        let icon_path = ext_root.join(rel);
        match read_jsonc_value(&icon_path) {
            Ok(val) => {
                let compiled = CompiledIconTheme {
                    id: icon_decl.id.clone(),
                    label: icon_decl.label.clone(),
                    file: val.get("file").and_then(Value::as_str).map(str::to_string),
                    folder: val
                        .get("folder")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    folder_expanded: val
                        .get("folderExpanded")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    file_extensions: extract_string_map(val.get("fileExtensions")),
                    file_names: extract_string_map(val.get("fileNames")),
                    folder_names: extract_string_map(val.get("folderNames")),
                    language_ids: extract_string_map(val.get("languageIds")),
                };
                bundle.icon_themes.push(compiled);
            }
            Err(msg) => {
                bundle
                    .warnings
                    .push(format!("Icon theme '{}' ({}): {msg}", icon_decl.label, rel));
            }
        }
    }

    // 3. Compile Snippets.
    for snip_decl in &pkg.contributes.snippets {
        let rel = snip_decl.path.trim_start_matches("./");
        let snip_path = ext_root.join(rel);
        match read_jsonc_value(&snip_path) {
            Ok(Value::Object(entries)) => {
                for (name, spec) in entries {
                    let prefixes = match spec.get("prefix") {
                        Some(Value::String(s)) => vec![s.clone()],
                        Some(Value::Array(arr)) => arr
                            .iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect(),
                        _ => Vec::new(),
                    };
                    let body = match spec.get("body") {
                        Some(Value::String(s)) => s.lines().map(str::to_string).collect(),
                        Some(Value::Array(arr)) => arr
                            .iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect(),
                        _ => Vec::new(),
                    };
                    let description = spec
                        .get("description")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    if !prefixes.is_empty() && !body.is_empty() {
                        bundle.snippets.push(CompiledSnippetEntry {
                            language: snip_decl.language.clone(),
                            name,
                            prefixes,
                            body,
                            description,
                        });
                    }
                }
            }
            Ok(_) => bundle
                .warnings
                .push(format!("Snippet file '{rel}' root is not a JSON object")),
            Err(msg) => bundle.warnings.push(format!("Snippet file '{rel}': {msg}")),
        }
    }

    // 4. Compile TextMate Grammars (`.tmLanguage.json` JSONC natively; flag XML plist cleanly).
    for gram_decl in &pkg.contributes.grammars {
        let rel = gram_decl.path.trim_start_matches("./");
        let gram_path = ext_root.join(rel);
        let lower = rel.to_ascii_lowercase();
        if lower.ends_with(".json") {
            match read_jsonc_value(&gram_path) {
                Ok(val) => bundle.grammars.push(CompiledGrammarAsset {
                    language: gram_decl.language.clone(),
                    scope_name: gram_decl.scope_name.clone(),
                    source_format: "tmLanguage.json".into(),
                    grammar_json: Some(val),
                }),
                Err(msg) => bundle
                    .warnings
                    .push(format!("Grammar '{}' ({rel}): {msg}", gram_decl.scope_name)),
            }
        } else {
            bundle.grammars.push(CompiledGrammarAsset {
                language: gram_decl.language.clone(),
                scope_name: gram_decl.scope_name.clone(),
                source_format: "plist-xml".into(),
                grammar_json: None,
            });
            bundle.warnings.push(format!(
                "Grammar '{}' ({rel}) uses legacy XML plist format; preserved in payload for plist adapter.",
                gram_decl.scope_name
            ));
        }
    }

    // 5. Compile Language Configurations (`language-configuration.json`).
    for lang_decl in &pkg.contributes.languages {
        if let Some(cfg_rel) = &lang_decl.configuration {
            let rel = cfg_rel.trim_start_matches("./");
            let cfg_path = ext_root.join(rel);
            match read_jsonc_value(&cfg_path) {
                Ok(val) => bundle.language_configs.push(CompiledLanguageConfigAsset {
                    language_id: lang_decl.id.clone(),
                    config_json: val,
                }),
                Err(msg) => bundle
                    .warnings
                    .push(format!("Language config '{}' ({rel}): {msg}", lang_decl.id)),
            }
        }
    }

    Ok(bundle)
}

fn load_theme_recursive(
    path: &Path,
    depth: usize,
    visited: &mut HashSet<PathBuf>,
) -> Result<CompiledColorTheme, String> {
    if depth > MAX_THEME_INCLUDE_DEPTH {
        return Err("theme include depth exceeded".into());
    }
    let canonical = path.to_path_buf();
    if !visited.insert(canonical) {
        return Err("cyclic theme include detected".into());
    }

    let raw = read_jsonc_value(path)?;
    let mut merged = CompiledColorTheme::default();

    // Resolve parent `"include": "./base_theme.json"` first so child overrides win.
    if let Some(include_rel) = raw.get("include").and_then(Value::as_str) {
        if let Some(parent_dir) = path.parent() {
            let inc_path = parent_dir.join(include_rel.trim_start_matches("./"));
            if inc_path.is_file() {
                let parent_theme = load_theme_recursive(&inc_path, depth + 1, visited)?;
                merged.colors.extend(parent_theme.colors);
                merged.token_colors.extend(parent_theme.token_colors);
                merged.semantic_highlighting |= parent_theme.semantic_highlighting;
                merged
                    .semantic_token_colors
                    .extend(parent_theme.semantic_token_colors);
            }
        }
    }

    if let Some(colors_obj) = raw.get("colors").and_then(Value::as_object) {
        for (k, v) in colors_obj {
            if let Some(s) = v.as_str() {
                merged.colors.insert(k.clone(), s.to_string());
            }
        }
    }
    if let Some(tokens_arr) = raw.get("tokenColors").and_then(Value::as_array) {
        merged.token_colors.extend(tokens_arr.iter().cloned());
    }
    if let Some(sem_bool) = raw.get("semanticHighlighting").and_then(Value::as_bool) {
        merged.semantic_highlighting = sem_bool;
    }
    if let Some(sem_obj) = raw.get("semanticTokenColors").and_then(Value::as_object) {
        for (k, v) in sem_obj {
            merged.semantic_token_colors.insert(k.clone(), v.clone());
        }
    }

    Ok(merged)
}

fn read_jsonc_value(path: &Path) -> Result<Value, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    let clean = strip_jsonc_comments_and_commas(&text);
    serde_json::from_str(&clean).map_err(|e| format!("JSONC parse error: {e}"))
}

fn extract_string_map(val: Option<&Value>) -> HashMap<String, String> {
    val.and_then(Value::as_object)
        .map(|obj| {
            obj.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

/// Pure JSONC preprocessor stripping `//` comments, `/* ... */` block comments,
/// and trailing commas outside string literals.
pub fn strip_jsonc_comments_and_commas(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut step1 = String::with_capacity(input.len());
    let mut i = 0usize;
    let mut in_str = false;

    while i < chars.len() {
        let ch = chars[i];
        if in_str {
            step1.push(ch);
            if ch == '\\' && i + 1 < chars.len() {
                i += 1;
                step1.push(chars[i]);
            } else if ch == '"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if ch == '"' {
            in_str = true;
            step1.push(ch);
            i += 1;
            continue;
        }
        if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            i += 2;
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                if chars[i] == '\n' {
                    step1.push('\n');
                }
                i += 1;
            }
            i = (i + 2).min(chars.len());
            continue;
        }
        step1.push(ch);
        i += 1;
    }

    let c2: Vec<char> = step1.chars().collect();
    let mut out = String::with_capacity(step1.len());
    let mut j = 0usize;
    in_str = false;
    while j < c2.len() {
        let ch = c2[j];
        if in_str {
            out.push(ch);
            if ch == '\\' && j + 1 < c2.len() {
                j += 1;
                out.push(c2[j]);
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
            let mut look = j + 1;
            while look < c2.len() && c2[look].is_whitespace() {
                look += 1;
            }
            if look < c2.len() && (c2[look] == '}' || c2[look] == ']') {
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

    #[test]
    fn compiles_theme_with_include_inheritance_and_jsonc() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let themes_dir = tmp.path().join("themes");
        fs::create_dir_all(&themes_dir).expect("mkdir");

        fs::write(
            themes_dir.join("base.json"),
            r##"{
                // Base theme colors
                "colors": {
                    "editor.background": "#111111",
                    "editor.foreground": "#EEEEEE",
                },
                "tokenColors": [
                    { "scope": "comment", "settings": { "foreground": "#6272A4" } }
                ],
            }"##,
        )
        .expect("write base");

        fs::write(
            themes_dir.join("child.json"),
            r##"{
                "include": "./base.json",
                "colors": {
                    "editor.background": "#282A36",
                },
                "semanticHighlighting": true,
            }"##,
        )
        .expect("write child");

        let pkg: VsCodePackageJson = serde_json::from_str(
            r#"{
                "name": "dracula-test",
                "publisher": "themes",
                "version": "1.0.0",
                "contributes": {
                    "themes": [{
                        "id": "themes.dracula-child",
                        "label": "Dracula Child",
                        "uiTheme": "vs-dark",
                        "path": "./themes/child.json"
                    }]
                }
            }"#,
        )
        .expect("pkg");

        let compiled = compile_tier0_assets(tmp.path(), &pkg).expect("compile");
        assert_eq!(compiled.color_themes.len(), 1);
        let t = &compiled.color_themes[0];
        assert_eq!(
            t.colors.get("editor.background").map(String::as_str),
            Some("#282A36")
        );
        assert_eq!(
            t.colors.get("editor.foreground").map(String::as_str),
            Some("#EEEEEE")
        );
        assert_eq!(t.token_colors.len(), 1);
        assert!(t.semantic_highlighting);
    }
}
