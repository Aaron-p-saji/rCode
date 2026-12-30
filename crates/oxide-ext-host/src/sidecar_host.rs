//! Tier 4 Isolated N-API Sidecar Extension Host (`SidecarNapiHostBackend`, T051 / ADR-0007 / ADR-0015).
//!
//! Runs extensions carrying unmapped `.node` C++ native addons in a **strictly separate**
//! supervised OS child process speaking OxideCode's identical 13-byte binary `oxide-rpc`
//! protocol. If a third-party `.node` binary segfaults, neither the Rust Workbench nor
//! Tier 2/3 extensions crash, and the watchdog automatically respawns the sidecar.

use crate::js_shim::OXIDE_EXT_HOST_RUNTIME_CJS;
use crate::process_host::{absolutize_for_node, resolve_js_entrypoint};
use crate::runtime::{ExtensionHostError, ExtensionRuntimeBackend, LoadedExtension};
use async_trait::async_trait;
use oxide_base::CancellationToken;
use oxide_rpc::{ExtHostContextId, RpcPeer, RpcRouter};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

static NEXT_SIDECAR_BOOTSTRAP_SEQ: AtomicU64 = AtomicU64::new(1);
use tokio::process::{Child, Command};
use tokio::sync::Mutex;
use tracing::{info, warn};

struct RunningSidecar {
    child: Child,
    pid: u64,
    peer: RpcPeer,
    _bootstrap_script: PathBuf,
}

/// Dedicated isolated OS process host for Tier 4 unmapped `.node` native-addon extensions.
pub struct SidecarNapiHostBackend {
    runtime_program: String,
    rpc_router: Arc<RpcRouter>,
    worker: Mutex<Option<RunningSidecar>>,
    restart_count: AtomicU64,
}

