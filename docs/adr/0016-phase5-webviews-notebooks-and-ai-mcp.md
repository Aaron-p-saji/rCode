# ADR-0016: Phase 5 WebView Sandbox, Native Notebooks (.ipynb) & Modern AI/MCP APIs

- **Status**: Accepted
- **Date**: 2026-12-29
- **Deciders**: Chief Architect (`00-orchestrator`), WebView/Notebook Squad (`07`), ExtHost/RPC Squad (`05`)
- **Extends**: ADR-0008, ADR-0010, ADR-0012, ADR-0015

---

## Context

Phase 5 (`T060`–`T063`) delivers Tier 5 WebView isolation (`localResourceRoots` CSP sandbox + `acquireVsCodeApi()` preload + `--vscode-*` CSS theme bridge), Custom Editors, native `.ipynb` Jupyter Notebooks, and modern P2 VS Code AI/MCP APIs (`vscode.lm`, `vscode.chat`, `vscode.mcp`) while keeping OxideCode lightweight (zero bundled Chromium, zero `unsafe` code, headless-testable).

---

## Decisions

1. **Zero-Chromium WebView Sandbox & Bridge (`oxide-workbench::contrib::webview`, `T060`–`T061`)**:
   - Enforce canonical `localResourceRoots` containment in `WebviewResourcePolicy`, blocking `..` traversal, out-of-root paths, and malformed scheme URIs (`oxide-webview-resource://`).
   - Inject strict nonce-based CSP headers, live `--vscode-*` CSS custom properties generated from the active `ColorTheme`, and the exact `acquireVsCodeApi()` preload bridge (`postMessage`, `getState`, `setState`) into every WebView document.
   - Keep the WebView panel state machine decoupled from OS windowing so headless CI verifies security/messaging while optional OS-native `wry` rendering plugs into the identical `WebviewPanelStore`.

2. **Native `.ipynb` Notebook Engine & Custom Editors (`oxide-workbench::contrib::notebook`, `T062`)**:
   - Parse and losslessly serialize Jupyter Notebook v4 (`.ipynb`) documents with Markdown/Code cells, multi-MIME rich outputs (`Stream`, `ExecuteResult`, `DisplayData`, `Error`), and `NotebookController` kernel execution.
   - Register `CustomEditorRegistration` entries for custom binary/text editors alongside built-in Notebook editing.

3. **Modern P2 AI & MCP Registries (`oxide-workbench::contrib::ai_mcp`, `T063`)**:
   - Implement `LanguageModelRegistry` (`vscode.lm` models + `languageModelTools`), `ChatParticipantRegistry` (`vscode.chat` `@participant` agents + turns), and `McpServerRegistry` (`vscode.mcp` `mcpServerDefinitionProviders` stdio/HTTP definitions).
   - Wire `MainThreadWebviews`, `MainThreadNotebooks`, `MainThreadLanguageModels`, `MainThreadChatAgents`, and `MainThreadMcp` in `bind_main_thread_rpc` and expose their matching JS APIs in `oxide-ext-host::js_shim`.
