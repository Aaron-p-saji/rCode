#![forbid(unsafe_code)]
//! `oxide-ext-host`: Isolated Extension Host supervisor & activation router (ADR-0007).

pub mod js_shim;
pub mod process_host;
pub mod runtime;
pub mod sidecar_host;
pub mod supervisor;

pub use js_shim::OXIDE_EXT_HOST_RUNTIME_CJS;
pub use process_host::ProcessJsHostBackend;
pub use runtime::{
    EmbeddedJsHostBackend, ExtensionHostError, ExtensionRuntimeBackend, ExtensionState,
    LoadedExtension, NativeTier0Backend,
};
pub use sidecar_host::SidecarNapiHostBackend;
pub use supervisor::ExtensionHostSupervisor;
