# ADR-0015: Phase 4 Native Replacements, Tier 4 N-API Sidecar, AEAD SecretStorage, DAP 1.65 & Tasks/SCM/Tests/Comments

- **Status**: Accepted
- **Date**: 2026-12-29
- **Deciders**: Chief Architect (`00-orchestrator`), Converter Squad (`04`), ExtHost/RPC Squad (`05`), Dev Services Squad (`06`)
- **Supersedes / Extends**: ADR-0006, ADR-0007, ADR-0008, ADR-0012, ADR-0014

---

## Context

Phase 4 (`T050`–`T054`) adds native-addon elimination & Tier 4 isolation, encrypted credential storage, Debug Adapter Protocol (DAP) debugging, and P1 VS Code Workbench extension APIs (`tasks`, `scm`, `tests`, `comments`, `debug`, `authentication`, `secrets`) while strictly preserving OxideCode's **lightweight single-binary footprint**, `#![forbid(unsafe_code)]`, and zero-bloat dependency budget.

---

## Decisions

1. **Known-Native Replacement Table Over Binary `oxide-rpc` (`T050`)**:
   - Extend `MainContextId` with `MainThreadNativeOps = 28` alongside `MainThreadSecretState = 19` and `MainThreadTerminalService = 15`.
   - Intercept `require()` and ESM `import` of `@vscode/ripgrep`, `vscode-ripgrep`, `node-pty`, `vscode-oniguruma`, `keytar`, and `@parcel/watcher` inside `oxide-ext-host` (`js_shim.rs`), transparently routing calls to OxideCode's native pure-Rust services (`WorkspaceSearchService`, `PtyHostService`, `SecretStorageService`, `FileWatcherService`, and pure-Rust regex scanner) with zero `.node` FFI.

2. **Tier 4 Isolated N-API Sidecar Process (`T051`)**:
   - Upgrade `SidecarNapiHostBackend` into a dedicated, strictly isolated OS child process separate from the Tier 2/3 JS worker (`ProcessJsHostBackend`), configured via `OXIDE_NAPI_SIDECAR_RUNTIME` (defaulting to `node`).
   - Speaks the exact same 13-byte binary `oxide-rpc` wire protocol and `require('vscode')` shim, enforces explicit `allow_native_sidecar` / `unmapped_native_addons` pre-flight audit, and auto-restarts on native `.node` segfault without impacting Tier 2/3 extensions or the Rust Workbench.

3. **Pure-Rust `#![forbid(unsafe_code)]` AEAD `SecretStorageService` & `AuthenticationService` (`T052`)**:
   - Reuse `ring` (already linked via `rustls` — zero new binary bloat) + `redb` (`secrets_v1` table) in `oxide-platform::secrets`.
   - Encrypt every secret entry with `ChaCha20-Poly1305` AEAD using a CSPRNG 96-bit nonce per write, AAD bound to the secret key, and a local 256-bit key sealed in a dedicated owner-restricted key file (`.oxide-store/secret.key`, plus pluggable `SecretBackend` trait for future OS Keychain bridges).
   - Provide `AuthenticationService` (`oxide-platform::auth`) managing providers/sessions and emitting live change events over `MainThreadSecretState` / `MainThreadAuthentication`.

4. **Pure-Rust DAP 1.65 Client & Desktop Run & Debug UI (`T053`)**:
   - Implement `Content-Length` framed DAP transport, multiplexed async `DapClient`, `BreakpointStore`, `DebugSessionState`, and `DebugManager` (with built-in adapter specs for `codelldb` / `lldb-dap`, `debugpy`, and `js-debug`) in `oxide-workbench::contrib::dap`.
   - Wire live **Run & Debug** sidebar (Breakpoints, Call Stack, Variables, stepping toolbar) and **Debug Console** tab into `OxideDesktopApp`, plus `vscode.debug` RPC bindings.

5. **Native `TaskService`, `ScmProviderStore`, `TestControllerStore` & `CommentThreadStore` (`T054`)**:
   - Add `MainThreadTask = 25`, `MainThreadTesting = 26`, `MainThreadComments = 27`, and matching `ExtHost*` IDs (`114`–`118`) to `oxide-rpc::protocol`.
   - Implement `TaskService` (`oxide-workbench::contrib::tasks`) executing shell/process tasks natively with live streaming into `OutputChannelStore` (`Task: <name>`), plus `TestControllerStore`, `CommentThreadStore`, and `ScmProviderStore` (`oxide-workbench::contrib::testing`) wired into `MainThread*` RPC and `js_shim.rs`.

---

## Consequences

- Zero new external crates downloaded; zero `unsafe` blocks introduced; zero Chromium/Electron bloat added.
- Extensions requiring `keytar`, `node-pty`, `@vscode/ripgrep`, `vscode-oniguruma`, or `@parcel/watcher` execute directly against OxideCode's native Rust engines.
- Segfaulting Tier 4 `.node` addons are crash-isolated in a separate process from standard extensions and the IDE shell.
