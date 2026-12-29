//! Bidirectional multiplexed async `RpcPeer` & OS IPC transports (ADR-0005, ADR-0008, T040).
//!
//! Runs the exact 13-byte big-endian `oxide-rpc` binary wire protocol over:
//! - Any `AsyncRead + AsyncWrite` stream (child process stdio pipes, TLS/SSH tunnels)
//! - In-memory `tokio::io::duplex` (deterministic sub-millisecond tests)
//! - Windows Named Pipes (`\\.\pipe\oxide-rpc-...`)
//! - Unix Domain Sockets (`/tmp/oxide-rpc-...sock`)

use crate::{
    RpcErrorBody, RpcFrame, RpcFrameError, RpcMessageType, RpcRequestBody, RpcRouter,
    MAX_FRAME_PAYLOAD_BYTES, RPC_HEADER_LEN,
};
use oxide_base::{CancellationToken, VSBuffer};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot};

#[derive(Debug, Error)]
pub enum RpcTransportError {
    #[error("IPC I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("RPC framing error: {0}")]
    Frame(#[from] RpcFrameError),
    #[error("RPC connection closed")]
    Closed,
    #[error("RPC call cancelled")]
    Cancelled,
    #[error("remote RPC error ({name}): {message}")]
    Remote {
        name: String,
        message: String,
        code: Option<String>,
    },
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

type PendingResult = Result<Value, RpcTransportError>;
type PendingMap = Arc<Mutex<HashMap<u32, oneshot::Sender<PendingResult>>>>;

/// Reads one 13-byte framed [`RpcFrame`] from an async byte stream (`Ok(None)` on clean EOF).
pub async fn read_rpc_frame<R: AsyncRead + Unpin>(
    reader: &mut R,
) -> Result<Option<RpcFrame>, RpcTransportError> {
    let mut header = [0u8; RPC_HEADER_LEN];
    let mut filled = 0usize;
    while filled < RPC_HEADER_LEN {
        let n = reader.read(&mut header[filled..]).await?;
        if n == 0 {
            if filled == 0 {
                return Ok(None);
            }
            return Err(RpcTransportError::Closed);
        }
        filled += n;
    }

    let msg_type = RpcMessageType::try_from(header[0])?;
    let req_id = u32::from_be_bytes([header[1], header[2], header[3], header[4]]);
    let ack_or_meta = u32::from_be_bytes([header[5], header[6], header[7], header[8]]);
    let payload_len = u32::from_be_bytes([header[9], header[10], header[11], header[12]]) as usize;

    if payload_len > MAX_FRAME_PAYLOAD_BYTES {
        return Err(RpcTransportError::Frame(RpcFrameError::PayloadTooLarge(
            payload_len,
        )));
    }

    let mut payload = vec![0u8; payload_len];
    if payload_len > 0 {
        reader.read_exact(&mut payload).await?;
    }

    Ok(Some(RpcFrame::new(
        msg_type,
        req_id,
        ack_or_meta,
        VSBuffer::from_vec(payload),
    )))
}

/// Writes one 13-byte framed [`RpcFrame`] to an async byte stream and flushes it.
pub async fn write_rpc_frame<W: AsyncWrite + Unpin>(
    writer: &mut W,
    frame: &RpcFrame,
) -> Result<(), RpcTransportError> {
    let bytes = frame.encode()?;
    writer.write_all(&bytes).await?;
    writer.flush().await?;
    Ok(())
}

/// Multiplexed full-duplex RPC peer connecting Workbench <-> Extension Host over binary frames.
#[derive(Clone)]
pub struct RpcPeer {
    next_req_id: Arc<AtomicU32>,
    outbound_tx: mpsc::UnboundedSender<RpcFrame>,
    pending: PendingMap,
    closed: Arc<AtomicBool>,
}

impl RpcPeer {
    /// Attaches an [`RpcPeer`] to any split async `(reader, writer)` transport and spawns its
    /// background reader & writer loops on the active Tokio runtime.
    pub fn from_split<R, W>(mut reader: R, mut writer: W, router: Arc<RpcRouter>) -> Self
    where
        R: AsyncRead + Unpin + Send + 'static,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        let (outbound_tx, mut outbound_rx) = mpsc::unbounded_channel::<RpcFrame>();
        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let closed = Arc::new(AtomicBool::new(false));

        // Writer task
        let closed_w = Arc::clone(&closed);
        tokio::spawn(async move {
            while let Some(frame) = outbound_rx.recv().await {
                if write_rpc_frame(&mut writer, &frame).await.is_err() {
                    break;
                }
            }
            closed_w.store(true, Ordering::Release);
        });

        // Reader & dispatcher task
        let pending_r = Arc::clone(&pending);
        let closed_r = Arc::clone(&closed);
        let reply_tx = outbound_tx.clone();
        tokio::spawn(async move {
            while let Ok(Some(frame)) = read_rpc_frame(&mut reader).await {
                match frame.msg_type {
                    RpcMessageType::RequestJsonArgs
                    | RpcMessageType::RequestJsonArgsWithCancellation => {
                        let r = Arc::clone(&router);
                        let tx = reply_tx.clone();
                        tokio::spawn(async move {
                            if let Some(reply) = r.handle_frame(frame).await {
                                let _ = tx.send(reply);
                            }
                        });
                    }
                    RpcMessageType::Cancel => {
                        let _ = router.handle_frame(frame).await;
                    }
                    RpcMessageType::ReplyOkEmpty => {
                        complete_pending(&pending_r, frame.req_id, Ok(Value::Null));
                    }
                    RpcMessageType::ReplyOkJson => {
                        let parsed = serde_json::from_slice::<Value>(frame.payload.as_slice())
                            .map_err(RpcTransportError::Json);
                        complete_pending(&pending_r, frame.req_id, parsed);
                    }
                    RpcMessageType::ReplyOkBuffer => {
                        let b = frame.payload.as_slice().to_vec();
                        complete_pending(&pending_r, frame.req_id, Ok(Value::from(b)));
                    }
                    RpcMessageType::ReplyErrError => {
                        let err = match serde_json::from_slice::<RpcErrorBody>(
                            frame.payload.as_slice(),
                        ) {
                            Ok(body) => RpcTransportError::Remote {
                                name: body.name,
                                message: body.message,
                                code: body.code,
                            },
                            Err(e) => RpcTransportError::Json(e),
                        };
                        complete_pending(&pending_r, frame.req_id, Err(err));
                    }
                    RpcMessageType::ReplyErrEmpty => {
                        complete_pending(
                            &pending_r,
                            frame.req_id,
                            Err(RpcTransportError::Cancelled),
                        );
                    }
                    _ => {}
                }
            }

            closed_r.store(true, Ordering::Release);
            if let Ok(mut map) = pending_r.lock() {
                for (_, tx) in map.drain() {
                    let _ = tx.send(Err(RpcTransportError::Closed));
                }
            }
        });

        Self {
            next_req_id: Arc::new(AtomicU32::new(1)),
            outbound_tx,
            pending,
            closed,
        }
    }

    /// Attaches an [`RpcPeer`] to a unified `AsyncRead + AsyncWrite` stream.
    pub fn from_stream<S>(stream: S, router: Arc<RpcRouter>) -> Self
    where
        S: AsyncRead + AsyncWrite + Send + 'static,
    {
        let (r, w) = tokio::io::split(stream);
        Self::from_split(r, w, router)
    }

    /// Creates a connected pair of in-memory [`RpcPeer`]s over `tokio::io::duplex`.
    pub fn in_memory_pair(router_a: Arc<RpcRouter>, router_b: Arc<RpcRouter>) -> (Self, Self) {
        let (a, b) = tokio::io::duplex(256 * 1024);
        (
            Self::from_stream(a, router_a),
            Self::from_stream(b, router_b),
        )
    }

    /// Returns `true` if the underlying IPC transport has closed or disconnected.
    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    /// Invokes a remote `$`-prefixed RPC method on `rpc_id` with cooperative cancellation.
    pub async fn call(
        &self,
        rpc_id: u16,
        method: impl Into<String>,
        args: Vec<Value>,
        token: CancellationToken,
    ) -> Result<Value, RpcTransportError> {
        if self.is_closed() {
            return Err(RpcTransportError::Closed);
        }
        if token.is_cancelled() {
            return Err(RpcTransportError::Cancelled);
        }

        let req_id = self.next_req_id.fetch_add(1, Ordering::Relaxed);
        let body = RpcRequestBody {
            rpc_id,
            method: method.into(),
            args,
        };
        let payload = serde_json::to_vec(&body)?;
        let frame = RpcFrame::new(
            RpcMessageType::RequestJsonArgsWithCancellation,
            req_id,
            0,
            VSBuffer::from_vec(payload),
        );

        let (tx, rx) = oneshot::channel();
        if let Ok(mut map) = self.pending.lock() {
            map.insert(req_id, tx);
        }

        if self.outbound_tx.send(frame).is_err() {
            if let Ok(mut map) = self.pending.lock() {
                map.remove(&req_id);
            }
            return Err(RpcTransportError::Closed);
        }

        tokio::select! {
            res = rx => res.map_err(|_| RpcTransportError::Closed)?,
            _ = token.cancelled() => {
                if let Ok(mut map) = self.pending.lock() {
                    map.remove(&req_id);
                }
                let cancel_frame = RpcFrame::new(RpcMessageType::Cancel, req_id, 0, VSBuffer::empty());
                let _ = self.outbound_tx.send(cancel_frame);
                Err(RpcTransportError::Cancelled)
            }
        }
    }
}

/// Connects to a local Windows Named Pipe (`\\.\pipe\<name>`) as an [`RpcPeer`].
#[cfg(windows)]
pub fn connect_named_pipe(
    pipe_name: &str,
    router: Arc<RpcRouter>,
) -> Result<RpcPeer, RpcTransportError> {
    let client = tokio::net::windows::named_pipe::ClientOptions::new().open(pipe_name)?;
    Ok(RpcPeer::from_stream(client, router))
}

/// Listens for a single client connection on a local Windows Named Pipe (`\\.\pipe\<name>`).
#[cfg(windows)]
pub async fn accept_named_pipe(
    pipe_name: &str,
    router: Arc<RpcRouter>,
) -> Result<RpcPeer, RpcTransportError> {
    let server = tokio::net::windows::named_pipe::ServerOptions::new()
        .first_pipe_instance(true)
        .create(pipe_name)?;
    server.connect().await?;
    Ok(RpcPeer::from_stream(server, router))
}

/// Connects to a Unix Domain Socket as an [`RpcPeer`].
#[cfg(unix)]
pub async fn connect_unix_socket(
    path: &std::path::Path,
    router: Arc<RpcRouter>,
) -> Result<RpcPeer, RpcTransportError> {
    let stream = tokio::net::UnixStream::connect(path).await?;
    Ok(RpcPeer::from_stream(stream, router))
}

/// Accepts a single client connection on a Unix Domain Socket.
#[cfg(unix)]
pub async fn accept_unix_socket(
    path: &std::path::Path,
    router: Arc<RpcRouter>,
) -> Result<RpcPeer, RpcTransportError> {
    let listener = tokio::net::UnixListener::bind(path)?;
    let (stream, _) = listener.accept().await?;
    Ok(RpcPeer::from_stream(stream, router))
}

fn complete_pending(pending: &PendingMap, req_id: u32, outcome: PendingResult) {
    if let Ok(mut map) = pending.lock() {
        if let Some(tx) = map.remove(&req_id) {
            let _ = tx.send(outcome);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ExtHostContextId, MainContextId};
    use oxide_base::CancellationTokenSource;
    use serde_json::json;
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    #[tokio::test]
    async fn bidirectional_rpc_peer_calls_and_cancels_cleanly() {
        let main_router = Arc::new(RpcRouter::new());
        let host_router = Arc::new(RpcRouter::new());

        main_router.register_proxy(
            MainContextId::MainThreadCommands as u16,
            Arc::new(|method, args, _token| {
                Box::pin(
                    async move { Ok(json!({ "side": "main", "method": method, "args": args })) },
                )
            }),
        );

        let observed_cancel = Arc::new(AtomicBool::new(false));
        let observed_clone = Arc::clone(&observed_cancel);
        host_router.register_proxy(
            ExtHostContextId::ExtHostLanguageFeatures as u16,
            Arc::new(move |method, _args, token| {
                let flag = Arc::clone(&observed_clone);
                Box::pin(async move {
                    if method == "$slowHover" {
                        token.cancelled().await;
                        flag.store(true, Ordering::SeqCst);
                        return Err(RpcErrorBody {
                            name: "Cancelled".into(),
                            message: "cancelled".into(),
                            code: None,
                        });
                    }
                    Ok(json!({ "side": "host", "method": method }))
                })
            }),
        );

        let (main_peer, host_peer) = RpcPeer::in_memory_pair(main_router, host_router);

        // 1. ExtHost -> MainThread call
        let res1 = host_peer
            .call(
                MainContextId::MainThreadCommands as u16,
                "$executeCommand",
                vec![json!("oxide.hello")],
                CancellationToken::none(),
            )
            .await
            .expect("main call");
        assert_eq!(res1["side"], "main");
        assert_eq!(res1["method"], "$executeCommand");

        // 2. MainThread -> ExtHost call
        let res2 = main_peer
            .call(
                ExtHostContextId::ExtHostLanguageFeatures as u16,
                "$provideHover",
                vec![],
                CancellationToken::none(),
            )
            .await
            .expect("host call");
        assert_eq!(res2["side"], "host");

        // 3. Cancellation propagation across the binary wire
        let cts = CancellationTokenSource::new();
        let tok = cts.token();
        let slow = tokio::spawn({
            let peer = main_peer.clone();
            async move {
                peer.call(
                    ExtHostContextId::ExtHostLanguageFeatures as u16,
                    "$slowHover",
                    vec![],
                    tok,
                )
                .await
            }
        });
        tokio::time::sleep(Duration::from_millis(20)).await;
        cts.cancel();

        let err = slow.await.expect("join").expect_err("must cancel");
        assert!(matches!(err, RpcTransportError::Cancelled));
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert!(observed_cancel.load(Ordering::SeqCst));
    }
}
