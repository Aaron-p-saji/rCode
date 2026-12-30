//! Isolated OS-process JS Extension Host backend (`ProcessJsHostBackend`, T041-T042 / ADR-0014).
//!
//! Spawns a dedicated isolated JS child worker running [`crate::OXIDE_EXT_HOST_RUNTIME_CJS`]
//! connected via our 13-byte binary [`RpcPeer`] over stdio pipes, with watchdog crash detection
//! and automatic respawn.

use crate::js_shim::OXIDE_EXT_HOST_RUNTIME_CJS;
use crate::runtime::{ExtensionHostError, ExtensionRuntimeBackend, LoadedExtension};
use async_trait::async_trait;
use oxide_base::{CancellationToken, Uri};
use oxide_rpc::{ExtHostContextId, RpcPeer, RpcRouter};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

static NEXT_EXT_HOST_BOOTSTRAP_SEQ: AtomicU64 = AtomicU64::new(1);
use tokio::process::{Child, Command};
use tokio::sync::Mutex;
use tracing::{info, warn};

struct RunningWorker {
    _child: Child,
    peer: RpcPeer,
    _bootstrap_script: PathBuf,
}

/// Supervised isolated JS Extension Host worker speaking 13-byte binary `oxide-rpc`.
pub struct ProcessJsHostBackend {
    runtime_program: String,
    rpc_router: Arc<RpcRouter>,
    worker: Mutex<Option<RunningWorker>>,
}

