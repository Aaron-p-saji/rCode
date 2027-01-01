//! Extension Host Supervisor: registers `.rvx` bundles, enforces Workspace Trust,
//! and dispatches lazy `ActivationEvent` triggers to the appropriate tier backend.

use crate::process_host::ProcessJsHostBackend;
use crate::runtime::{
    ExtensionHostError, ExtensionRuntimeBackend, ExtensionState, LoadedExtension,
    NativeTier0Backend,
};
use crate::sidecar_host::SidecarNapiHostBackend;
use oxide_base::{CancellationToken, Uri};
use oxide_ext_converter::{CompiledContributes, ConvertedExtension, ExecutionTier};
use oxide_platform::WorkspaceTrustService;
use oxide_rpc::RpcRouter;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

/// Coordinates all loaded `.rvx` extensions across Tiers 0–5.
pub struct ExtensionHostSupervisor {
    trust: Arc<WorkspaceTrustService>,
    rpc_router: Arc<RpcRouter>,
    tier0: Arc<dyn ExtensionRuntimeBackend>,
    js_host: Arc<ProcessJsHostBackend>,
    sidecar_napi: Arc<SidecarNapiHostBackend>,
    extensions: RwLock<HashMap<String, LoadedExtension>>,
    activation_index: RwLock<HashMap<String, Vec<String>>>,
    revision: AtomicU64,
}

impl ExtensionHostSupervisor {
    pub fn new(trust: Arc<WorkspaceTrustService>, rpc_router: Arc<RpcRouter>) -> Self {
        let js_host = Arc::new(ProcessJsHostBackend::new(Arc::clone(&rpc_router)));
        let sidecar_napi = Arc::new(SidecarNapiHostBackend::new(Arc::clone(&rpc_router)));
        Self {
            trust,
            rpc_router,
            tier0: Arc::new(NativeTier0Backend),
            js_host,
            sidecar_napi,
            extensions: RwLock::new(HashMap::new()),
            activation_index: RwLock::new(HashMap::new()),
            revision: AtomicU64::new(1),
        }
    }

    /// Monotonically increasing revision bumped on every extension register/unregister.
    /// Lets UI caches invalidate in O(1) without locking or cloning extension manifests.
    pub fn extensions_revision(&self) -> u64 {
        self.revision.load(Ordering::Relaxed)
    }

    /// Lock-light count of currently mounted extensions (zero manifest cloning).
    pub fn extension_count(&self) -> usize {
        self.extensions.read().map(|m| m.len()).unwrap_or(0)
    }

    pub fn rpc_router(&self) -> &Arc<RpcRouter> {
        &self.rpc_router
    }

    pub fn js_host(&self) -> &Arc<ProcessJsHostBackend> {
        &self.js_host
    }

    pub fn sidecar_host(&self) -> &Arc<SidecarNapiHostBackend> {
        &self.sidecar_napi
    }

    /// Syncs the open workspace folder into `vscode.workspace.workspaceFolders` on the JS Host.
    pub async fn initialize_workspace_folder(&self, uri: &Uri, name: &str) {
        let _ = self.js_host.initialize_workspace(uri, name).await;
    }

    /// Resolves a WebviewViewProvider (`onView:<view_id>` + `$resolveWebviewView`).
    pub async fn resolve_webview_view(
        &self,
        view_id: &str,
        handle: &str,
        title: &str,
    ) -> Result<bool, ExtensionHostError> {
        let _ = self.activate_by_event(&format!("onView:{view_id}")).await;
        self.js_host
            .resolve_webview_view(view_id, handle, title)
            .await
    }

    /// Forwards a message emitted by a live WebView (`acquireVsCodeApi().postMessage`) to ExtHost.
    pub async fn post_message_to_webview(
        &self,
        handle: &str,
        message: Value,
    ) -> Result<(), ExtensionHostError> {
        self.js_host.post_message_to_webview(handle, message).await
    }

    /// Executes a command contributed by any active JS or Tier 4 Sidecar extension
    /// (auto-activating `onCommand:<id>` first).
    pub async fn execute_extension_command(
        &self,
        command_id: &str,
        args: Vec<Value>,
        token: CancellationToken,
    ) -> Result<Value, ExtensionHostError> {
        let activated = self
            .activate_by_event(&format!("onCommand:{command_id}"))
            .await
            .unwrap_or_default();

        // Check if any extension contributing/activated for this command lives in Tier 4 Sidecar.
        let is_tier4 = self
            .extensions
            .read()
            .map(|map| {
                activated.iter().any(|id| {
                    map.get(id)
                        .map(|e| e.manifest.execution_tier == ExecutionTier::Tier4NativeAddon)
                        .unwrap_or(false)
                }) || map.values().any(|e| {
                    e.manifest.execution_tier == ExecutionTier::Tier4NativeAddon
                        && e.contributes
                            .commands
                            .iter()
                            .any(|c| c.command == command_id)
                })
            })
            .unwrap_or(false);

        if is_tier4 {
            self.sidecar_napi
                .execute_command(command_id, args, token)
                .await
        } else {
            self.js_host.execute_command(command_id, args, token).await
        }
    }

    /// Propagates document open events to the active isolated JS host (if running).
    pub async fn sync_document_opened(
        &self,
        uri: &Uri,
        language_id: &str,
        version: u64,
        text: &str,
    ) {
        let _ = self
            .js_host
            .notify_document_opened(uri, language_id, version, text)
            .await;
    }