impl SidecarNapiHostBackend {
    /// Creates a Tier 4 N-API sidecar supervisor (`OXIDE_NAPI_SIDECAR_RUNTIME` or `"node"`).
    pub fn new(rpc_router: Arc<RpcRouter>) -> Self {
        let runtime_program = std::env::var("OXIDE_NAPI_SIDECAR_RUNTIME")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "node".to_string());
        Self {
            runtime_program,
            rpc_router,
            worker: Mutex::new(None),
            restart_count: AtomicU64::new(0),
        }
    }

    pub fn restart_count(&self) -> u64 {
        self.restart_count.load(Ordering::Relaxed)
    }

    /// Returns the OS PID of the currently active Tier 4 sidecar process, if running.
    pub async fn worker_pid(&self) -> Option<u64> {
        let guard = self.worker.lock().await;
        guard
            .as_ref()
            .filter(|w| !w.peer.is_closed())
            .map(|w| w.pid)
    }

    /// Ensures the isolated Tier 4 sidecar process is online, automatically respawning on crash.
    pub async fn ensure_peer(&self) -> Result<RpcPeer, ExtensionHostError> {
        let mut guard = self.worker.lock().await;
        if let Some(existing) = guard.as_ref() {
            if !existing.peer.is_closed() {
                return Ok(existing.peer.clone());
            }
            warn!("Tier 4 N-API sidecar crashed or disconnected; respawning isolated sidecar");
            self.restart_count.fetch_add(1, Ordering::Relaxed);
        }

        let seq = NEXT_SIDECAR_BOOTSTRAP_SEQ.fetch_add(1, Ordering::Relaxed);
        let bootstrap_path = std::env::temp_dir().join(format!(
            "oxide-napi-sidecar-{}-{}-{}.cjs",
            std::process::id(),
            self.restart_count.load(Ordering::Relaxed),
            seq
        ));
        std::fs::write(&bootstrap_path, OXIDE_EXT_HOST_RUNTIME_CJS)?;

        let mut cmd = Command::new(&self.runtime_program);
        cmd.arg(&bootstrap_path)
            .env("OXIDE_NAPI_SIDECAR", "1")
            .env("OXIDE_EXT_HOST_TIER", "4")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(true);

        let mut child = cmd
            .spawn()
            .map_err(|err| ExtensionHostError::ActivationFailed {
                id: "oxide-napi-sidecar".into(),
                reason: format!(
                    "failed to spawn Tier 4 N-API sidecar '{}': {err}",
                    self.runtime_program
                ),
            })?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| ExtensionHostError::ActivationFailed {
                id: "oxide-napi-sidecar".into(),
                reason: "sidecar stdin pipe unavailable".into(),
            })?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| ExtensionHostError::ActivationFailed {
                id: "oxide-napi-sidecar".into(),
                reason: "sidecar stdout pipe unavailable".into(),
            })?;

        let peer = RpcPeer::from_split(stdout, stdin, Arc::clone(&self.rpc_router));
        let pong = peer
            .call(
                ExtHostContextId::ExtHostExtensionService as u16,
                "$ping",
                vec![],
                CancellationToken::none(),
            )
            .await
            .map_err(|err| ExtensionHostError::ActivationFailed {
                id: "oxide-napi-sidecar".into(),
                reason: format!("Tier 4 sidecar handshake ping failed: {err}"),
            })?;

        let pid = pong["pid"].as_u64().unwrap_or(0);
        info!(
            runtime = %self.runtime_program,
            sidecar_pid = pid,
            "Isolated Tier 4 N-API sidecar process online over 13-byte binary oxide-rpc"
        );

        let peer_clone = peer.clone();
        *guard = Some(RunningSidecar {
            child,
            pid,
            peer,
            _bootstrap_script: bootstrap_path,
        });
        Ok(peer_clone)
    }

    /// Executes a command hosted inside the isolated Tier 4 N-API sidecar process.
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

    /// Force-terminates the sidecar child process (useful for watchdog/crash-isolation tests).
    pub async fn kill_worker(&self) {
        let mut guard = self.worker.lock().await;
        if let Some(sidecar) = guard.as_mut() {
            let _ = sidecar.child.kill().await;
        }
    }

    /// Gracefully deactivates Tier 4 extensions and terminates the isolated sidecar process.
    pub async fn shutdown(&self) {
        let mut guard = self.worker.lock().await;
        if let Some(mut sidecar) = guard.take() {
            let _ = sidecar
                .peer
                .call(
                    ExtHostContextId::ExtHostExtensionService as u16,
                    "$deactivateAll",
                    vec![],
                    CancellationToken::none(),
                )
                .await;
            let _ = sidecar.child.kill().await;
        }
    }
}

