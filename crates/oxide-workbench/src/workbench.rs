//! Top-level [`OxideWorkbench`] coordinator wiring Platform, Editor, RPC, Converter, and Host.

use crate::{ColorTheme, ThemeRegistry, WorkbenchLayout};
use oxide_base::Uri;
use oxide_editor::{HighlighterRegistry, LanguageConfiguration, TextMateGrammar, TextModel};
use oxide_ext_converter::{
    CompiledIconTheme, CompiledSnippetEntry, CompiledTier0Assets, ConvertedExtension,
};
use oxide_ext_host::{ExtensionHostError, ExtensionHostSupervisor};
use oxide_platform::{
    CommandRegistry, ConfigScope, ConfigurationService, ContextKeyService, FileService,
    KeybindingEntry, KeybindingResolver, ServiceRegistry, WorkspaceTrustService,
    WorkspaceTrustState,
};
use oxide_rpc::RpcRouter;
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
    pub files: Arc<FileService>,
    pub trust: Arc<WorkspaceTrustService>,
    pub rpc_router: Arc<RpcRouter>,
    pub ext_host: Arc<ExtensionHostSupervisor>,
    pub layout: RwLock<WorkbenchLayout>,
    pub themes: RwLock<ThemeRegistry>,
    pub icon_themes: RwLock<HashMap<String, CompiledIconTheme>>,
    pub highlighters: RwLock<HighlighterRegistry>,
    pub snippets: RwLock<HashMap<String, Vec<CompiledSnippetEntry>>>,
    pub language_configs: RwLock<HashMap<String, LanguageConfiguration>>,
    models: RwLock<HashMap<Uri, TextModel>>,
}

impl OxideWorkbench {
    pub fn new(initial_trust: WorkspaceTrustState) -> Self {
        let services = Arc::new(ServiceRegistry::new());
        let commands = Arc::new(CommandRegistry::new());
        let config = Arc::new(ConfigurationService::new());
        let context_keys = Arc::new(ContextKeyService::new());
        let keybindings = Arc::new(KeybindingResolver::new());
        let files = Arc::new(FileService::new());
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
        services.register(Arc::clone(&files));
        services.register(Arc::clone(&trust));

        Self {
            services,
            commands,
            config,
            context_keys,
            keybindings,
            files,
            trust,
            rpc_router,
            ext_host,
            layout: RwLock::new(WorkbenchLayout::default()),
            themes: RwLock::new(ThemeRegistry::default()),
            icon_themes: RwLock::new(HashMap::new()),
            highlighters: RwLock::new(HighlighterRegistry::with_builtins()),
            snippets: RwLock::new(HashMap::new()),
            language_configs: RwLock::new(HashMap::new()),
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
            models.insert(
                uri.clone(),
                TextModel::new(uri.clone(), language_id, content),
            );
        }
        if let Ok(mut layout) = self.layout.write() {
            layout.open_tab(uri, label);
        }
    }

    /// Mounts a converted `.rvx` VS Code extension directly into the live Workbench:
    /// registers keybindings, configuration defaults, AOT Tier 0 themes, icon themes,
    /// TextMate grammars, snippets, language configurations, and activation triggers!
    pub fn mount_converted_extension(
        &self,
        converted: &ConvertedExtension,
    ) -> Result<(), WorkbenchError> {
        let loaded = self.ext_host.register_converted(converted)?;

        // 1. Merge contributed configuration defaults.
        for (key, value) in &loaded.contributes.configuration_defaults {
            self.config
                .set(ConfigScope::Default, key.clone(), value.clone());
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

        // 3. Load AOT-compiled Tier 0 assets (`assets/tier0.compiled.json`) natively with zero JS.
        let tier0_path = loaded.rvx_dir.join("assets").join("tier0.compiled.json");
        if let Ok(bytes) = fs::read(&tier0_path) {
            if let Ok(assets) = serde_json::from_slice::<CompiledTier0Assets>(&bytes) {
                if let Ok(mut themes) = self.themes.write() {
                    for compiled in assets.color_themes {
                        themes.register(ColorTheme {
                            id: compiled.id,
                            label: compiled.label,
                            ui_theme: compiled.ui_theme,
                            colors: compiled.colors,
                            token_colors: compiled.token_colors,
                        });
                    }
                }
                if let Ok(mut icons) = self.icon_themes.write() {
                    for icon_theme in assets.icon_themes {
                        icons.insert(icon_theme.id.clone(), icon_theme);
                    }
                }
                if let Ok(mut hl) = self.highlighters.write() {
                    for gram in assets.grammars {
                        if let Some(json_val) = gram.grammar_json {
                            if let Ok(tm) = serde_json::from_value::<TextMateGrammar>(json_val) {
                                hl.register_textmate(gram.language.as_deref(), &tm);
                            }
                        }
                    }
                }
                if let Ok(mut snips) = self.snippets.write() {
                    for entry in assets.snippets {
                        snips.entry(entry.language.clone()).or_default().push(entry);
                    }
                }
                if let Ok(mut lcfgs) = self.language_configs.write() {
                    for lcfg in assets.language_configs {
                        if let Ok(raw) = serde_json::to_string(&lcfg.config_json) {
                            if let Ok(parsed) = LanguageConfiguration::from_jsonc(&raw) {
                                lcfgs.insert(lcfg.language_id, parsed);
                            }
                        }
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
            zip.start_file("extension/package.json", opts)
                .expect("start");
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

            zip.start_file("extension/themes/sunset.json", opts)
                .expect("start");
            zip.write_all(br##"{"colors":{"editor.background":"#191724"}}"##)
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
