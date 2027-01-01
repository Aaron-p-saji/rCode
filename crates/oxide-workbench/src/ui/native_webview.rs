//! Native Embedded Child OS WebView Host (`wry` -> Edge WebView2 / WKWebView / WebKitGTK, `T136`, `T142`).
//!
//! Pure `#![forbid(unsafe_code)]` implementation that embeds real VS Code extension WebViews
//! (such as Google Antigravity, Claude Code, REST Client, Mermaid, etc.) directly inside the exact
//! screen rectangle of whichever Workbench container hosts them (`Primary Side Bar`,
//! `Secondary Side Bar`, or `Bottom Panel`), complete with:
//! - Local loopback `http://127.0.0.1:<ephemeral_port>` secure origin (`T142`): satisfies Chromium's
//!   Secure Context rules, `localStorage`, `frame-ancestors http://127.0.0.1:*`, AND extension origin
//!   whitelists (`isAllowedExtensionOrigin` in Antigravity's Jetski iframe) with zero external exposure
//! - Same-origin `/__res/<encoded>` asset serving strictly sandboxed by [`WebviewResourcePolicy`]
//! - `acquireVsCodeApi()` bidirectional IPC bridge (`postMessage` <-> `ExtHostWebviews.$onMessage`)
//!   with `page_ready` queue so zero messages are dropped during initial load or HTML version swaps
//! - Live `--vscode-*` CSS theme variable injection (cached per `(html_version, theme.id)` for zero
//!   per-frame allocation overhead) & automatic occlusion hiding whenever egui popups/menus open.

use crate::contrib::webview::{build_vscode_theme_css, WebviewResourcePolicy};
use crate::{ColorTheme, OxideWorkbench};
use serde_json::Value;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, RwLock};
use wry::dpi::{LogicalPosition, LogicalSize, Position, Size};
use wry::http::{Response, StatusCode};
use wry::{Rect as WryRect, WebView, WebViewBuilder};

/// Desired screen rectangle & identity for the currently visible extension WebView in this frame.
#[derive(Debug, Clone)]
pub struct NativeWebviewTarget {
    pub handle: String,
    pub view_id: String,
    pub rect: egui::Rect,
}

struct LiveWebviewInstance {
    webview: WebView,
    last_html_version: u64,
    last_rect: egui::Rect,
    visible: bool,
    page_ready: bool,
    pending_messages: Vec<Value>,
}

/// Manages real embedded child WebView2/WKWebView/WebKitGTK instances attached to `eframe::Frame`.
pub struct NativeWebviewHost {
    instances: HashMap<String, LiveWebviewInstance>,
    html_docs: Arc<RwLock<HashMap<String, String>>>,
    resource_roots: Arc<RwLock<Vec<PathBuf>>>,
    prepared_cache: HashMap<String, (u64, String)>,
    loopback_port: Option<u16>,
    ipc_tx: Sender<(String, Value)>,
    ipc_rx: Receiver<(String, Value)>,
    last_error: Option<String>,
}

impl Default for NativeWebviewHost {
    fn default() -> Self {
        let (ipc_tx, ipc_rx) = mpsc::channel();
        Self {
            instances: HashMap::new(),
            html_docs: Arc::new(RwLock::new(HashMap::new())),
            resource_roots: Arc::new(RwLock::new(Vec::new())),
            prepared_cache: HashMap::new(),
            loopback_port: None,
            ipc_tx,
            ipc_rx,
            last_error: None,
        }
    }
}

impl NativeWebviewHost {
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub fn has_live_instance(&self, handle: &str) -> bool {
        self.instances.contains_key(handle)
    }

    /// Lazily starts the loopback `127.0.0.1:0` HTTP/1.1 server on first WebView mount.
    fn ensure_loopback_port(&mut self) -> Option<u16> {
        if let Some(p) = self.loopback_port {
            return Some(p);
        }
        let port = start_loopback_webview_server(
            Arc::clone(&self.html_docs),
            Arc::clone(&self.resource_roots),
        )?;
        self.loopback_port = Some(port);
        Some(port)
    }