impl ProcessJsHostBackend {
    /// Creates a supervised host using `OXIDE_JS_RUNTIME` env var or default `"node"`.
    pub fn new(rpc_router: Arc<RpcRouter>) -> Self {
        let runtime_program = std::env::var("OXIDE_JS_RUNTIME")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "node".to_string());
        Self {
            runtime_program,
            rpc_router,
            worker: Mutex::new(None),
        }
    }

    /// Ensures the isolated child JS worker is running and healthy, automatically respawning on crash.
    pub async fn ensure_peer(&self) -> Result<RpcPeer, ExtensionHostError> {
        let mut guard = self.worker.lock().await;
        if let Some(existing) = guard.as_ref() {
            if !existing.peer.is_closed() {
                return Ok(existing.peer.clone());
            }
            warn!("Isolated Extension Host worker disconnected; respawning via watchdog");
        }

        let seq = NEXT_EXT_HOST_BOOTSTRAP_SEQ.fetch_add(1, Ordering::Relaxed);
        let bootstrap_path = std::env::temp_dir().join(format!(
            "oxide-ext-host-runtime-{}-{}.cjs",
            std::process::id(),
            seq
        ));
        std::fs::write(&bootstrap_path, OXIDE_EXT_HOST_RUNTIME_CJS)?;

        let mut cmd = Command::new(&self.runtime_program);
        cmd.arg(&bootstrap_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(true);

        let mut child = cmd
            .spawn()
            .map_err(|err| ExtensionHostError::ActivationFailed {
                id: "oxide-ext-host".into(),
                reason: format!(
                    "failed to spawn JS runtime '{}': {err}",
                    self.runtime_program
                ),
            })?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| ExtensionHostError::ActivationFailed {
                id: "oxide-ext-host".into(),
                reason: "child stdin pipe unavailable".into(),
            })?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| ExtensionHostError::ActivationFailed {
                id: "oxide-ext-host".into(),
                reason: "child stdout pipe unavailable".into(),
            })?;

        let peer = RpcPeer::from_split(stdout, stdin, Arc::clone(&self.rpc_router));

        // Watchdog handshake ping over real 13-byte binary oxide-rpc.
        let pong = peer
            .call(
                ExtHostContextId::ExtHostExtensionService as u16,
                "$ping",
                vec![],
                CancellationToken::none(),
            )
            .await
            .map_err(|err| ExtensionHostError::ActivationFailed {
                id: "oxide-ext-host".into(),
                reason: format!("ExtHost handshake ping failed: {err}"),
            })?;

        info!(
            runtime = %self.runtime_program,
            worker_pid = %pong["pid"],
            "Isolated JS Extension Host process online over 13-byte binary oxide-rpc"
        );

        let peer_clone = peer.clone();
        *guard = Some(RunningWorker {
            _child: child,
            peer,
            _bootstrap_script: bootstrap_path,
        });
        Ok(peer_clone)
    }

    /// Executes a command registered inside the isolated JS Extension Host.
    pub async fn execute_command(
        &self,
        command_id: &str,
        args: Vec<Value>,
        token: CancellationToken,
    ) -> Result<Value, ExtensionHostError> {
        let peer = self.ensure_peer().await?;
        peer.call(
            ExtHostContextId::ExtHostCommands as u16,
            "$executeContributedCommand",
            vec![json!(command_id), Value::Array(args)],
            token,
        )
        .await
        .map_err(|e| ExtensionHostError::ActivationFailed {
            id: command_id.to_string(),
            reason: e.to_string(),
        })
    }

    /// Synchronizes an opened document into `vscode.workspace.textDocuments`.
    pub async fn notify_document_opened(
        &self,
        uri: &Uri,
        language_id: &str,
        version: u64,
        text: &str,
    ) -> Result<(), ExtensionHostError> {
        let peer = self.ensure_peer().await?;
        let _ = peer
            .call(
                ExtHostContextId::ExtHostDocuments as u16,
                "$acceptModelAdded",
                vec![json!({
                    "uri": uri.to_components(),
                    "languageId": language_id,
                    "version": version,
                    "text": text,
                    "isDirty": false
                })],
                CancellationToken::none(),
            )
            .await;
        Ok(())
    }

    /// Initializes `vscode.workspace.workspaceFolders` inside the isolated JS Extension Host.
    pub async fn initialize_workspace(
        &self,
        uri: &Uri,
        name: &str,
    ) -> Result<(), ExtensionHostError> {
        let peer = self.ensure_peer().await?;
        let _ = peer
            .call(
                ExtHostContextId::ExtHostWorkspace as u16,
                "$initializeWorkspace",
                vec![json!([{
                    "uri": uri.to_components(),
                    "name": name,
                }])],
                CancellationToken::none(),
            )
            .await;
        Ok(())
    }

    /// Resolves a registered `vscode.window.registerWebviewViewProvider(viewId, ...)` inside the
    /// JS Extension Host so the extension populates `webviewView.webview.html` and message handlers.
    pub async fn resolve_webview_view(
        &self,
        view_id: &str,
        handle: &str,
        title: &str,
    ) -> Result<bool, ExtensionHostError> {
        let peer = self.ensure_peer().await?;
        let res = peer
            .call(
                ExtHostContextId::ExtHostWebviews as u16,
                "$resolveWebviewView",
                vec![json!(view_id), json!(handle), json!(title)],
                CancellationToken::none(),
            )
            .await
            .map_err(|e| ExtensionHostError::ActivationFailed {
                id: view_id.to_string(),
                reason: e.to_string(),
            })?;
        Ok(res
            .get("resolved")
            .and_then(Value::as_bool)
            .unwrap_or(false))
    }

    /// Delivers a `window.acquireVsCodeApi().postMessage(msg)` payload from WebView2 to ExtHost.
    pub async fn post_message_to_webview(
        &self,
        handle: &str,
        message: Value,
    ) -> Result<(), ExtensionHostError> {
        let peer = self.ensure_peer().await?;
        let _ = peer
            .call(
                ExtHostContextId::ExtHostWebviews as u16,
                "$onMessage",
                vec![json!(handle), message],
                CancellationToken::none(),
            )
            .await;
        Ok(())
    }

    /// Synchronizes document edits into `vscode.workspace.onDidChangeTextDocument`.
    pub async fn notify_document_changed(
        &self,
        uri: &Uri,
        version: u64,
        text: &str,
    ) -> Result<(), ExtensionHostError> {
        let peer = self.ensure_peer().await?;
        let _ = peer
            .call(
                ExtHostContextId::ExtHostDocuments as u16,
                "$acceptModelChanged",
                vec![json!(uri.to_components()), json!(version), json!(text)],
                CancellationToken::none(),
            )
            .await;
        Ok(())
    }

    /// Queries an extension-registered Hover provider over binary RPC.
    pub async fn provide_hover(
        &self,
        handle: u32,
        uri: &Uri,
        line: u32,
        character: u32,
        token: CancellationToken,
    ) -> Result<Value, ExtensionHostError> {
        let peer = self.ensure_peer().await?;
        peer.call(
            ExtHostContextId::ExtHostLanguageFeatures as u16,
            "$provideHover",
            vec![
                json!(handle),
                json!(uri.to_components()),
                json!({ "line": line, "character": character }),
            ],
            token,
        )
        .await
        .map_err(|e| ExtensionHostError::ActivationFailed {
            id: format!("hover:{handle}"),
            reason: e.to_string(),
        })
    }

    /// Queries an extension-registered CompletionItemProvider over binary RPC.
    pub async fn provide_completions(
        &self,
        handle: u32,
        uri: &Uri,
        line: u32,
        character: u32,
        token: CancellationToken,
    ) -> Result<Value, ExtensionHostError> {
        let peer = self.ensure_peer().await?;
        peer.call(
            ExtHostContextId::ExtHostLanguageFeatures as u16,
            "$provideCompletionItems",
            vec![
                json!(handle),
                json!(uri.to_components()),
                json!({ "line": line, "character": character }),
            ],
            token,
        )
        .await
        .map_err(|e| ExtensionHostError::ActivationFailed {
            id: format!("completion:{handle}"),
            reason: e.to_string(),
        })
    }

    /// Gracefully deactivates all extensions and terminates the isolated child worker.
    pub async fn shutdown(&self) {
        let mut guard = self.worker.lock().await;
        if let Some(worker) = guard.take() {
            let _ = worker
                .peer
                .call(
                    ExtHostContextId::ExtHostExtensionService as u16,
                    "$deactivateAll",
                    vec![],
                    CancellationToken::none(),
                )
                .await;
        }
    }
}

