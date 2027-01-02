//! High-level Direct API Extension Handler orchestrating Pull -> Verify -> Convert -> Store.

use crate::analyzer::{analyze_unpacked_extension, ExecutionTier};
use crate::deps::{resolve_dependency_order, DependencyGraphPlan};
use crate::manifest::{VsCodePackageJson, VsixManifestMetadata};
use crate::registry::{
    detect_target_platform, ExtensionRegistry, FederatedRegistry, OpenVsxRegistry,
    RegistrySearchItem, RegistrySource, VsMarketplaceRegistry, DEFAULT_OPEN_VSX_URL,
};
use crate::rvx::{emit_rvx_bundle, ConversionReport, RvxManifest};
use crate::unpack::{sha256_hex, unpack_vsix_safely, ArchiveLimits};
use crate::ConverterError;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;
use tracing::info;

/// Configuration controlling where `.rvx` bundles are stored and security policies.
#[derive(Debug, Clone)]
pub struct ConverterConfig {
    pub store_dir: PathBuf,
    pub registry_url: String,
    pub registry_source: RegistrySource,
    pub allow_native_sidecar: bool,
    pub archive_limits: ArchiveLimits,
}

impl Default for ConverterConfig {
    fn default() -> Self {
        Self {
            store_dir: PathBuf::from(".oxide-store/extensions"),
            registry_url: DEFAULT_OPEN_VSX_URL.to_string(),
            registry_source: RegistrySource::All,
            allow_native_sidecar: true,
            archive_limits: ArchiveLimits::default(),
        }
    }
}

/// Request accepted by CLI, Rust SDK, and `POST /v1/extensions/pull`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequest {
    pub extension_id: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub registry_url: Option<String>,
    #[serde(default = "default_true")]
    pub allow_native_sidecar: bool,
}

fn default_true() -> bool {
    true
}

impl PullRequest {
    pub fn by_id(extension_id: impl Into<String>) -> Self {
        Self {
            extension_id: extension_id.into(),
            version: None,
            registry_url: None,
            allow_native_sidecar: true,
        }
    }
}

/// Result returned when an extension has been converted into an `.rvx` artifact and stored.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertedExtension {
    pub rvx_dir: PathBuf,
    pub manifest: RvxManifest,
    pub report: ConversionReport,
}

/// Result of pulling an extension together with its transitive `extensionDependencies` & `extensionPack`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackPullResult {
    pub plan: DependencyGraphPlan,
    pub extensions: Vec<ConvertedExtension>,
}

/// Unified Direct-API Extension Handler & Converter facade.
pub struct ExtensionHandler {
    config: ConverterConfig,
}

impl ExtensionHandler {
    pub fn new(config: ConverterConfig) -> Result<Self, ConverterError> {
        fs::create_dir_all(&config.store_dir)?;
        Ok(Self { config })
    }

    pub fn store_dir(&self) -> &Path {
        &self.config.store_dir
    }

    fn build_registry(
        &self,
        source_override: Option<&RegistrySource>,
        url_override: Option<&str>,
    ) -> Result<Box<dyn ExtensionRegistry>, ConverterError> {
        if let Some(url) = url_override {
            return build_registry_from_url(url);
        }
        let source = source_override.unwrap_or(&self.config.registry_source);
        match source {
            RegistrySource::All => {
                if self.config.registry_url != DEFAULT_OPEN_VSX_URL {
                    Ok(Box::new(FederatedRegistry::with_open_vsx_url(
                        &self.config.registry_url,
                    )?))
                } else {
                    Ok(Box::new(FederatedRegistry::default_registries()?))
                }
            }
            RegistrySource::VsMarketplace => {
                Ok(Box::new(VsMarketplaceRegistry::vs_marketplace_default()?))
            }
            RegistrySource::OpenVsx => {
                Ok(Box::new(OpenVsxRegistry::new(&self.config.registry_url)?))
            }
            RegistrySource::Custom(url) => build_registry_from_url(url),
        }
    }