#[async_trait]
impl ExtensionRuntimeBackend for SidecarNapiHostBackend {
    fn backend_name(&self) -> &'static str {
        "isolated-tier4-napi-sidecar"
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
                reason: "Tier 4 extension has no main entrypoint".into(),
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
                "tier": 4,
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
            native_addons = ?ext.manifest.capabilities.unmapped_native_addons,
            trigger = trigger_event,
            "Activated Tier 4 native-addon extension inside isolated N-API sidecar"
        );
        Ok(())
    }

    async fn deactivate(&self, _extension_id: &str) -> Result<(), ExtensionHostError> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ProcessJsHostBackend;
    use oxide_ext_converter::{
        CapabilityManifest, CompiledContributes, ExecutionTier, RvxManifest, RVX_SCHEMA_VERSION,
    };
    use oxide_platform::UntrustedWorkspaceSupport;
    use oxide_rpc::MainContextId;
    use std::sync::Mutex as StdMutex;

    #[tokio::test]
    async fn tier4_sidecar_runs_in_separate_pid_and_respawns_after_crash() {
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
        std::fs::write(
            ext_dir.join("extension.js"),
            r##"
            const vscode = require('vscode');
            exports.activate = (ctx) => {
                ctx.subscriptions.push(
                    vscode.commands.registerCommand('tier4.envCheck', () => ({
                        isSidecar: process.env.OXIDE_NAPI_SIDECAR === '1',
                        tier: process.env.OXIDE_EXT_HOST_TIER,
                        pid: process.pid,
                    }))
                );
            };
            "##,
        )
        .expect("write");

        let router = Arc::new(RpcRouter::new());
        router.register_proxy(
            MainContextId::MainThreadCommands as u16,
            Arc::new(|_m, _a, _t| Box::pin(async { Ok(Value::Null) })),
        );

        let std_host = ProcessJsHostBackend::new(Arc::clone(&router));
        let sidecar = SidecarNapiHostBackend::new(Arc::clone(&router));

        let loaded = LoadedExtension {
            rvx_dir: tmp.path().to_path_buf(),
            manifest: RvxManifest {
                schema_version: RVX_SCHEMA_VERSION,
                extension_id: "acme.native-sidecar".into(),
                publisher: "acme".into(),
                name: "native-sidecar".into(),
                display_name: "Acme Native".into(),
                version: "1.0.0".into(),
                description: String::new(),
                license: None,
                target_platform: "win32-x64".into(),
                vsix_sha256: "xyz".into(),
                converted_at: chrono::Utc::now(),
                execution_tier: ExecutionTier::Tier4NativeAddon,
                untrusted_workspace_support: UntrustedWorkspaceSupport::Unsupported,
                entrypoint_main: Some("./extension.js".into()),
                entrypoint_browser: None,
                shim_wrapper: None,
                activation_events: vec!["onCommand:tier4.envCheck".into()],
                extension_dependencies: vec![],
                extension_pack: vec![],
                capabilities: CapabilityManifest::default(),
            },
            contributes: CompiledContributes::default(),
            state: crate::ExtensionState::Installed,
        };

        // Ensure standard JS worker and Tier 4 sidecar have distinct OS PIDs.
        let std_peer = std_host.ensure_peer().await.expect("std peer");
        let std_pong = std_peer
            .call(
                ExtHostContextId::ExtHostExtensionService as u16,
                "$ping",
                vec![],
                CancellationToken::none(),
            )
            .await
            .expect("std ping");

        sidecar
            .activate(&loaded, "onCommand:tier4.envCheck")
            .await
            .expect("activate tier4");
        let res = sidecar
            .execute_command("tier4.envCheck", vec![], CancellationToken::none())
            .await
            .expect("exec");

        assert_eq!(res["isSidecar"], true);
        assert_eq!(res["tier"], "4");
        assert_ne!(res["pid"], std_pong["pid"]);

        // Simulate native addon crash (SIGKILL) and verify watchdog respawns cleanly.
        let first_pid = sidecar.worker_pid().await.expect("pid 1");
        sidecar.kill_worker().await;
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
        let _ = sidecar.ensure_peer().await.expect("respawn");
        let second_pid = sidecar.worker_pid().await.expect("pid 2");
        assert_ne!(first_pid, second_pid);
        assert!(sidecar.restart_count() >= 1);

        sidecar.shutdown().await;
        std_host.shutdown().await;
    }

    #[tokio::test]
    async fn known_native_replacements_intercept_keytar_ripgrep_oniguruma_and_node_pty() {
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
        std::fs::write(
            ext_dir.join("extension.js"),
            r##"
            const vscode = require('vscode');
            const keytar = require('keytar');
            const rg = require('@vscode/ripgrep');
            const onig = require('vscode-oniguruma');
            const pty = require('node-pty');
            exports.activate = (ctx) => {
                ctx.subscriptions.push(
                    vscode.commands.registerCommand('native.testAll', async () => {
                        await keytar.setPassword('oxide-svc', 'alice', 'tok-123');
                        const pw = await keytar.getPassword('oxide-svc', 'alice');
                        const hits = await rg.search('/ws', 'PieceTree', {});
                        await onig.loadWASM();
                        const scanner = new onig.OnigScanner(['fn\\s+(\\w+)']);
                        const m = scanner.findNextMatchSync('pub fn demo() {}', 0);
                        const term = pty.spawn('sh', [], { cols: 80, rows: 24 });
                        return {
                            pw,
                            rgPath: rg.rgPath,
                            hitsCount: hits.length,
                            onigMatched: !!m && m.captureIndices[0].start === 4,
                            hasPtyWrite: typeof term.write === 'function',
                        };
                    })
                );
            };
            "##,
        )
        .expect("write");

        let router = Arc::new(RpcRouter::new());
        let vault: Arc<StdMutex<std::collections::HashMap<String, String>>> =
            Arc::new(StdMutex::new(std::collections::HashMap::new()));

        router.register_proxy(
            MainContextId::MainThreadCommands as u16,
            Arc::new(|_m, _a, _t| Box::pin(async { Ok(Value::Null) })),
        );
        {
            let v = Arc::clone(&vault);
            router.register_proxy(
                MainContextId::MainThreadSecretState as u16,
                Arc::new(move |method, args, _t| {
                    let v = Arc::clone(&v);
                    Box::pin(async move {
                        let k = format!(
                            "{}:{}",
                            args.first().and_then(Value::as_str).unwrap_or(""),
                            args.get(1).and_then(Value::as_str).unwrap_or("")
                        );
                        match method.as_str() {
                            "$setPassword" => {
                                let val = args
                                    .get(2)
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string();
                                if let Ok(mut g) = v.lock() {
                                    g.insert(k, val);
                                }
                                Ok(Value::Null)
                            }
                            "$getPassword" => {
                                let res = v.lock().ok().and_then(|g| g.get(&k).cloned());
                                Ok(res.map(Value::String).unwrap_or(Value::Null))
                            }
                            _ => Ok(Value::Null),
                        }
                    })
                }),
            );
        }
        router.register_proxy(
            MainContextId::MainThreadNativeOps as u16,
            Arc::new(|method, _args, _t| {
                Box::pin(async move {
                    match method.as_str() {
                        "$ripgrepSearch" => Ok(json!([{ "path": "lib.rs", "line": 1 }])),
                        "$ptySpawn" => Ok(json!(7)),
                        _ => Ok(Value::Null),
                    }
                })
            }),
        );

        let host = ProcessJsHostBackend::new(router);
        let loaded = LoadedExtension {
            rvx_dir: tmp.path().to_path_buf(),
            manifest: RvxManifest {
                schema_version: RVX_SCHEMA_VERSION,
                extension_id: "acme.native-replacements".into(),
                publisher: "acme".into(),
                name: "native-replacements".into(),
                display_name: "Native Replacements".into(),
                version: "1.0.0".into(),
                description: String::new(),
                license: None,
                target_platform: "universal".into(),
                vsix_sha256: "def".into(),
                converted_at: chrono::Utc::now(),
                execution_tier: ExecutionTier::Tier3NodeRuntime,
                untrusted_workspace_support: UntrustedWorkspaceSupport::Supported,
                entrypoint_main: Some("./extension.js".into()),
                entrypoint_browser: None,
                shim_wrapper: None,
                activation_events: vec!["onCommand:native.testAll".into()],
                extension_dependencies: vec![],
                extension_pack: vec![],
                capabilities: CapabilityManifest::default(),
            },
            contributes: CompiledContributes::default(),
            state: crate::ExtensionState::Installed,
        };

        host.activate(&loaded, "onCommand:native.testAll")
            .await
            .expect("activate");
        let res = host
            .execute_command("native.testAll", vec![], CancellationToken::none())
            .await
            .expect("exec");

        assert_eq!(res["pw"], "tok-123");
        assert_eq!(res["rgPath"], "oxide-native-ripgrep");
        assert_eq!(res["hitsCount"], 1);
        assert_eq!(res["onigMatched"], true);
        assert_eq!(res["hasPtyWrite"], true);

        host.shutdown().await;
    }
}