#[async_trait]
impl ExtensionRuntimeBackend for ProcessJsHostBackend {
    fn backend_name(&self) -> &'static str {
        "isolated-js-process-host"
    }

    async fn activate(
        &self,
        ext: &LoadedExtension,
        trigger_event: &str,
    ) -> Result<(), ExtensionHostError> {
        let entry_rel = ext
            .manifest
            .entrypoint_main
            .as_deref()
            .or(ext.manifest.entrypoint_browser.as_deref())
            .ok_or_else(|| ExtensionHostError::ActivationFailed {
                id: ext.manifest.extension_id.clone(),
                reason: "extension has no main/browser entrypoint".into(),
            })?;

        let raw_ext_dir = ext.rvx_dir.join("payload").join("extension");
        let ext_dir = absolutize_for_node(&raw_ext_dir);
        let entry_path = absolutize_for_node(&resolve_js_entrypoint(&ext_dir, entry_rel));
        let peer = self.ensure_peer().await?;

        peer.call(
            ExtHostContextId::ExtHostExtensionService as u16,
            "$activateExtension",
            vec![json!({
                "extensionId": ext.manifest.extension_id,
                "extensionPath": ext_dir.display().to_string(),
                "entryPath": entry_path.display().to_string(),
                "triggerEvent": trigger_event,
            })],
            CancellationToken::none(),
        )
        .await
        .map_err(|err| ExtensionHostError::ActivationFailed {
            id: ext.manifest.extension_id.clone(),
            reason: err.to_string(),
        })?;

        info!(
            extension = %ext.manifest.extension_id,
            trigger = trigger_event,
            "Activated VS Code JS extension inside isolated ProcessJsHostBackend"
        );
        Ok(())
    }

    async fn deactivate(&self, _extension_id: &str) -> Result<(), ExtensionHostError> {
        Ok(())
    }
}

