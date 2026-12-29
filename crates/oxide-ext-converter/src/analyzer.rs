//! Static JS/Manifest/Binary analyzer, Known-Native Rust Replacement Table,
//! 6-Tier Classifier & Capability Auditor (ADR-0006, ADR-0012).

use crate::manifest::VsCodePackageJson;
use crate::ConverterError;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

const MAX_SCAN_FILES: usize = 5_000;
const MAX_JS_SCAN_BYTES: u64 = 4 * 1024 * 1024;

/// Deterministic 6-tier execution classification assigned to every pulled VS Code extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ExecutionTier {
    /// Zero-JS declarative assets (themes, icons, grammars, snippets, keymaps, languages).
    Tier0Declarative,
    /// Thin LSP/DAP wrapper that can fast-path to native Rust server supervision (with JS fallback).
    Tier1ToolingWrapper,
    /// Pure JS / Web extension (`browser` entry or zero Node.js built-ins).
    Tier2WebJs,
    /// Full Node.js JS/TS extension running on `deno_core` + `deno_node` + Known-Native Rust swaps.
    Tier3NodeRuntime,
    /// Extension bundling unmapped C++/Rust `.node` binaries routed to the isolated Tier 4 N-API sidecar.
    Tier4NativeAddon,
    /// Extension rendering HTML/CSS/JS inside WebViews, Custom Editors, or Notebooks via `wry`.
    Tier5WebviewHybrid,
}

/// Static risk rating surfaced in the pre-activation Capability Audit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum RiskLevel {
    #[default]
    Low,
    Medium,
    Elevated,
    High,
}

/// Mapping from a well-known VS Code/npm native C++ addon to its pure-Rust OxideCode op shim.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownNativeReplacement {
    pub original_package: String,
    pub rust_shim: String,
    pub description: String,
}

/// Audited registry of popular native modules automatically replaced by native Rust implementations.
pub fn known_native_replacements() -> Vec<KnownNativeReplacement> {
    vec![
        KnownNativeReplacement {
            original_package: "@vscode/ripgrep".into(),
            rust_shim: "oxide:ripgrep".into(),
            description: "Native grep-searcher + ignore crate".into(),
        },
        KnownNativeReplacement {
            original_package: "vscode-ripgrep".into(),
            rust_shim: "oxide:ripgrep".into(),
            description: "Native grep-searcher + ignore crate".into(),
        },
        KnownNativeReplacement {
            original_package: "node-pty".into(),
            rust_shim: "oxide:pty".into(),
            description: "Isolated portable-pty ptyHost bridge".into(),
        },
        KnownNativeReplacement {
            original_package: "vscode-oniguruma".into(),
            rust_shim: "oxide:oniguruma".into(),
            description: "Native Rust Oniguruma regex engine".into(),
        },
        KnownNativeReplacement {
            original_package: "keytar".into(),
            rust_shim: "oxide:secrets".into(),
            description: "OS Keychain / DPAPI / libsecret via oxide-platform".into(),
        },
        KnownNativeReplacement {
            original_package: "@parcel/watcher".into(),
            rust_shim: "oxide:watcher".into(),
            description: "Isolated notify fileWatcher utility service".into(),
        },
        KnownNativeReplacement {
            original_package: "better-sqlite3".into(),
            rust_shim: "oxide:sqlite".into(),
            description: "Native Rust rusqlite op shim".into(),
        },
    ]
}

/// Security & runtime capability manifest extracted statically prior to execution.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityManifest {
    pub filesystem_access: bool,
    pub subprocess_spawn: bool,
    pub network_access: bool,
    pub secret_storage: bool,
    pub webviews: bool,
    pub uses_language_client: bool,
    pub proposed_apis: Vec<String>,
    pub node_builtins: Vec<String>,
    pub vscode_namespaces: Vec<String>,
    pub native_addons: Vec<String>,
    pub unmapped_native_addons: Vec<String>,
    pub native_replacements: Vec<KnownNativeReplacement>,
    pub wasm_modules: Vec<String>,
    pub risk_level: RiskLevel,
}

/// Full output of static analysis + 6-tier classification.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StaticScanResult {
    pub execution_tier: ExecutionTier,
    pub capabilities: CapabilityManifest,
    pub compatibility_score: u8,
    pub warnings: Vec<String>,
    pub scanned_files: usize,
}

