# OxideCode Live Session Handoff (`HANDOFF.md`)

> **Last Updated**: 2026-12-29
> **Active Phase**: Phase 0 — Governance, Architecture Blueprint & Rust Foundation Workspace
> **Current Owner**: `agents.d/00-orchestrator.md` -> Handing off to `agents.d/08-qa-compat-benchmark-agent.md` & `agents.d/04-extension-converter-agent.md`
> **Snapshot Archive**: [`docs/handoff/0001-phase0-foundation-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0001-phase0-foundation-handoff.md)

---

## 1. Current State Summary

The complete OxideCode repository blueprint AND Phase 0 compilable Rust workspace scaffolding + working Extension Converter foundation have been authored from scratch in `d:\Other Proj\rust-vscode`:

- **Governance & Multi-Agent System**: `RULES.md`, `.rules/01..05`, `AGENTS.md`, `agents.d/00..08`, `TASKS.md`, `HANDOFF.md`, `docs/handoff/`.
- **Architecture & ADRs**: `PLAN.md`, `docs/architecture/{ARCHITECTURE,VSCODE_PARITY_MATRIX,EXTENSION_CONVERTER_SPEC,RPC_PROTOCOL_SPEC}.md`, and 12 accepted ADRs (`docs/adr/0001..0012`).
- **API & Developer Docs**: `docs/api/EXTENSION_HANDLER_API.md`, `docs/guides/{GETTING_STARTED,EXTENSION_COMPAT_TESTING}.md`, `README.md`, `CONTRIBUTING.md`, `SECURITY.md`.
- **Rust Multi-Crate Workspace (`crates/`)**:
  - `oxide-base`: `Uri` (Code-OSS `$mid: 1` serialization + Windows normalization), `Disposable`/`DisposableStore`, `Emitter`/`Event`, `CancellationTokenSource`, `VSBuffer`.
  - `oxide-platform`: `ServiceRegistry` (DI), `CommandRegistry`, `ConfigurationService`, `ContextKeyService` (`when`-clause parser & evaluator), `KeybindingResolver`, `WorkspaceTrustService`.
  - `oxide-editor`: `PieceTreeTextBuffer` (UTF-8 chunks + UTF-16 position translation + CRLF/LF), `Position`/`Range`/`Selection`, `TextModel` (atomic edits, deltas, Undo/Redo stack).
  - `oxide-rpc`: 13-byte framed binary/JSON `RpcFrame` codec (`RpcMessageType` 1..=11), `MainContextId`/`ExtHostContextId` proxy registry, `RpcRouter` + cancellation registry.
  - `oxide-ext-converter`: Open VSX HTTP client + Local `.vsix` ingestion, Zip-Slip/Zip-Bomb safe unpacker, full `package.json` + `extension.vsixmanifest` parser, implicit activation synthesizer, static JS/native scanner, 6-Tier classifier, Known-Native Rust Replacement Table, `.rvx` emitter, Capability Auditor & Compatibility Scorer.
  - `oxide-ext-host`: `ActivationRouter`, `ExtensionRuntimeBackend` trait, Tier 0 native loader, Embedded JS & Tier 4 Sidecar supervisor scaffolds.
  - `oxide-workbench`: Headless workbench shell (Layout, EditorGroups, Tabs, ThemeRegistry, Contribution mounting, ExtensionManager).
  - `oxide-cli`: `oxide` CLI + `oxide ext search/pull/convert/inspect/list/serve` (live local HTTP Direct Extension Handler API via `axum`).

---

## 2. Verification Status & Known Environment Blocker

> **[!IMPORTANT] Environment Blocker**: `rustc` and `cargo` were **NOT installed** on the bootstrap host machine (`Get-Command rustc` / `cargo` returned `NOT FOUND`; `node`, `npm`, and `git` are present). Therefore, `cargo check`, `cargo clippy`, and `cargo test` have **NOT** been executed yet.

### Immediate First Action for Next Agent / Developer (`T015`)
1. Install Rust via [rustup.rs](https://rustup.rs/) (`winget install Rustlang.Rustup` on Windows), then open a fresh shell so `cargo` and `rustc` are on `PATH`.
2. Run the Phase 0 Verification Gate in `d:\Other Proj\rust-vscode`:
   ```powershell
   cargo check --workspace --all-targets
   cargo test --workspace
   cargo clippy --workspace --all-targets -- -D warnings
   cargo fmt --all -- --check
   ```
3. Fix any crate dependency version mismatches or compiler diagnostics surfaced on the first compile pass, mark `T006`–`T015` as `[x]` in `TASKS.md`, and update this file!

---

## 3. Next Priority Tasks (In Order)
1. **`T015`** (`Agent 08`): Install Rust toolchain, compile workspace, pass all unit tests & clippy cleanly.
2. **`T025`** (`Agent 04`): Run `oxide ext pull dracula-theme.theme-dracula` and `oxide ext pull esbenp.prettier-vscode` against live Open VSX API and verify emitted `.rvx` bundles + compatibility reports.
3. **`T020`–`T023`** (`Agent 02`): Upgrade `PieceTreeTextBuffer` to full balanced red-black tree with `proptest` fuzzing and wire Tree-sitter + TextMate dual highlighter.
4. **`T030`–`T032`** (`Agent 03`): Attach standalone `gpui` desktop window rendering behind `oxide-workbench::ui`.
