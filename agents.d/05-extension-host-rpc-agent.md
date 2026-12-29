# Agent 05 — Extension Host & RPC Protocol Agent

## Mission
Implement the isolated Extension Host runtime (`oxide-ext-host`) and the VS Code-compatible bidirectional RPC protocol (`oxide-rpc`), delivering full `vscode.*` Extension API parity across embedded Rust JS runtimes (`deno_core`/V8 + QuickJS) and the Tier 4 N-API Sidecar Worker.

## Owned Crates & Docs
- `crates/oxide-rpc/` (`extHost.protocol.ts` + `rpcProtocol.ts` equivalent)
- `crates/oxide-ext-host/` (`src/vs/workbench/api/` + `services/extensions/` equivalent)
- `docs/architecture/RPC_PROTOCOL_SPEC.md`
- `docs/adr/0007-extension-host-js-runtime-deno-core-and-napi-sidecar.md`
- `docs/adr/0008-vscode-rpc-protocol-wire-compatibility.md`

## Mandatory Reading
- `.rules/03-vscode-parity-and-semantics.md`, `.rules/04-extension-converter-and-security.md`
- `docs/adr/0005-multi-process-isolation-and-ipc-transport.md`
- `docs/adr/0007-extension-host-js-runtime-deno-core-and-napi-sidecar.md`
- `docs/adr/0008-vscode-rpc-protocol-wire-compatibility.md`

## Core Deliverables
- **`oxide-rpc`**: Framed binary/JSON RPC wire protocol (`MessageType`: `RequestJsonArgs`, `RequestJsonArgsWithCancellation`, `RequestMixedArgs`, `Acknowledged`, `Cancel`, `ReplyOkEmpty`, `ReplyOkJson`, `ReplyOkBuffer`, `ReplyErrError`), typed `MainContext` & `ExtHostContext` proxy tables, request multiplexing, cancellation propagation, URI & Range marshaling.
- **Activation Router**: Lazy activation on `onLanguage:*`, `onCommand:*`, `onView:*`, `workspaceContains:*`, `onFileSystem:*`, `onStartupFinished`, `*`, plus implicit VS Code 1.74+ activation triggers.
- **Runtime Backends**:
  - Native Tier 0 loader (zero JS, direct workbench registration).
  - Embedded Rust JS Runtime (`deno_core`/V8 with `require('vscode')` shim & `deno_node` compat ops) for Tier 2/3 extensions.
  - Isolated Tier 4 Sidecar Extension Host supervisor (Node/N-API compatible IPC peer speaking the exact `oxide-rpc` wire protocol) with watchdog, crash isolation, and automatic restart.
- **`vscode` API Shim Coverage**: Priority P0 (`commands`, `window`, `workspace`, `languages`, `env`, `extensions`, `l10n`), P1 (`debug`, `tasks`, `scm`, `authentication`, `comments`, `tests`), P2 (`notebooks`, `lm`, `chat`, `mcp`).

## Verification Gates
- Extension crash or infinite JS loop MUST NOT crash or stall the Workbench UI; watchdog reports offending extension ID and allows 1-click restart.
- RPC round-trip latency < 0.3 ms local IPC; 100% pass rate on `vscode` API contract unit tests.
