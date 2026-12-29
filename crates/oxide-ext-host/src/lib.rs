#![forbid(unsafe_code)]
//! `oxide-ext-host`: Isolated Extension Host supervisor & activation router (ADR-0007).

pub mod runtime;
pub mod supervisor;

pub use runtime::{
    EmbeddedJsHostBackend, ExtensionHostError, ExtensionRuntimeBackend, ExtensionState,
    LoadedExtension, NativeTier0Backend, SidecarNapiHostBackend,
};
pub use supervisor::ExtensionHostSupervisor;
