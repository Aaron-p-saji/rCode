//! `.rvx` OxideCode converted extension bundle schema & emitter (ADR-0006).

use crate::analyzer::{CapabilityManifest, ExecutionTier, StaticScanResult};
use crate::manifest::{
    ContributedCommand, ContributedGrammar, ContributedIconTheme, ContributedKeybinding,
    ContributedLanguage, ContributedSnippet, ContributedTheme, ContributedView, VsCodePackageJson,
    VsixManifestMetadata,
};
use crate::tier0_compiler::compile_tier0_assets;
use crate::ConverterError;
use chrono::{DateTime, Utc};
use oxide_platform::UntrustedWorkspaceSupport;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

/// Current `.rvx` on-disk schema version.
pub const RVX_SCHEMA_VERSION: u32 = 1;

/// High-level human-readable compatibility grade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompatibilityVerdict {
    NativeReady,
    CompatibleWithBridge,
    PartialCompatibility,
    RequiresSidecarOrManualReview,
}

impl CompatibilityVerdict {
    pub fn from_score(score: u8) -> Self {
        match score {
            90..=100 => Self::NativeReady,
            70..=89 => Self::CompatibleWithBridge,
            40..=69 => Self::PartialCompatibility,
            _ => Self::RequiresSidecarOrManualReview,
        }
    }
}

/// Top-level `rvx.manifest.json` persisted inside every converted `.rvx` bundle directory.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RvxManifest {
    pub schema_version: u32,
    pub extension_id: String,
    pub publisher: String,
    pub name: String,
    pub display_name: String,
    pub version: String,
    pub description: String,
    pub license: Option<String>,
    pub target_platform: String,
    pub vsix_sha256: String,
    pub converted_at: DateTime<Utc>,
    pub execution_tier: ExecutionTier,
    pub untrusted_workspace_support: UntrustedWorkspaceSupport,
    pub entrypoint_main: Option<String>,
    pub entrypoint_browser: Option<String>,
    pub shim_wrapper: Option<String>,
    pub activation_events: Vec<String>,
    pub extension_dependencies: Vec<String>,
    pub extension_pack: Vec<String>,
    pub capabilities: CapabilityManifest,
}

/// Pre-indexed contributions written to `contributes.compiled.json` for zero-parse startup.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledContributes {
    pub commands: Vec<ContributedCommand>,
    pub keybindings: Vec<ContributedKeybinding>,
    pub themes: Vec<ContributedTheme>,
    pub icon_themes: Vec<ContributedIconTheme>,
    pub product_icon_themes: Vec<ContributedIconTheme>,
    pub languages: Vec<ContributedLanguage>,
    pub grammars: Vec<ContributedGrammar>,
    pub snippets: Vec<ContributedSnippet>,
    #[serde(default)]
    pub views_containers: HashMap<String, Value>,
    #[serde(default)]
    pub views: HashMap<String, Vec<ContributedView>>,
    #[serde(default)]
    pub menus: HashMap<String, Value>,
    #[serde(default)]
    pub submenus: Vec<Value>,
    pub configuration_defaults: HashMap<String, Value>,
    pub raw_configuration: Option<Value>,
}

/// Human- and machine-readable conversion audit emitted alongside every `.rvx` bundle.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversionReport {
    pub extension_id: String,
    pub version: String,
    pub execution_tier: ExecutionTier,
    pub compatibility_score: u8,
    pub verdict: CompatibilityVerdict,
    pub conversion_duration_ms: u64,
    pub scanned_files: usize,
    pub vsix_sha256: String,
    pub capabilities: CapabilityManifest,
    pub activation_events: Vec<String>,
    pub warnings: Vec<String>,
}