    /// Searches the configured extension registry (default: federated VS Marketplace + Open VSX).
    pub async fn search(
        &self,
        query: &str,
        limit: usize,
        registry_override: Option<&str>,
    ) -> Result<Vec<RegistrySearchItem>, ConverterError> {
        let reg = self.build_registry(None, registry_override)?;
        reg.search(query, limit).await
    }

    /// Searches a specific [`RegistrySource`] (`All`, `VsMarketplace`, `OpenVsx`, or `Custom`).
    pub async fn search_with_source(
        &self,
        query: &str,
        limit: usize,
        source: &RegistrySource,
    ) -> Result<Vec<RegistrySearchItem>, ConverterError> {
        let reg = self.build_registry(Some(source), None)?;
        reg.search(query, limit).await
    }

    /// Fetches raw bytes of an extension asset (e.g. PNG/JPEG icon) from any marketplace CDN.
    pub async fn fetch_asset_bytes(&self, asset_url: &str) -> Result<Vec<u8>, ConverterError> {
        let reg = OpenVsxRegistry::new(&self.config.registry_url)?;
        reg.fetch_asset_bytes(asset_url).await
    }

    /// Fetches UTF-8 text of an extension document (e.g. README.md or CHANGELOG.md) from any marketplace CDN.
    pub async fn fetch_asset_text(&self, asset_url: &str) -> Result<String, ConverterError> {
        let reg = OpenVsxRegistry::new(&self.config.registry_url)?;
        reg.fetch_asset_text(asset_url).await
    }

