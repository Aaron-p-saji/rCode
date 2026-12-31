//! Top-level [`OxideWorkbench`] coordinator wiring Platform, Editor, RPC, Converter, and Host.

use crate::{
    AiMcpRegistry, ColorTheme, CommentThreadStore, DebugManager, DiagnosticStore,
    ExplorerTreeModel, GitScmService, LanguageFeatureRegistry, LspManager, NotebookService,
    NotificationCenter, OutputChannelStore, PtyHostService, QuickPickModel, ScmProviderStore,
    StatusBarStore, TaskService, TestControllerStore, ThemeRegistry, WebviewPanelStore,
    WorkbenchLayout,
};
use oxide_base::Uri;
use oxide_editor::{
    HighlighterRegistry, LanguageConfiguration, Position, Range, TextEdit, TextMateGrammar,
    TextModel,
};
use oxide_ext_converter::{
    CompiledIconTheme, CompiledSnippetEntry, CompiledTier0Assets, ConvertedExtension,
};
use oxide_ext_host::{ExtensionHostError, ExtensionHostSupervisor};
use oxide_platform::{
    AuthenticationService, CommandRegistry, ConfigScope, ConfigurationService, ContextKeyService,
    FileService, KeybindingEntry, KeybindingResolver, SecretStorageService, ServiceRegistry,
    StorageScope, StorageService, WorkspaceTrustService, WorkspaceTrustState,
};
use oxide_rpc::RpcRouter;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use thiserror::Error;
use tracing::info;

const ACTIVE_THEME_STORAGE_KEY: &str = "workbench.colorTheme";

#[derive(Debug, Error)]
pub enum WorkbenchError {
    #[error("extension host error: {0}")]
    ExtensionHost(#[from] ExtensionHostError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Core Workbench instance powering headless tests, CLI, and the desktop GPU window.
pub struct OxideWorkbench {
    pub services: Arc<ServiceRegistry>,
    pub commands: Arc<CommandRegistry>,
    pub config: Arc<ConfigurationService>,
    pub context_keys: Arc<ContextKeyService>,
    pub keybindings: Arc<KeybindingResolver>,
    pub files: Arc<FileService>,
    pub storage: Arc<StorageService>,
    pub secrets: Arc<SecretStorageService>,
    pub auth: Arc<AuthenticationService>,
    pub pty: Arc<PtyHostService>,
    pub trust: Arc<WorkspaceTrustService>,
    pub rpc_router: Arc<RpcRouter>,
    pub ext_host: Arc<ExtensionHostSupervisor>,
    pub layout: RwLock<WorkbenchLayout>,
    pub themes: RwLock<ThemeRegistry>,
    pub icon_themes: RwLock<HashMap<String, CompiledIconTheme>>,
    pub highlighters: RwLock<HighlighterRegistry>,
    pub snippets: RwLock<HashMap<String, Vec<CompiledSnippetEntry>>>,
    pub language_configs: RwLock<HashMap<String, LanguageConfiguration>>,
    pub notifications: RwLock<NotificationCenter>,
    pub quick_pick: RwLock<QuickPickModel>,
    pub explorer: RwLock<Option<ExplorerTreeModel>>,
    pub git: RwLock<Option<GitScmService>>,
    pub workspace_root: RwLock<Option<PathBuf>>,
    pub diagnostics: Arc<RwLock<DiagnosticStore>>,
    pub output_channels: Arc<RwLock<OutputChannelStore>>,
    pub status_bar: RwLock<StatusBarStore>,
    pub language_features: RwLock<LanguageFeatureRegistry>,
    pub ext_commands: RwLock<HashSet<String>>,
    pub lsp: Arc<LspManager>,
    pub debug: Arc<DebugManager>,
    pub tasks: Arc<TaskService>,
    pub scm_providers: RwLock<ScmProviderStore>,
    pub testing: RwLock<TestControllerStore>,
    pub comments: RwLock<CommentThreadStore>,
    pub webviews: RwLock<WebviewPanelStore>,
    pub notebooks: RwLock<NotebookService>,
    pub ai_mcp: RwLock<AiMcpRegistry>,
    models: RwLock<HashMap<Uri, TextModel>>,
}

/// Strips Windows `\\?\` / `\\?\UNC\` verbatim path prefixes produced by `fs::canonicalize()`
/// so PowerShell prompts (`PS D:\...`), `Uri::file`, and extension CLI flags (`--add-dir=...`)
/// receive clean standard paths.
pub fn normalize_fs_path(path: &Path) -> PathBuf {
    let raw = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    #[cfg(windows)]
    {
        let s = raw.to_string_lossy();
        if let Some(unc) = s.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{unc}"));
        }
        if let Some(stripped) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(stripped);
        }
    }
    raw
}

