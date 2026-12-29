//! Headless Remote Server (`oxide remote serve`, T070 / ADR-0017).
//!
//! Multiplexes OxideCode's 13-byte binary [`RpcPeer`] over SSH-tunneled or loopback TCP
//! connections authenticated via a constant-time bearer token handshake.

use oxide_rpc::{RpcPeer, RpcRouter};
use std::net::SocketAddr;
use std::sync::Arc;
use thiserror::Error;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Notify;
use tracing::{info, warn};

const HANDSHAKE_PREFIX: &str = "OXIDE-REMOTE-V1 ";

#[derive(Debug, Error)]
pub enum RemoteError {
    #[error("remote I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("remote authentication rejected")]
    AuthRejected,
    #[error("malformed remote handshake")]
    MalformedHandshake,
}

#[derive(Debug, Clone)]
pub struct RemoteServerConfig {
    pub bind_addr: SocketAddr,
    pub auth_token: String,
}

/// Running headless Remote OxideCode RPC server handle.
pub struct RunningRemoteServer {
    local_addr: SocketAddr,
    shutdown: Arc<Notify>,
}

impl RunningRemoteServer {
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    pub fn stop(&self) {
        self.shutdown.notify_waiters();
    }
}

/// Starts the headless Remote OxideCode binary-RPC server bound to `config.bind_addr`.
pub async fn start_remote_server(
    config: RemoteServerConfig,
    router: Arc<RpcRouter>,
) -> Result<RunningRemoteServer, RemoteError> {
    let listener = TcpListener::bind(config.bind_addr).await?;
    let local_addr = listener.local_addr()?;
    let shutdown = Arc::new(Notify::new());
    let shutdown_bg = Arc::clone(&shutdown);
    let expected_token = Arc::new(config.auth_token);

    info!(addr = %local_addr, "Headless OxideCode Remote Server listening (13-byte binary oxide-rpc)");

    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = shutdown_bg.notified() => break,
                accepted = listener.accept() => {
                    let Ok((stream, peer_addr)) = accepted else { break; };
                    let r = Arc::clone(&router);
                    let tok = Arc::clone(&expected_token);
                    tokio::spawn(async move {
                        if let Err(err) = handle_remote_connection(stream, &tok, r).await {
                            warn!(peer = %peer_addr, error = %err, "Remote client handshake rejected");
                        }
                    });
                }
            }
        }
    });

    Ok(RunningRemoteServer {
        local_addr,
        shutdown,
    })
}

async fn handle_remote_connection(
    stream: TcpStream,
    expected_token: &str,
    router: Arc<RpcRouter>,
) -> Result<(), RemoteError> {
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);
    let mut line = String::new();
    let n = reader.read_line(&mut line).await?;
    if n == 0 {
        return Err(RemoteError::MalformedHandshake);
    }

    let trimmed = line.trim_end_matches(['\r', '\n']);
    let provided = trimmed
        .strip_prefix(HANDSHAKE_PREFIX)
        .ok_or(RemoteError::MalformedHandshake)?;

    if !constant_time_eq(provided.as_bytes(), expected_token.as_bytes()) {
        let _ = write_half.write_all(b"ERR AUTH\n").await;
        let _ = write_half.flush().await;
        return Err(RemoteError::AuthRejected);
    }

    write_half.write_all(b"OK OXIDE-REMOTE-V1\n").await?;
    write_half.flush().await?;

    // Upgrade remaining TCP stream directly into full-duplex 13-byte binary RpcPeer.
    let _peer = RpcPeer::from_split(reader, write_half, router);
    Ok(())
}

/// Connects to a headless Remote OxideCode server and upgrades to a live binary [`RpcPeer`].
pub async fn connect_remote_server(
    addr: SocketAddr,
    auth_token: &str,
    local_router: Arc<RpcRouter>,
) -> Result<RpcPeer, RemoteError> {
    let stream = TcpStream::connect(addr).await?;
    let (read_half, mut write_half) = stream.into_split();
    let handshake = format!("{HANDSHAKE_PREFIX}{auth_token}\n");
    write_half.write_all(handshake.as_bytes()).await?;
    write_half.flush().await?;

    let mut reader = BufReader::new(read_half);
    let mut resp = String::new();
    let n = reader.read_line(&mut resp).await?;
    if n == 0 || !resp.starts_with("OK OXIDE-REMOTE-V1") {
        return Err(RemoteError::AuthRejected);
    }

    Ok(RpcPeer::from_split(reader, write_half, local_router))
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{bind_main_thread_rpc, OxideWorkbench};
    use oxide_base::CancellationToken;
    use oxide_platform::WorkspaceTrustState;
    use oxide_rpc::MainContextId;
    use serde_json::json;

    #[tokio::test]
    async fn remote_server_authenticates_and_multiplexes_binary_rpc_over_tcp() {
        let wb = Arc::new(OxideWorkbench::new(WorkspaceTrustState::Trusted));
        bind_main_thread_rpc(&wb);
        let _reg = wb
            .commands
            .register("remote.ping", |_| Ok(json!("PONG_FROM_REMOTE")));

        let server = start_remote_server(
            RemoteServerConfig {
                bind_addr: "127.0.0.1:0".parse().expect("addr"),
                auth_token: "oxide-secret-token-2026".into(),
            },
            Arc::clone(&wb.rpc_router),
        )
        .await
        .expect("start remote server");

        // Wrong token must be rejected cleanly.
        let bad = connect_remote_server(
            server.local_addr(),
            "wrong-token",
            Arc::new(RpcRouter::new()),
        )
        .await;
        assert!(matches!(bad, Err(RemoteError::AuthRejected)));

        // Valid token upgrades straight to binary RpcPeer and calls remote Workbench.
        let peer = connect_remote_server(
            server.local_addr(),
            "oxide-secret-token-2026",
            Arc::new(RpcRouter::new()),
        )
        .await
        .expect("connect");

        let reply = peer
            .call(
                MainContextId::MainThreadCommands as u16,
                "$executeCommand",
                vec![json!("remote.ping")],
                CancellationToken::none(),
            )
            .await
            .expect("remote rpc");
        assert_eq!(reply, json!("PONG_FROM_REMOTE"));

        server.stop();
    }
}
