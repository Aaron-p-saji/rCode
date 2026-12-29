# ADR-0014: Phase 3 Bidirectional Binary IPC (`RpcPeer`), Isolated JS Extension Host Bridge & Native LSP 3.17 Client

- **Status**: Accepted (Extends [ADR-0005](file:///d:/Other%20Proj/rust-vscode/docs/adr/0005-multi-process-isolation-and-ipc-transport.md), [ADR-0007](file:///d:/Other%20Proj/rust-vscode/docs/adr/0007-extension-host-js-runtime-deno-core-and-napi-sidecar.md), and [ADR-0008](file:///d:/Other%20Proj/rust-vscode/docs/adr/0008-vscode-rpc-protocol-wire-compatibility.md))
- **Date**: 2026-12-29
- **Deciders**: Extension Host & RPC Agent (`agents.d/05-extension-host-rpc-agent.md`), Chief Architect
- **Affected Crates**: `crates/oxide-rpc`, `crates/oxide-ext-host`, `crates/oxide-workbench`

## Context
Phase 3 requires running **real unmodified JavaScript/TypeScript VS Code extensions** (CommonJS and ESM calling `require('vscode')`, Node stdlib modules, and LSP clients) inside an isolated child OS process communicating over OxideCode's 13-byte binary `oxide-rpc` wire protocol without pulling a 100 MB C++ `rusty_v8` binary download into every developer's build loop.

## Decision
1. **Transport-Agnostic Bidirectional `RpcPeer` (`crates/oxide-rpc/src/transport.rs`)**:
   - Implement a multiplexed full-duplex `RpcPeer` over any `tokio::io::AsyncRead + AsyncWrite` stream using our exact 13-byte big-endian `RpcFrame` codec (`RpcMessageType` 1..=11).
   - Provide native stream constructors for:
     - **In-memory `tokio::io::duplex`** (sub-millisecond deterministic tests)
     - **Isolated Child Process Stdio Pipes** (zero-config cross-platform Workbench <-> Extension Host IPC)
     - **Windows Named Pipes (`\\.\pipe\oxide-rpc-...`) / Unix Domain Sockets** (for detached/shared Extension Host & Phase 6 Remote Server).
   - Wire outgoing `call(rpc_id, method, args, CancellationToken)` directly to `RpcMessageType::Cancel` transmission on cancellation.
2. **Isolated JS Extension Host Worker + Embedded P0 `vscode` Shim (`crates/oxide-ext-host`)**:
   - Embed a self-contained CommonJS runtime bootstrapper (`oxide-ext-host-runtime.cjs`) that speaks the exact 13-byte big-endian `oxide-rpc` binary wire protocol, intercepts `Module._load("vscode")` to supply all P0 `vscode.*` classes and namespaces (`commands`, `window`, `workspace`, `languages`, `env`, `extensions`, `l10n`), and exposes `ExtHost*` receivers (`ExtHostExtensionService`, `ExtHostCommands`, `ExtHostDocuments`, `ExtHostLanguageFeatures`, `ExtHostConfiguration`).
   - Execute the isolated worker via `ProcessJsHostBackend` (spawning a supervised child runtime with automatic crash detection and restart), behind `ExtensionRuntimeBackend` so an optional embedded `deno_core` worker binary plugs into the identical `oxide-rpc` wire contract without changing any workbench code.
3. **Workbench `MainThread*` P0 RPC Handlers & Native LSP 3.17 Client (`crates/oxide-workbench`)**:
   - Implement `DiagnosticStore`, `OutputChannelStore`, `StatusBarStore`, and `register_main_thread_handlers(...)` routing every P0 `MainContextId` directly into `OxideWorkbench`.
   - Implement a pure-Rust `Content-Length` framed JSON-RPC 2.0 **LSP 3.17 Client (`LspClient` + `LspManager`)** supporting `initialize`, document sync (`didOpen`/`didChange`/`didSave`/`didClose`), `hover`, `completion`, `definition`, `formatting`, and `publishDiagnostics` wired directly into the Workbench `DiagnosticStore` and Problems panel.

## Consequences
- **Positive**: Zero new external crate bloat, fast clean builds, genuine process isolation for third-party JS extensions, real end-to-end execution of CommonJS/ESM VS Code extensions over binary `oxide-rpc` verified by automated `cargo test`, and native LSP 3.17 language intelligence.
- **Negative**: Running Tier 2/3/4 JS extensions with `ProcessJsHostBackend` uses the host `node` (or compatible JS) runtime until the optional self-contained `v8-host` (`deno_core`) feature binary is bundled in release installers.
- **Verification**: Real end-to-end Rust↔JS integration tests in `oxide-ext-host` & `oxide-workbench` plus full duplex LSP 3.17 JSON-RPC tests in `oxide-workbench::contrib::lsp`.
