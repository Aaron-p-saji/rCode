# Rule 01 — Rust Engineering Standards

## 1. Safety & Correctness
- `#![forbid(unsafe_code)]` is REQUIRED in `oxide-base`, `oxide-platform`, `oxide-rpc`, `oxide-ext-converter`, `oxide-workbench`, and `oxide-cli`.
- `unsafe` is permitted ONLY in narrow FFI boundary crates (`oxide-editor` SIMD/Oniguruma FFI if needed, `oxide-ext-host` V8/N-API FFI, GPU/PTY/WebView OS bindings) and every `unsafe` block MUST carry a `// SAFETY:` invariant comment verified during code review.
- No `.unwrap()` or `.expect()` in library code outside tests. Use `thiserror` for structured domain errors in library crates and `anyhow` only at binary/CLI edges (`oxide-cli`).
- Prefer exhaustive `match` over catch-all `_ =>` on internal enums (`ExecutionTier`, `RpcMessageType`, `ContributionKind`) so adding a new variant forces compile-time review across all handlers.

## 2. Concurrency & Performance Budgets
- Use `tokio` multi-threaded runtime for I/O, IPC, LSP/DAP streams, registry HTTP pulls, and background extension conversion.
- Use `rayon` or dedicated worker pools for CPU-bound work (ripgrep search, bulk file indexing, AOT TextMate grammar compilation).
- Never hold a `std::sync::Mutex` or `parking_lot::Mutex` across an `.await` point.
- Performance budgets:
  - Cold startup to interactive window: **< 250 ms**
  - Keystroke-to-photon latency: **< 8.33 ms** (p99 < 16 ms)
  - Opening a 100 MB text file: **< 150 ms** (`PieceTree` chunked load)
  - Tier 0 declarative extension conversion (`.vsix` -> `.rvx`): **< 100 ms**
  - Tier 2/3 JS extension pull + convert + cold activate: **< 15 s** (local cache hit **< 150 ms**)

## 3. Coding Hygiene & Tooling
- Rust Edition: **2021** (upgrading to 2024 only via ADR when all MSRV targets stabilize).
- Formatting: `cargo fmt --all -- --check` must pass with zero diffs.
- Linting: `cargo clippy --workspace --all-targets -- -D warnings` must pass with zero warnings.
- Serialization: Use `serde` with explicit `#[serde(rename_all = "camelCase")]` on all VS Code manifest & JSON-RPC models; version every on-disk cache format (`.rvx` manifest carries `schemaVersion`).
- Logging: Use `tracing` (`info!`, `warn!`, `error!`, `debug!`, `instrument`); never use `println!` inside library crates.
