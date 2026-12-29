#![forbid(unsafe_code)]
//! `oxide-rpc`: Wire-faithful VS Code Extension Host RPC protocol (`ADR-0008`).
//!
//! Allowed internal dependency: `oxide-base` ONLY (ADR-0001 / Rule 02).

pub mod framing;
pub mod protocol;
pub mod router;

pub use framing::{
    RpcFrame, RpcFrameError, RpcMessageType, MAX_FRAME_PAYLOAD_BYTES, RPC_HEADER_LEN,
};
pub use protocol::{ExtHostContextId, MainContextId, RpcErrorBody, RpcRequestBody};
pub use router::{RpcFuture, RpcHandler, RpcRouter};
