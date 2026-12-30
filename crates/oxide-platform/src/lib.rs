#![forbid(unsafe_code)]
//! `oxide-platform`: Core platform services mirroring `microsoft/vscode/src/vs/platform`.
//!
//! Allowed internal crate dependency: `oxide-base` ONLY (ADR-0001 / Rule 02).

pub mod auth;
pub mod commands;
pub mod config;
pub mod context_key;
pub mod di;
pub mod files;
pub mod keybindings;
pub mod secrets;
pub mod storage;
pub mod trust;

pub use auth::{
    AuthenticationAccount, AuthenticationProviderInfo, AuthenticationService,
    AuthenticationSession, AuthenticationSessionsChangeEvent,
};
pub use commands::{CommandError, CommandHandler, CommandRegistry};
pub use config::{ConfigScope, ConfigurationService};
pub use context_key::{ContextKeyExpr, ContextKeyService, ContextValue};
pub use di::ServiceRegistry;
pub use files::{
    decode_text_bytes, encode_text_bytes, FileChangeEvent, FileChangeType, FileService, FileStat,
    FileSystemError, FileSystemProvider, FileType, FileWriteOptions, InMemoryFileSystemProvider,
    LocalFileSystemProvider, TextEncoding,
};
pub use keybindings::{
    format_chord_display, normalize_chord, normalize_stroke, KeybindingEntry, KeybindingResolver,
    ResolvedKeybinding,
};
pub use secrets::{SecretBackend, SecretChangeEvent, SecretError, SecretStorageService};
pub use storage::{StorageError, StorageScope, StorageService};
pub use trust::{UntrustedWorkspaceSupport, WorkspaceTrustService, WorkspaceTrustState};