const NODE_BUILTINS: &[&str] = &[
    "fs",
    "fs/promises",
    "path",
    "child_process",
    "net",
    "http",
    "https",
    "crypto",
    "os",
    "worker_threads",
    "vm",
    "tls",
    "dns",
    "stream",
    "zlib",
    "readline",
    "util",
];

const VSCODE_NAMESPACES: &[&str] = &[
    "vscode.commands",
    "vscode.window",
    "vscode.workspace",
    "vscode.languages",
    "vscode.debug",
    "vscode.tasks",
    "vscode.scm",
    "vscode.env",
    "vscode.extensions",
    "vscode.authentication",
    "vscode.comments",
    "vscode.notebooks",
    "vscode.tests",
    "vscode.lm",
    "vscode.chat",
    "vscode.l10n",
];

/// Performs non-executing static inspection of an unpacked extension directory.
pub fn analyze_unpacked_extension(
    ext_root: &Path,
    pkg: &VsCodePackageJson,
) -> Result<StaticScanResult, ConverterError> {
    let mut node_builtins = BTreeSet::new();
    let mut vscode_namespaces = BTreeSet::new();
    let mut native_addons = BTreeSet::new();
    let mut wasm_modules = BTreeSet::new();
    let mut uses_webview_api = false;
    let mut uses_language_client = false;
    let mut uses_secrets = false;
    let mut uses_dlopen = false;
    let mut warnings = Vec::new();
    let mut scanned_files = 0usize;

    let mut stack = vec![ext_root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if scanned_files >= MAX_SCAN_FILES {
                warnings.push(format!(
                    "Static scanner hit file cap ({MAX_SCAN_FILES}); remaining files audited conservatively."
                ));
                break;
            }
            let path = entry.path();
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                stack.push(path);
                continue;
            }
            scanned_files += 1;

            let rel = path
                .strip_prefix(ext_root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");

            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .unwrap_or_default();

            match ext.as_str() {
                "node" => {
                    native_addons.insert(rel);
                }
                "wasm" => {
                    wasm_modules.insert(rel);
                }
                "js" | "cjs" | "mjs" => {
                    if meta.len() > MAX_JS_SCAN_BYTES {
                        warnings.push(format!(
                            "Large JS bundle '{rel}' ({} bytes) exceeded inline scan cap; treated conservatively.",
                            meta.len()
                        ));
                        continue;
                    }
                    if let Ok(src) = fs::read_to_string(&path) {
                        scan_js_source(
                            &src,
                            &mut node_builtins,
                            &mut vscode_namespaces,
                            &mut uses_webview_api,
                            &mut uses_language_client,
                            &mut uses_secrets,
                            &mut uses_dlopen,
                        );
                    }
                }
                _ => {}
            }
        }
    }

    // Match discovered native addons & known packages against the Rust Replacement Table.
    let replacements_table = known_native_replacements();
    let mut matched_replacements = Vec::new();
    let mut unmapped_native_addons = Vec::new();

    for addon_path in &native_addons {
        let lower = addon_path.to_ascii_lowercase();
        if let Some(hit) = replacements_table.iter().find(|r| {
            let pkg_key = r
                .original_package
                .trim_start_matches('@')
                .to_ascii_lowercase();
            lower.contains(&pkg_key) || lower.contains(&r.original_package.to_ascii_lowercase())
        }) {
            if !matched_replacements
                .iter()
                .any(|m: &KnownNativeReplacement| m.original_package == hit.original_package)
            {
                matched_replacements.push(hit.clone());
            }
        } else {
            unmapped_native_addons.push(addon_path.clone());
        }
    }

    // Determine WebView usage from both package.json contributes and static API scan.
    let has_webview_contributes = !pkg.contributes.custom_editors.is_empty()
        || !pkg.contributes.notebook_renderer.is_empty()
        || pkg
            .contributes
            .views
            .values()
            .flatten()
            .any(|v| v.view_type.as_deref() == Some("webview"));
    let webviews = has_webview_contributes || uses_webview_api;

    let filesystem_access = node_builtins.contains("fs") || node_builtins.contains("fs/promises");
    let subprocess_spawn = node_builtins.contains("child_process");
    let network_access = node_builtins.contains("net")
        || node_builtins.contains("http")
        || node_builtins.contains("https")
        || node_builtins.contains("tls");

    let has_entrypoint = pkg.main.is_some() || pkg.browser.is_some();

    // Deterministic 6-Tier Classification (ADR-0006)
    let execution_tier = if !has_entrypoint {
        ExecutionTier::Tier0Declarative
    } else if webviews {
        ExecutionTier::Tier5WebviewHybrid
    } else if !unmapped_native_addons.is_empty() || uses_dlopen {
        ExecutionTier::Tier4NativeAddon
    } else if uses_language_client
        && pkg.contributes.views.is_empty()
        && pkg.contributes.custom_editors.is_empty()
        && !subprocess_spawn
    {
        ExecutionTier::Tier1ToolingWrapper
    } else if !node_builtins.is_empty() {
        ExecutionTier::Tier3NodeRuntime
    } else {
        ExecutionTier::Tier2WebJs
    };

    // Compute static risk level
    let risk_level = if !unmapped_native_addons.is_empty() || uses_dlopen {
        RiskLevel::High
    } else if subprocess_spawn || network_access || uses_secrets {
        RiskLevel::Elevated
    } else if filesystem_access || webviews || has_entrypoint {
        RiskLevel::Medium
    } else {
        RiskLevel::Low
    };

    // Compute transparent Compatibility Score (0..=100)
    let mut score: i32 = 100;
    if !pkg.enabled_api_proposals.is_empty() {
        score -= (pkg.enabled_api_proposals.len() as i32 * 8).min(24);
        warnings.push(format!(
            "Uses {} proposed VS Code API(s): {:?}",
            pkg.enabled_api_proposals.len(),
            pkg.enabled_api_proposals
        ));
    }
    if !unmapped_native_addons.is_empty() {
        score -= 12;
        warnings.push(format!(
            "Contains {} unmapped .node native addon(s); requires Tier 4 N-API sidecar worker.",
            unmapped_native_addons.len()
        ));
    }
    if webviews {
        score -= 5;
        warnings.push("Requires Tier 5 OS-native wry WebView host for HTML/CSS panels.".into());
    }
    if vscode_namespaces.contains("vscode.notebooks") {
        score -= 8;
        warnings.push("Notebook API (vscode.notebooks) activates in Phase 5.".into());
    }
    if vscode_namespaces.contains("vscode.lm") || vscode_namespaces.contains("vscode.chat") {
        score -= 5;
        warnings.push("AI Language Model / Chat APIs activate in Phase 5.".into());
    }

    let compatibility_score = score.clamp(0, 100) as u8;

    let capabilities = CapabilityManifest {
        filesystem_access,
        subprocess_spawn,
        network_access,
        secret_storage: uses_secrets,
        webviews,
        uses_language_client,
        proposed_apis: pkg.enabled_api_proposals.clone(),
        node_builtins: node_builtins.into_iter().collect(),
        vscode_namespaces: vscode_namespaces.into_iter().collect(),
        native_addons: native_addons.into_iter().collect(),
        unmapped_native_addons,
        native_replacements: matched_replacements,
        wasm_modules: wasm_modules.into_iter().collect(),
        risk_level,
    };

    Ok(StaticScanResult {
        execution_tier,
        capabilities,
        compatibility_score,
        warnings,
        scanned_files,
    })
}

