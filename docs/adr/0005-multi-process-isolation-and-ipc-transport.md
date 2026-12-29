# ADR-0005: Multi-Process Isolation & Framed IPC Transport

- **Status**: Accepted
- **Date**: 2026-12-29
- **Deciders**: Chief Architect, Extension Host Agent, Terminal/SCM Agent
- **Affected Crates**: `crates/oxide-rpc`, `crates/oxide-ext-host`, `crates/oxide-workbench`

## Context
A core lesson of `microsoft/vscode`'s evolution (especially the migration to Electron `utilityProcess` + `ptyHost` + `fileWatcher` + `extensionHost`) is that **in-process extensions and shell/watcher loops inevitably freeze or crash the editor**. Even in Rust, third-party JS/V8 extensions, C++ `.node` addons, rogue shell output floods, and OS filesystem watcher stalls can exhaust threads, leak memory, or segfault inside FFI.

## Decision
Replicate modern VS Code's **Multi-Process Isolation Architecture** using lightweight Rust worker binaries communicating over framed OS IPC:
1. **Workbench UI Process (`oxide`)**: Owns GPU rendering (`GPUI`), `PieceTreeTextBuffer`, and UI state. Never executes third-party JS, `.node` FFI, or shell PTYs.
2. **Extension Host Process (`oxide-ext-host`)**: Runs Tier 2/3 extensions (embedded `deno_core`/V8). Spawned lazily ONLY when the first non-Tier-0 extension activates.
3. **Tier 4 N-API Sidecar Process (`oxide-ext-sidecar`)**: Spawned strictly on demand for extensions with unmapped native `.node` addons.
4. **Utility Processes**:
   - `ptyHost`: Isolates terminal ConPTY/POSIX PTY streams with bounded ring-buffer backpressure.
   - `fileWatcher`: Isolates OS filesystem notifications (`notify`) and correlated workspace filtering.
5. **IPC Transport**:
   - Local desktop: **Unix Domain Sockets** (Linux/macOS) and **Windows Named Pipes** (Windows), carrying `oxide-rpc` 13-byte big-endian framed packets.
   - Remote development (Phase 6): Exact same `oxide-rpc` wire protocol tunneled over SSH/TLS multiplexed streams.
   - Unit/integration tests: In-memory `tokio::io::duplex` channels using the exact same framing codec.

## Alternatives Considered
1. **Single-process multi-threaded architecture**: Lower initial plumbing, but a V8 OOM, infinite JS loop, or `.node` C++ segfault kills the user's unsaved editor buffers. Rejected.
2. **gRPC / HTTP2 for local IPC**: Heavier serialization overhead and harder to keep 1:1 wire parity with VS Code's `rpcProtocol.ts` mixed JSON + binary buffer frames. Rejected for the core `ExtHost` link (note: HTTP/JSON is used for the external **Direct Extension Handler API** per `EXTENSION_HANDLER_API.md`).

## Consequences
- **Positive**: Crash isolation, zero UI freezes, instant watchdog restart of dead Extension/PTY hosts, and seamless path to Remote SSH/Container workspaces.
- **Negative**: Requires clean lifecycle supervision (orphan cleanup on parent crash via OS job objects on Windows / `PR_SET_PDEATHSIG` on Linux) and careful marshaling of large buffers.
- **Verification**: Fault-injection test killing `oxide-ext-host` mid-session verifies zero data loss in `oxide-workbench` and automatic recovery within 1 s.