    /// Synchronizes all native child WebView bounds, visibility, HTML updates, and bidirectional
    /// `postMessage` IPC for the current frame.
    pub fn sync_frame(
        &mut self,
        frame: &eframe::Frame,
        target: Option<NativeWebviewTarget>,
        occluded_by_popup: bool,
        theme: &ColorTheme,
        workbench: &Arc<OxideWorkbench>,
        rt_handle: &tokio::runtime::Handle,
    ) {
        // 1. Drain any incoming messages from WebView2 -> handle internal lifecycle signals or forward to ExtHost
        while let Ok((handle, msg)) = self.ipc_rx.try_recv() {
            if let Some(kind) = msg.get("__oxide_internal").and_then(|v| v.as_str()) {
                match kind {
                    "page_ready" => {
                        if let Some(inst) = self.instances.get_mut(&handle) {
                            inst.page_ready = true;
                            let queued = std::mem::take(&mut inst.pending_messages);
                            for pending in queued {
                                dispatch_message_to_webview(&inst.webview, &pending);
                            }
                        }
                    }
                    "console_error" => {
                        let detail = msg
                            .get("message")
                            .and_then(|v| v.as_str())
                            .unwrap_or("unknown");
                        tracing::warn!(handle = %handle, "WebView JS error: {detail}");
                    }
                    _ => {}
                }
                continue;
            }
            if let Ok(mut wv) = workbench.webviews.write() {
                wv.receive_message_from_webview(&handle, msg.clone());
            }
            let wb = Arc::clone(workbench);
            rt_handle.spawn(async move {
                let _ = wb.ext_host.post_message_to_webview(&handle, msg).await;
            });
        }

        // 2. If occluded by any egui popup/menu/modal/drag-overlay or no active target, hide all
        let Some(target) = target
            .filter(|t| !occluded_by_popup && t.rect.width() >= 40.0 && t.rect.height() >= 40.0)
        else {
            for inst in self.instances.values_mut() {
                if inst.visible {
                    let _ = inst.webview.set_visible(false);
                    inst.visible = false;
                }
            }
            return;
        };

        // Hide any other inactive WebViews so only the active target is shown
        for (h, inst) in self.instances.iter_mut() {
            if h != &target.handle && inst.visible {
                let _ = inst.webview.set_visible(false);
                inst.visible = false;
            }
        }

        // 3. Look up latest WebView HTML + options from `workbench.webviews`
        let record = workbench.webviews.read().ok().and_then(|wv| {
            wv.get_panel(&target.handle)
                .cloned()
                .or_else(|| wv.find_panel_by_view_type(&target.view_id))
        });
        let Some(rec) = record else {
            return;
        };
        if rec.html.trim().is_empty() {
            return;
        }

        let loopback_port = self.ensure_loopback_port();

        // Only rebuild HTML document & resource roots when html_version or active theme changes!
        let needs_prepare = self
            .prepared_cache
            .get(&rec.handle)
            .is_none_or(|(ver, tid)| *ver != rec.html_version || tid != &theme.id);
        if needs_prepare {
            if let Ok(mut roots) = self.resource_roots.write() {
                roots.clear();
                roots.extend(rec.options.local_resource_roots.iter().cloned());
                for ext in workbench.ext_host.list_extensions() {
                    roots.push(ext.rvx_dir.join("payload").join("extension"));
                }
            }
            let wrapped_html = prepare_webview_document(&rec.html, theme, loopback_port);
            if let Ok(mut docs) = self.html_docs.write() {
                docs.insert(rec.handle.clone(), wrapped_html);
            }
            self.prepared_cache
                .insert(rec.handle.clone(), (rec.html_version, theme.id.clone()));
        }

        let bounds = egui_rect_to_wry_rect(target.rect);
        let url_base = host_doc_url(loopback_port, &rec.handle, rec.html_version);

        // 4. Create child `wry::WebView` on demand, or update bounds/visibility/HTML if already live
        if let Some(inst) = self.instances.get_mut(&rec.handle) {
            if (inst.last_rect.min - target.rect.min).length_sq() > 0.5
                || (inst.last_rect.size() - target.rect.size()).length_sq() > 0.5
            {
                let _ = inst.webview.set_bounds(bounds);
                inst.last_rect = target.rect;
            }
            if !inst.visible {
                let _ = inst.webview.set_visible(true);
                inst.visible = true;
            }
            if inst.last_html_version != rec.html_version {
                inst.page_ready = false;
                inst.pending_messages.clear();
                let _ = inst.webview.load_url(&url_base);
                inst.last_html_version = rec.html_version;
            }
        } else {
            let init_script = build_init_preload_script(theme);
            let tx = self.ipc_tx.clone();
            let handle_for_ipc = rec.handle.clone();
            let docs_ref = Arc::clone(&self.html_docs);
            let roots_ref = Arc::clone(&self.resource_roots);

            let build_res = WebViewBuilder::new()
                .with_bounds(bounds)
                .with_visible(true)
                .with_background_color((0x18, 0x18, 0x18, 255))
                .with_initialization_script(&init_script)
                .with_ipc_handler(move |req| {
                    let raw = req.body();
                    let val: Value = serde_json::from_str(raw)
                        .unwrap_or_else(|_| Value::String(raw.to_string()));
                    let _ = tx.send((handle_for_ipc.clone(), val));
                })
                .with_custom_protocol("oxide-webview".into(), move |_wv_id, req| {
                    handle_custom_protocol_request(req.uri().path(), &docs_ref, &roots_ref)
                })
                .with_url(&url_base)
                .build_as_child(frame);

            match build_res {
                Ok(webview) => {
                    self.last_error = None;
                    self.instances.insert(
                        rec.handle.clone(),
                        LiveWebviewInstance {
                            webview,
                            last_html_version: rec.html_version,
                            last_rect: target.rect,
                            visible: true,
                            page_ready: false,
                            pending_messages: Vec::new(),
                        },
                    );
                }
                Err(err) => {
                    self.last_error = Some(format!("WebView2 init error: {err}"));
                }
            }
        }

        // 5. Pump outgoing Extension Host -> WebView `postMessage` queue into WebView2
        let outgoing = workbench
            .webviews
            .write()
            .map(|mut wv| wv.drain_host_to_webview_messages(&rec.handle))
            .unwrap_or_default();
        if !outgoing.is_empty() {
            if let Some(inst) = self.instances.get_mut(&rec.handle) {
                for msg in outgoing {
                    if inst.page_ready {
                        dispatch_message_to_webview(&inst.webview, &msg);
                    } else {
                        inst.pending_messages.push(msg);
                    }
                }
            }
        }
    }
}

