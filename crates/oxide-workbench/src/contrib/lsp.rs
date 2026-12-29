//! Native LSP 3.17 JSON-RPC 2.0 Client & Tier 1 Direct Language Server Manager (T044 / ADR-0014).
//!
//! Bypasses JavaScript completely for Tier 1 language servers (`rust-analyzer`, `pyright`,
//! `typescript-language-server`, `gopls`, `clangd`, and `.rvx`-declared server binaries),
//! framing `Content-Length` JSON-RPC 2.0 over stdio or duplex streams and bridging
//! `textDocument/publishDiagnostics` directly into [`DiagnosticStore`].

use crate::{DiagnosticStore, OutputChannelStore, WorkspaceDiagnostic};
use oxide_base::Uri;
use oxide_editor::{DiagnosticSeverity, Position, Range, TextEdit};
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
use tracing::{debug, info, warn};

const MAX_LSP_MESSAGE_BYTES: usize = 32 * 1024 * 1024;
type PendingMap = Arc<Mutex<HashMap<i64, oneshot::Sender<Result<Value, LspError>>>>>;

#[derive(Debug, Error)]
pub enum LspError {
    #[error("LSP I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("LSP JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("LSP protocol violation: {0}")]
    Protocol(String),
    #[error("LSP server '{server}' returned error {code}: {message}")]
    ServerError {
        server: String,
        code: i64,
        message: String,
    },
    #[error("LSP transport closed")]
    Closed,
    #[error("no LSP server registered for language '{0}'")]
    NoServerForLanguage(String),
}

/// Specification for launching a native LSP 3.17 server binary (built-in or Tier 1 `.rvx`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspServerSpec {
    pub id: String,
    pub language_ids: Vec<String>,
    pub command: String,
    pub args: Vec<String>,
}

/// Parsed LSP `textDocument/hover` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LspHover {
    pub contents: String,
    pub range: Option<Range>,
}

/// Parsed LSP `textDocument/completion` item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LspCompletionItem {
    pub label: String,
    pub detail: Option<String>,
    pub insert_text: Option<String>,
    pub kind: Option<u32>,
}

/// Parsed LSP `Location` (e.g. `textDocument/definition`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LspLocation {
    pub uri: Uri,
    pub range: Range,
}

/// Reads a single `Content-Length`-framed JSON-RPC 2.0 message. Returns `Ok(None)` on clean EOF.
pub async fn read_lsp_message<R: AsyncBufRead + Unpin>(
    reader: &mut R,
) -> Result<Option<Value>, LspError> {
    let mut content_length: Option<usize> = None;
    let mut header_line = String::new();

    loop {
        header_line.clear();
        let n = reader.read_line(&mut header_line).await?;
        if n == 0 {
            if content_length.is_none() {
                return Ok(None);
            }
            return Err(LspError::Closed);
        }
        let trimmed = header_line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((key, val)) = trimmed.split_once(':') {
            if key.trim().eq_ignore_ascii_case("Content-Length") {
                let len = val.trim().parse::<usize>().map_err(|e| {
                    LspError::Protocol(format!("invalid Content-Length '{val}': {e}"))
                })?;
                content_length = Some(len);
            }
        }
    }

    let len =
        content_length.ok_or_else(|| LspError::Protocol("missing Content-Length header".into()))?;
    if len > MAX_LSP_MESSAGE_BYTES {
        return Err(LspError::Protocol(format!(
            "LSP payload ({len} bytes) exceeds 32 MiB safety cap"
        )));
    }

    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload).await?;
    let val: Value = serde_json::from_slice(&payload)?;
    Ok(Some(val))
}

/// Writes a single `Content-Length`-framed JSON-RPC 2.0 message and flushes.
pub async fn write_lsp_message<W: AsyncWrite + Unpin>(
    writer: &mut W,
    msg: &Value,
) -> Result<(), LspError> {
    let body = serde_json::to_vec(msg)?;
    let header = format!("Content-Length: {}\r\n\r\n", body.len());
    writer.write_all(header.as_bytes()).await?;
    writer.write_all(&body).await?;
    writer.flush().await?;
    Ok(())
}