impl OxideWorkbench {
    pub fn new(initial_trust: WorkspaceTrustState) -> Self {
        Self::with_storage(initial_trust, Arc::new(StorageService::in_memory()))
    }

    pub fn with_storage(initial_trust: WorkspaceTrustState, storage: Arc<StorageService>) -> Self {
        let secrets = SecretStorageService::in_memory()
            .map(Arc::new)
            .unwrap_or_else(|_| {
                let tmp = std::env::temp_dir().join("oxide-fallback-secrets");
                Arc::new(
                    SecretStorageService::open(&tmp.join("s.redb"), &tmp.join("s.key"))
                        .unwrap_or_else(|_| unreachable!("in_memory secret store cannot fail")),
                )
            });
        Self::with_storage_and_secrets(initial_trust, storage, secrets)
    }

    pub fn with_storage_and_secrets(
        initial_trust: WorkspaceTrustState,
        storage: Arc<StorageService>,
        secrets: Arc<SecretStorageService>,
    ) -> Self {
        let services = Arc::new(ServiceRegistry::new());
        let commands = Arc::new(CommandRegistry::new());
        let config = Arc::new(ConfigurationService::new());
        let context_keys = Arc::new(ContextKeyService::new());
        let keybindings = Arc::new(KeybindingResolver::new());
        let files = Arc::new(FileService::new());
        let auth = Arc::new(AuthenticationService::new(Some(Arc::clone(&secrets))));
        let pty = Arc::new(PtyHostService::new());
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
        services.register(Arc::clone(&storage));
        services.register(Arc::clone(&secrets));
        services.register(Arc::clone(&auth));
        services.register(Arc::clone(&trust));

        Self {
            services,
            commands,
            config,
            context_keys,
            keybindings,
            files,
            storage,
            secrets,
            auth,
            pty,
            trust,
            rpc_router,
            ext_host,
            layout: RwLock::new(WorkbenchLayout::default()),
            themes: RwLock::new(ThemeRegistry::default()),
            icon_themes: RwLock::new(HashMap::new()),
            highlighters: RwLock::new(HighlighterRegistry::with_builtins()),
            snippets: RwLock::new(HashMap::new()),
            language_configs: RwLock::new(HashMap::new()),
            notifications: RwLock::new(NotificationCenter::default()),
            quick_pick: RwLock::new(QuickPickModel::default()),
            explorer: RwLock::new(None),
            git: RwLock::new(None),
            workspace_root: RwLock::new(None),
            diagnostics: Arc::new(RwLock::new(DiagnosticStore::default())),
            output_channels: Arc::new(RwLock::new(OutputChannelStore::default())),
            status_bar: RwLock::new(StatusBarStore::default()),
            language_features: RwLock::new(LanguageFeatureRegistry::default()),
            ext_commands: RwLock::new(HashSet::new()),
            lsp: Arc::new(LspManager::with_builtin_presets()),
            debug: Arc::new(DebugManager::with_builtin_adapters()),
            tasks: Arc::new(TaskService::new()),
            scm_providers: RwLock::new(ScmProviderStore::default()),
            testing: RwLock::new(TestControllerStore::default()),
            comments: RwLock::new(CommentThreadStore::default()),
            webviews: RwLock::new(WebviewPanelStore::default()),
            notebooks: RwLock::new(NotebookService::default()),
            ai_mcp: RwLock::new(AiMcpRegistry::default()),
            models: RwLock::new(HashMap::new()),
        }
    }

