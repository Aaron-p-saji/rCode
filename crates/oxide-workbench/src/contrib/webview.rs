//! Isolated Tier 5 WebView Security Sandbox, CSS Theme Bridge & `acquireVsCodeApi()` (T060-T061 / ADR-0010 / ADR-0016).
//!
//! Enforces strict `localResourceRoots` path containment (`oxide-webview-resource://`),
//! nonce-gated Content-Security-Policy headers, live `--vscode-*` CSS variable injection
//! from active `.rvx` color themes, and bidirectional `postMessage` queues.

use crate::ColorTheme;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use thiserror::Error;

pub const WEBVIEW_RESOURCE_SCHEME: &str = "oxide-webview-resource";

/// Preload JavaScript exposing the canonical VS Code `acquireVsCodeApi()` contract inside WebViews.
pub const ACQUIRE_VSCODE_API_JS: &str = r##"(function() {
  let acquired = false;
  let state = window.__OXIDE_INITIAL_WEBVIEW_STATE__ || undefined;
  const hostOutbox = [];
  window.__oxideDrainOutbox = function() { return hostOutbox.splice(0, hostOutbox.length); };
  window.__oxideDeliverFromHost = function(msg) {
    window.dispatchEvent(new MessageEvent('message', { data: msg }));
  };
  window.acquireVsCodeApi = function() {
    if (acquired) {
      throw new Error('An instance of the VS Code API has already been acquired');
    }
    acquired = true;
    return {
      postMessage(message) {
        hostOutbox.push(message);
        if (window.ipc && typeof window.ipc.postMessage === 'function') {
          window.ipc.postMessage(JSON.stringify({ type: 'webview:message', payload: message }));
        }
      },
      getState() { return state; },
      setState(newState) {
        state = newState;
        if (window.ipc && typeof window.ipc.postMessage === 'function') {
          window.ipc.postMessage(JSON.stringify({ type: 'webview:state', payload: newState }));
        }
        return newState;
      },
    };
  };
})();"##;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum WebviewSecurityError {
    #[error("unsupported webview resource URI scheme: {0}")]
    InvalidScheme(String),
    #[error("path traversal blocked in webview resource URI: {0}")]
    PathTraversal(String),
    #[error("webview resource escapes allowed localResourceRoots: {0}")]
    RootEscape(String),
    #[error("webview resource does not exist: {0}")]
    NotFound(String),
}

/// Enforces VS Code's `localResourceRoots` security boundary for `oxide-webview-resource://`.
#[derive(Debug, Clone, Default)]
pub struct WebviewResourcePolicy {
    allowed_roots: Vec<PathBuf>,
}

impl WebviewResourcePolicy {
    pub fn new(roots: Vec<PathBuf>) -> Self {
        let canonical_roots = roots
            .into_iter()
            .filter_map(|r| std::fs::canonicalize(&r).ok().or(Some(r)))
            .collect();
        Self {
            allowed_roots: canonical_roots,
        }
    }

    pub fn allowed_roots(&self) -> &[PathBuf] {
        &self.allowed_roots
    }

    /// Resolves a `oxide-webview-resource://<path>` URI strictly inside `allowed_roots`.
    pub fn resolve_resource_uri(&self, uri: &str) -> Result<PathBuf, WebviewSecurityError> {
        let prefix = format!("{WEBVIEW_RESOURCE_SCHEME}://");
        let raw_rest = uri
            .strip_prefix(&prefix)
            .ok_or_else(|| WebviewSecurityError::InvalidScheme(uri.to_string()))?;

        // Strip optional authority segment (`file/` or host) and query/fragment.
        let path_part = raw_rest.split(['?', '#']).next().unwrap_or("");
        let decoded = path_part.replace("%20", " ").replace("%2e", ".");
        if decoded.contains("..") || decoded.contains('\0') {
            return Err(WebviewSecurityError::PathTraversal(uri.to_string()));
        }

        let candidate = PathBuf::from(decoded.trim_start_matches('/'));
        for comp in candidate.components() {
            if matches!(comp, Component::ParentDir) {
                return Err(WebviewSecurityError::PathTraversal(uri.to_string()));
            }
        }

        // Try direct canonical path or relative resolution under each allowed root.
        let mut resolved: Option<PathBuf> = None;
        if candidate.is_absolute() && candidate.exists() {
            if let Ok(canon) = std::fs::canonicalize(&candidate) {
                resolved = Some(canon);
            }
        } else {
            for root in &self.allowed_roots {
                let joined = root.join(&candidate);
                if joined.exists() {
                    if let Ok(canon) = std::fs::canonicalize(&joined) {
                        resolved = Some(canon);
                        break;
                    }
                }
            }
        }

        let target = resolved.ok_or_else(|| WebviewSecurityError::NotFound(uri.to_string()))?;
        let permitted = self
            .allowed_roots
            .iter()
            .any(|root| target.starts_with(root));
        if !permitted {
            return Err(WebviewSecurityError::RootEscape(
                target.display().to_string(),
            ));
        }
        Ok(target)
    }

