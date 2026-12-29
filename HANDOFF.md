# OxideCode Live Session Handoff (`HANDOFF.md`)

> **Last Updated**: 2026-12-29
> **Active Phase**: **Phase 4 COMPLETE — Awaiting User Verification & Approval Gate before Phase 5**
> **Current Owner**: Handed off to User for Phase 4 Testing (`T050`–`T054`)
> **Snapshot Archive**:
> - [`0001-phase0-foundation-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0001-phase0-foundation-handoff.md)
> - [`0002-phase1-core-editor-and-tier0-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0002-phase1-core-editor-and-tier0-handoff.md)
> - [`0003-phase2-workbench-and-dev-workflow-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0003-phase2-workbench-and-dev-workflow-handoff.md)
> - [`0004-phase3-extension-host-and-lsp-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0004-phase3-extension-host-and-lsp-handoff.md)
> - [`0005-phase4-tier4-dap-secrets-and-tasks-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0005-phase4-tier4-dap-secrets-and-tasks-handoff.md)

---

## 1. Current State Summary

**Phases 0 through 4** are implemented, verified (**59/59** unit & live integration tests + strict Clippy `--all-features` + headless `--no-default-features` + `rustfmt`), merged into `master` via multi-branch `--no-ff` merges, and pushed to `origin`:

- **Phase 4 Branches Merged (`phase-4/tier4-dap-secrets-and-tasks` -> `master`)**:
  - `phase-4/bootstrap-phase3-done-and-adr0015` — ADR-0015 + Phase 3 completion markers + Phase 4 RPC IDs.
  - `phase-4/T052-secrets-and-auth` — ChaCha20-Poly1305 AEAD `SecretStorageService` (`ring` + `redb`) + `AuthenticationService`.
  - `phase-4/T050-T051-native-ops-and-tier4-sidecar` — Known-Native Replacement CJS/ESM interceptors (`keytar`, `@vscode/ripgrep`, `node-pty`, `vscode-oniguruma`, `@parcel/watcher`), isolated Tier 4 N-API Sidecar with watchdog respawn, and Phase 4 P1 JS shims.
  - `phase-4/T053-native-dap-and-debug-ui` — Pure-Rust DAP 1.65 `DapClient` & `DebugManager`, persistent secret vault wiring, and Desktop **Run & Debug (`DBG`)** sidebar + **DEBUG CONSOLE** tab.
  - `phase-4/T054-tasks-scm-tests-comments-rpc` — Native `TaskService`, `ScmProviderStore`, `TestControllerStore`, `CommentThreadStore`, all 8 Phase 4 `MainThread*` RPC bindings, Command Palette Tasks, and Status Bar Test summary.
  - `phase-4/docs-and-handoff` — Parity Matrix, `TASKS.md`, `HANDOFF.md`, and `0005-phase4-tier4-dap-secrets-and-tasks-handoff.md`.

---

## 2. Verification Status & User Interactive Testing Checklist (Phase 4 Gate)

- **Verified Automatically on Rust `1.101.0` + Node.js**:
  - `cargo fmt --all -- --check` — **PASS**
  - `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings` — **PASS (0 warnings)**
  - `cargo check --workspace --no-default-features --offline` — **PASS**
  - `cargo test --workspace --all-features --offline` — **PASS (`59 passed, 0 failed`)**

### Interactive Smoke Tests (Run on Your Machine)
```powershell
# 1. Run all 59 unit + live binary-RPC + Tier 4 Sidecar + AEAD + DAP 1.65 tests:
cargo test --workspace --all-features

# 2. Launch the GPU Desktop IDE and verify Phase 4 interactive features:
cargo run -p oxide-cli -- open .
# Inside OxideCode:
# - Activity Bar -> `DBG`: add/toggle/remove Breakpoints, inspect Call Stack/Variables & adapter presets
# - Bottom Panel -> `DEBUG CONSOLE`: inspect DAP console & REPL evaluator
# - Command Palette (`Ctrl+Shift+P`) -> run `Tasks: Run cargo check` -> live output streams into `OUTPUT` panel!

# 3. Optional lightweight single-binary release build check:
cargo build --release -p oxide-cli
```

---

## 3. Next Phase (Blocked Pending User Approval)
Upon your approval of Phase 4, **Phase 5 — Tier 5 WebViews (`wry`), Custom Editors, Notebooks & AI/MCP APIs** (`T060`–`T063` on `phase-5/webviews-notebooks-and-ai-mcp`) will implement:
- `T060`: Native OS WebView host (`wry` — uses OS WebView2/WKWebView/WebKitGTK, zero bundled Chromium!) with CSP & `localResourceRoots` sandbox
- `T061`: `acquireVsCodeApi()` preload bridge + live `--vscode-*` CSS theme sync + `MainThreadWebviews` RPC
- `T062`: Custom Editors & Jupyter Notebooks (`.ipynb`, `vscode.notebooks`)
- `T063`: Modern P2 AI & MCP APIs (`vscode.lm`, `vscode.chat`, `chatAgents`, `languageModelTools`, `mcpServerDefinitionProviders`)