    /// Opens a workspace folder, initializing Explorer tree, Git SCM discovery, and saved theme.
    pub fn open_workspace_folder(&self, root: &Path) {
        let canonical = normalize_fs_path(root);
        if let Ok(mut ws) = self.workspace_root.write() {
            *ws = Some(canonical.clone());
        }
        if let Ok(mut exp) = self.explorer.write() {
            *exp = Some(ExplorerTreeModel::open(canonical.clone()));
        }
        if let Ok(mut git) = self.git.write() {
            *git = GitScmService::discover(&canonical);
        }
        self.tasks.detect_workspace_tasks(&canonical);
        if let Ok(Some(saved_theme)) = self
            .storage
            .get(StorageScope::Global, ACTIVE_THEME_STORAGE_KEY)
        {
            if let Ok(mut themes) = self.themes.write() {
                themes.set_active(&saved_theme);
            }
        }
    }

    /// Opens a file on disk into an editor tab with automatic language detection.
    pub fn open_file_from_disk(&self, path: &Path) -> Result<Uri, WorkbenchError> {
        let canonical = normalize_fs_path(path);
        let uri = Uri::file(&canonical);
        let already_open = self
            .models
            .read()
            .map(|m| m.contains_key(&uri))
            .unwrap_or(false);
        if already_open {
            if let Ok(mut layout) = self.layout.write() {
                let label = file_label(&uri);
                layout.open_tab(uri.clone(), label);
            }
            return Ok(uri);
        }
        let content = fs::read_to_string(&canonical)?;
        let lang = detect_language_id(&canonical);
        self.open_text_document(uri.clone(), lang, &content);
        Ok(uri)
    }

