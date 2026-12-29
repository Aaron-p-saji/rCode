//! Native Debug Adapter Protocol (DAP 1.65) Engine & `DebugManager` (T053 / ADR-0015).
//!
//! Pure-Rust `Content-Length` framed DAP client supporting breakpoints, call stack inspection,
//! scope/variable trees, expression evaluation, stepping (`continue`, `next`, `stepIn`, `stepOut`),
//! and live Debug Console output over child stdio or duplex streams.

use oxide_base::Uri;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, RwLock};
use thiserror::Error;
use tokio::io::{
    AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader,
};
use tokio::process::{Child, Command};
use tokio::sync::{mpsc, oneshot, Mutex};
use tracing::{info, warn};

const MAX_DAP_MESSAGE_BYTES: usize = 16 * 1024 * 1024;
type DapPendingMap = Arc<Mutex<HashMap<i64, oneshot::Sender<Result<Value, DapError>>>>>;

#[derive(Debug, Error)]
pub enum DapError {
    #[error("DAP I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("DAP JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("DAP protocol error: {0}")]
    Protocol(String),
    #[error("DAP command '{command}' failed: {message}")]
    CommandFailed { command: String, message: String },
    #[error("DAP transport closed")]
    Closed,
    #[error("no debug adapter registered for type '{0}'")]
    UnknownAdapter(String),
}

