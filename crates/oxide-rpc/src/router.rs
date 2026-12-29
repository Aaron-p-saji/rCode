//! Async RPC request router with integrated [`CancellationToken`] propagation.

use crate::{RpcErrorBody, RpcFrame, RpcMessageType, RpcRequestBody};
use oxide_base::{CancellationToken, CancellationTokenSource, VSBuffer};
use serde_json::Value;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, RwLock};

pub type RpcFuture = Pin<Box<dyn Future<Output = Result<Value, RpcErrorBody>> + Send>>;
pub type RpcHandler = Arc<dyn Fn(String, Vec<Value>, CancellationToken) -> RpcFuture + Send + Sync>;

/// Dispatches incoming [`RpcFrame`]s to registered `MainThread*` or `ExtHost*` proxy handlers.
#[derive(Default)]
pub struct RpcRouter {
    handlers: RwLock<HashMap<u16, RpcHandler>>,
    in_flight: RwLock<HashMap<u32, Arc<CancellationTokenSource>>>,
}

impl RpcRouter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers an async handler for a given numeric proxy ID (`MainContextId` / `ExtHostContextId`).
    pub fn register_proxy(&self, rpc_id: u16, handler: RpcHandler) {
        if let Ok(mut map) = self.handlers.write() {
            map.insert(rpc_id, handler);
        }
    }

    /// Handles an incoming [`RpcFrame`], optionally producing a reply [`RpcFrame`].
    pub async fn handle_frame(&self, frame: RpcFrame) -> Option<RpcFrame> {
        match frame.msg_type {
            RpcMessageType::Cancel => {
                if let Ok(mut map) = self.in_flight.write() {
                    if let Some(source) = map.remove(&frame.req_id) {
                        source.cancel();
                    }
                }
                None
            }
            RpcMessageType::RequestJsonArgs | RpcMessageType::RequestJsonArgsWithCancellation => {
                let req: RpcRequestBody = match serde_json::from_slice(frame.payload.as_slice()) {
                    Ok(body) => body,
                    Err(err) => {
                        return Some(error_reply(
                            frame.req_id,
                            RpcErrorBody {
                                name: "SerializationError".into(),
                                message: err.to_string(),
                                code: Some("RPC_BAD_REQUEST".into()),
                            },
                        ));
                    }
                };

                let handler = self
                    .handlers
                    .read()
                    .ok()
                    .and_then(|map| map.get(&req.rpc_id).cloned());

                let Some(handler) = handler else {
                    return Some(error_reply(
                        frame.req_id,
                        RpcErrorBody {
                            name: "UnknownProxy".into(),
                            message: format!("No RPC handler registered for rpc_id {}", req.rpc_id),
                            code: Some("RPC_UNKNOWN_PROXY".into()),
                        },
                    ));
                };

                let cancel_source = Arc::new(CancellationTokenSource::new());
                let token = cancel_source.token();
                if frame.msg_type == RpcMessageType::RequestJsonArgsWithCancellation {
                    if let Ok(mut map) = self.in_flight.write() {
                        map.insert(frame.req_id, Arc::clone(&cancel_source));
                    }
                }

                let result = handler(req.method, req.args, token).await;

                if let Ok(mut map) = self.in_flight.write() {
                    map.remove(&frame.req_id);
                }

                match result {
                    Ok(Value::Null) => Some(RpcFrame::new(
                        RpcMessageType::ReplyOkEmpty,
                        frame.req_id,
                        0,
                        VSBuffer::empty(),
                    )),
                    Ok(val) => {
                        let bytes = serde_json::to_vec(&val).unwrap_or_default();
                        Some(RpcFrame::new(
                            RpcMessageType::ReplyOkJson,
                            frame.req_id,
                            0,
                            VSBuffer::from_vec(bytes),
                        ))
                    }
                    Err(err_body) => Some(error_reply(frame.req_id, err_body)),
                }
            }
            _ => None,
        }
    }
}

fn error_reply(req_id: u32, body: RpcErrorBody) -> RpcFrame {
    let bytes = serde_json::to_vec(&body).unwrap_or_default();
    RpcFrame::new(
        RpcMessageType::ReplyErrError,
        req_id,
        0,
        VSBuffer::from_vec(bytes),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MainContextId;
    use serde_json::json;

    #[tokio::test]
    async fn router_dispatches_and_returns_json_reply() {
        let router = RpcRouter::new();
        router.register_proxy(
            MainContextId::MainThreadCommands as u16,
            Arc::new(|method, args, _token| {
                Box::pin(async move { Ok(json!({ "called": method, "count": args.len() })) })
            }),
        );

        let payload = serde_json::to_vec(&RpcRequestBody {
            rpc_id: MainContextId::MainThreadCommands as u16,
            method: "$executeCommand".into(),
            args: vec![json!("oxide.ping")],
        })
        .expect("json");

        let reply = router
            .handle_frame(RpcFrame::new(
                RpcMessageType::RequestJsonArgs,
                9,
                0,
                VSBuffer::from_vec(payload),
            ))
            .await
            .expect("reply");

        assert_eq!(reply.msg_type, RpcMessageType::ReplyOkJson);
        let value: Value = serde_json::from_slice(reply.payload.as_slice()).expect("parse reply");
        assert_eq!(value["called"], "$executeCommand");
        assert_eq!(value["count"], 1);
    }
}
