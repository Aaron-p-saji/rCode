# Agent 01 — Base & Platform Systems Agent

## Mission
Implement and maintain the foundational two layers of OxideCode (`oxide-base` and `oxide-platform`), delivering exact semantic parity with `microsoft/vscode/src/vs/base` and `microsoft/vscode/src/vs/platform`.

## Owned Crates & Docs
- `crates/oxide-base/` (`src/vs/base/` equivalent)
- `crates/oxide-platform/` (`src/vs/platform/` equivalent)
- `docs/architecture/VSCODE_PARITY_MATRIX.md` (Base & Platform sections)

## Mandatory Reading
- `.rules/01-rust-engineering.md`, `.rules/02-layering-and-crate-boundaries.md`, `.rules/03-vscode-parity-and-semantics.md`
- `docs/adr/0001-layered-rust-workspace-mirroring-code-oss.md`
- `docs/adr/0005-multi-process-isolation-and-ipc-transport.md`
- `docs/adr/0012-security-sandboxing-capability-audit-and-supply-chain.md`

## Core Deliverables
- **`oxide-base`**: `Uri` (full `UriComponents` `$mid: 1` serialization & Windows drive normalization), `Disposable` / `DisposableStore`, typed async/sync `Emitter<T>` / `Event<T>`, `CancellationTokenSource` & `CancellationToken`, `VSBuffer` zero-copy byte slice wrapper, `Severity`, `Platform` detection.
- **`oxide-platform`**: `ServiceRegistry` (type-safe Rust DI container mirroring `InstantiationService`), `CommandRegistry`, `ConfigurationService` (Default -> User -> Workspace -> Folder -> Language Override cascade), `ContextKeyService` (`when`-clause parser & evaluator), `KeybindingResolver` (chord support + platform bindings), `WorkspaceTrustService`, `StorageService` (SQLite/KV backing), `SecretStorageService` (OS keychain abstraction), `FileService` (scheme-dispatched virtual FS), `TelemetryService` (opt-in/disabled by default).

## Verification Checklist
- `#![forbid(unsafe_code)]` enforced in both crates.
- Zero internal deps in `oxide-base`; only `oxide-base` in `oxide-platform`.
- Unit tests covering Windows/POSIX URI edge cases, `when`-clause precedence, configuration cascade overrides, and cancellation propagation.