/// Starts a lightweight loopback-only (`127.0.0.1:0`) HTTP/1.1 asset & host document server.
/// Serving extension WebViews from `http://127.0.0.1:<port>` ensures 100% compatibility with
/// `frame-ancestors http://127.0.0.1:*` headers and Chromium Secure Context APIs.
fn start_loopback_webview_server(
    docs: Arc<RwLock<HashMap<String, String>>>,
    roots: Arc<RwLock<Vec<PathBuf>>>,
) -> Option<u16> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).ok()?;
    let port = listener.local_addr().ok()?.port();
    let _ = std::thread::Builder::new()
        .name("oxide-webview-loopback".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let d = Arc::clone(&docs);
                let r = Arc::clone(&roots);
                let _ = std::thread::spawn(move || {
                    handle_loopback_http_connection(stream, &d, &r);
                });
            }
        });
    Some(port)
}

fn handle_loopback_http_connection(
    mut stream: TcpStream,
    docs: &Arc<RwLock<HashMap<String, String>>>,
    roots: &Arc<RwLock<Vec<PathBuf>>>,
) {
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(3)));
    let mut buf = [0u8; 8192];
    let Ok(n) = stream.read(&mut buf) else {
        return;
    };
    if n == 0 {
        return;
    }
    let req_str = String::from_utf8_lossy(&buf[..n]);
    let first_line = req_str.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_target = parts.next().unwrap_or("/");
    if method != "GET" && method != "HEAD" {
        let _ = write_http_response(
            &mut stream,
            405,
            "Method Not Allowed",
            "text/plain",
            b"Method Not Allowed",
            method == "HEAD",
        );
        return;
    }

    let path_only = raw_target.split(['?', '#']).next().unwrap_or("/");
    let trimmed = path_only.trim_start_matches('/');

    if let Some(handle) = trimmed.strip_prefix("__host/") {
        let html = docs
            .read()
            .ok()
            .and_then(|m| m.get(handle).cloned())
            .unwrap_or_else(|| {
                "<!DOCTYPE html><html><body style=\"background:#181818;color:#888\">Loading extension view...</body></html>"
                    .into()
            });
        let _ = write_http_response(
            &mut stream,
            200,
            "OK",
            "text/html; charset=utf-8",
            html.as_bytes(),
            method == "HEAD",
        );
        return;
    }

    let resource_part = trimmed.strip_prefix("__res/").unwrap_or(trimmed);
    let decoded = percent_decode(resource_part);
    let allowed = roots.read().map(|r| r.clone()).unwrap_or_default();
    let policy = WebviewResourcePolicy::new(allowed);
    let uri = format!("oxide-webview-resource://{decoded}");
    match policy.resolve_resource_uri(&uri) {
        Ok(fs_path) => match std::fs::read(&fs_path) {
            Ok(bytes) => {
                let _ = write_http_response(
                    &mut stream,
                    200,
                    "OK",
                    guess_mime(&fs_path),
                    &bytes,
                    method == "HEAD",
                );
            }
            Err(_) => {
                let _ = write_http_response(
                    &mut stream,
                    404,
                    "Not Found",
                    "text/plain",
                    b"Not Found",
                    method == "HEAD",
                );
            }
        },
        Err(_) => {
            let _ = write_http_response(
                &mut stream,
                403,
                "Forbidden",
                "text/plain",
                b"Forbidden",
                method == "HEAD",
            );
        }
    }
}

