# ADR-0010: Tier 5 WebView, Custom Editor & Notebook Isolation via `wry`

- **Status**: Accepted
- **Date**: 2026-12-29
- **Deciders**: WebView & Notebook Agent (`agents.d/07-webview-notebook-agent.md`), Chief Architect
- **Affected Crates**: `crates/oxide-workbench`, future `crates/oxide-webview`, `crates/oxide-ext-converter`

## Context
Roughly 10–15% of popular VS Code extensions (Markdown Preview, Jupyter Notebooks, Draw.io, GitGraph, REST/HTTP viewers, AI Chat panels, Custom Binary Editors) render arbitrary HTML/CSS/JS inside `vscode.window.createWebviewPanel` or `WebviewViewProvider`. Re-implementing HTML5/CSS3/DOM in GPUI is impractical, while switching the *entire* IDE to Electron/WebView would destroy OxideCode's native Rust performance advantage.

## Decision
Use **`wry`** (Tauri's standalone Rust WebView crate wrapping OS-native engines: **WebView2** on Windows, **WKWebView** on macOS, **WebKitGTK** on Linux) **exclusively for Tier 5 extension WebViews**:
1. **Zero Cost When Unused**: No WebView process is spawned until a Tier 5 extension actually opens a WebView panel, Custom Editor, or Notebook renderer.
2. **Custom Resource Scheme**: Serve local extension assets via `oxide-webview-resource://` strictly enforcing `WebviewOptions.localResourceRoots` (rejecting any path traversal or out-of-root file read).
3. **`acquireVsCodeApi()` Injection**: Preload script injects `window.acquireVsCodeApi()` providing `postMessage`, `getState`, and `setState`, routed directly through `MainThreadWebviews` <-> `ExtHostWebviews` in `oxide-rpc`.
4. **Live Theme Variable Sync**: Whenever OxideCode switches Color Themes, push updated `--vscode-*` CSS custom properties into all mounted WebViews so extension UIs visually match the native GPUI workbench seamlessly.

## Alternatives Considered
1. **Embed CEF (Chromium Embedded Framework)**: Adds 150–250 MB to installer size and heavy distribution maintenance. Rejected in favor of OS-native `wry` (CEF remains a future optional backend on headless/minimal Linux distros lacking WebKitGTK).
2. **Drop WebView support**: Breaks Markdown preview, Jupyter Notebooks, Draw.io, and modern AI Chat extensions. Rejected.

## Consequences
- **Positive**: Tiny binary footprint, full HTML5/SVG/Canvas compatibility for Tier 5 extensions, and zero memory overhead for developers who only use Tiers 0–4.
- **Negative**: Minor platform differences across WebView2 / WKWebView / WebKitGTK require cross-OS smoke testing on `Agent 08`'s harness.
- **Verification**: Security test verifying `localResourceRoots` enforcement + round-trip `postMessage` echo test in Phase 5.
