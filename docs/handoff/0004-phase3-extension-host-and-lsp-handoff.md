# Handoff 0004 — Phase 3: Isolated Extension Host, P0 `vscode.*` APIs & Native LSP 3.17 Client

- **Date**: 2026-12-29
- **From**: Chief Architect & Extension Host / LSP Squads
- **To**: User (Phase 3 Approval Gate) -> Phase 4 Squad (Tier 4 Native Addons, DAP, SecretStorage, Tasks/SCM)
- **Integration Branch**: `phase-3/extension-host-and-lsp` -> merged into `master` via `--no-ff`
- **Architecture Decision**: [`ADR-0014`](file:///d:/Other%20Proj/rust-vscode/docs/adr/0014-phase3-ipc-ext-host-js-bridge-and-lsp-client.md)

---

## 1. Completed Scope (`T040`–`T044`)

| Branch | Tasks | Highlights |
| :--- | :--- | :--- |
| `phase-3/bootstrap-phase2-done-and-adr0014` | Governance | Marked Phase 2 `[x]` in `TASKS.md`; authored `ADR-0014` defining OS IPC, isolated JS Extension Host bridge, and pure-Rust LSP 3.17 client |
| `phase-3/T040-ipc-transport-and-rpc-peer` | `T040` | Full-duplex 13-byte binary `RpcPeer` (`read_rpc_frame`, `write_rpc_frame`, `call`, `notify`, cancellation propagation, Windows Named Pipes, Unix Domain Sockets, in-memory duplex) in `oxide-rpc::transport` |
| `phase-3/T041-T042-js-ext-host-and-vscode-shim` | `T041`, `T042` | Embedded `oxide-ext-host-runtime.cjs` (`Module._load` `require('vscode')` interceptor, `console.log` -> `stderr` isolation, P0 `vscode.*` classes & namespaces) + supervised `ProcessJsHostBackend` with `$ping` handshake, watchdog & auto-respawn |
| `phase-3/T043-mainthread-rpc-handlers` | `T043` | `DiagnosticStore`, `OutputChannelStore`, `StatusBarStore`, `LanguageFeatureRegistry`, and `bind_main_thread_rpc` wiring all P0 `MainContextId` proxies via `Weak<OxideWorkbench>`, plus `oxide ext activate` CLI & `POST /v1/extensions/:id/activate` |
| `phase-3/T044-native-lsp-317-client` | `T044` | Pure-Rust `Content-Length` JSON-RPC 2.0 `LspClient` + `LspManager` Tier 1 presets (`rust-analyzer`, `pyright`, `typescript-language-server`, `gopls`, `clangd`), auto-bridging `publishDiagnostics` & `window/logMessage`, plus live Phase 3 Desktop UI panels (Problems, Output, Status Bar items, Extension Activate, Command Palette `extcmd:` & `LSP: Start`) |

---

## 2. Verification Results (Rust `1.101.0` + Node.js)

- `cargo fmt --all -- --check`: **PASS**
- `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings`: **PASS (0 warnings)**
- `cargo check --workspace --no-default-features --offline`: **PASS**
- `cargo test --workspace --all-features --offline`: **PASS — 49 passed, 0 failed**:
  - `oxide-base`: 6 passed
  - `oxide-editor`: 14 passed
  - `oxide-ext-converter`: 6 passed
  - `oxide-ext-host`: 1 passed (**live Node.js child process executing `require('vscode')` over 13-byte binary `oxide-rpc`**)
  - `oxide-platform`: 8 passed
  - `oxide-rpc`: 3 passed (**bidirectional `RpcPeer` + cancellation**)
  - `oxide-workbench`: 11 passed (**full `.vsix` -> `.rvx` -> isolated JS host -> live Workbench `MainThread*` E2E test** + **full duplex LSP 3.17 `initialize`/`didOpen`/`publishDiagnostics`/`hover`/`completion`/`formatting`/`shutdown` test**)

---

## 3. User Verification Playbook (Phase 3 Gate)

```powershell
# 1. Run all 49 unit + live binary-RPC JS Extension Host + LSP 3.17 integration tests:
cargo test --workspace --all-features

# 2. Pull a REAL JavaScript VS Code extension from Open VSX and activate it in the isolated Extension Host!
cargo run -p oxide-cli -- ext pull usernamehw.errorlens
cargo run -p oxide-cli -- ext activate usernamehw.errorlens

# 3. Launch the live GPU Desktop IDE to test Phase 3 panels interactively:
cargo run -p oxide-cli -- open .
# Inside the Desktop UI:
# - Open Extensions (EXT) sidebar -> click "Activate" on an installed extension -> watch badge turn ACTIVE
# - Open Command Palette (Ctrl+Shift+P) -> run "Ext: ..." commands or "LSP: Start Language Server for Active File"
# - Click the Status Bar `E:0 W:0` badge -> inspect live Problems panel (diagnostics from extensions & LSP!)
# - Switch bottom panel to OUTPUT -> inspect live Extension & LSP Output channels via the channel dropdown
# - Notice extension Status Bar items rendered dynamically in the Status Bar
```

---

## 4. Next Phase Preview (Phase 4 — Blocked Pending Approval)

Once you approve Phase 3:
- `T050`: Rust native ops for the Known-Native Replacement Table (`@vscode/ripgrep`, `node-pty`, `vscode-oniguruma`, `keytar`, `@parcel/watcher`)
- `T051`: Tier 4 Isolated N-API Sidecar Extension Host speaking identical `oxide-rpc`
- `T052`: `SecretStorageService` (OS Keychain/DPAPI/libsecret) + `MainThreadAuthentication` / `MainThreadSecretState`
- `T053`: Native DAP Debug Engine (`oxide-dap`), Breakpoints, Call Stack, Variables UI & `vscode.debug` RPC
- `T054`: `vscode.tasks`, `vscode.scm`, `vscode.tests`, and `vscode.comments` RPC proxies & UI panels
