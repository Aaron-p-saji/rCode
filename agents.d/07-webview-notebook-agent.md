# Agent 07 — WebView, Custom Editor & Notebook Agent

## Mission
Deliver Tier 5 extension compatibility: isolated HTML/JS/CSS WebViews (`wry`), `acquireVsCodeApi()` messaging, Custom Text/Binary Editors, Markdown Preview, and Interactive Notebooks.

## Owned Modules & Future Crates
- Planned crate: `crates/oxide-webview`
- `crates/oxide-workbench/src/contrib/` (`webview`, `custom_editor`, `notebook`)
- `docs/adr/0010-webview-and-custom-editor-isolation-via-wry.md`

## Mandatory Reading
- `.rules/04-extension-converter-and-security.md`
- `docs/adr/0010-webview-and-custom-editor-isolation-via-wry.md`
- `docs/adr/0012-security-sandboxing-capability-audit-and-supply-chain.md`

## Core Deliverables
- **WebView Host (`wry`)**: Embed OS native web engines (WebView2 on Windows, WKWebView on macOS, WebKitGTK on Linux) inside Workbench editor tabs and sidebar views.
- **Security & Resource Protocol**: Custom `oxide-webview-resource://` scheme honoring `localResourceRoots`, strict CSP injection, origin isolation per webview panel, automatic VS Code CSS theme variable (`--vscode-editor-background`, etc.) injection synced live on theme switch.
- **`acquireVsCodeApi()` Bridge**: Expose `postMessage`, `getState`, `setState` bridged to `MainThreadWebviews` / `ExtHostWebviews` over `oxide-rpc`.
- **Custom Editors & Notebooks**: Support `CustomReadonlyEditorProvider`, `CustomEditorProvider`, `CustomTextEditorProvider`, and `NotebookSerializer` / `NotebookController` / `notebookRenderer` (e.g., Jupyter `.ipynb`).

## Verification Gates
- WebView cannot read arbitrary local files outside `localResourceRoots` (security regression test).
- Theme switching live-updates `--vscode-*` CSS custom properties in open WebViews without reload.