/// Source line breakpoint managed by `DebugManager` & `vscode.debug`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceBreakpoint {
    pub id: String,
    pub uri: Uri,
    /// 1-indexed line number matching DAP conventions.
    pub line: u32,
    pub enabled: bool,
    #[serde(default)]
    pub condition: Option<String>,
    #[serde(default)]
    pub verified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugThread {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StackFrame {
    pub id: i64,
    pub name: String,
    pub source_path: Option<String>,
    pub line: u32,
    pub column: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugVariable {
    pub name: String,
    pub value: String,
    pub var_type: Option<String>,
    pub variables_reference: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugAdapterSpec {
    pub debug_type: String,
    pub command: String,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchConfiguration {
    pub name: String,
    pub debug_type: String,
    #[serde(default = "default_launch_request")]
    pub request: String,
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub cwd: Option<String>,
}

fn default_launch_request() -> String {
    "launch".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DebugSessionStatus {
    #[default]
    Idle,
    Starting,
    Running,
    Stopped {
        reason: String,
        thread_id: i64,
    },
    Terminated,
}

/// Live observable state rendered in the Desktop Run & Debug sidebar and Debug Console.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugSessionSnapshot {
    pub status: DebugSessionStatus,
    pub adapter_id: Option<String>,
    pub threads: Vec<DebugThread>,
    pub stack_frames: Vec<StackFrame>,
    pub variables: Vec<DebugVariable>,
    pub console_lines: Vec<String>,
}

/// Reads a single `Content-Length`-framed DAP message. Returns `Ok(None)` on clean EOF.
pub async fn read_dap_message<R: AsyncBufRead + Unpin>(
    reader: &mut R,
) -> Result<Option<Value>, DapError> {
    let mut content_length: Option<usize> = None;
    let mut header_line = String::new();

    loop {
        header_line.clear();
        let n = reader.read_line(&mut header_line).await?;
        if n == 0 {
            if content_length.is_none() {
                return Ok(None);
            }
            return Err(DapError::Closed);
        }
        let trimmed = header_line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((key, val)) = trimmed.split_once(':') {
            if key.trim().eq_ignore_ascii_case("Content-Length") {
                let len = val.trim().parse::<usize>().map_err(|e| {
                    DapError::Protocol(format!("invalid DAP Content-Length '{val}': {e}"))
                })?;
                content_length = Some(len);
            }
        }
    }

    let len = content_length
        .ok_or_else(|| DapError::Protocol("missing DAP Content-Length header".into()))?;
    if len > MAX_DAP_MESSAGE_BYTES {
        return Err(DapError::Protocol(format!(
            "DAP payload ({len} bytes) exceeds 16 MiB cap"
        )));
    }

    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload).await?;
    Ok(Some(serde_json::from_slice(&payload)?))
}

/// Writes a single `Content-Length`-framed DAP message and flushes.
pub async fn write_dap_message<W: AsyncWrite + Unpin>(
    writer: &mut W,
    msg: &Value,
) -> Result<(), DapError> {
    let body = serde_json::to_vec(msg)?;
    let header = format!("Content-Length: {}\r\n\r\n", body.len());
    writer.write_all(header.as_bytes()).await?;
    writer.write_all(&body).await?;
    writer.flush().await?;
    Ok(())
}

/// Multiplexed asynchronous DAP 1.65 client.
pub struct DapClient {
    adapter_id: String,
    next_seq: AtomicI64,
    outbound_tx: mpsc::UnboundedSender<Value>,
    pending: DapPendingMap,
    snapshot: Arc<RwLock<DebugSessionSnapshot>>,
    child: Mutex<Option<Child>>,
}

impl DapClient {
    /// Spawns a real DAP debug adapter process (`lldb-dap`, `debugpy`, `js-debug`, etc.).
    pub fn spawn(
        spec: &DebugAdapterSpec,
        workspace_root: &Path,
        snapshot: Arc<RwLock<DebugSessionSnapshot>>,
    ) -> Result<Arc<Self>, DapError> {
        let mut cmd = Command::new(&spec.command);
        cmd.args(&spec.args)
            .current_dir(workspace_root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);

        let mut child = cmd.spawn()?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| DapError::Protocol("failed to capture DAP stdin".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| DapError::Protocol("failed to capture DAP stdout".into()))?;

        let client = Self::from_transport_inner(
            spec.debug_type.clone(),
            BufReader::new(stdout),
            stdin,
            snapshot,
            Some(child),
        );
        info!(adapter = %spec.debug_type, command = %spec.command, "Spawned native DAP 1.65 debug adapter");
        Ok(client)
    }

    /// Connects a [`DapClient`] over any `AsyncRead + AsyncWrite` stream (for duplex tests).
    pub fn from_transport<R, W>(
        adapter_id: impl Into<String>,
        reader: R,
        writer: W,
        snapshot: Arc<RwLock<DebugSessionSnapshot>>,
    ) -> Arc<Self>
    where
        R: tokio::io::AsyncRead + Unpin + Send + 'static,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        Self::from_transport_inner(
            adapter_id.into(),
            BufReader::new(reader),
            writer,
            snapshot,
            None,
        )
    }

    fn from_transport_inner<R, W>(
        adapter_id: String,
        mut reader: BufReader<R>,
        mut writer: W,
        snapshot: Arc<RwLock<DebugSessionSnapshot>>,
        child: Option<Child>,
    ) -> Arc<Self>
    where
        R: tokio::io::AsyncRead + Unpin + Send + 'static,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        let (outbound_tx, mut outbound_rx) = mpsc::unbounded_channel::<Value>();
        let pending: DapPendingMap = Arc::new(Mutex::new(HashMap::new()));

        if let Ok(mut snap) = snapshot.write() {
            snap.status = DebugSessionStatus::Starting;
            snap.adapter_id = Some(adapter_id.clone());
            snap.threads.clear();
            snap.stack_frames.clear();
            snap.variables.clear();
        }

        tokio::spawn(async move {
            while let Some(msg) = outbound_rx.recv().await {
                if let Err(err) = write_dap_message(&mut writer, &msg).await {
                    warn!(error = %err, "DAP writer closed");
                    break;
                }
            }
        });

        let pending_reader = Arc::clone(&pending);
        let snap_reader = Arc::clone(&snapshot);
        tokio::spawn(async move {
            loop {
                let msg = match read_dap_message(&mut reader).await {
                    Ok(Some(m)) => m,
                    Ok(None) => break,
                    Err(err) => {
                        warn!(error = %err, "DAP reader stopped");
                        break;
                    }
                };

                let msg_type = msg.get("type").and_then(Value::as_str).unwrap_or("");
                match msg_type {
                    "response" => {
                        if let Some(req_seq) = msg.get("request_seq").and_then(Value::as_i64) {
                            if let Some(tx) = pending_reader.lock().await.remove(&req_seq) {
                                let success =
                                    msg.get("success").and_then(Value::as_bool).unwrap_or(false);
                                if success {
                                    let body = msg.get("body").cloned().unwrap_or(Value::Null);
                                    let _ = tx.send(Ok(body));
                                } else {
                                    let command = msg
                                        .get("command")
                                        .and_then(Value::as_str)
                                        .unwrap_or("unknown")
                                        .to_string();
                                    let message = msg
                                        .get("message")
                                        .and_then(Value::as_str)
                                        .unwrap_or("DAP request failed")
                                        .to_string();
                                    let _ =
                                        tx.send(Err(DapError::CommandFailed { command, message }));
                                }
                            }
                        }
                    }
                    "event" => {
                        let event_name = msg.get("event").and_then(Value::as_str).unwrap_or("");
                        let body = msg.get("body").cloned().unwrap_or(Value::Null);
                        if let Ok(mut snap) = snap_reader.write() {
                            match event_name {
                                "stopped" => {
                                    let reason = body
                                        .get("reason")
                                        .and_then(Value::as_str)
                                        .unwrap_or("breakpoint")
                                        .to_string();
                                    let thread_id =
                                        body.get("threadId").and_then(Value::as_i64).unwrap_or(1);
                                    snap.status = DebugSessionStatus::Stopped { reason, thread_id };
                                }
                                "continued" => {
                                    snap.status = DebugSessionStatus::Running;
                                }
                                "terminated" | "exited" => {
                                    snap.status = DebugSessionStatus::Terminated;
                                }
                                "output" => {
                                    if let Some(out) = body.get("output").and_then(Value::as_str) {
                                        for line in out.lines() {
                                            snap.console_lines.push(line.to_string());
                                        }
                                        if snap.console_lines.len() > 2_000 {
                                            let drain = snap.console_lines.len() - 2_000;
                                            snap.console_lines.drain(..drain);
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
            }

            let mut guard = pending_reader.lock().await;
            for (_, tx) in guard.drain() {
                let _ = tx.send(Err(DapError::Closed));
            }
        });

        Arc::new(Self {
            adapter_id,
            next_seq: AtomicI64::new(1),
            outbound_tx,
            pending,
            snapshot,
            child: Mutex::new(child),
        })
    }

    pub fn adapter_id(&self) -> &str {
        &self.adapter_id
    }

    pub async fn send_request(&self, command: &str, arguments: Value) -> Result<Value, DapError> {
        let seq = self.next_seq.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().await.insert(seq, tx);

        let payload = json!({
            "seq": seq,
            "type": "request",
            "command": command,
            "arguments": arguments,
        });
        if self.outbound_tx.send(payload).is_err() {
            self.pending.lock().await.remove(&seq);
            return Err(DapError::Closed);
        }
        rx.await.map_err(|_| DapError::Closed)?
    }

    pub async fn initialize(&self) -> Result<Value, DapError> {
        self.send_request(
            "initialize",
            json!({
                "clientID": "oxidecode",
                "clientName": "OxideCode",
                "adapterID": self.adapter_id,
                "linesStartAt1": true,
                "columnsStartAt1": true,
                "pathFormat": "path",
                "supportsVariableType": true,
            }),
        )
        .await
    }

    pub async fn launch(&self, cfg: &LaunchConfiguration) -> Result<Value, DapError> {
        let res = self
            .send_request(
                &cfg.request,
                json!({
                    "name": cfg.name,
                    "type": cfg.debug_type,
                    "request": cfg.request,
                    "program": cfg.program,
                    "args": cfg.args,
                    "cwd": cfg.cwd,
                }),
            )
            .await?;
        if let Ok(mut snap) = self.snapshot.write() {
            if matches!(snap.status, DebugSessionStatus::Starting) {
                snap.status = DebugSessionStatus::Running;
            }
        }
        Ok(res)
    }

    pub async fn set_breakpoints(
        &self,
        source_path: &str,
        lines: &[u32],
    ) -> Result<Vec<(u32, bool)>, DapError> {
        let bps: Vec<Value> = lines.iter().map(|l| json!({ "line": l })).collect();
        let body = self
            .send_request(
                "setBreakpoints",
                json!({
                    "source": { "path": source_path },
                    "breakpoints": bps,
                }),
            )
            .await?;

        let verified = body
            .get("breakpoints")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .enumerate()
                    .map(|(i, bp)| {
                        let ln = bp
                            .get("line")
                            .and_then(Value::as_u64)
                            .map(|v| v as u32)
                            .unwrap_or_else(|| lines.get(i).copied().unwrap_or(0));
                        let ok = bp.get("verified").and_then(Value::as_bool).unwrap_or(false);
                        (ln, ok)
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(verified)
    }

    pub async fn configuration_done(&self) -> Result<(), DapError> {
        let _ = self.send_request("configurationDone", json!({})).await?;
        Ok(())
    }

    pub async fn threads(&self) -> Result<Vec<DebugThread>, DapError> {
        let body = self.send_request("threads", json!({})).await?;
        Ok(body
            .get("threads")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|t| {
                        Some(DebugThread {
                            id: t.get("id")?.as_i64()?,
                            name: t
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or("Thread")
                                .to_string(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    pub async fn stack_trace(&self, thread_id: i64) -> Result<Vec<StackFrame>, DapError> {
        let body = self
            .send_request(
                "stackTrace",
                json!({ "threadId": thread_id, "startFrame": 0, "levels": 30 }),
            )
            .await?;
        Ok(body
            .get("stackFrames")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|f| {
                        Some(StackFrame {
                            id: f.get("id")?.as_i64()?,
                            name: f
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or("<frame>")
                                .to_string(),
                            source_path: f
                                .get("source")
                                .and_then(|s| s.get("path"))
                                .and_then(Value::as_str)
                                .map(str::to_string),
                            line: f.get("line").and_then(Value::as_u64).unwrap_or(0) as u32,
                            column: f.get("column").and_then(Value::as_u64).unwrap_or(0) as u32,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    pub async fn scopes(&self, frame_id: i64) -> Result<Vec<(String, i64)>, DapError> {
        let body = self
            .send_request("scopes", json!({ "frameId": frame_id }))
            .await?;
        Ok(body
            .get("scopes")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|s| {
                        Some((
                            s.get("name")?.as_str()?.to_string(),
                            s.get("variablesReference")?.as_i64()?,
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    pub async fn variables(
        &self,
        variables_reference: i64,
    ) -> Result<Vec<DebugVariable>, DapError> {
        let body = self
            .send_request(
                "variables",
                json!({ "variablesReference": variables_reference }),
            )
            .await?;
        Ok(body
            .get("variables")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| {
                        Some(DebugVariable {
                            name: v.get("name")?.as_str()?.to_string(),
                            value: v
                                .get("value")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string(),
                            var_type: v.get("type").and_then(Value::as_str).map(str::to_string),
                            variables_reference: v
                                .get("variablesReference")
                                .and_then(Value::as_i64)
                                .unwrap_or(0),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    pub async fn evaluate(
        &self,
        expression: &str,
        frame_id: Option<i64>,
    ) -> Result<String, DapError> {
        let body = self
            .send_request(
                "evaluate",
                json!({ "expression": expression, "frameId": frame_id, "context": "repl" }),
            )
            .await?;
        let res = body
            .get("result")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if let Ok(mut snap) = self.snapshot.write() {
            snap.console_lines.push(format!("> {expression}"));
            snap.console_lines.push(res.clone());
        }
        Ok(res)
    }

    /// Populates `threads`, `stack_frames`, and top-frame `variables` in the live snapshot.
    pub async fn refresh_stopped_state(&self, thread_id: i64) -> Result<(), DapError> {
        let threads = self.threads().await.unwrap_or_default();
        let frames = self.stack_trace(thread_id).await.unwrap_or_default();
        let mut vars = Vec::new();
        if let Some(top) = frames.first() {
            if let Ok(scopes) = self.scopes(top.id).await {
                if let Some((_, vref)) = scopes.first() {
                    if *vref > 0 {
                        vars = self.variables(*vref).await.unwrap_or_default();
                    }
                }
            }
        }
        if let Ok(mut snap) = self.snapshot.write() {
            snap.threads = threads;
            snap.stack_frames = frames;
            snap.variables = vars;
        }
        Ok(())
    }

    pub async fn continue_execution(&self, thread_id: i64) -> Result<(), DapError> {
        let _ = self
            .send_request("continue", json!({ "threadId": thread_id }))
            .await?;
        if let Ok(mut snap) = self.snapshot.write() {
            snap.status = DebugSessionStatus::Running;
        }
        Ok(())
    }

    pub async fn next_step(&self, thread_id: i64) -> Result<(), DapError> {
        let _ = self
            .send_request("next", json!({ "threadId": thread_id }))
            .await?;
        Ok(())
    }

    pub async fn step_in(&self, thread_id: i64) -> Result<(), DapError> {
        let _ = self
            .send_request("stepIn", json!({ "threadId": thread_id }))
            .await?;
        Ok(())
    }

    pub async fn step_out(&self, thread_id: i64) -> Result<(), DapError> {
        let _ = self
            .send_request("stepOut", json!({ "threadId": thread_id }))
            .await?;
        Ok(())
    }

    pub async fn pause(&self, thread_id: i64) -> Result<(), DapError> {
        let _ = self
            .send_request("pause", json!({ "threadId": thread_id }))
            .await?;
        Ok(())
    }

    pub async fn disconnect(&self) -> Result<(), DapError> {
        let _ = self
            .send_request("disconnect", json!({ "terminateDebuggee": true }))
            .await;
        if let Ok(mut snap) = self.snapshot.write() {
            snap.status = DebugSessionStatus::Terminated;
        }
        if let Some(mut child) = self.child.lock().await.take() {
            let _ = child.kill().await;
        }
        Ok(())
    }
}

/// Manages breakpoints, debug adapter presets, and the active [`DapClient`] session.
pub struct DebugManager {
    adapters: RwLock<HashMap<String, DebugAdapterSpec>>,
    breakpoints: RwLock<Vec<SourceBreakpoint>>,
    snapshot: Arc<RwLock<DebugSessionSnapshot>>,
    active_client: Mutex<Option<Arc<DapClient>>>,
    next_bp_id: AtomicI64,
}

impl Default for DebugManager {
    fn default() -> Self {
        Self::with_builtin_adapters()
    }
}

impl DebugManager {
    pub fn with_builtin_adapters() -> Self {
        let mgr = Self {
            adapters: RwLock::new(HashMap::new()),
            breakpoints: RwLock::new(Vec::new()),
            snapshot: Arc::new(RwLock::new(DebugSessionSnapshot::default())),
            active_client: Mutex::new(None),
            next_bp_id: AtomicI64::new(1),
        };
        for spec in [
            DebugAdapterSpec {
                debug_type: "lldb".into(),
                command: "lldb-dap".into(),
                args: vec![],
            },
            DebugAdapterSpec {
                debug_type: "codelldb".into(),
                command: "codelldb".into(),
                args: vec![],
            },
            DebugAdapterSpec {
                debug_type: "python".into(),
                command: "python".into(),
                args: vec!["-m".into(), "debugpy.adapter".into()],
            },
            DebugAdapterSpec {
                debug_type: "node".into(),
                command: "js-debug".into(),
                args: vec![],
            },
        ] {
            mgr.register_adapter(spec);
        }
        mgr
    }

    pub fn register_adapter(&self, spec: DebugAdapterSpec) {
        if let Ok(mut map) = self.adapters.write() {
            map.insert(spec.debug_type.clone(), spec);
        }
    }

    pub fn list_adapter_types(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .adapters
            .read()
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default();
        out.sort();
        out
    }

    pub fn add_breakpoint(
        &self,
        uri: Uri,
        line: u32,
        condition: Option<String>,
    ) -> SourceBreakpoint {
        let id = format!("bp.{}", self.next_bp_id.fetch_add(1, Ordering::Relaxed));
        let bp = SourceBreakpoint {
            id,
            uri,
            line,
            enabled: true,
            condition,
            verified: false,
        };
        if let Ok(mut list) = self.breakpoints.write() {
            if !list.iter().any(|b| b.uri == bp.uri && b.line == bp.line) {
                list.push(bp.clone());
            }
        }
        bp
    }

    pub fn toggle_breakpoint(&self, id: &str) {
        if let Ok(mut list) = self.breakpoints.write() {
            if let Some(bp) = list.iter_mut().find(|b| b.id == id) {
                bp.enabled = !bp.enabled;
            }
        }
    }

    pub fn remove_breakpoint(&self, id: &str) {
        if let Ok(mut list) = self.breakpoints.write() {
            list.retain(|b| b.id != id);
        }
    }

    pub fn list_breakpoints(&self) -> Vec<SourceBreakpoint> {
        self.breakpoints
            .read()
            .map(|l| l.clone())
            .unwrap_or_default()
    }

    pub fn snapshot(&self) -> DebugSessionSnapshot {
        self.snapshot.read().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn snapshot_handle(&self) -> Arc<RwLock<DebugSessionSnapshot>> {
        Arc::clone(&self.snapshot)
    }

    pub async fn start_session(
        &self,
        workspace_root: &Path,
        config: &LaunchConfiguration,
    ) -> Result<Arc<DapClient>, DapError> {
        let spec = self
            .adapters
            .read()
            .ok()
            .and_then(|m| m.get(&config.debug_type).cloned())
            .ok_or_else(|| DapError::UnknownAdapter(config.debug_type.clone()))?;

        let client = DapClient::spawn(&spec, workspace_root, Arc::clone(&self.snapshot))?;
        client.initialize().await?;

        // Sync breakpoints grouped by source file path.
        let mut by_file: HashMap<String, Vec<u32>> = HashMap::new();
        for bp in self.list_breakpoints() {
            if bp.enabled {
                by_file.entry(bp.uri.fs_path()).or_default().push(bp.line);
            }
        }
        for (path, lines) in by_file {
            let _ = client.set_breakpoints(&path, &lines).await;
        }

        client.launch(config).await?;
        let _ = client.configuration_done().await;

        *self.active_client.lock().await = Some(Arc::clone(&client));
        Ok(client)
    }

    pub async fn active_client(&self) -> Option<Arc<DapClient>> {
        self.active_client.lock().await.clone()
    }

    pub async fn stop_active_session(&self) {
        if let Some(client) = self.active_client.lock().await.take() {
            let _ = client.disconnect().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn dap_165_full_lifecycle_breakpoints_stack_variables_and_eval() {
        let (client_io, server_io) = tokio::io::duplex(64 * 1024);
        let (c_read, c_write) = tokio::io::split(client_io);
        let (s_read, mut s_write) = tokio::io::split(server_io);

        // Mock DAP 1.65 server speaking authentic Content-Length frames.
        let server = tokio::spawn(async move {
            let mut reader = BufReader::new(s_read);
            let mut seq = 1i64;
            while let Ok(Some(msg)) = read_dap_message(&mut reader).await {
                let req_seq = msg["seq"].as_i64().unwrap_or(0);
                let cmd = msg["command"].as_str().unwrap_or("");
                let (body, emit_stopped) = match cmd {
                    "initialize" => (json!({ "supportsConfigurationDoneRequest": true }), false),
                    "setBreakpoints" => (
                        json!({ "breakpoints": [{ "verified": true, "line": 12 }] }),
                        false,
                    ),
                    "launch" => (json!({}), false),
                    "configurationDone" => (json!({}), true),
                    "threads" => (json!({ "threads": [{ "id": 1, "name": "main" }] }), false),
                    "stackTrace" => (
                        json!({
                            "stackFrames": [{
                                "id": 100,
                                "name": "main",
                                "source": { "path": "/workspace/src/main.rs" },
                                "line": 12,
                                "column": 5
                            }]
                        }),
                        false,
                    ),
                    "scopes" => (
                        json!({ "scopes": [{ "name": "Locals", "variablesReference": 500 }] }),
                        false,
                    ),
                    "variables" => (
                        json!({
                            "variables": [{
                                "name": "counter",
                                "value": "41",
                                "type": "i32",
                                "variablesReference": 0
                            }]
                        }),
                        false,
                    ),
                    "evaluate" => (json!({ "result": "42", "variablesReference": 0 }), false),
                    "next" | "continue" => (json!({}), false),
                    "disconnect" => {
                        let _ = write_dap_message(
                            &mut s_write,
                            &json!({
                                "seq": seq,
                                "type": "response",
                                "request_seq": req_seq,
                                "success": true,
                                "command": cmd,
                                "body": {}
                            }),
                        )
                        .await;
                        break;
                    }
                    _ => (json!({}), false),
                };

                let _ = write_dap_message(
                    &mut s_write,
                    &json!({
                        "seq": seq,
                        "type": "response",
                        "request_seq": req_seq,
                        "success": true,
                        "command": cmd,
                        "body": body,
                    }),
                )
                .await;
                seq += 1;

                if emit_stopped {
                    let _ = write_dap_message(
                        &mut s_write,
                        &json!({
                            "seq": seq,
                            "type": "event",
                            "event": "output",
                            "body": { "category": "stdout", "output": "Hit breakpoint at main.rs:12\n" }
                        }),
                    )
                    .await;
                    seq += 1;
                    let _ = write_dap_message(
                        &mut s_write,
                        &json!({
                            "seq": seq,
                            "type": "event",
                            "event": "stopped",
                            "body": { "reason": "breakpoint", "threadId": 1 }
                        }),
                    )
                    .await;
                    seq += 1;
                }
            }
        });

        let snapshot = Arc::new(RwLock::new(DebugSessionSnapshot::default()));
        let client = DapClient::from_transport("lldb", c_read, c_write, Arc::clone(&snapshot));

        client.initialize().await.expect("init");
        let bps = client
            .set_breakpoints("/workspace/src/main.rs", &[12])
            .await
            .expect("bps");
        assert_eq!(bps, vec![(12, true)]);

        client
            .launch(&LaunchConfiguration {
                name: "Debug Rust".into(),
                debug_type: "lldb".into(),
                request: "launch".into(),
                program: "/workspace/target/debug/app".into(),
                args: vec![],
                cwd: None,
            })
            .await
            .expect("launch");
        client.configuration_done().await.expect("cfgDone");

        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
        assert_eq!(
            snapshot.read().expect("snap").status,
            DebugSessionStatus::Stopped {
                reason: "breakpoint".into(),
                thread_id: 1
            }
        );

        client.refresh_stopped_state(1).await.expect("refresh");
        {
            let s = snapshot.read().expect("snap");
            assert_eq!(s.threads.len(), 1);
            assert_eq!(s.stack_frames[0].name, "main");
            assert_eq!(s.variables[0].name, "counter");
            assert_eq!(s.variables[0].value, "41");
            assert!(s
                .console_lines
                .iter()
                .any(|l| l.contains("Hit breakpoint at main.rs:12")));
        }

        let eval = client
            .evaluate("counter + 1", Some(100))
            .await
            .expect("eval");
        assert_eq!(eval, "42");

        client.next_step(1).await.expect("next");
        client.continue_execution(1).await.expect("continue");
        client.disconnect().await.expect("disconnect");
        assert_eq!(
            snapshot.read().expect("snap").status,
            DebugSessionStatus::Terminated
        );
        let _ = server.await;
    }
}
