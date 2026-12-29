//! Top-level [`OxideWorkbench`] coordinator wiring Platform, Editor, RPC, Converter, and Host.

use crate::{ColorTheme, ThemeRegistry, WorkbenchLayout};
use oxide_base::Uri;
use oxide_editor::TextModel;
use oxide_ext_converter::ConvertedExtension;
use oxide_ext_host::{ExtensionHostError, ExtensionHostSupervisor};
use oxide_platform::{
    CommandRegistry, ConfigScope, ConfigurationService, ContextKeyService, KeybindingEntry,
    KeybindingResolver, ServiceRegistry, WorkspaceTrustService, WorkspaceTrustState,
};
use oxide_rpc::RpcRouter;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::sync::{Arc, RwLock};
use thiserror::Error;
use tracing::info;

#[derive(Debug, Error)]
pub enum WorkbenchError {
    #[error("extension host error: {0}")]
    ExtensionHost(#[from] ExtensionHostError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Core Workbench instance powering both headless tests and the GPUI desktop window.
pub struct OxideWorkbench {
    pub services: Arc<ServiceRegistry>,
    pub commands: Arc<CommandRegistry>,
    pub config: Arc<ConfigurationService>,
    pub context_keys: Arc<ContextKeyService>,
    pub keybindings: Arc<KeybindingResolver>,
    pub trust: Arc<WorkspaceTrustService>,
    pub rpc_router: Arc<RpcRouter>,
    pub ext_host: Arc<ExtensionHostSupervisor>,
    pub layout: RwLock<WorkbenchLayout>,
    pub themes: RwLock<ThemeRegistry>,
    models: RwLock<HashMap<Uri, TextModel>>,
}

impl OxideWorkbench {
    pub fn new(initial_trust: WorkspaceTrustState) -> Self {
        let services = Arc::new(ServiceRegistry::new());
        let commands = Arc::new(CommandRegistry::new());
        let config = Arc::new(ConfigurationService::new());
        let context_keys = Arc::new(ContextKeyService::new());
        let keybindings = Arc::new(KeybindingResolver::new());
        let trust = Arc::new(WorkspaceTrustService::new(initial_trust));
        let rpc_router = Arc::new(RpcRouter::new());
        let ext_host = Arc::new(ExtensionHostSupervisor::new(
            Arc::clone(&trust),
            Arc::clone(&rpc_router),
        ));

        services.register(Arc::clone(&commands));
        services.register(Arc::clone(&config));
        services.register(Arc::clone(&context_keys));
        services.register(Arc::clone(&keybindings));
        services.register(Arc::clone(&trust));

        Self {
            services,
            commands,
            config,
            context_keys,
            keybindings,
            trust,
            rpc_router,
            ext_host,
            layout: RwLock::new(WorkbenchLayout::default()),
            themes: RwLock::new(ThemeRegistry::default()),
            models: RwLock::new(HashMap::new()),
        }
    }

    /// Opens a text document in the Workbench, creating its [`TextModel`] and editor tab.
    pub fn open_text_document(&self, uri: Uri, language_id: &str, content: &str) {
        let label = uri
            .path()
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("Untitled")
            .to_string();

        if let Ok(mut models) = self.models.write() {
            models.insert(uri.clone(), TextModel::new(uri.clone(), language_id, content));
        }
        if let Ok(mut layout) = self.layout.write() {
            layout.open_tab(uri, label);
        }
    }

    /// Mounts a converted `.rvx` VS Code extension directly into the live Workbench:
    /// registers keybindings, configuration defaults, Tier 0 themes, and activation triggers!
    pub fn mount_converted_extension(
        &self,
        converted: &ConvertedExtension,
    ) -> Result<(), WorkbenchError> {
        let loaded = self.ext_host.register_converted(converted)?;

        // 1. Merge contributed configuration defaults.
        for (key, value) in &loaded.contributes.configuration_defaults {
            self.config.set(ConfigScope::Default, key.clone(), value.clone());
        }

        // 2. Register contributed keybindings into KeybindingResolver.
        for kb in &loaded.contributes.keybindings {
            self.keybindings.register(KeybindingEntry {
                key: kb.key.clone(),
                command: kb.command.clone(),
                when: kb.when.clone(),
                source: loaded.manifest.extension_id.clone(),
            });
        }

        // 3. Load Tier 0 Color Themes natively with zero JS.
        if let Ok(mut themes) = self.themes.write() {
            for theme_decl in &loaded.contributes.themes {
                let rel = theme_decl.path.trim_start_matches("./");
                let theme_file = loaded.rvx_dir.join("payload").join("extension").join(rel);
                if let Ok(bytes) = fs::read(&theme_file) {
                    if let Ok(raw) = serde_json::from_slice::<Value>(&bytes) {
                        let colors = raw
                            .get("colors")
                            .and_then(Value::as_object)
                            .map(|obj| {
                                obj.iter()
                                    .filter_map(|(k, v)| {
                                        v.as_str().map(|s| (k.clone(), s.to_string()))
                                    })
                                    .collect::<HashMap<_, _>>()
                            })
                            .unwrap_or_default();

                        let token_colors = raw
                            .get("tokenColors")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default();

                        let theme_id = theme_decl
                            .id
                            .clone()
                            .unwrap_or_else(|| format!("{}:{}", loaded.manifest.extension_id, theme_decl.label));

                        themes.register(ColorTheme {
                            id: theme_id,
                            label: theme_decl.label.clone(),
                            ui_theme: theme_decl.ui_theme.clone(),
                            colors,
                            token_colors,
                        });
                    }
                }
            }
        }

        info!(
            extension = %loaded.manifest.extension_id,
            tier = ?loaded.manifest.execution_tier,
            "Mounted converted .rvx extension into OxideWorkbench"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxide_ext_converter::{ConverterConfig, ExtensionHandler};
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    #[test]
    fn end_to_end_vsix_to_rvx_to_live_workbench_theme() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let handler = ExtensionHandler::new(ConverterConfig {
            store_dir: tmp.path().to_path_buf(),
            ..ConverterConfig::default()
        })
        .expect("handler");

        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default();
            zip.start_file("extension/package.json", opts).expect("start");
            zip.write_all(
                br#"{
                "name": "sunset-theme",
                "publisher": "oxide",
                "version": "1.0.0",
                "contributes": {
                    "themes": [{
                        "id": "oxide.sunset",
                        "label": "Oxide Sunset",
                        "uiTheme": "vs-dark",
                        "path": "./themes/sunset.json"
                    }]
                }
            }"#,
            )
            .expect("write pkg");

            zip.start_file("extension/themes/sunset.json", opts).expect("start");
            zip.write_all(br#"{"colors":{"editor.background":"#191724"}}"#)
                .expect("write theme");
            zip.finish().expect("finish");
        }

        let converted = handler
            .convert_vsix_bytes(&cursor.into_inner(), true)
            .expect("convert");

        let wb = OxideWorkbench::new(WorkspaceTrustState::Trusted);
        wb.mount_converted_extension(&converted).expect("mount");

        let mut themes = wb.themes.write().expect("themes lock");
        assert!(themes.set_active("oxide.sunset"));
        assert_eq!(
            themes
                .active()
                .and_then(|t| t.colors.get("editor.background"))
                .map(String::as_str),
            Some("#191724")
        );
    }
}