/// Multiplexed asynchronous LSP 3.17 client bridging a language server directly into [`OxideWorkbench`].
pub struct LspClient {
    server_id: String,
    next_id: AtomicI64,
    outbound_tx: mpsc::UnboundedSender<Value>,
    pending: PendingMap,
    server_capabilities: RwLock<Value>,
    _child: Mutex<Option<Child>>,
}

impl LspClient {
    /// Spawns a native LSP server child process connected over stdio pipes.
    pub fn spawn(
        spec: &LspServerSpec,
        workspace_root: &Path,
        diagnostics: Arc<RwLock<DiagnosticStore>>,
        output_channels: Option<Arc<RwLock<OutputChannelStore>>>,
    ) -> Result<Arc<Self>, LspError> {
        let mut cmd = Command::new(&spec.command);
        cmd.args(&spec.args)
            .current_dir(workspace_root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let mut child = cmd.spawn()?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| LspError::Protocol("failed to capture LSP stdin".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| LspError::Protocol("failed to capture LSP stdout".into()))?;

        if let Some(stderr) = child.stderr.take() {
            let sid = spec.id.clone();
            let out_opt = output_channels.clone();
            tokio::spawn(async move {
                let mut err_reader = BufReader::new(stderr);
                let mut line = String::new();
                while let Ok(n) = err_reader.read_line(&mut line).await {
                    if n == 0 {
                        break;
                    }
                    let trimmed = line.trim_end();
                    if !trimmed.is_empty() {
                        debug!(lsp = %sid, "{trimmed}");
                        if let Some(out) = &out_opt {
                            if let Ok(mut store) = out.write() {
                                store.append(&format!("LSP: {sid}"), &format!("[stderr] {line}"));
                            }
                        }
                    }
                    line.clear();
                }
            });
        }

        let client = Self::from_transport_inner(
            spec.id.clone(),
            BufReader::new(stdout),
            stdin,
            diagnostics,
            output_channels,
            Some(child),
        );
        info!(server = %spec.id, command = %spec.command, "Spawned native LSP 3.17 server");
        Ok(client)
    }

    /// Connects an [`LspClient`] over any `AsyncRead + AsyncWrite` transport (ideal for duplex tests).
    pub fn from_transport<R, W>(
        server_id: impl Into<String>,
        reader: R,
        writer: W,
        diagnostics: Arc<RwLock<DiagnosticStore>>,
        output_channels: Option<Arc<RwLock<OutputChannelStore>>>,
    ) -> Arc<Self>
    where
        R: tokio::io::AsyncRead + Unpin + Send + 'static,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        Self::from_transport_inner(
            server_id.into(),
            BufReader::new(reader),
            writer,
            diagnostics,
            output_channels,
            None,
        )
    }

    fn from_transport_inner<R, W>(
        server_id: String,
        mut reader: BufReader<R>,
        mut writer: W,
        diagnostics: Arc<RwLock<DiagnosticStore>>,
        output_channels: Option<Arc<RwLock<OutputChannelStore>>>,
        child: Option<Child>,
    ) -> Arc<Self>
    where
        R: tokio::io::AsyncRead + Unpin + Send + 'static,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        let (outbound_tx, mut outbound_rx) = mpsc::unbounded_channel::<Value>();
        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));

        // Writer task
        tokio::spawn(async move {
            while let Some(msg) = outbound_rx.recv().await {
                if let Err(err) = write_lsp_message(&mut writer, &msg).await {
                    warn!(error = %err, "LSP writer closed");
                    break;
                }
            }
        });

        // Reader & notification dispatcher task
        let pending_reader = Arc::clone(&pending);
        let outbound_reply = outbound_tx.clone();
        let owner = format!("lsp:{server_id}");
        let channel_name = format!("LSP: {server_id}");
        let server_label = server_id.clone();

        tokio::spawn(async move {
            loop {
                let msg = match read_lsp_message(&mut reader).await {
                    Ok(Some(m)) => m,
                    Ok(None) => break,
                    Err(err) => {
                        warn!(server = %server_label, error = %err, "LSP reader terminated");
                        break;
                    }
                };

                let has_method = msg.get("method").and_then(Value::as_str);
                let has_id = msg.get("id");

                match (has_method, has_id) {
                    // 1. Response to an outgoing client request
                    (None, Some(id_val)) => {
                        if let Some(id) = id_val.as_i64() {
                            if let Some(tx) = pending_reader.lock().await.remove(&id) {
                                if let Some(err_obj) = msg.get("error") {
                                    let code = err_obj
                                        .get("code")
                                        .and_then(Value::as_i64)
                                        .unwrap_or(-32603);
                                    let message = err_obj
                                        .get("message")
                                        .and_then(Value::as_str)
                                        .unwrap_or("unknown LSP error")
                                        .to_string();
                                    let _ = tx.send(Err(LspError::ServerError {
                                        server: server_label.clone(),
                                        code,
                                        message,
                                    }));
                                } else {
                                    let res = msg.get("result").cloned().unwrap_or(Value::Null);
                                    let _ = tx.send(Ok(res));
                                }
                            }
                        }
                    }
                    // 2. Server-to-client request (must reply so server never deadlocks)
                    (Some(method), Some(id_val)) => {
                        let result = match method {
                            "workspace/configuration" => {
                                let count = msg
                                    .get("params")
                                    .and_then(|p| p.get("items"))
                                    .and_then(Value::as_array)
                                    .map(Vec::len)
                                    .unwrap_or(0);
                                Value::Array(vec![Value::Null; count])
                            }
                            _ => Value::Null,
                        };
                        let _ = outbound_reply.send(json!({
                            "jsonrpc": "2.0",
                            "id": id_val,
                            "result": result,
                        }));
                    }
                    // 3. Server-to-client notification
                    (Some(method), None) => {
                        let params = msg.get("params").cloned().unwrap_or(Value::Null);
                        match method {
                            "textDocument/publishDiagnostics" => {
                                handle_publish_diagnostics(&owner, &params, &diagnostics);
                            }
                            "window/logMessage" | "window/showMessage" => {
                                if let Some(text) = params.get("message").and_then(Value::as_str) {
                                    if let Some(out) = &output_channels {
                                        if let Ok(mut store) = out.write() {
                                            store.append(&channel_name, &format!("{text}\n"));
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    (None, None) => {}
                }
            }

            // Fail any remaining inflight requests cleanly on EOF.
            let mut guard = pending_reader.lock().await;
            for (_, tx) in guard.drain() {
                let _ = tx.send(Err(LspError::Closed));
            }
        });

        Arc::new(Self {
            server_id,
            next_id: AtomicI64::new(1),
            outbound_tx,
            pending,
            server_capabilities: RwLock::new(Value::Null),
            _child: Mutex::new(child),
        })
    }

    pub fn server_id(&self) -> &str {
        &self.server_id
    }

    pub fn capabilities(&self) -> Value {
        self.server_capabilities
            .read()
            .map(|c| c.clone())
            .unwrap_or(Value::Null)
    }

    /// Sends a JSON-RPC 2.0 request and awaits its response.
    pub async fn request(&self, method: &str, params: Value) -> Result<Value, LspError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().await.insert(id, tx);

        let payload = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });
        if self.outbound_tx.send(payload).is_err() {
            self.pending.lock().await.remove(&id);
            return Err(LspError::Closed);
        }

        rx.await.map_err(|_| LspError::Closed)?
    }

    /// Sends a fire-and-forget JSON-RPC 2.0 notification.
    pub fn notify(&self, method: &str, params: Value) -> Result<(), LspError> {
        self.outbound_tx
            .send(json!({
                "jsonrpc": "2.0",
                "method": method,
                "params": params,
            }))
            .map_err(|_| LspError::Closed)
    }

    /// Executes the LSP 3.17 `initialize` -> `initialized` handshake.
    pub async fn initialize(&self, workspace_root_uri: &Uri) -> Result<Value, LspError> {
        let params = json!({
            "processId": std::process::id(),
            "clientInfo": {
                "name": "OxideCode",
                "version": env!("CARGO_PKG_VERSION"),
            },
            "rootUri": workspace_root_uri.to_string(),
            "workspaceFolders": [{
                "uri": workspace_root_uri.to_string(),
                "name": workspace_root_uri
                    .path()
                    .rsplit('/')
                    .next()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("workspace"),
            }],
            "capabilities": {
                "workspace": {
                    "configuration": true,
                    "workspaceFolders": true,
                },
                "textDocument": {
                    "synchronization": {
                        "dynamicRegistration": false,
                        "didSave": true,
                    },
                    "hover": {
                        "contentFormat": ["markdown", "plaintext"],
                    },
                    "completion": {
                        "completionItem": {
                            "snippetSupport": true,
                        },
                    },
                    "definition": { "linkSupport": false },
                    "formatting": { "dynamicRegistration": false },
                    "publishDiagnostics": { "relatedInformation": true },
                }
            }
        });

        let result = self.request("initialize", params).await?;
        if let Some(caps) = result.get("capabilities") {
            if let Ok(mut guard) = self.server_capabilities.write() {
                *guard = caps.clone();
            }
        }
        self.notify("initialized", json!({}))?;
        Ok(result)
    }

    pub fn did_open(
        &self,
        uri: &Uri,
        language_id: &str,
        version: i64,
        text: &str,
    ) -> Result<(), LspError> {
        self.notify(
            "textDocument/didOpen",
            json!({
                "textDocument": {
                    "uri": uri.to_string(),
                    "languageId": language_id,
                    "version": version,
                    "text": text,
                }
            }),
        )
    }

    pub fn did_change(&self, uri: &Uri, version: i64, full_text: &str) -> Result<(), LspError> {
        self.notify(
            "textDocument/didChange",
            json!({
                "textDocument": {
                    "uri": uri.to_string(),
                    "version": version,
                },
                "contentChanges": [{ "text": full_text }],
            }),
        )
    }

    pub fn did_save(&self, uri: &Uri, text: Option<&str>) -> Result<(), LspError> {
        let mut params = json!({ "textDocument": { "uri": uri.to_string() } });
        if let Some(t) = text {
            params["text"] = json!(t);
        }
        self.notify("textDocument/didSave", params)
    }

    pub fn did_close(&self, uri: &Uri) -> Result<(), LspError> {
        self.notify(
            "textDocument/didClose",
            json!({ "textDocument": { "uri": uri.to_string() } }),
        )
    }

    pub async fn hover(
        &self,
        uri: &Uri,
        line: u32,
        character: u32,
    ) -> Result<Option<LspHover>, LspError> {
        let val = self
            .request(
                "textDocument/hover",
                json!({
                    "textDocument": { "uri": uri.to_string() },
                    "position": { "line": line, "character": character },
                }),
            )
            .await?;
        if val.is_null() {
            return Ok(None);
        }
        let contents = extract_hover_contents(val.get("contents"));
        let range = val.get("range").and_then(parse_lsp_range);
        Ok(Some(LspHover { contents, range }))
    }

    pub async fn completion(
        &self,
        uri: &Uri,
        line: u32,
        character: u32,
    ) -> Result<Vec<LspCompletionItem>, LspError> {
        let val = self
            .request(
                "textDocument/completion",
                json!({
                    "textDocument": { "uri": uri.to_string() },
                    "position": { "line": line, "character": character },
                }),
            )
            .await?;
        let raw_items = if let Some(arr) = val.as_array() {
            arr.as_slice()
        } else if let Some(arr) = val.get("items").and_then(Value::as_array) {
            arr.as_slice()
        } else {
            return Ok(Vec::new());
        };

        Ok(raw_items
            .iter()
            .filter_map(|item| {
                let label = item.get("label").and_then(Value::as_str)?.to_string();
                Some(LspCompletionItem {
                    label,
                    detail: item
                        .get("detail")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    insert_text: item
                        .get("insertText")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    kind: item.get("kind").and_then(Value::as_u64).map(|k| k as u32),
                })
            })
            .collect())
    }

    pub async fn definition(
        &self,
        uri: &Uri,
        line: u32,
        character: u32,
    ) -> Result<Vec<LspLocation>, LspError> {
        let val = self
            .request(
                "textDocument/definition",
                json!({
                    "textDocument": { "uri": uri.to_string() },
                    "position": { "line": line, "character": character },
                }),
            )
            .await?;

        let mut locs = Vec::new();
        if let Some(arr) = val.as_array() {
            for item in arr {
                if let Some(loc) = parse_lsp_location(item) {
                    locs.push(loc);
                }
            }
        } else if let Some(loc) = parse_lsp_location(&val) {
            locs.push(loc);
        }
        Ok(locs)
    }

    pub async fn format_document(
        &self,
        uri: &Uri,
        tab_size: u32,
        insert_spaces: bool,
    ) -> Result<Vec<TextEdit>, LspError> {
        let val = self
            .request(
                "textDocument/formatting",
                json!({
                    "textDocument": { "uri": uri.to_string() },
                    "options": {
                        "tabSize": tab_size,
                        "insertSpaces": insert_spaces,
                    },
                }),
            )
            .await?;

        let Some(arr) = val.as_array() else {
            return Ok(Vec::new());
        };
        Ok(arr
            .iter()
            .filter_map(|e| {
                let range = parse_lsp_range(e.get("range")?)?;
                let text = e.get("newText").and_then(Value::as_str)?.to_string();
                Some(TextEdit { range, text })
            })
            .collect())
    }

    pub async fn shutdown(&self) -> Result<(), LspError> {
        let _ = self.request("shutdown", Value::Null).await;
        let _ = self.notify("exit", Value::Null);
        if let Some(mut child) = self._child.lock().await.take() {
            let _ = child.kill().await;
        }
        Ok(())
    }
}

/// Manages Tier 1 native LSP server specs and active [`LspClient`] sessions per workspace.
pub struct LspManager {
    specs: RwLock<HashMap<String, LspServerSpec>>,
    clients: Mutex<HashMap<String, Arc<LspClient>>>,
}

impl Default for LspManager {
    fn default() -> Self {
        Self::with_builtin_presets()
    }
}

impl LspManager {
    /// Creates an [`LspManager`] pre-loaded with standard Tier 1 language server presets.
    pub fn with_builtin_presets() -> Self {
        let mgr = Self {
            specs: RwLock::new(HashMap::new()),
            clients: Mutex::new(HashMap::new()),
        };
        for spec in [
            LspServerSpec {
                id: "rust-analyzer".into(),
                language_ids: vec!["rust".into()],
                command: "rust-analyzer".into(),
                args: vec![],
            },
            LspServerSpec {
                id: "pyright".into(),
                language_ids: vec!["python".into()],
                command: "pyright-langserver".into(),
                args: vec!["--stdio".into()],
            },
            LspServerSpec {
                id: "typescript-language-server".into(),
                language_ids: vec![
                    "typescript".into(),
                    "typescriptreact".into(),
                    "javascript".into(),
                    "javascriptreact".into(),
                ],
                command: "typescript-language-server".into(),
                args: vec!["--stdio".into()],
            },
            LspServerSpec {
                id: "gopls".into(),
                language_ids: vec!["go".into()],
                command: "gopls".into(),
                args: vec![],
            },
            LspServerSpec {
                id: "clangd".into(),
                language_ids: vec!["c".into(), "cpp".into()],
                command: "clangd".into(),
                args: vec![],
            },
        ] {
            mgr.register_server(spec);
        }
        mgr
    }

    pub fn register_server(&self, spec: LspServerSpec) {
        if let Ok(mut map) = self.specs.write() {
            map.insert(spec.id.clone(), spec);
        }
    }

    pub fn spec_for_language(&self, language_id: &str) -> Option<LspServerSpec> {
        let map = self.specs.read().ok()?;
        map.values()
            .find(|s| s.language_ids.iter().any(|l| l == language_id))
            .cloned()
    }

    pub fn list_specs(&self) -> Vec<LspServerSpec> {
        let mut out: Vec<LspServerSpec> = self
            .specs
            .read()
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default();
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }

    /// Starts (or reuses) the native LSP server for `language_id` and executes `initialize`.
    pub async fn ensure_client_for_language(
        &self,
        language_id: &str,
        workspace_root: &Path,
        diagnostics: Arc<RwLock<DiagnosticStore>>,
        output_channels: Option<Arc<RwLock<OutputChannelStore>>>,
    ) -> Result<Arc<LspClient>, LspError> {
        let spec = self
            .spec_for_language(language_id)
            .ok_or_else(|| LspError::NoServerForLanguage(language_id.to_string()))?;

        let mut clients = self.clients.lock().await;
        if let Some(existing) = clients.get(&spec.id) {
            return Ok(Arc::clone(existing));
        }

        let client = LspClient::spawn(&spec, workspace_root, diagnostics, output_channels)?;
        let root_uri = Uri::file(workspace_root);
        client.initialize(&root_uri).await?;
        clients.insert(spec.id.clone(), Arc::clone(&client));
        Ok(client)
    }

    pub async fn active_server_ids(&self) -> Vec<String> {
        let guard = self.clients.lock().await;
        let mut ids: Vec<String> = guard.keys().cloned().collect();
        ids.sort();
        ids
    }
}

fn handle_publish_diagnostics(
    owner: &str,
    params: &Value,
    diagnostics: &Arc<RwLock<DiagnosticStore>>,
) {
    let Some(uri_str) = params.get("uri").and_then(Value::as_str) else {
        return;
    };
    let Ok(uri) = Uri::parse(uri_str) else {
        return;
    };
    let items = params
        .get("diagnostics")
        .and_then(Value::as_array)
        .map(|raw| {
            raw.iter()
                .map(|d| {
                    let range = d
                        .get("range")
                        .and_then(parse_lsp_range)
                        .unwrap_or_else(|| Range::new(Position::new(0, 0), Position::new(0, 0)));
                    // LSP DiagnosticSeverity: 1=Error, 2=Warning, 3=Information, 4=Hint
                    let severity = match d.get("severity").and_then(Value::as_u64).unwrap_or(1) {
                        1 => DiagnosticSeverity::Error,
                        2 => DiagnosticSeverity::Warning,
                        3 => DiagnosticSeverity::Information,
                        _ => DiagnosticSeverity::Hint,
                    };
                    let code = d.get("code").and_then(|c| {
                        c.as_str()
                            .map(str::to_string)
                            .or_else(|| c.as_i64().map(|n| n.to_string()))
                    });
                    WorkspaceDiagnostic {
                        uri: uri.clone(),
                        line: range.start.line,
                        start_char: range.start.character,
                        end_line: range.end.line,
                        end_char: range.end.character,
                        message: d
                            .get("message")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        severity,
                        source: d
                            .get("source")
                            .and_then(Value::as_str)
                            .unwrap_or(owner)
                            .to_string(),
                        code,
                    }
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    if let Ok(mut store) = diagnostics.write() {
        store.set_for_owner(owner, &uri, items);
    }
}

fn parse_lsp_range(val: &Value) -> Option<Range> {
    let start = val.get("start")?;
    let end = val.get("end")?;
    let sl = start.get("line")?.as_u64()? as u32;
    let sc = start.get("character")?.as_u64()? as u32;
    let el = end.get("line")?.as_u64()? as u32;
    let ec = end.get("character")?.as_u64()? as u32;
    Some(Range::new(Position::new(sl, sc), Position::new(el, ec)))
}

fn parse_lsp_location(val: &Value) -> Option<LspLocation> {
    let uri_str = val
        .get("uri")
        .or_else(|| val.get("targetUri"))
        .and_then(Value::as_str)?;
    let uri = Uri::parse(uri_str).ok()?;
    let range = val
        .get("range")
        .or_else(|| val.get("targetRange"))
        .and_then(parse_lsp_range)?;
    Some(LspLocation { uri, range })
}

fn extract_hover_contents(val: Option<&Value>) -> String {
    match val {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Object(obj)) => obj
            .get("value")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        Some(Value::Array(arr)) => arr
            .iter()
            .map(|v| extract_hover_contents(Some(v)))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n"),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn lsp_317_full_lifecycle_diagnostics_hover_completion_and_formatting() {
        let (client_io, server_io) = tokio::io::duplex(64 * 1024);
        let (c_read, c_write) = tokio::io::split(client_io);
        let (s_read, mut s_write) = tokio::io::split(server_io);

        // Mock LSP 3.17 server speaking authentic Content-Length JSON-RPC 2.0.
        let server_task = tokio::spawn(async move {
            let mut s_reader = BufReader::new(s_read);
            while let Ok(Some(msg)) = read_lsp_message(&mut s_reader).await {
                let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
                let id = msg.get("id").cloned();

                match method {
                    "initialize" => {
                        let _ = write_lsp_message(
                            &mut s_write,
                            &json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {
                                    "capabilities": {
                                        "hoverProvider": true,
                                        "completionProvider": { "triggerCharacters": ["."] },
                                        "definitionProvider": true,
                                        "documentFormattingProvider": true
                                    }
                                }
                            }),
                        )
                        .await;
                    }
                    "textDocument/didOpen" => {
                        let uri = msg["params"]["textDocument"]["uri"]
                            .as_str()
                            .unwrap_or("file:///workspace/lib.rs");
                        // Emit a live diagnostic + log notification like rust-analyzer.
                        let _ = write_lsp_message(
                            &mut s_write,
                            &json!({
                                "jsonrpc": "2.0",
                                "method": "window/logMessage",
                                "params": { "type": 3, "message": "Analyzed lib.rs cleanly" }
                            }),
                        )
                        .await;
                        let _ = write_lsp_message(
                            &mut s_write,
                            &json!({
                                "jsonrpc": "2.0",
                                "method": "textDocument/publishDiagnostics",
                                "params": {
                                    "uri": uri,
                                    "diagnostics": [{
                                        "range": {
                                            "start": { "line": 1, "character": 4 },
                                            "end": { "line": 1, "character": 12 }
                                        },
                                        "severity": 1,
                                        "code": "E0425",
                                        "source": "rust-analyzer",
                                        "message": "cannot find value `missing` in this scope"
                                    }]
                                }
                            }),
                        )
                        .await;
                    }
                    "textDocument/hover" => {
                        let _ = write_lsp_message(
                            &mut s_write,
                            &json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {
                                    "contents": { "kind": "markdown", "value": "```rust\nfn main()\n```" }
                                }
                            }),
                        )
                        .await;
                    }
                    "textDocument/completion" => {
                        let _ = write_lsp_message(
                            &mut s_write,
                            &json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {
                                    "isIncomplete": false,
                                    "items": [
                                        { "label": "println!", "kind": 15, "detail": "macro_rules! println" }
                                    ]
                                }
                            }),
                        )
                        .await;
                    }
                    "textDocument/formatting" => {
                        let _ = write_lsp_message(
                            &mut s_write,
                            &json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": [{
                                    "range": {
                                        "start": { "line": 0, "character": 0 },
                                        "end": { "line": 0, "character": 6 }
                                    },
                                    "newText": "fn main() {}"
                                }]
                            }),
                        )
                        .await;
                    }
                    "shutdown" => {
                        let _ = write_lsp_message(
                            &mut s_write,
                            &json!({ "jsonrpc": "2.0", "id": id, "result": null }),
                        )
                        .await;
                    }
                    "exit" => break,
                    _ => {}
                }
            }
        });

        let diags = Arc::new(RwLock::new(DiagnosticStore::default()));
        let output = Arc::new(RwLock::new(OutputChannelStore::default()));
        let client = LspClient::from_transport(
            "mock-rust-analyzer",
            c_read,
            c_write,
            Arc::clone(&diags),
            Some(Arc::clone(&output)),
        );

        let root_uri = Uri::parse("file:///workspace").expect("root uri");
        let init = client.initialize(&root_uri).await.expect("initialize");
        assert_eq!(init["capabilities"]["hoverProvider"], json!(true));

        let doc_uri = Uri::parse("file:///workspace/lib.rs").expect("doc uri");
        client
            .did_open(&doc_uri, "rust", 1, "fn main() {\n    missing;\n}")
            .expect("didOpen");

        // Hover & Completion & Formatting RPCs
        let hover = client
            .hover(&doc_uri, 0, 3)
            .await
            .expect("hover")
            .expect("hover payload");
        assert!(hover.contents.contains("fn main()"));

        let items = client.completion(&doc_uri, 1, 4).await.expect("completion");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].label, "println!");

        let edits = client
            .format_document(&doc_uri, 4, true)
            .await
            .expect("format");
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].text, "fn main() {}");

        // Verify diagnostics & output log arrived into live Workbench stores.
        assert_eq!(diags.read().expect("diags").counts(), (1, 0));
        let listed = diags.read().expect("diags").for_uri(&doc_uri);
        assert_eq!(listed[0].code.as_deref(), Some("E0425"));
        assert!(output
            .read()
            .expect("out")
            .content("LSP: mock-rust-analyzer")
            .contains("Analyzed lib.rs"));

        client.shutdown().await.expect("shutdown");
        let _ = server_task.await;
    }

    #[test]
    fn lsp_manager_registers_builtin_tier1_presets() {
        let mgr = LspManager::with_builtin_presets();
        assert_eq!(
            mgr.spec_for_language("rust").expect("rust").command,
            "rust-analyzer"
        );
        assert_eq!(
            mgr.spec_for_language("python").expect("py").command,
            "pyright-langserver"
        );
        assert!(mgr.list_specs().len() >= 5);
    }
}