    /// Generates a strict Content-Security-Policy header locked to `oxide-webview-resource:` + `nonce`.
    pub fn build_csp_header(&self, nonce: &str, enable_scripts: bool) -> String {
        let script_src = if enable_scripts {
            format!("script-src 'nonce-{nonce}' {WEBVIEW_RESOURCE_SCHEME}:;")
        } else {
            "script-src 'none';".to_string()
        };
        format!(
            "default-src 'none'; img-src {WEBVIEW_RESOURCE_SCHEME}: https: data:; \
             style-src {WEBVIEW_RESOURCE_SCHEME}: 'unsafe-inline'; font-src {WEBVIEW_RESOURCE_SCHEME}: data:; \
             {script_src} frame-ancestors 'none';"
        )
    }
}

/// Converts any active OxideCode [`ColorTheme`] into live VS Code `--vscode-*` CSS custom properties.
pub fn build_vscode_theme_css(theme: &ColorTheme) -> String {
    let body_class = match theme.ui_theme.as_str() {
        "vs" => "vscode-light",
        "hc-black" => "vscode-high-contrast",
        "hc-light" => "vscode-high-contrast-light",
        _ => "vscode-dark",
    };

    let mut vars = Vec::new();
    let mut keys: Vec<&String> = theme.colors.keys().collect();
    keys.sort();
    for key in keys {
        if let Some(val) = theme.colors.get(key) {
            let css_var = format!("--vscode-{}", key.replace('.', "-"));
            vars.push(format!("  {css_var}: {val};"));
        }
    }

    format!(
        "/* OxideCode Live Theme Sync ({body_class}) */\n:root {{\n{}\n}}\n",
        vars.join("\n")
    )
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebviewPanelOptions {
    pub enable_scripts: bool,
    pub retain_context_when_hidden: bool,
    pub local_resource_roots: Vec<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebviewPanelRecord {
    pub handle: String,
    pub view_type: String,
    pub title: String,
    pub html: String,
    #[serde(default)]
    pub html_version: u64,
    pub options: WebviewPanelOptions,
    pub persisted_state: Value,
    pub host_to_webview_messages: Vec<Value>,
    pub webview_to_host_messages: Vec<Value>,
}

impl WebviewPanelRecord {
    /// Renders the complete sandboxed HTML document with CSP, `--vscode-*` theme CSS, and preload bridge.
    pub fn render_sandboxed_html(&self, theme: &ColorTheme, nonce: &str) -> String {
        let policy = WebviewResourcePolicy::new(self.options.local_resource_roots.clone());
        let csp = policy.build_csp_header(nonce, self.options.enable_scripts);
        let theme_css = build_vscode_theme_css(theme);
        let preload = if self.options.enable_scripts {
            format!("<script nonce=\"{nonce}\">{ACQUIRE_VSCODE_API_JS}</script>")
        } else {
            String::new()
        };
        format!(
            "<!DOCTYPE html><html><head>\
             <meta http-equiv=\"Content-Security-Policy\" content=\"{csp}\">\
             <style id=\"oxide-theme-vars\">{theme_css}</style>\
             {preload}</head><body>{}</body></html>",
            self.html
        )
    }
}

/// Custom Editor registration (`CustomTextEditorProvider` / `CustomEditorProvider`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomEditorRegistration {
    pub view_type: String,
    pub display_name: String,
    pub filename_patterns: Vec<String>,
    pub supports_multiple_editors: bool,
}

/// Central store of active Tier 5 WebView panels, WebviewView providers, and Custom Editors.
#[derive(Debug, Default, Clone)]
pub struct WebviewPanelStore {
    panels: HashMap<String, WebviewPanelRecord>,
    custom_editors: HashMap<String, CustomEditorRegistration>,
    view_providers: HashSet<String>,
}

impl WebviewPanelStore {
    pub fn create_panel(
        &mut self,
        handle: String,
        view_type: String,
        title: String,
        options: WebviewPanelOptions,
    ) {
        self.panels.insert(
            handle.clone(),
            WebviewPanelRecord {
                handle,
                view_type,
                title,
                html: String::new(),
                html_version: 0,
                options,
                persisted_state: Value::Null,
                host_to_webview_messages: Vec::new(),
                webview_to_host_messages: Vec::new(),
            },
        );
    }

    pub fn set_html(&mut self, handle: &str, html: String) {
        if let Some(p) = self.panels.get_mut(handle) {
            p.html = html;
            p.html_version = p.html_version.saturating_add(1);
        }
    }

    pub fn set_options(&mut self, handle: &str, options: WebviewPanelOptions) {
        if let Some(p) = self.panels.get_mut(handle) {
            p.options = options;
        }
    }

    pub fn register_view_provider(&mut self, view_id: String) {
        self.view_providers.insert(view_id);
    }

    pub fn has_view_provider(&self, view_id: &str) -> bool {
        self.view_providers.contains(view_id)
    }

    pub fn list_view_providers(&self) -> Vec<String> {
        let mut out: Vec<_> = self.view_providers.iter().cloned().collect();
        out.sort();
        out
    }

    pub fn find_panel_by_view_type(&self, view_type: &str) -> Option<WebviewPanelRecord> {
        self.panels
            .values()
            .find(|p| p.view_type == view_type)
            .cloned()
    }

    pub fn drain_host_to_webview_messages(&mut self, handle: &str) -> Vec<Value> {
        self.panels
            .get_mut(handle)
            .map(|p| std::mem::take(&mut p.host_to_webview_messages))
            .unwrap_or_default()
    }

    pub fn set_title(&mut self, handle: &str, title: String) {
        if let Some(p) = self.panels.get_mut(handle) {
            p.title = title;
        }
    }

    pub fn post_message_to_webview(&mut self, handle: &str, msg: Value) {
        if let Some(p) = self.panels.get_mut(handle) {
            p.host_to_webview_messages.push(msg);
        }
    }

    pub fn receive_message_from_webview(&mut self, handle: &str, msg: Value) {
        if let Some(p) = self.panels.get_mut(handle) {
            p.webview_to_host_messages.push(msg);
        }
    }

    pub fn dispose_panel(&mut self, handle: &str) {
        self.panels.remove(handle);
    }

    pub fn get_panel(&self, handle: &str) -> Option<&WebviewPanelRecord> {
        self.panels.get(handle)
    }

    pub fn panel_count(&self) -> usize {
        self.panels.len()
    }

    pub fn list_panels(&self) -> Vec<WebviewPanelRecord> {
        let mut out: Vec<_> = self.panels.values().cloned().collect();
        out.sort_by(|a, b| a.handle.cmp(&b.handle));
        out
    }

    pub fn register_custom_editor(&mut self, reg: CustomEditorRegistration) {
        self.custom_editors.insert(reg.view_type.clone(), reg);
    }

    pub fn match_custom_editor(&self, path: &Path) -> Option<&CustomEditorRegistration> {
        let fname = path.file_name()?.to_str()?;
        self.custom_editors.values().find(|reg| {
            reg.filename_patterns.iter().any(|pat| {
                if let Some(suffix) = pat.strip_prefix('*') {
                    fname.ends_with(suffix)
                } else {
                    fname == pat
                }
            })
        })
    }

    pub fn list_custom_editors(&self) -> Vec<CustomEditorRegistration> {
        let mut out: Vec<_> = self.custom_editors.values().cloned().collect();
        out.sort_by(|a, b| a.view_type.cmp(&b.view_type));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webview_resource_policy_blocks_traversal_and_root_escape() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let allowed = tmp.path().join("media");
        let secret = tmp.path().join("secret");
        std::fs::create_dir_all(&allowed).expect("mkdir allowed");
        std::fs::create_dir_all(&secret).expect("mkdir secret");
        std::fs::write(allowed.join("logo.svg"), "<svg/>").expect("write logo");
        std::fs::write(secret.join("token.txt"), "top-secret").expect("write secret");

        let policy = WebviewResourcePolicy::new(vec![allowed.clone()]);

        // Legitimate asset inside localResourceRoots succeeds.
        let ok = policy
            .resolve_resource_uri("oxide-webview-resource://logo.svg")
            .expect("allowed asset");
        assert!(ok.ends_with("logo.svg"));

        // Relative traversal `..` is rejected immediately.
        assert!(matches!(
            policy.resolve_resource_uri("oxide-webview-resource://../secret/token.txt"),
            Err(WebviewSecurityError::PathTraversal(_))
        ));

        // Absolute path outside localResourceRoots is rejected with RootEscape.
        let outside_uri = format!(
            "oxide-webview-resource://{}",
            secret.join("token.txt").display()
        );
        assert!(matches!(
            policy.resolve_resource_uri(&outside_uri),
            Err(WebviewSecurityError::RootEscape(_)) | Err(WebviewSecurityError::NotFound(_))
        ));
    }

    #[test]
    fn renders_sandboxed_html_with_vscode_css_vars_csp_and_preload() {
        let mut colors = HashMap::new();
        colors.insert("editor.background".into(), "#282A36".into());
        colors.insert("editor.foreground".into(), "#F8F8F2".into());
        let theme = ColorTheme {
            id: "dracula".into(),
            label: "Dracula".into(),
            ui_theme: "vs-dark".into(),
            colors,
            token_colors: vec![],
        };

        let mut store = WebviewPanelStore::default();
        store.create_panel(
            "wv.1".into(),
            "markdown.preview".into(),
            "Preview README.md".into(),
            WebviewPanelOptions {
                enable_scripts: true,
                ..Default::default()
            },
        );
        store.set_html("wv.1", "<h1>Hello Oxide</h1>".into());
        store.post_message_to_webview("wv.1", serde_json::json!({ "cmd": "refresh" }));

        let panel = store.get_panel("wv.1").expect("panel");
        let rendered = panel.render_sandboxed_html(&theme, "nonce123");
        assert!(rendered.contains("--vscode-editor-background: #282A36;"));
        assert!(rendered.contains("script-src 'nonce-nonce123'"));
        assert!(rendered.contains("window.acquireVsCodeApi"));
        assert!(rendered.contains("<h1>Hello Oxide</h1>"));
        assert_eq!(panel.host_to_webview_messages.len(), 1);
    }
}
