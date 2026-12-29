#![forbid(unsafe_code)]
//! `oxide-rpc`: Wire-faithful VS Code Extension Host RPC protocol (`ADR-0008`).
//!
//! Allowed internal dependency: `oxide-base` ONLY (ADR-0001 / Rule 02).

pub mod framing;
pub mod protocol;
pub mod router;
pub mod transport;

pub use framing::{
    RpcFrame, RpcFrameError, RpcMessageType, MAX_FRAME_PAYLOAD_BYTES, RPC_HEADER_LEN,
};
pub use protocol::{ExtHostContextId, MainContextId, RpcErrorBody, RpcRequestBody};
pub use router::{RpcFuture, RpcHandler, RpcRouter};
#[cfg(windows)]
pub use transport::{accept_named_pipe, connect_named_pipe};
#[cfg(unix)]
pub use transport::{accept_unix_socket, connect_unix_socket};
pub use transport::{read_rpc_frame, write_rpc_frame, RpcPeer, RpcTransportError};
