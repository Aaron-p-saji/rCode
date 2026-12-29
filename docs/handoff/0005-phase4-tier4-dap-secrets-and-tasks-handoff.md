# Handoff 0005 — Phase 4: Known-Native Replacements, Tier 4 Sidecar, AEAD SecretStorage, DAP 1.65 & P1 APIs

- **Date**: 2026-12-29
- **From**: Chief Architect & Phase 4 Engineering Squads
- **To**: User (Phase 4 Approval Gate) -> Phase 5 Squad (Tier 5 WebViews, Custom Editors, Notebooks & AI/MCP APIs)
- **Integration Branch**: `phase-4/tier4-dap-secrets-and-tasks` -> merged into `master` via `--no-ff`
- **Architecture Decision**: [`ADR-0015`](file:///d:/Other%20Proj/rust-vscode/docs/adr/0015-phase4-native-ops-sidecar-secrets-dap-and-p1-apis.md)

---

## 1. Completed Scope (`T050`–`T054`)

| Branch | Tasks | Highlights |
| :--- | :--- | :--- |
| `phase-4/bootstrap-phase3-done-and-adr0015` | Governance | Marked Phase 3 `[x]` in `TASKS.md`; authored `ADR-0015`; added Phase 4 RPC proxy IDs (`MainThreadTask`, `MainThreadTesting`, `MainThreadComments`, `MainThreadNativeOps`, `ExtHost*`) |
| `phase-4/T052-secrets-and-auth` | `T052` | ChaCha20-Poly1305 AEAD `SecretStorageService` (`ring` + `redb`, CSPRNG 96-bit nonces, AAD bound to `(namespace, key)`, `#![forbid(unsafe_code)]`) + `AuthenticationService` |
| `phase-4/T050-T051-native-ops-and-tier4-sidecar` | `T050`, `T051` | CJS + ESM interception of `keytar`, `@vscode/ripgrep`, `vscode-ripgrep`, `node-pty`, `vscode-oniguruma`, and `@parcel/watcher` routed over binary `oxide-rpc`; dedicated crash-isolated `SidecarNapiHostBackend` (`OXIDE_NAPI_SIDECAR=1`) with auto-respawn; full Phase 4 P1 JS shims (`secrets`, `authentication`, `debug`, `tasks`, `scm`, `tests`, `comments`) |
| `phase-4/T053-native-dap-and-debug-ui` | `T053` | Pure-Rust DAP 1.65 `Content-Length` client (`DapClient`, `DebugManager`, built-in `lldb`/`codelldb`/`python`/`node` adapters), persistent `.oxide-store/secrets.redb` wiring in CLI, and live Desktop **Run & Debug (`DBG`)** sidebar + **DEBUG CONSOLE** REPL tab |
| `phase-4/T054-tasks-scm-tests-comments-rpc` | `T054` | Native `TaskService` (Cargo/npm task auto-detection + live Output Channel streaming), `ScmProviderStore`, `TestControllerStore`, `CommentThreadStore`, all 8 Phase 4 `MainThread*` RPC bindings, Command Palette `Tasks: Run ...`, and Status Bar test summary badge |

---

## 2. Verification Results (Rust `1.101.0` + Node.js)

- `cargo fmt --all -- --check`: **PASS**
- `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings`: **PASS (0 warnings)**
- `cargo check --workspace --no-default-features --offline`: **PASS**
- `cargo test --workspace --all-features --offline`: **PASS — 59 passed, 0 failed**:
  - `oxide-base`: 6 passed
  - `oxide-editor`: 14 passed
  - `oxide-ext-converter`: 6 passed
  - `oxide-ext-host`: 4 passed (includes distinct-PID Tier 4 sidecar + crash-respawn test & Known-Native Replacements zero-FFI test)
  - `oxide-platform`: 11 passed (includes AEAD encrypted-at-rest persistence, tamper rejection, and Auth hydration tests)
  - `oxide-rpc`: 3 passed
  - `oxide-workbench`: 15 passed (includes full duplex DAP 1.65 lifecycle, native `TaskService`, full Phase 4 P1 E2E extension test, AND live activation of real `dracula-theme` + `errorlens` + `prettier-vscode`)

---

## 3. User Verification Playbook (Phase 4 Gate)

```powershell
# 1. Run all 59 unit + live binary-RPC + Tier 4 Sidecar + AEAD + DAP 1.65 tests:
cargo test --workspace --all-features

# 2. Launch the GPU Desktop IDE and verify Phase 4 interactive features:
cargo run -p oxide-cli -- open .
# Inside OxideCode:
# - Click `DBG` in the Activity Bar: explore Run & Debug (adapter selector, add/toggle/remove Breakpoints on any open file, Call Stack, Variables)
# - Open Bottom Panel -> `DEBUG CONSOLE` tab (expression evaluation REPL)
# - Press `Ctrl+Shift+P` -> run `Tasks: Run cargo check` or `Tasks: Run cargo test` -> watch live task stdout/stderr stream directly into the `OUTPUT` panel (`Task: cargo check`)!
# - Verify `.oxide-store/secrets.redb` and `.oxide-store/secret.key` are initialized cleanly.

# 3. Optional lightweight release build check:
cargo build --release -p oxide-cli
```

---

## 4. Next Phase Preview (Phase 5 — Blocked Pending Approval)

Upon your approval of Phase 4:
- `T060`: Isolated `oxide-webview` crate (`wry`: native OS WebView2 / WKWebView / WebKitGTK — zero bundled Chromium!) with custom resource scheme & CSP sandbox
- `T061`: `acquireVsCodeApi()` preload bridge + live `--vscode-*` CSS theme sync + `MainThreadWebviews` RPC
- `T062`: Custom Editors (`CustomTextEditorProvider` / `CustomEditorProvider`) & Notebooks (`.ipynb`, `vscode.notebooks`)
- `T063`: Modern P2 AI & MCP APIs (`vscode.lm`, `vscode.chat`, `chatAgents`, `languageModelTools`, `mcpServerDefinitionProviders`)