    /// Opens a text document in the Workbench, creating its [`TextModel`] and editor tab.
    pub fn open_text_document(&self, uri: Uri, language_id: &str, content: &str) {
        let label = file_label(&uri);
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

    /// Returns `(text, language_id, is_dirty, version_id)` for an open document.
    pub fn document_snapshot(&self, uri: &Uri) -> Option<(String, String, bool, u64)> {
        let models = self.models.read().ok()?;
        let model = models.get(uri)?;
        Some((
            model.text(),
            model.language_id().to_string(),
            model.is_dirty(),
            model.version_id(),
        ))
    }

    /// Replaces the document text through [`TextModel::apply_edits`] preserving Undo/Redo history.
    pub fn replace_document_text(&self, uri: &Uri, new_text: &str) {
        let mut changed = false;
        if let Ok(mut models) = self.models.write() {
            if let Some(model) = models.get_mut(uri) {
                if model.text() != new_text {
                    let end = model.position_at_end();
                    model.apply_edits(vec![TextEdit {
                        range: Range::new(Position::new(0, 0), end),
                        text: new_text.to_string(),
                    }]);
                    changed = true;
                }
            }
        }
        if changed {
            if let Ok(mut layout) = self.layout.write() {
                layout.set_tab_dirty(uri, true);
            }
        }
    }

    /// Applies targeted [`TextEdit`]s (e.g. from `MainThreadBulkEdits` or LSP formatting)
    /// directly onto an open [`TextModel`].
    pub fn apply_document_edits(&self, uri: &Uri, edits: Vec<TextEdit>) {
        if edits.is_empty() {
            return;
        }
        let mut applied = false;
        if let Ok(mut models) = self.models.write() {
            if let Some(model) = models.get_mut(uri) {
                model.apply_edits(edits);
                applied = true;
            }
        }
        if applied {
            if let Ok(mut layout) = self.layout.write() {
                layout.set_tab_dirty(uri, true);
            }
        }
    }

    pub fn undo_document(&self, uri: &Uri) -> bool {
        if let Ok(mut models) = self.models.write() {
            if let Some(model) = models.get_mut(uri) {
                return model.undo().is_some();
            }
        }
        false
    }

    pub fn redo_document(&self, uri: &Uri) -> bool {
        if let Ok(mut models) = self.models.write() {
            if let Some(model) = models.get_mut(uri) {
                return model.redo().is_some();
            }
        }
        false
    }

    /// Saves an open `file://` document to disk and clears its dirty badge.
    pub fn save_document(&self, uri: &Uri) -> Result<(), WorkbenchError> {
        let text = self
            .models
            .read()
            .ok()
            .and_then(|m| m.get(uri).map(TextModel::text));
        let Some(text) = text else {
            return Ok(());
        };
        if uri.scheme() == "file" {
            let path = PathBuf::from(uri.fs_path());
            fs::write(&path, text)?;
        }
        if let Ok(mut models) = self.models.write() {
            if let Some(model) = models.get_mut(uri) {
                model.mark_saved();
            }
        }
        if let Ok(mut layout) = self.layout.write() {
            layout.set_tab_dirty(uri, false);
        }
        if let Ok(mut notifs) = self.notifications.write() {
            notifs.info(format!("Saved {}", file_label(uri)));
        }
        Ok(())
    }

    pub fn close_document(&self, uri: &Uri) {
        if let Ok(mut layout) = self.layout.write() {
            layout.close_tab(uri);
        }
        if let Ok(mut models) = self.models.write() {
            models.remove(uri);
        }
    }

    /// Switches active Color Theme and persists it to [`StorageService`].
    pub fn set_active_theme(&self, theme_id: &str) -> bool {
        let ok = self
            .themes
            .write()
            .map(|mut t| t.set_active(theme_id))
            .unwrap_or(false);
        if ok {
            let _ = self
                .storage
                .set(StorageScope::Global, ACTIVE_THEME_STORAGE_KEY, theme_id);
        }
        ok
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

        // 2. Register contributed keybindings into KeybindingResolver (selecting OS-specific key).
        for kb in &loaded.contributes.keybindings {
            let os_key = if cfg!(target_os = "macos") {
                kb.mac.as_deref().unwrap_or(&kb.key)
            } else if cfg!(target_os = "windows") {
                kb.win.as_deref().unwrap_or(&kb.key)
            } else {
                kb.linux.as_deref().unwrap_or(&kb.key)
            };
            if !os_key.trim().is_empty() {
                self.keybindings.register(KeybindingEntry {
                    key: os_key.to_string(),
                    command: kb.command.clone(),
                    when: kb.when.clone(),
                    source: loaded.manifest.extension_id.clone(),
                });
            }
        }

        // 3. Load AOT-compiled Tier 0 assets (`assets/tier0.compiled.json`) natively with zero JS.
        let tier0_path = loaded.rvx_dir.join("assets").join("tier0.compiled.json");
        if let Ok(bytes) = fs::read(&tier0_path) {
            if let Ok(assets) = serde_json::from_slice::<CompiledTier0Assets>(&bytes) {
                let saved_theme = self
                    .storage
                    .get(StorageScope::Global, ACTIVE_THEME_STORAGE_KEY)
                    .ok()
                    .flatten();

                if let Ok(mut themes) = self.themes.write() {
                    for compiled in assets.color_themes {
                        let id = compiled.id.clone();
                        themes.register(ColorTheme {
                            id: compiled.id,
                            label: compiled.label,
                            ui_theme: compiled.ui_theme,
                            colors: compiled.colors,
                            token_colors: compiled.token_colors,
                        });
                        if saved_theme.as_deref() == Some(id.as_str()) {
                            themes.set_active(&id);
                        }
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

/// Maps common file extensions to canonical VS Code language IDs.
pub fn detect_language_id(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("rs") => "rust",
        Some("ts") => "typescript",
        Some("tsx") => "typescriptreact",
        Some("js" | "mjs" | "cjs") => "javascript",
        Some("jsx") => "javascriptreact",
        Some("json" | "jsonc") => "json",
        Some("toml") => "toml",
        Some("md" | "markdown") => "markdown",
        Some("mdx") => "mdx",
        Some("py") => "python",
        Some("go") => "go",
        Some("c" | "h") => "c",
        Some("cpp" | "cc" | "cxx" | "hpp") => "cpp",
        Some("html" | "htm") => "html",
        Some("css") => "css",
        Some("yaml" | "yml") => "yaml",
        Some("sh" | "bash") => "shellscript",
        Some("ps1") => "powershell",
        _ => "plaintext",
    }
}

fn file_label(uri: &Uri) -> String {
    uri.path()
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("Untitled")
        .to_string()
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