    /// Uninstalls an extension by removing its `.rvx` directory from the local extension store.
    pub fn remove_installed(&self, extension_id: &str) -> Result<bool, ConverterError> {
        let target_lower = extension_id.to_ascii_lowercase();
        let mut removed = false;
        if let Ok(entries) = fs::read_dir(&self.config.store_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let manifest_path = path.join("rvx.manifest.json");
                let matches = if let Ok(bytes) = fs::read(&manifest_path) {
                    serde_json::from_slice::<RvxManifest>(&bytes)
                        .map(|m| m.extension_id.eq_ignore_ascii_case(&target_lower))
                        .unwrap_or(false)
                } else {
                    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                        n.to_ascii_lowercase()
                            .starts_with(&format!("{target_lower}-"))
                    })
                };
                if matches {
                    fs::remove_dir_all(&path)?;
                    removed = true;
                }
            }
        }
        Ok(removed)
    }

    /// Pulls an extension directly from the registry API, verifies it, converts it to `.rvx`,
    /// and stores it atomically in the local OxideCode extension store.
    pub async fn pull_and_convert(
        &self,
        request: PullRequest,
    ) -> Result<ConvertedExtension, ConverterError> {
        self.pull_and_convert_with_source(request, None).await
    }

    /// Pulls and converts an extension using an explicit [`RegistrySource`] preference.
    pub async fn pull_and_convert_with_source(
        &self,
        request: PullRequest,
        source_override: Option<&RegistrySource>,
    ) -> Result<ConvertedExtension, ConverterError> {
        let reg = self.build_registry(source_override, request.registry_url.as_deref())?;
        self.pull_with_registry(reg.as_ref(), &request).await
    }

    /// Pulls an extension AND recursively resolves all transitive `extensionDependencies` and
    /// `extensionPack` members in cycle-safe topological order (T026).
    pub async fn pull_with_dependencies(
        &self,
        request: PullRequest,
    ) -> Result<PackPullResult, ConverterError> {
        let reg = self.build_registry(None, request.registry_url.as_deref())?;
        self.pull_with_dependencies_using(reg.as_ref(), &request)
            .await
    }

    /// Transitive pack/dependency pull using any custom [`ExtensionRegistry`].
    pub async fn pull_with_dependencies_using(
        &self,
        registry: &dyn ExtensionRegistry,
        request: &PullRequest,
    ) -> Result<PackPullResult, ConverterError> {
        let root_id = request.extension_id.to_ascii_lowercase();
        let mut queue: VecDeque<(String, Option<String>)> = VecDeque::new();
        queue.push_back((root_id.clone(), request.version.clone()));

        let mut seen: HashSet<String> = HashSet::new();
        let mut converted_map: HashMap<String, ConvertedExtension> = HashMap::new();
        let mut edges: HashMap<String, Vec<String>> = HashMap::new();

        while let Some((ext_id, ver)) = queue.pop_front() {
            if !seen.insert(ext_id.clone()) {
                continue;
            }
            let sub_req = PullRequest {
                extension_id: ext_id.clone(),
                version: ver,
                registry_url: request.registry_url.clone(),
                allow_native_sidecar: request.allow_native_sidecar,
            };
            let converted = self.pull_with_registry(registry, &sub_req).await?;

            let mut deps = Vec::new();
            for dep in converted
                .manifest
                .extension_dependencies
                .iter()
                .chain(converted.manifest.extension_pack.iter())
            {
                let dep_key = dep.to_ascii_lowercase();
                if !deps.contains(&dep_key) {
                    deps.push(dep_key.clone());
                }
                if !seen.contains(&dep_key) {
                    queue.push_back((dep_key, None));
                }
            }
            edges.insert(ext_id.clone(), deps);
            converted_map.insert(ext_id, converted);
        }

        let plan = resolve_dependency_order(&[root_id], &edges);
        let extensions = plan
            .install_order
            .iter()
            .filter_map(|id| converted_map.get(id).cloned())
            .collect();

        Ok(PackPullResult { plan, extensions })
    }

    /// Pulls and converts using any custom [`ExtensionRegistry`] implementation.
    pub async fn pull_with_registry(
        &self,
        registry: &dyn ExtensionRegistry,
        request: &PullRequest,
    ) -> Result<ConvertedExtension, ConverterError> {
        let target_platform = detect_target_platform();
        info!(
            extension = %request.extension_id,
            platform = target_platform,
            "Pulling VS Code extension metadata from registry"
        );
        let meta = registry
            .fetch_metadata(
                &request.extension_id,
                request.version.as_deref(),
                target_platform,
            )
            .await?;

        info!(
            extension = %request.extension_id,
            version = %meta.version,
            url = %meta.download_url,
            "Downloading .vsix package"
        );
        let vsix_bytes = registry.download_vsix(&meta.download_url).await?;

        let allow_sidecar = self.config.allow_native_sidecar && request.allow_native_sidecar;
        self.convert_vsix_bytes(&vsix_bytes, allow_sidecar)
    }

    /// Converts a local `.vsix` file on disk directly into an installed `.rvx` bundle.
    pub fn convert_local_vsix(
        &self,
        vsix_path: &Path,
        allow_native_sidecar: bool,
    ) -> Result<ConvertedExtension, ConverterError> {
        let vsix_bytes = fs::read(vsix_path)?;
        self.convert_vsix_bytes(
            &vsix_bytes,
            self.config.allow_native_sidecar && allow_native_sidecar,
        )
    }

    /// Core conversion pipeline operating on raw `.vsix` bytes (ideal for HTTP, CLI, and unit tests).
    pub fn convert_vsix_bytes(
        &self,
        vsix_bytes: &[u8],
        allow_native_sidecar: bool,
    ) -> Result<ConvertedExtension, ConverterError> {
        let started = Instant::now();
        let digest = sha256_hex(vsix_bytes);
        let short_hash = &digest[..12.min(digest.len())];

        // Stage into a unique temporary staging directory inside store_dir for atomic install.
        let staging_dir = self.config.store_dir.join(format!(".staging-{short_hash}"));
        if staging_dir.exists() {
            let _ = fs::remove_dir_all(&staging_dir);
        }
        let payload_dir = staging_dir.join("payload");

        let unpack = unpack_vsix_safely(vsix_bytes, &payload_dir, &self.config.archive_limits)?;

        let pkg_bytes = fs::read(unpack.extension_root.join("package.json"))?;
        let pkg: VsCodePackageJson = serde_json::from_slice(&pkg_bytes)?;

        let vsix_meta = match &unpack.vsixmanifest_path {
            Some(path) => {
                let xml = fs::read_to_string(path)?;
                Some(VsixManifestMetadata::parse_xml(&xml)?)
            }
            None => None,
        };

        let scan = analyze_unpacked_extension(&unpack.extension_root, &pkg)?;

        if scan.execution_tier == ExecutionTier::Tier4NativeAddon && !allow_native_sidecar {
            let _ = fs::remove_dir_all(&staging_dir);
            return Err(ConverterError::PolicyDenied(format!(
                "Extension '{}' requires Tier 4 N-API sidecar for unmapped .node addons: {:?}",
                pkg.canonical_id(),
                scan.capabilities.unmapped_native_addons
            )));
        }

        let publisher = if !pkg.publisher.is_empty() {
            pkg.publisher.as_str()
        } else {
            vsix_meta
                .as_ref()
                .and_then(|m| m.publisher.as_deref())
                .unwrap_or("local")
        };

        let safe_folder_name = sanitize_folder_name(&format!(
            "{}.{}-{}-{}",
            publisher, pkg.name, pkg.version, short_hash
        ));
        let final_dir = self.config.store_dir.join(safe_folder_name);

        let duration_ms = started.elapsed().as_millis() as u64;
        let (manifest, report) = emit_rvx_bundle(
            &staging_dir,
            &unpack.extension_root,
            &pkg,
            vsix_meta.as_ref(),
            &scan,
            &unpack.vsix_sha256,
            detect_target_platform(),
            duration_ms,
        )?;

        if final_dir.exists() {
            fs::remove_dir_all(&final_dir)?;
        }
        fs::rename(&staging_dir, &final_dir)?;

        info!(
            extension = %manifest.extension_id,
            tier = ?manifest.execution_tier,
            score = report.compatibility_score,
            duration_ms = report.conversion_duration_ms,
            "Converted VS Code extension into .rvx bundle"
        );

        Ok(ConvertedExtension {
            rvx_dir: final_dir,
            manifest,
            report,
        })
    }

    /// Lists all installed `.rvx` extension manifests from the local store.
    pub fn list_installed(&self) -> Result<Vec<ConvertedExtension>, ConverterError> {
        let mut results = Vec::new();
        if !self.config.store_dir.exists() {
            return Ok(results);
        }
        for entry in fs::read_dir(&self.config.store_dir)?.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let manifest_path = path.join("rvx.manifest.json");
            let report_path = path.join("compat.report.json");
            if manifest_path.is_file() && report_path.is_file() {
                let manifest: RvxManifest = serde_json::from_slice(&fs::read(&manifest_path)?)?;
                let report: ConversionReport = serde_json::from_slice(&fs::read(&report_path)?)?;
                results.push(ConvertedExtension {
                    rvx_dir: path,
                    manifest,
                    report,
                });
            }
        }
        results.sort_by(|a, b| a.manifest.extension_id.cmp(&b.manifest.extension_id));
        Ok(results)
    }

    /// Finds an installed `.rvx` bundle by canonical ID (`publisher.name`).
    pub fn get_installed(
        &self,
        extension_id: &str,
    ) -> Result<Option<ConvertedExtension>, ConverterError> {
        let needle = extension_id.to_ascii_lowercase();
        Ok(self
            .list_installed()?
            .into_iter()
            .find(|ext| ext.manifest.extension_id.to_ascii_lowercase() == needle))
    }
}