pub(crate) fn resolve_js_entrypoint(ext_dir: &std::path::Path, entry_rel: &str) -> PathBuf {
    let trimmed = entry_rel.trim_start_matches("./");
    let direct = ext_dir.join(trimmed);
    if direct.is_file() {
        return direct;
    }
    let with_js = ext_dir.join(format!("{trimmed}.js"));
    if with_js.is_file() {
        return with_js;
    }
    direct
}

/// Converts a potentially relative path into a clean OS absolute path without Windows `\\?\` prefix
/// so Node.js `require(entryPath)` resolves the exact module regardless of bootstrapper temp dir.
pub(crate) fn absolutize_for_node(path: &std::path::Path) -> PathBuf {
    let abs = std::fs::canonicalize(path).unwrap_or_else(|_| {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()
                .map(|cwd| cwd.join(path))
                .unwrap_or_else(|_| path.to_path_buf())
        }
    });
    let s = abs.to_string_lossy();
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        abs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxide_ext_converter::{
        CapabilityManifest, CompiledContributes, ExecutionTier, RvxManifest, RVX_SCHEMA_VERSION,
    };
    use oxide_platform::UntrustedWorkspaceSupport;
    use oxide_rpc::MainContextId;
    use std::sync::Mutex as StdMutex;

    #[tokio::test]
    async fn real_vscode_js_extension_executes_over_binary_rpc() {
        // Verify host has `node` available before executing real JS subprocess test.
        if std::process::Command::new("node")
            .arg("--version")
            .output()
            .is_err()
        {
            return;
        }

        let tmp = tempfile::tempdir().expect("tempdir");
        let ext_dir = tmp.path().join("payload").join("extension");
        std::fs::create_dir_all(&ext_dir).expect("mkdir");

        // Write a real VS Code CommonJS extension calling `require('vscode')`.
        std::fs::write(
            ext_dir.join("extension.js"),
            r##"
            const vscode = require('vscode');
            exports.activate = function(context) {
                const diags = vscode.languages.createDiagnosticCollection('oxide-lint');
                diags.set(vscode.Uri.file('/workspace/main.rs'), [
                    new vscode.Diagnostic(new vscode.Range(0, 0, 0, 5), 'Sample OxideCode lint', vscode.DiagnosticSeverity.Warning)
                ]);
                context.subscriptions.push(diags);

                const hoverSub = vscode.languages.registerHoverProvider('rust', {
                    provideHover(doc, pos) {
                        return new vscode.Hover(new vscode.MarkdownString('**OxideHover** at line ' + pos.line));
                    }
                });
                context.subscriptions.push(hoverSub);

                const cmd = vscode.commands.registerCommand('acme.hello', async (name) => {
                    await vscode.window.showInformationMessage('Hello from JS ext: ' + name);
                    return { ok: true, greeting: 'hi ' + name };
                });
                context.subscriptions.push(cmd);
            };
            "##,
        )
        .expect("write extension.js");

        let router = Arc::new(RpcRouter::new());
        let received_messages: Arc<StdMutex<Vec<String>>> = Arc::new(StdMutex::new(Vec::new()));
        let received_diags: Arc<StdMutex<usize>> = Arc::new(StdMutex::new(0));
        let hover_handle: Arc<StdMutex<Option<u32>>> = Arc::new(StdMutex::new(None));

        router.register_proxy(
            MainContextId::MainThreadCommands as u16,
            Arc::new(|_m, _a, _t| Box::pin(async { Ok(Value::Null) })),
        );
        {
            let msgs = Arc::clone(&received_messages);
            router.register_proxy(
                MainContextId::MainThreadMessageService as u16,
                Arc::new(move |_m, args, _t| {
                    let msgs = Arc::clone(&msgs);
                    Box::pin(async move {
                        if let Some(txt) = args.get(1).and_then(Value::as_str) {
                            if let Ok(mut g) = msgs.lock() {
                                g.push(txt.to_string());
                            }
                        }
                        Ok(Value::Null)
                    })
                }),
            );
        }
        {
            let diags = Arc::clone(&received_diags);
            router.register_proxy(
                MainContextId::MainThreadDiagnostics as u16,
                Arc::new(move |_m, args, _t| {
                    let diags = Arc::clone(&diags);
                    Box::pin(async move {
                        if let Some(entries) = args.get(1).and_then(Value::as_array) {
                            if let Ok(mut g) = diags.lock() {
                                *g = entries.len();
                            }
                        }
                        Ok(Value::Null)
                    })
                }),
            );
        }
        {
            let hh = Arc::clone(&hover_handle);
            router.register_proxy(
                MainContextId::MainThreadLanguageFeatures as u16,
                Arc::new(move |method, args, _t| {
                    let hh = Arc::clone(&hh);
                    Box::pin(async move {
                        if method == "$registerHoverProvider" {
                            if let Some(h) = args.first().and_then(Value::as_u64) {
                                if let Ok(mut g) = hh.lock() {
                                    *g = Some(h as u32);
                                }
                            }
                        }
                        Ok(Value::Null)
                    })
                }),
            );
        }

        let host = ProcessJsHostBackend::new(router);
        let loaded = LoadedExtension {
            rvx_dir: tmp.path().to_path_buf(),
            manifest: RvxManifest {
                schema_version: RVX_SCHEMA_VERSION,
                extension_id: "acme.hello-ext".into(),
                publisher: "acme".into(),
                name: "hello-ext".into(),
                display_name: "Acme Hello".into(),
                version: "1.0.0".into(),
                description: String::new(),
                license: None,
                target_platform: "universal".into(),
                vsix_sha256: "abc".into(),
                converted_at: chrono::Utc::now(),
                execution_tier: ExecutionTier::Tier2WebJs,
                untrusted_workspace_support: UntrustedWorkspaceSupport::Supported,
                entrypoint_main: Some("./extension.js".into()),
                entrypoint_browser: None,
                shim_wrapper: None,
                activation_events: vec!["onCommand:acme.hello".into()],
                extension_dependencies: vec![],
                extension_pack: vec![],
                capabilities: CapabilityManifest::default(),
            },
            contributes: CompiledContributes::default(),
            state: crate::ExtensionState::Installed,
        };

        host.activate(&loaded, "onCommand:acme.hello")
            .await
            .expect("activate JS extension");

        let res = host
            .execute_command(
                "acme.hello",
                vec![json!("OxideCode")],
                CancellationToken::none(),
            )
            .await
            .expect("execute contributed command");
        assert_eq!(res["ok"], true);
        assert_eq!(res["greeting"], "hi OxideCode");

        // Verify reverse RPC calls arrived from JS into Rust MainThread proxies!
        assert_eq!(
            received_messages.lock().expect("lock").as_slice(),
            &["Hello from JS ext: OxideCode"]
        );
        assert_eq!(*received_diags.lock().expect("lock"), 1);

        // Verify Hover provider invocation over binary RPC!
        let handle = hover_handle
            .lock()
            .expect("lock")
            .expect("hover handle registered");
        let hover = host
            .provide_hover(
                handle,
                &Uri::file("/workspace/main.rs"),
                4,
                2,
                CancellationToken::none(),
            )
            .await
            .expect("hover");
        assert_eq!(hover["contents"][0], "**OxideHover** at line 4");

        host.shutdown().await;
    }

    #[test]
    fn absolutize_for_node_converts_relative_paths_and_strips_verbatim_prefix() {
        let rel = PathBuf::from("Cargo.toml");
        let abs = absolutize_for_node(&rel);
        assert!(abs.is_absolute());
        assert!(!abs.to_string_lossy().starts_with(r"\\?\"));
    }
}