/// Compiles and writes `.rvx` metadata, pre-indexed contributions, AOT Tier 0 assets, shims, and audit report.
#[allow(clippy::too_many_arguments)]
pub fn emit_rvx_bundle(
    rvx_dir: &Path,
    ext_root: &Path,
    pkg: &VsCodePackageJson,
    vsix_meta: Option<&VsixManifestMetadata>,
    scan: &StaticScanResult,
    vsix_sha256: &str,
    target_platform: &str,
    duration_ms: u64,
) -> Result<(RvxManifest, ConversionReport), ConverterError> {
    fs::create_dir_all(rvx_dir)?;

    let tier0_assets = compile_tier0_assets(ext_root, pkg)?;
    let assets_dir = rvx_dir.join("assets");
    fs::create_dir_all(&assets_dir)?;
    fs::write(
        assets_dir.join("tier0.compiled.json"),
        serde_json::to_vec_pretty(&tier0_assets)?,
    )?;

    let activation_events = pkg.synthesize_activation_events();
    let shim_wrapper = if scan.execution_tier != ExecutionTier::Tier0Declarative {
        let shims_dir = rvx_dir.join("shims");
        fs::create_dir_all(&shims_dir)?;
        let wrapper_path = shims_dir.join("entry.wrapper.mjs");
        let entry_target = pkg
            .main
            .as_deref()
            .or(pkg.browser.as_deref())
            .unwrap_or("./extension.js");

        let wrapper_js = generate_entry_wrapper_js(&pkg.canonical_id(), entry_target);
        fs::write(&wrapper_path, wrapper_js)?;

        let swaps_path = shims_dir.join("native-swaps.json");
        fs::write(
            &swaps_path,
            serde_json::to_vec_pretty(&scan.capabilities.native_replacements)?,
        )?;
        Some("shims/entry.wrapper.mjs".to_string())
    } else {
        None
    };

    let compiled_contributes = CompiledContributes {
        commands: pkg.contributes.commands.clone(),
        keybindings: pkg.contributes.keybindings.clone(),
        themes: pkg.contributes.themes.clone(),
        icon_themes: pkg.contributes.icon_themes.clone(),
        product_icon_themes: pkg.contributes.product_icon_themes.clone(),
        languages: pkg.contributes.languages.clone(),
        grammars: pkg.contributes.grammars.clone(),
        snippets: pkg.contributes.snippets.clone(),
        views_containers: pkg.contributes.views_containers.clone(),
        views: pkg.contributes.views.clone(),
        menus: pkg.contributes.menus.clone(),
        submenus: pkg.contributes.submenus.clone(),
        configuration_defaults: pkg.contributes.configuration_defaults.clone(),
        raw_configuration: pkg.contributes.configuration.clone(),
    };

    let publisher = if !pkg.publisher.is_empty() {
        pkg.publisher.clone()
    } else {
        vsix_meta
            .and_then(|m| m.publisher.clone())
            .unwrap_or_else(|| "local".into())
    };
    let extension_id = format!("{}.{}", publisher, pkg.name);

    let manifest = RvxManifest {
        schema_version: RVX_SCHEMA_VERSION,
        extension_id: extension_id.clone(),
        publisher,
        name: pkg.name.clone(),
        display_name: pkg
            .display_name
            .clone()
            .or_else(|| vsix_meta.and_then(|m| m.display_name.clone()))
            .unwrap_or_else(|| pkg.name.clone()),
        version: pkg.version.clone(),
        description: pkg.description.clone().unwrap_or_default(),
        license: pkg.license.clone(),
        target_platform: vsix_meta
            .and_then(|m| m.target_platform.clone())
            .unwrap_or_else(|| target_platform.to_string()),
        vsix_sha256: vsix_sha256.to_string(),
        converted_at: Utc::now(),
        execution_tier: scan.execution_tier,
        untrusted_workspace_support: pkg.untrusted_workspace_support(),
        entrypoint_main: pkg.main.clone(),
        entrypoint_browser: pkg.browser.clone(),
        shim_wrapper,
        activation_events: activation_events.clone(),
        extension_dependencies: pkg.extension_dependencies.clone(),
        extension_pack: pkg.extension_pack.clone(),
        capabilities: scan.capabilities.clone(),
    };

    let mut warnings = scan.warnings.clone();
    warnings.extend(tier0_assets.warnings);

    let report = ConversionReport {
        extension_id,
        version: pkg.version.clone(),
        execution_tier: scan.execution_tier,
        compatibility_score: scan.compatibility_score,
        verdict: CompatibilityVerdict::from_score(scan.compatibility_score),
        conversion_duration_ms: duration_ms,
        scanned_files: scan.scanned_files,
        vsix_sha256: vsix_sha256.to_string(),
        capabilities: scan.capabilities.clone(),
        activation_events,
        warnings,
    };

    fs::write(
        rvx_dir.join("rvx.manifest.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    fs::write(
        rvx_dir.join("contributes.compiled.json"),
        serde_json::to_vec_pretty(&compiled_contributes)?,
    )?;
    fs::write(
        rvx_dir.join("compat.report.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;

    Ok((manifest, report))
}

fn generate_entry_wrapper_js(extension_id: &str, entry_target: &str) -> String {
    format!(
        r#"// Auto-generated by OxideCode Extension Converter (.rvx schema v{RVX_SCHEMA_VERSION})
// Extension: {extension_id}
// Bridges require('vscode') and Known-Native Rust replacements into oxide-rpc.

export const OXIDE_EXTENSION_ID = "{extension_id}";
export const OXIDE_ENTRY_TARGET = "../payload/extension/{trimmed}";

export async function oxideBootstrap(oxideRpcBridge, extensionContext) {{
  globalThis.__OXIDE_VSCODE_BRIDGE__ = oxideRpcBridge;
  const mod = await import(OXIDE_ENTRY_TARGET);
  if (typeof mod.activate === "function") {{
    return await mod.activate(extensionContext);
  }}
  if (mod.default && typeof mod.default.activate === "function") {{
    return await mod.default.activate(extensionContext);
  }}
  return undefined;
}}
"#,
        trimmed = entry_target.trim_start_matches("./")
    )
}
