#![forbid(unsafe_code)]
//! `oxide-base`: Foundational layer mirroring `microsoft/vscode/src/vs/base`.
//!
//! Strictly ZERO internal workspace crate dependencies (ADR-0001 / Rule 02).

pub mod buffer;
pub mod cancellation;
pub mod disposable;
pub mod event;
pub mod uri;

pub use buffer::VSBuffer;
pub use cancellation::{CancellationToken, CancellationTokenSource};
pub use disposable::{Disposable, DisposableStore};
pub use event::{Emitter, Event};
pub use uri::{Uri, UriComponents, UriError};
