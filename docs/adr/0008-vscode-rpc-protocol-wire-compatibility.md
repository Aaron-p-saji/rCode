# ADR-0008: VS Code `MainThread*` / `ExtHost*` RPC Protocol Wire Compatibility

- **Status**: Accepted
- **Date**: 2026-12-29
- **Deciders**: Extension Host & RPC Agent (`agents.d/05-extension-host-rpc-agent.md`)
- **Affected Crates**: `crates/oxide-rpc`, `crates/oxide-ext-host`, `crates/oxide-workbench`

## Context
In `microsoft/vscode`, `src/vs/workbench/api/common/extHost.protocol.ts` defines mirrored `MainContext` (`MainThread*Shape`) and `ExtHostContext` (`ExtHost*Shape`) proxy interfaces, transported by `rpcProtocol.ts` using compact 13-byte big-endian message frames supporting JSON arguments, zero-copy binary `VSBuffer` slices, request acknowledgements, and `CancellationToken` interrupts.

## Decision
Implement `crates/oxide-rpc` directly mirroring VS Code's `rpcProtocol.ts` and `extHost.protocol.ts`:
1. **13-Byte Framed Wire Codec**: Exact `RpcMessageType` enum (`1..=11`) with big-endian `(msg_type: u8, req_id: u32, ack_or_meta: u32, payload_len: u32)` header so binary buffers (like file reads via `FileSystemProvider` or semantic token `Uint32Array`s) avoid base64 JSON inflation.
2. **Typed Proxy Registry**: Define `MainContextId` and `ExtHostContextId` enums with canonical Code-OSS proxy names (`MainThreadCommands`, `ExtHostDocuments`, `MainThreadLanguageFeatures`, etc.) and `$`-prefixed RPC method constants.
3. **First-Class Cancellation**: Every cancellable RPC request carries a `req_id` mapped to an `oxide_base::CancellationTokenSource`; receiving `RpcMessageType::Cancel(req_id)` immediately triggers cancellation on the target async task.
4. **Canonical DTO Marshaling**: Strictly separate 0-based `vscode.Position`/`Range` DTOs from 1-based Monaco internal DTOs via distinct newtype structs so off-by-one bugs are impossible at compile time.

## Alternatives Considered
1. **JSON-RPC 2.0 (newline/Content-Length delimited like LSP)**: Familiar, but lacks native mixed binary buffer framing (forces base64 encoding for `FileSystemProvider.readFile` and large semantic token payloads) and requires an extra translation layer for the Tier 4 sidecar.

## Consequences
- **Positive**: High throughput, zero-copy binary transfers, deterministic cancellation, and one single wire protocol shared across embedded V8 host, Tier 4 N-API sidecar, and Phase 6 Remote Dev Server.
- **Negative**: Requires careful codec fuzzing (`cargo-fuzz`) to guarantee malformed frames from a compromised host can never panic the Workbench process.
- **Verification**: Round-trip codec tests, cancellation race tests, and fuzzing target for `RpcFrame::decode`.