    /// Registers a converted `.rvx` extension and indexes all of its activation events.
    pub fn register_converted(
        &self,
        converted: &ConvertedExtension,
    ) -> Result<LoadedExtension, ExtensionHostError> {
        let contributes_path = converted.rvx_dir.join("contributes.compiled.json");
        let contributes: CompiledContributes = if contributes_path.is_file() {
            serde_json::from_slice(&fs::read(&contributes_path)?)?
        } else {
            CompiledContributes::default()
        };

        let ext_id = converted.manifest.extension_id.clone();
        let loaded = LoadedExtension {
            rvx_dir: converted.rvx_dir.clone(),
            manifest: converted.manifest.clone(),
            contributes,
            state: ExtensionState::Installed,
        };

        if let Ok(mut map) = self.extensions.write() {
            map.insert(ext_id.clone(), loaded.clone());
        }
        self.revision.fetch_add(1, Ordering::Relaxed);

        if let Ok(mut idx) = self.activation_index.write() {
            for event in &converted.manifest.activation_events {
                let list = idx.entry(event.clone()).or_default();
                if !list.contains(&ext_id) {
                    list.push(ext_id.clone());
                }
            }
            // VS Code 1.74+ implicit `onView:<id>` activation events for every contributed view
            for views_list in loaded.contributes.views.values() {
                for view in views_list {
                    if !view.id.is_empty() {
                        let ev = format!("onView:{}", view.id);
                        let list = idx.entry(ev).or_default();
                        if !list.contains(&ext_id) {
                            list.push(ext_id.clone());
                        }
                    }
                }
            }
        }

        Ok(loaded)
    }

    /// Activates all extensions subscribed to `event` (e.g., `onCommand:acme.format` or `*`).
    pub async fn activate_by_event(&self, event: &str) -> Result<Vec<String>, ExtensionHostError> {
        let targets: Vec<String> = {
            let mut ids = Vec::new();
            if let Ok(idx) = self.activation_index.read() {
                if let Some(exact) = idx.get(event) {
                    ids.extend(exact.iter().cloned());
                }
                if event != "*" {
                    if let Some(star) = idx.get("*") {
                        for id in star {
                            if !ids.contains(id) {
                                ids.push(id.clone());
                            }
                        }
                    }
                }
            }
            ids
        };

        let mut activated = Vec::new();
        for ext_id in targets {
            self.activate_extension(&ext_id, event).await?;
            activated.push(ext_id);
        }
        Ok(activated)
    }

    /// Activates a specific extension by ID, enforcing Workspace Trust policy first.
    pub async fn activate_extension(
        &self,
        extension_id: &str,
        trigger_event: &str,
    ) -> Result<(), ExtensionHostError> {
        let ext = {
            let map = self
                .extensions
                .read()
                .map_err(|_| ExtensionHostError::ActivationFailed {
                    id: extension_id.to_string(),
                    reason: "extension registry lock poisoned".into(),
                })?;
            map.get(extension_id)
                .cloned()
                .ok_or_else(|| ExtensionHostError::NotFound(extension_id.to_string()))?
        };

        if ext.state == ExtensionState::Active {
            return Ok(());
        }

        // Tier 0 pure declarative extensions are always safe; JS/native tiers enforce Workspace Trust.
        if ext.manifest.execution_tier != ExecutionTier::Tier0Declarative
            && !self
                .trust
                .can_activate_extension(ext.manifest.untrusted_workspace_support)
        {
            return Err(ExtensionHostError::TrustDenied(extension_id.to_string()));
        }

        let backend = self.backend_for_tier(ext.manifest.execution_tier);
        match backend.activate(&ext, trigger_event).await {
            Ok(()) => {
                if let Ok(mut map) = self.extensions.write() {
                    if let Some(entry) = map.get_mut(extension_id) {
                        entry.state = ExtensionState::Active;
                    }
                }
                Ok(())
            }
            Err(err) => {
                if let Ok(mut map) = self.extensions.write() {
                    if let Some(entry) = map.get_mut(extension_id) {
                        entry.state = ExtensionState::Failed(err.to_string());
                    }
                }
                Err(err)
            }
        }
    }

    pub fn list_extensions(&self) -> Vec<LoadedExtension> {
        self.extensions
            .read()
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default()
    }

    /// Unregisters an installed extension from the Extension Host Supervisor (live uninstall).
    pub fn unregister_extension(&self, extension_id: &str) -> bool {
        let removed = self
            .extensions
            .write()
            .map(|mut m| {
                if m.remove(extension_id).is_some() {
                    true
                } else {
                    let key = m
                        .keys()
                        .find(|k| k.eq_ignore_ascii_case(extension_id))
                        .cloned();
                    key.is_some_and(|k| m.remove(&k).is_some())
                }
            })
            .unwrap_or(false);
        if removed {
            self.revision.fetch_add(1, Ordering::Relaxed);
            if let Ok(mut idx) = self.activation_index.write() {
                for ids in idx.values_mut() {
                    ids.retain(|id| !id.eq_ignore_ascii_case(extension_id));
                }
            }
        }
        removed
    }

    fn backend_for_tier(&self, tier: ExecutionTier) -> Arc<dyn ExtensionRuntimeBackend> {
        match tier {
            ExecutionTier::Tier0Declarative => Arc::clone(&self.tier0),
            ExecutionTier::Tier4NativeAddon => {
                let s: Arc<SidecarNapiHostBackend> = Arc::clone(&self.sidecar_napi);
                s
            }
            ExecutionTier::Tier1ToolingWrapper
            | ExecutionTier::Tier2WebJs
            | ExecutionTier::Tier3NodeRuntime
            | ExecutionTier::Tier5WebviewHybrid => {
                let h: Arc<ProcessJsHostBackend> = Arc::clone(&self.js_host);
                h
            }
        }
    }
}
