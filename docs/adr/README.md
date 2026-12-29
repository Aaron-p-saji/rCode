# Architecture Decision Records (ADRs)

This directory captures every significant architectural decision in **OxideCode**. Per [Rule 05](file:///d:/Other%20Proj/rust-vscode/.rules/05-agent-workflow-and-handoff.md), any change altering crate layering, rendering stack, text buffer semantics, RPC wire protocol, `.rvx` extension bundle format, or security boundaries requires an ADR before implementation merges.

## Index

| ADR | Title | Status | Area |
| :--- | :--- | :--- | :--- |
| [0000](file:///d:/Other%20Proj/rust-vscode/docs/adr/0000-template.md) | ADR Standard Template | Reference | Governance |
| [0001](file:///d:/Other%20Proj/rust-vscode/docs/adr/0001-layered-rust-workspace-mirroring-code-oss.md) | Layered Rust Workspace Mirroring Code-OSS `src/vs/` | Accepted | Workspace & Layering |
| [0002](file:///d:/Other%20Proj/rust-vscode/docs/adr/0002-gpu-ui-rendering-stack-gpui.md) | GPU UI Rendering Stack: GPUI + Taffy Behind Workbench State Abstraction | Accepted | UI / Rendering |
| [0003](file:///d:/Other%20Proj/rust-vscode/docs/adr/0003-text-buffer-piece-tree-and-rope-semantics.md) | Text Buffer Architecture: UTF-8 PieceTree with O(log N) UTF-16 Index | Accepted | Core Editor |
| [0004](file:///d:/Other%20Proj/rust-vscode/docs/adr/0004-syntax-highlighting-tree-sitter-and-textmate-dual-engine.md) | Dual Syntax Highlighting: Tree-sitter Primary + TextMate Fallback | Accepted | Core Editor |
| [0005](file:///d:/Other%20Proj/rust-vscode/docs/adr/0005-multi-process-isolation-and-ipc-transport.md) | Multi-Process Isolation & Framed IPC Transport | Accepted | Process Model |
| [0006](file:///d:/Other%20Proj/rust-vscode/docs/adr/0006-universal-vsix-extension-converter-and-6-tier-pipeline.md) | Universal VSIX Extension Handler & 6-Tier `.rvx` Conversion Pipeline | Accepted | Extension Converter |
| [0007](file:///d:/Other%20Proj/rust-vscode/docs/adr/0007-extension-host-js-runtime-deno-core-and-napi-sidecar.md) | Extension Host Runtime: `deno_core` (V8) + Tier 4 N-API Sidecar | Accepted | Extension Host |
| [0008](file:///d:/Other%20Proj/rust-vscode/docs/adr/0008-vscode-rpc-protocol-wire-compatibility.md) | VS Code `MainThread*` / `ExtHost*` RPC Protocol Wire Compatibility | Accepted | RPC Protocol |
| [0009](file:///d:/Other%20Proj/rust-vscode/docs/adr/0009-extension-registry-open-vsx-and-marketplace-tos.md) | Extension Registry Strategy: Open VSX Default & Marketplace ToS Compliance | Accepted | Distribution / Legal |
| [0010](file:///d:/Other%20Proj/rust-vscode/docs/adr/0010-webview-and-custom-editor-isolation-via-wry.md) | Tier 5 WebView, Custom Editor & Notebook Isolation via `wry` | Accepted | WebView / Notebooks |
| [0011](file:///d:/Other%20Proj/rust-vscode/docs/adr/0011-terminal-pty-and-file-watcher-utility-services.md) | Isolated `ptyHost`, `fileWatcher`, and Native Ripgrep Utility Services | Accepted | Developer Workflow |
| [0012](file:///d:/Other%20Proj/rust-vscode/docs/adr/0012-security-sandboxing-capability-audit-and-supply-chain.md) | Security Sandboxing, Capability Auditing & Supply-Chain Hardening | Accepted | Security |
| [0013](file:///d:/Other%20Proj/rust-vscode/docs/adr/0013-phase2-desktop-ui-eframe-and-pure-rust-dev-services.md) | Phase 2 Desktop GPU UI (`eframe`/`egui`) & Pure-Rust Developer Services | Accepted | UI / Dev Workflow |
| [0014](file:///d:/Other%20Proj/rust-vscode/docs/adr/0014-phase3-ipc-ext-host-js-bridge-and-lsp-client.md) | Phase 3 Binary IPC `RpcPeer`, Isolated JS ExtHost Bridge & Native LSP 3.17 | Accepted | ExtHost / RPC / LSP |
| [0015](file:///d:/Other%20Proj/rust-vscode/docs/adr/0015-phase4-native-ops-sidecar-secrets-dap-and-p1-apis.md) | Phase 4 Native Replacements, Tier 4 N-API Sidecar, AEAD SecretStorage, DAP 1.65 & P1 APIs | Accepted | Tier 4 / Security / DAP / P1 |
| [0016](file:///d:/Other%20Proj/rust-vscode/docs/adr/0016-phase5-webviews-notebooks-and-ai-mcp.md) | Phase 5 WebView Sandbox, Native Notebooks (.ipynb) & Modern AI/MCP APIs | Accepted | WebView / Notebooks / AI-MCP |
| [0017](file:///d:/Other%20Proj/rust-vscode/docs/adr/0017-phase6-remote-a11y-certification-and-release.md) | Phase 6 Headless Remote Server, Accessibility Audit, Certification Harness & Release Pipeline | Accepted | Remote / A11y / QA / Release |
| [0018](file:///d:/Other%20Proj/rust-vscode/docs/adr/0018-phase7-vscode-visual-ui-parity-and-marketplace-ux.md) | Phase 7 VS Code Visual UI Parity, Vector Codicons & Live Extensions Marketplace UX | Accepted | Workbench UI / UX |