fn write_http_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    content_type: &str,
    body: &[u8],
    head_only: bool,
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Cache-Control: no-store\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    if !head_only {
        stream.write_all(body)?;
    }
    stream.flush()
}

fn dispatch_message_to_webview(webview: &WebView, msg: &Value) {
    if let Ok(json_str) = serde_json::to_string(msg) {
        let js =
            format!("window.dispatchEvent(new MessageEvent('message', {{ data: {json_str} }}));");
        let _ = webview.evaluate_script(&js);
    }
}

fn egui_rect_to_wry_rect(r: egui::Rect) -> WryRect {
    WryRect {
        position: Position::Logical(LogicalPosition::new(r.min.x as f64, r.min.y as f64)),
        size: Size::Logical(LogicalSize::new(
            r.width().max(1.0) as f64,
            r.height().max(1.0) as f64,
        )),
    }
}

fn host_doc_url(loopback_port: Option<u16>, handle: &str, version: u64) -> String {
    if let Some(port) = loopback_port {
        format!("http://127.0.0.1:{port}/__host/{handle}?v={version}")
    } else if cfg!(target_os = "windows") {
        format!("http://oxide-webview.localhost/__host/{handle}?v={version}")
    } else {
        format!("oxide-webview://localhost/__host/{handle}?v={version}")
    }
}