fn scan_js_source(
    src: &str,
    node_builtins: &mut BTreeSet<String>,
    vscode_namespaces: &mut BTreeSet<String>,
    uses_webview_api: &mut bool,
    uses_language_client: &mut bool,
    uses_secrets: &mut bool,
    uses_dlopen: &mut bool,
) {
    for builtin in NODE_BUILTINS {
        let patterns = [
            format!("require(\"{builtin}\")"),
            format!("require('{builtin}')"),
            format!("require(\"node:{builtin}\")"),
            format!("require('node:{builtin}')"),
            format!("from \"{builtin}\""),
            format!("from '{builtin}'"),
            format!("from \"node:{builtin}\""),
            format!("from 'node:{builtin}'"),
        ];
        if patterns.iter().any(|p| src.contains(p)) {
            node_builtins.insert((*builtin).to_string());
        }
    }

    for ns in VSCODE_NAMESPACES {
        if src.contains(ns) {
            vscode_namespaces.insert((*ns).to_string());
        }
    }

    if src.contains("createWebviewPanel") || src.contains("registerWebviewViewProvider") {
        *uses_webview_api = true;
    }
    if src.contains("vscode-languageclient") || src.contains("LanguageClient") {
        *uses_language_client = true;
    }
    if src.contains(".secrets.get") || src.contains(".secrets.store") || src.contains("keytar") {
        *uses_secrets = true;
    }
    if src.contains("process.dlopen") || src.contains("node-gyp-build") {
        *uses_dlopen = true;
    }
}