fn build_registry_from_url(url: &str) -> Result<Box<dyn ExtensionRegistry>, ConverterError> {
    let lower = url.to_ascii_lowercase();
    if lower.contains("extensionquery") || lower.contains("marketplace.visualstudio.com") {
        Ok(Box::new(VsMarketplaceRegistry::new(url)?))
    } else {
        Ok(Box::new(OpenVsxRegistry::new(url)?))
    }
}

fn sanitize_folder_name(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn build_synthetic_vsix(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = ZipWriter::new(&mut cursor);
            let options = SimpleFileOptions::default();
            for (name, content) in files {
                writer.start_file(*name, options).expect("start file");
                writer.write_all(content).expect("write bytes");
            }
            writer.finish().expect("finish zip");
        }
        cursor.into_inner()
    }

    #[test]
    fn converts_tier0_declarative_theme_extension() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let handler = ExtensionHandler::new(ConverterConfig {
            store_dir: tmp.path().to_path_buf(),
            ..ConverterConfig::default()
        })
        .expect("handler");

        let pkg = br#"{
            "name": "oxide-dracula",
            "publisher": "themes",
            "displayName": "Oxide Dracula",
            "version": "2.0.0",
            "contributes": {
                "themes": [{
                    "label": "Oxide Dracula",
                    "uiTheme": "vs-dark",
                    "path": "./themes/dracula.json"
                }]
            }
        }"#;
        let theme_json = br##"{"name":"Oxide Dracula","colors":{"editor.background":"#282a36"}}"##;

        let vsix = build_synthetic_vsix(&[
            ("extension/package.json", pkg),
            ("extension/themes/dracula.json", theme_json),
        ]);

        let converted = handler.convert_vsix_bytes(&vsix, true).expect("convert");
        assert_eq!(
            converted.manifest.execution_tier,
            ExecutionTier::Tier0Declarative
        );
        assert_eq!(converted.report.compatibility_score, 100);
        assert!(converted.manifest.shim_wrapper.is_none());
        assert!(converted.rvx_dir.join("rvx.manifest.json").is_file());
    }

    #[test]
    fn converts_tier3_node_extension_with_known_native_replacement() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let handler = ExtensionHandler::new(ConverterConfig {
            store_dir: tmp.path().to_path_buf(),
            ..ConverterConfig::default()
        })
        .expect("handler");

        let pkg = br#"{
            "name": "fast-formatter",
            "publisher": "acme",
            "version": "1.2.3",
            "main": "./dist/extension.js",
            "contributes": {
                "commands": [{ "command": "acme.format", "title": "Format Now" }]
            }
        }"#;
        let js = br#"
            const fs = require('fs');
            const vscode = require('vscode');
            exports.activate = () => vscode.commands.registerCommand('acme.format', () => {});
        "#;

        let vsix = build_synthetic_vsix(&[
            ("extension/package.json", pkg),
            ("extension/dist/extension.js", js),
            (
                "extension/node_modules/keytar/build/Release/keytar.node",
                b"ELF_FAKE",
            ),
        ]);

        let converted = handler.convert_vsix_bytes(&vsix, true).expect("convert");
        assert_eq!(
            converted.manifest.execution_tier,
            ExecutionTier::Tier3NodeRuntime
        );
        assert_eq!(converted.manifest.capabilities.native_replacements.len(), 1);
        assert!(converted
            .manifest
            .activation_events
            .contains(&"onCommand:acme.format".to_string()));
        assert!(converted.rvx_dir.join("shims/entry.wrapper.mjs").is_file());
    }

    #[test]
    fn rejects_zip_slip_traversal_archive() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let handler = ExtensionHandler::new(ConverterConfig {
            store_dir: tmp.path().to_path_buf(),
            ..ConverterConfig::default()
        })
        .expect("handler");

        let hostile_vsix = build_synthetic_vsix(&[("../evil.txt", b"pwned")]);
        let err = handler
            .convert_vsix_bytes(&hostile_vsix, true)
            .expect_err("must reject zip-slip");
        assert!(matches!(err, ConverterError::UnsafeArchivePath(_)));
    }
}