/// Injects `window.acquireVsCodeApi()` (bridged to `window.ipc.postMessage`) & theme class
/// before any extension WebView script runs.
fn build_init_preload_script(theme: &ColorTheme) -> String {
    let body_class = match theme.ui_theme.as_str() {
        "vs" => "vscode-light",
        "hc-black" => "vscode-high-contrast",
        "hc-light" => "vscode-high-contrast-light",
        _ => "vscode-dark",
    };
    let theme_css = build_vscode_theme_css(theme);
    let theme_css_json = serde_json::to_string(&theme_css).unwrap_or_else(|_| "\"\"".into());
    format!(
        r#"(function() {{
  if (typeof window.acquireVsCodeApi !== 'function') {{
    let _api = null;
    window.acquireVsCodeApi = function() {{
      if (_api) return _api;
      _api = {{
        postMessage(msg) {{
          try {{
            if (window.ipc && typeof window.ipc.postMessage === 'function') {{
              window.ipc.postMessage(JSON.stringify(msg));
            }}
          }} catch (e) {{ console.error('[rCode WebView IPC]', e); }}
        }},
        getState() {{
          try {{
            const raw = window.localStorage.getItem('__oxide_vscode_state__');
            return raw ? JSON.parse(raw) : undefined;
          }} catch (_) {{ return undefined; }}
        }},
        setState(s) {{
          try {{
            window.localStorage.setItem('__oxide_vscode_state__', JSON.stringify(s));
          }} catch (_) {{}}
          return s;
        }}
      }};
      return _api;
    }};
  }}
  function notifyReady() {{
    try {{
      if (document.body && !document.body.classList.contains('{body_class}')) {{
        document.body.classList.add('{body_class}');
      }}
      if (!document.getElementById('oxide-theme-vars')) {{
        const st = document.createElement('style');
        st.id = 'oxide-theme-vars';
        st.textContent = {theme_css_json};
        (document.head || document.documentElement).appendChild(st);
      }}
      if (window.ipc && typeof window.ipc.postMessage === 'function') {{
        window.ipc.postMessage(JSON.stringify({{ __oxide_internal: 'page_ready' }}));
      }}
    }} catch (_) {{}}
  }}
  window.addEventListener('error', function(ev) {{
    try {{
      if (window.ipc && typeof window.ipc.postMessage === 'function') {{
        window.ipc.postMessage(JSON.stringify({{
          __oxide_internal: 'console_error',
          message: String(ev && (ev.message || ev.error) || 'script error')
        }}));
      }}
    }} catch (_) {{}}
  }});
  if (document.readyState === 'loading') {{
    document.addEventListener('DOMContentLoaded', notifyReady);
  }} else {{
    setTimeout(notifyReady, 0);
  }}
}})();"#
    )
}

/// Preserves complete `<!DOCTYPE html>` extension documents verbatim while rewriting local
/// `asWebviewUri` asset URLs onto the same-origin `127.0.0.1:<port>/__res/` server and injecting
/// live `--vscode-*` CSS theme variables.
fn prepare_webview_document(
    raw_html: &str,
    theme: &ColorTheme,
    loopback_port: Option<u16>,
) -> String {
    let rewritten = if let Some(port) = loopback_port {
        let base = format!("http://127.0.0.1:{port}/__res/");
        raw_html
            .replace("http://oxide-webview.localhost/", &base)
            .replace("https://oxide-webview.localhost/", &base)
            .replace("oxide-webview://localhost/", &base)
    } else {
        raw_html.to_string()
    };

    let theme_css = build_vscode_theme_css(theme);
    let body_class = match theme.ui_theme.as_str() {
        "vs" => "vscode-light",
        "hc-black" => "vscode-high-contrast",
        "hc-light" => "vscode-high-contrast-light",
        _ => "vscode-dark",
    };
    let lower = rewritten.to_ascii_lowercase();
    if lower.contains("<html") || lower.contains("<!doctype") {
        let style_tag = format!("<style id=\"oxide-theme-vars\">{theme_css}</style>");
        if let Some(pos) = lower.find("</head>") {
            let mut out = String::with_capacity(rewritten.len() + style_tag.len() + 4);
            out.push_str(&rewritten[..pos]);
            out.push_str(&style_tag);
            out.push_str(&rewritten[pos..]);
            return out;
        }
        return format!("{style_tag}{rewritten}");
    }
    format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\">\
         <style id=\"oxide-theme-vars\">{theme_css}\
         html,body{{margin:0;padding:0;background:#181818;color:#cccccc;font-family:'Segoe UI',sans-serif;}}\
         </style></head><body class=\"{body_class}\">{rewritten}</body></html>"
    )
}

