# OxideCode Live Session Handoff (`HANDOFF.md`)

> **Last Updated**: 2026-12-29
> **Active Phase**: **Phase 3 COMPLETE — Awaiting User Verification & Approval Gate before Phase 4**
> **Current Owner**: Handed off to User for Phase 3 Testing (`T040`–`T044`)
> **Snapshot Archive**:
> - [`0001-phase0-foundation-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0001-phase0-foundation-handoff.md)
> - [`0002-phase1-core-editor-and-tier0-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0002-phase1-core-editor-and-tier0-handoff.md)
> - [`0003-phase2-workbench-and-dev-workflow-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0003-phase2-workbench-and-dev-workflow-handoff.md)
> - [`0004-phase3-extension-host-and-lsp-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0004-phase3-extension-host-and-lsp-handoff.md)

---

## 1. Current State Summary

**Phase 0**, **Phase 1**, **Phase 2**, and **Phase 3 (Isolated Extension Host, P0 `vscode.*` APIs & Native LSP 3.17 Client)** are implemented, verified (`49/49` unit & live integration tests + strict Clippy `--all-features` + headless `--no-default-features` + `rustfmt`), merged into `master` via multi-branch `--no-ff` merges, and pushed to `origin`:

- **Phase 3 Branches Merged (`phase-3/extension-host-and-lsp` -> `master`)**:
  - `phase-3/bootstrap-phase2-done-and-adr0014` — ADR-0014 + Phase 2 completion markers.
  - `phase-3/T040-ipc-transport-and-rpc-peer` — Bidirectional 13-byte binary `RpcPeer` + Windows Named Pipes + Unix Domain Sockets + cancellation propagation.
  - `phase-3/T041-T042-js-ext-host-and-vscode-shim` — Supervised isolated JS Extension Host (`ProcessJsHostBackend` + watchdog) & embedded `require('vscode')` P0 API shim.
  - `phase-3/T043-mainthread-rpc-handlers` — `DiagnosticStore`, `OutputChannelStore`, `StatusBarStore`, `LanguageFeatureRegistry`, live `bind_main_thread_rpc`, `oxide ext activate`, and `POST /v1/extensions/:id/activate`.
  - `phase-3/T044-native-lsp-317-client` — Pure-Rust `Content-Length` JSON-RPC 2.0 `LspClient` + Tier 1 `LspManager` presets + live Desktop Problems/Output/StatusBar/Extension Activation UI hooks.
  - `phase-3/docs-and-handoff` — Parity Matrix, `TASKS.md`, `HANDOFF.md`, and `0004-phase3-extension-host-and-lsp-handoff.md`.

---

## 2. Verification Status & User Interactive Testing Checklist (Phase 3 Gate)

- **Verified Automatically on Rust `1.101.0` + Node.js**:
  - `cargo fmt --all -- --check` — **PASS**
  - `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings` — **PASS (0 warnings)**
  - `cargo check --workspace --no-default-features --offline` — **PASS**
  - `cargo test --workspace --all-features --offline` — **PASS (`49 passed, 0 failed`)**

### Interactive Smoke Tests (Run on Your Machine)
```powershell
# 1. Run all 49 unit + live binary-RPC JS Extension Host + LSP 3.17 tests:
cargo test --workspace --all-features

# 2. Pull a REAL JavaScript VS Code extension directly from Open VSX and activate it in OxideCode's isolated JS host!
cargo run -p oxide-cli -- ext pull usernamehw.errorlens
cargo run -p oxide-cli -- ext activate usernamehw.errorlens

# 3. Launch the GPU Desktop IDE and verify Phase 3 live panels:
cargo run -p oxide-cli -- open .
# Inside the window:
# - Extensions (EXT) sidebar: click "Activate" on an installed extension -> badge switches to ACTIVE
# - Command Palette (Ctrl+Shift+P): run extension commands (`Ext: ...`) or `LSP: Start Language Server for Active File`
# - Status Bar: click `E:0 W:0` to open the live Problems panel, and view live Extension Status Bar items
# - Output panel: pick an Extension or LSP output channel from the dropdown
```

---

## 3. Next Phase (Blocked Pending User Approval)
Upon your approval of Phase 3, **Phase 4 — Tier 4 Native Addons, DAP Debugging, SecretStorage, SCM & Tasks** (`T050`–`T054` on `phase-4/tier4-dap-secrets-and-tasks`) will implement:
- `T050`: Native Rust ops for Known-Native Replacement Table (`@vscode/ripgrep`, `node-pty`, `vscode-oniguruma`, `keytar`, `@parcel/watcher`)
- `T051`: Tier 4 Isolated N-API Sidecar Extension Host speaking identical `oxide-rpc`
- `T052`: OS Keychain/DPAPI `SecretStorageService` + `MainThreadAuthentication` / `MainThreadSecretState`
- `T053`: Native DAP Debug Engine (`oxide-dap`), Breakpoints, Call Stack, Variables UI & `vscode.debug` RPC
- `T054`: `vscode.tasks`, `vscode.scm`, `vscode.tests`, and `vscode.comments` RPC proxies & UI panels
