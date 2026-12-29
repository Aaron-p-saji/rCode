# Handoff 0001 — Phase 0 Repository Bootstrap & Rust Workspace Foundation

- **Date**: 2026-12-29
- **From Agent**: `agents.d/00-orchestrator.md` (Bootstrap Session)
- **To Agent**: `agents.d/08-qa-compat-benchmark-agent.md` & `agents.d/04-extension-converter-agent.md`
- **Phase / Task IDs**: `T001`–`T014` implemented; `T015` ready to run

---

## 1. Completed Artifacts

### Governance, Planning & Documentation
- Rules: [`RULES.md`](file:///d:/Other%20Proj/rust-vscode/RULES.md), `.rules/01-rust-engineering.md` through `.rules/05-agent-workflow-and-handoff.md`
- Multi-Agent Specs: [`AGENTS.md`](file:///d:/Other%20Proj/rust-vscode/AGENTS.md), `agents.d/00-orchestrator.md` through `agents.d/08-qa-compat-benchmark-agent.md`
- Master Plan & Architecture: [`PLAN.md`](file:///d:/Other%20Proj/rust-vscode/PLAN.md), [`ARCHITECTURE.md`](file:///d:/Other%20Proj/rust-vscode/docs/architecture/ARCHITECTURE.md), [`VSCODE_PARITY_MATRIX.md`](file:///d:/Other%20Proj/rust-vscode/docs/architecture/VSCODE_PARITY_MATRIX.md), [`EXTENSION_CONVERTER_SPEC.md`](file:///d:/Other%20Proj/rust-vscode/docs/architecture/EXTENSION_CONVERTER_SPEC.md), [`RPC_PROTOCOL_SPEC.md`](file:///d:/Other%20Proj/rust-vscode/docs/architecture/RPC_PROTOCOL_SPEC.md)
- ADRs: `docs/adr/README.md`, `0000-template.md`, `0001` through `0012`
- API, Tasks, Guides & Root Docs: [`TASKS.md`](file:///d:/Other%20Proj/rust-vscode/TASKS.md), [`HANDOFF.md`](file:///d:/Other%20Proj/rust-vscode/HANDOFF.md), [`EXTENSION_HANDLER_API.md`](file:///d:/Other%20Proj/rust-vscode/docs/api/EXTENSION_HANDLER_API.md), [`GETTING_STARTED.md`](file:///d:/Other%20Proj/rust-vscode/docs/guides/GETTING_STARTED.md), [`EXTENSION_COMPAT_TESTING.md`](file:///d:/Other%20Proj/rust-vscode/docs/guides/EXTENSION_COMPAT_TESTING.md), [`README.md`](file:///d:/Other%20Proj/rust-vscode/README.md), [`CONTRIBUTING.md`](file:///d:/Other%20Proj/rust-vscode/CONTRIBUTING.md), [`SECURITY.md`](file:///d:/Other%20Proj/rust-vscode/SECURITY.md)

### Rust Workspace (`crates/`)
- `Cargo.toml`, `rust-toolchain.toml`, `.gitignore`
- `crates/oxide-base`: URI, Disposable, Event/Emitter, CancellationToken, VSBuffer
- `crates/oxide-platform`: ServiceRegistry DI, Commands, Cascading Config, `when`-clause Context Keys, Keybindings, Workspace Trust
- `crates/oxide-editor`: `PieceTreeTextBuffer`, UTF-8/UTF-16 index, `Position`/`Range`/`Selection`, `TextModel` edits + Undo/Redo
- `crates/oxide-rpc`: 13-byte `RpcFrame` codec, `MainContextId`/`ExtHostContextId`, `RpcRouter`
- `crates/oxide-ext-converter`: Open VSX REST pull client, local VSIX loader, Zip-Slip/Zip-Bomb unpacker, full `package.json` + `.vsixmanifest` parser, static analyzer, 6-Tier classifier, Known-Native Replacement Table, `.rvx` compiler, Capability Auditor & Compat Scorer
- `crates/oxide-ext-host`: `ActivationRouter`, `ExtensionRuntimeBackend` trait, Tier 0 native loader, JS/Sidecar runtime supervisor interfaces
- `crates/oxide-workbench`: Headless Workbench shell, Layout, EditorGroups, ThemeRegistry, ExtensionManager
- `crates/oxide-cli`: `oxide` CLI + local HTTP Direct Extension Handler server (`axum`)

---

## 2. Verification Log
- **Executed**:
  - Workspace directory inspection & file integrity audit across all markdown and Rust files.
  - Toolchain check (`Get-Command rustc, cargo, node, npm, git`).
- **NOT Executed (Toolchain Absent)**:
  - `cargo check --workspace --all-targets`
  - `cargo test --workspace`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - **Reason**: `rustc` and `cargo` are not installed on the current Windows host.

---

## 3. Architectural / Contract Decisions Locked In
- Strict Code-OSS `src/vs/` -> `crates/oxide-*` DAG (`ADR-0001`).
- GPUI behind pure-Rust workbench state abstraction (`ADR-0002`).
- UTF-8 `PieceTreeTextBuffer` with lossless UTF-16 API coordinates (`ADR-0003`).
- Universal 6-Tier `.vsix` -> `.rvx` Extension Handler & Converter (`ADR-0006`).
- Open VSX default registry with pluggable `ExtensionRegistry` trait (`ADR-0009`).

---

## 4. Known Blockers & Open Risks
1. **Missing Rust Toolchain**: Must install `rustup` (stable toolchain + MSVC Build Tools on Windows) to run `T015`.
2. **First-Compile Validation**: Dependency crate feature flags (e.g., `reqwest`, `zip`, `axum`, `tokio`) should be validated on the first `cargo check` pass and pinned in `Cargo.lock`.

---

## 5. Exact Next Actions
1. Install Rust (`winget install Rustlang.Rustup`) and run `cargo test --workspace`.
2. Fix any first-compile warnings/errors and mark `T006`–`T015` as `[x]` in `TASKS.md`.
3. Test live Open VSX extension pulls via `cargo run -p oxide-cli -- ext pull dracula-theme.theme-dracula` and `cargo run -p oxide-cli -- ext serve`.
4. Dispatch `Agent 02` (`T020`–`T023`) and `Agent 04` (`T025`–`T026`) in parallel to start Phase 1!
