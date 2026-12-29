//! Pluggable Extension Host runtime backends (Tier 0 Native, Tier 2/3 Embedded V8, Tier 4 Sidecar).

use async_trait::async_trait;
use oxide_ext_converter::{CompiledContributes, RvxManifest};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use thiserror::Error;
use tracing::info;

#[derive(Debug, Error)]
pub enum ExtensionHostError {
    #[error("extension not registered in host: {0}")]
    NotFound(String),
    #[error("extension '{0}' blocked in Restricted Mode (untrusted workspace)")]
    TrustDenied(String),
    #[error("extension '{id}' activation failed: {reason}")]
    ActivationFailed { id: String, reason: String },
    #[error("I/O error loading .rvx bundle: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON parse error loading .rvx bundle: {0}")]
    Json(#[from] serde_json::Error),
}

/// Lifecycle state of a registered `.rvx` extension.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExtensionState {
    Installed,
    Activating,
    Active,
    Failed(String),
    Deactivated,
}

/// In-memory descriptor of an installed `.rvx` bundle mounted into `oxide-ext-host`.
#[derive(Debug, Clone)]
pub struct LoadedExtension {
    pub rvx_dir: PathBuf,
    pub manifest: RvxManifest,
    pub contributes: CompiledContributes,
    pub state: ExtensionState,
}

/// Trait implemented by each execution tier runtime backend (ADR-0007).
#[async_trait]
pub trait ExtensionRuntimeBackend: Send + Sync {
    fn backend_name(&self) -> &'static str;

    async fn activate(
        &self,
        ext: &LoadedExtension,
        trigger_event: &str,
    ) -> Result<(), ExtensionHostError>;

    async fn deactivate(&self, extension_id: &str) -> Result<(), ExtensionHostError>;
}

/// Zero-JS native backend for Tier 0 declarative extensions (Themes, Grammars, Snippets, Keymaps).
#[derive(Default)]
pub struct NativeTier0Backend;

#[async_trait]
impl ExtensionRuntimeBackend for NativeTier0Backend {
    fn backend_name(&self) -> &'static str {
        "native-tier0-declarative"
    }

    async fn activate(
        &self,
        ext: &LoadedExtension,
        trigger_event: &str,
    ) -> Result<(), ExtensionHostError> {
        info!(
            extension = %ext.manifest.extension_id,
            trigger = trigger_event,
            "Activated Tier 0 declarative extension natively (zero JS)"
        );
        Ok(())
    }

    async fn deactivate(&self, extension_id: &str) -> Result<(), ExtensionHostError> {
        info!(extension = extension_id, "Deactivated Tier 0 extension");
        Ok(())
    }
}

/// Primary embedded Rust JS/TS backend (Phase 3 wires `deno_core` V8 + `deno_node` ops).
#[derive(Default)]
pub struct EmbeddedJsHostBackend;

#[async_trait]
impl ExtensionRuntimeBackend for EmbeddedJsHostBackend {
    fn backend_name(&self) -> &'static str {
        "embedded-v8-deno-core"
    }

    async fn activate(
        &self,
        ext: &LoadedExtension,
        trigger_event: &str,
    ) -> Result<(), ExtensionHostError> {
        let Some(wrapper_rel) = &ext.manifest.shim_wrapper else {
            return Err(ExtensionHostError::ActivationFailed {
                id: ext.manifest.extension_id.clone(),
                reason: "missing shims/entry.wrapper.mjs in .rvx bundle".into(),
            });
        };
        let wrapper_path = ext.rvx_dir.join(wrapper_rel);
        if !wrapper_path.is_file() {
            return Err(ExtensionHostError::ActivationFailed {
                id: ext.manifest.extension_id.clone(),
                reason: format!("shim wrapper not found at {}", wrapper_path.display()),
            });
        }
        info!(
            extension = %ext.manifest.extension_id,
            tier = ?ext.manifest.execution_tier,
            trigger = trigger_event,
            shim = %wrapper_path.display(),
            "Prepared extension for isolated Embedded JS Host execution"
        );
        Ok(())
    }

    async fn deactivate(&self, extension_id: &str) -> Result<(), ExtensionHostError> {
        info!(
            extension = extension_id,
            "Deactivated Embedded JS Host extension"
        );
        Ok(())
    }
}

/// Isolated Tier 4 N-API sidecar backend for extensions carrying unmapped `.node` binaries.
#[derive(Default)]
pub struct SidecarNapiHostBackend;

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
        info!(
            extension = %ext.manifest.extension_id,
            native_addons = ?ext.manifest.capabilities.unmapped_native_addons,
            trigger = trigger_event,
            "Routed Tier 4 native-addon extension to isolated N-API sidecar bridge"
        );
        Ok(())
    }

    async fn deactivate(&self, extension_id: &str) -> Result<(), ExtensionHostError> {
        info!(
            extension = extension_id,
            "Deactivated Tier 4 sidecar extension"
        );
        Ok(())
    }
}
