# OxideCode — Visual Studio Code Rebuilt in Rust + Universal VS Code Extension Converter

> **OxideCode** is a clean-room **Rust** rebuild of open-source Visual Studio Code (`microsoft/vscode` / Code-OSS) featuring a built-in **Universal VS Code Extension Handler & 6-Tier Converter (`.vsix` -> `.rvx`)** so users can pull *any* VS Code extension directly via API, CLI, or UI and run it inside our native Rust IDE within seconds to minutes.

---

## Key Architectural Pillars

1. **Exact Code-OSS Layered Architecture Enforced by Cargo**:
   Mirrors `microsoft/vscode/src/vs/` (`base` -> `platform` -> `editor` -> `workbench` -> `code`) as strictly ordered Rust crates with zero circular dependencies ([ADR-0001](file:///d:/Other%20Proj/rust-vscode/docs/adr/0001-layered-rust-workspace-mirroring-code-oss.md)).
2. **Native Rust Editor Engine (`oxide-editor`)**:
   UTF-8 `PieceTreeTextBuffer` with lossless `O(log N)` UTF-16 coordinate parity for VS Code & LSP APIs, transactional undo/redo, and dual Tree-sitter + TextMate syntax highlighting ([ADR-0003](file:///d:/Other%20Proj/rust-vscode/docs/adr/0003-text-buffer-piece-tree-and-rope-semantics.md), [ADR-0004](file:///d:/Other%20Proj/rust-vscode/docs/adr/0004-syntax-highlighting-tree-sitter-and-textmate-dual-engine.md)).
3. **120 FPS GPU Workbench (`oxide-workbench`)**:
   Framework-agnostic Rust workbench state machines backing standalone `gpui` + `taffy` GPU rendering ([ADR-0002](file:///d:/Other%20Proj/rust-vscode/docs/adr/0002-gpu-ui-rendering-stack-gpui.md)).
4. **Universal Direct-API Extension Handler & 6-Tier Converter (`oxide-ext-converter`)**:
   Pull any extension from **Open VSX** (default), custom enterprise registries, or local `.vsix` archives via CLI (`oxide ext pull <id>`) or Direct HTTP API (`POST /v1/extensions/pull`):
   - **Tier 0**: Declarative assets (Themes, Icons, Grammars, Snippets, Keymaps) -> **Zero-JS native Rust `.rvx` tables** (< 100 ms convert).
   - **Tier 1**: Thin LSP/DAP wrappers -> Native Rust tooling specs with JS fallback.
   - **Tier 2 & 3**: Web & Node.js JS/TS extensions -> Isolated Rust-embedded V8 (`deno_core` + `deno_node`) host + **Known-Native Rust Replacements** (`ripgrep`, `portable-pty`, `oniguruma`, `keyring`).
   - **Tier 4**: Arbitrary `.node` binary addons -> Isolated **N-API Sidecar Extension Host** speaking identical `oxide-rpc`.
   - **Tier 5**: WebViews, Custom Editors & Notebooks -> OS-native `wry` views with `acquireVsCodeApi()` & strict CSP.
5. **Wire-Faithful `MainThread*` <-> `ExtHost*` RPC Protocol (`oxide-rpc`)**:
   13-byte framed binary/JSON IPC protocol mirroring Code-OSS `rpcProtocol.ts` & `extHost.protocol.ts` ([ADR-0008](file:///d:/Other%20Proj/rust-vscode/docs/adr/0008-vscode-rpc-protocol-wire-compatibility.md)).

---

## Workspace Crate Map

```text
crates/
├── oxide-base/           # Mirrors src/vs/base (URI, Disposable, Event, Cancellation, VSBuffer)
├── oxide-platform/       # Mirrors src/vs/platform (DI Registry, Commands, Config, ContextKey 'when', Keybindings, Trust)
├── oxide-editor/         # Mirrors src/vs/editor (PieceTreeTextBuffer, UTF-16 index, TextModel, Undo/Redo)
├── oxide-rpc/            # Mirrors extHost.protocol.ts & rpcProtocol.ts (13-byte frames, Proxy IDs, Router)
├── oxide-ext-converter/  # Universal Direct-API VSIX Pull -> Safe Unpack -> Static Scan -> 6-Tier .rvx Converter & Auditor
├── oxide-ext-host/       # Isolated Extension Host supervisor, ActivationRouter, Tier 0/JS/Sidecar backends
├── oxide-workbench/      # Mirrors src/vs/workbench (Layout, EditorGroups, ThemeRegistry, Contrib & Extension mount)
└── oxide-cli/            # Unified `oxide` CLI + local HTTP Direct Extension Handler API (`oxide ext serve`)
```

---

## Quickstart

```powershell
# 1. Verify workspace & run unit tests (requires Rust stable >= 1.82)
cargo test --workspace

# 2. Pull & convert any VS Code extension directly from Open VSX API
cargo run -p oxide-cli -- ext pull dracula-theme.theme-dracula
cargo run -p oxide-cli -- ext pull esbenp.prettier-vscode

# 3. Convert a local .vsix package offline
cargo run -p oxide-cli -- ext convert .\path\to\extension.vsix

# 4. Run the Direct HTTP Extension Handler API server
cargo run -p oxide-cli -- ext serve --bind 127.0.0.1:7842
```

---

## Essential Documentation

- **Master Plan**: [PLAN.md](file:///d:/Other%20Proj/rust-vscode/PLAN.md)
- **Task List (WBS)**: [TASKS.md](file:///d:/Other%20Proj/rust-vscode/TASKS.md)
- **Architecture & Parity**: [ARCHITECTURE.md](file:///d:/Other%20Proj/rust-vscode/docs/architecture/ARCHITECTURE.md) | [VSCODE_PARITY_MATRIX.md](file:///d:/Other%20Proj/rust-vscode/docs/architecture/VSCODE_PARITY_MATRIX.md)
- **Extension Converter Spec & Direct API**: [EXTENSION_CONVERTER_SPEC.md](file:///d:/Other%20Proj/rust-vscode/docs/architecture/EXTENSION_CONVERTER_SPEC.md) | [EXTENSION_HANDLER_API.md](file:///d:/Other%20Proj/rust-vscode/docs/api/EXTENSION_HANDLER_API.md)
- **ADRs (0001–0012)**: [docs/adr/README.md](file:///d:/Other%20Proj/rust-vscode/docs/adr/README.md)
- **Rules, Multi-Agent Roster & Handoff**: [RULES.md](file:///d:/Other%20Proj/rust-vscode/RULES.md) | [AGENTS.md](file:///d:/Other%20Proj/rust-vscode/AGENTS.md) | [HANDOFF.md](file:///d:/Other%20Proj/rust-vscode/HANDOFF.md)
- **Full Documentation Index**: [docs/README.md](file:///d:/Other%20Proj/rust-vscode/docs/README.md)