fn handle_custom_protocol_request(
    raw_path: &str,
    docs: &Arc<RwLock<HashMap<String, String>>>,
    roots: &Arc<RwLock<Vec<PathBuf>>>,
) -> Response<std::borrow::Cow<'static, [u8]>> {
    let trimmed = raw_path.trim_start_matches('/');
    if let Some(handle_raw) = trimmed.strip_prefix("__host/") {
        let handle = handle_raw.split(['?', '#']).next().unwrap_or(handle_raw);
        let html = docs
            .read()
            .ok()
            .and_then(|m| m.get(handle).cloned())
            .unwrap_or_else(|| "<!DOCTYPE html><html><body style=\"background:#181818;color:#888\">Loading extension view...</body></html>".into());
        return Response::builder()
            .status(StatusCode::OK)
            .header("Content-Type", "text/html; charset=utf-8")
            .header("Cache-Control", "no-store")
            .header("Access-Control-Allow-Origin", "*")
            .body(std::borrow::Cow::Owned(html.into_bytes()))
            .unwrap_or_else(|_| Response::new(std::borrow::Cow::Borrowed(&[][..])));
    }

    let decoded = percent_decode(trimmed);
    let allowed = roots.read().map(|r| r.clone()).unwrap_or_default();
    let policy = WebviewResourcePolicy::new(allowed);
    let uri = format!("oxide-webview-resource://{decoded}");
    match policy.resolve_resource_uri(&uri) {
        Ok(fs_path) => match std::fs::read(&fs_path) {
            Ok(bytes) => Response::builder()
                .status(StatusCode::OK)
                .header("Content-Type", guess_mime(&fs_path))
                .header("Access-Control-Allow-Origin", "*")
                .body(std::borrow::Cow::Owned(bytes))
                .unwrap_or_else(|_| Response::new(std::borrow::Cow::Borrowed(&[][..]))),
            Err(_) => Response::builder()
                .status(StatusCode::NOT_FOUND)
                .body(std::borrow::Cow::Borrowed(b"Not Found" as &[u8]))
                .unwrap_or_else(|_| Response::new(std::borrow::Cow::Borrowed(&[][..]))),
        },
        Err(_) => Response::builder()
            .status(StatusCode::FORBIDDEN)
            .body(std::borrow::Cow::Borrowed(b"Forbidden" as &[u8]))
            .unwrap_or_else(|_| Response::new(std::borrow::Cow::Borrowed(&[][..]))),
    }
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn guess_mime(path: &std::path::Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("js" | "mjs" | "cjs") => "application/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("woff2") => "font/woff2",
        Some("ttf") => "font/ttf",
        Some("json") => "application/json",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn http_get(port: u16, path: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        let req = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
        s.write_all(req.as_bytes()).expect("write");
        let mut out = String::new();
        s.read_to_string(&mut out).expect("read");
        out
    }

    #[test]
    fn loopback_server_serves_webview_html_and_enforces_resource_policy() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let allowed_dir = tmp.path().join("ext");
        std::fs::create_dir_all(&allowed_dir).expect("mkdir");
        let bridge = allowed_dir.join("bridge.js");
        std::fs::write(&bridge, "console.log('bridge-ok');").expect("write bridge");

        let docs = Arc::new(RwLock::new(HashMap::new()));
        let roots = Arc::new(RwLock::new(vec![allowed_dir.clone()]));
        let port = start_loopback_webview_server(Arc::clone(&docs), Arc::clone(&roots))
            .expect("loopback port");

        let theme = ColorTheme {
            id: "dark".into(),
            label: "Dark".into(),
            ui_theme: "vs-dark".into(),
            colors: Default::default(),
            token_colors: Vec::new(),
        };
        let raw_html = "<!DOCTYPE html><html><head></head><body><script src=\"http://oxide-webview.localhost/bridge.js\"></script></body></html>";
        let prepared = prepare_webview_document(raw_html, &theme, Some(port));
        assert!(prepared.contains(&format!("http://127.0.0.1:{port}/__res/bridge.js")));
        docs.write()
            .expect("docs")
            .insert("wvview.test".into(), prepared);

        let host_resp = http_get(port, "/__host/wvview.test?v=1");
        assert!(host_resp.starts_with("HTTP/1.1 200 OK"));
        assert!(host_resp.contains(&format!("http://127.0.0.1:{port}/__res/bridge.js")));

        let res_resp = http_get(port, "/__res/bridge.js");
        assert!(res_resp.starts_with("HTTP/1.1 200 OK"));
        assert!(res_resp.contains("application/javascript"));
        assert!(res_resp.contains("bridge-ok"));

        let blocked_resp = http_get(port, "/__res/..%2Fsecret.txt");
        assert!(blocked_resp.starts_with("HTTP/1.1 403 Forbidden"));
    }
}
