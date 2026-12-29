# OxideCode Master Task List (`TASKS.md`)

> Canonical Work Breakdown Structure (WBS) tracking every task from **Phase 0 (Foundation & Converter Core)** through **Phase 6 (v1.0 Certification)**.
>
> **Status Legend**: `[x]` Done | `[~]` In Progress / Implemented (Pending Toolchain Verification) | `[ ]` Pending | `[!]` Blocked
>
> **Agent Ownership**: Maps directly to role definitions in [`agents.d/`](file:///d:/Other%20Proj/rust-vscode/agents.d).

---

## Phase 0 — Governance, Documentation, Layered Workspace & Extension Converter Core

| ID | Task | Owner | Target Crate / Path | Deps | Status | Acceptance Criteria |
| :--- | :--- | :--- | :--- | :--- | :---: | :--- |
| `T001` | Author governance rules (`RULES.md` + `.rules/01..05`) | `00-orchestrator` | `RULES.md`, `.rules/` | — | `[x]` | All 5 modular rule files & root invariants present and linked |
| `T002` | Author multi-agent roster (`AGENTS.md` + `agents.d/00..08`) | `00-orchestrator` | `AGENTS.md`, `agents.d/` | `T001` | `[x]` | Every crate/subsystem has a single owning agent with gates |
| `T003` | Author Master Plan & Architecture Specs (`PLAN.md`, `ARCHITECTURE.md`, Parity Matrix, Converter Spec, RPC Spec) | `00-orchestrator` | `PLAN.md`, `docs/architecture/` | `T001` | `[x]` | Complete `microsoft/vscode` -> OxideCode mapping + Mermaid diagrams |
| `T004` | Author Architecture Decision Records (`ADR-0000`..`ADR-0012`) | `00-orchestrator` | `docs/adr/` | `T003` | `[x]` | 12 accepted ADRs + template + index covering all major choices |
| `T005` | Author Handoff Protocol, Initial Handoff, API Spec, Guides, README, CONTRIBUTING, SECURITY | `00-orchestrator` | `HANDOFF.md`, `docs/`, root docs | `T004` | `[x]` | Complete developer onboarding & direct Handler API documentation |
| `T006` | Bootstrap Cargo Workspace & `rust-toolchain.toml` enforcing layered DAG | `00-orchestrator` | `Cargo.toml`, `rust-toolchain.toml` | `T004` | `[x]` | Workspace defines 8 crates with strict `Rule 02` DAG |
| `T007` | Implement `oxide-base` core (`Uri`, `Disposable`, `Emitter`/`Event`, `CancellationToken`, `VSBuffer`) | `01-base-platform` | `crates/oxide-base` | `T006` | `[x]` | Full `$mid: 1` URI parity + unit tests; `#![forbid(unsafe_code)]` |
| `T008` | Implement `oxide-platform` core (`ServiceRegistry` DI, `CommandRegistry`, `ConfigurationService`, `ContextKeyService` `when`-parser, `KeybindingResolver`, `WorkspaceTrustService`) | `01-base-platform` | `crates/oxide-platform` | `T007` | `[x]` | Cascading config + `when`-clause evaluator + trust gating tests |
| `T009` | Implement `oxide-editor` core (`PieceTreeTextBuffer`, UTF-8/UTF-16 index, `Position`/`Range`/`Selection`, `TextModel` edits + undo/redo) | `02-editor-engine` | `crates/oxide-editor` | `T008` | `[x]` | Lossless UTF-16 column conversion + CRLF/LF + undo/redo tests |
| `T010` | Implement `oxide-rpc` core (13-byte binary framing `RpcMessageType`, `MainContextId`/`ExtHostContextId`, request mux + cancellation) | `05-ext-host-rpc` | `crates/oxide-rpc` | `T007` | `[x]` | Binary encode/decode round-trip + proxy routing tests |
| `T011` | Implement `oxide-ext-converter` core (Open VSX + Local VSIX registry pull, Zip-Slip/Bomb safe unpacker, full `package.json` + `.vsixmanifest` parser, implicit activation synthesizer, static JS/native scanner, 6-Tier classifier, Known-Native Replacement Table, `.rvx` emitter, Capability Auditor & Compatibility Scorer) | `04-ext-converter` | `crates/oxide-ext-converter` | `T008` | `[x]` | End-to-end `.vsix` -> `.rvx` conversion across Tiers 0–5 with synthetic VSIX tests |
| `T012` | Implement `oxide-ext-host` core (`ActivationRouter`, `ExtensionRuntimeBackend` trait, Tier 0 native loader, Embedded JS & Tier 4 Sidecar supervisor scaffolds) | `05-ext-host-rpc` | `crates/oxide-ext-host` | `T010`, `T011` | `[x]` | Lazy activation dispatch + Tier 0 mounting + host lifecycle tests |
| `T013` | Implement `oxide-workbench` headless shell state (Layout grid, EditorGroups, Tabs, ThemeRegistry, Contribution mount, ExtensionManager) | `03-workbench-ui` | `crates/oxide-workbench` | `T009`, `T012` | `[x]` | Headless workbench opens files, applies Tier 0 themes, mounts extensions |
| `T014` | Implement `oxide-cli` (`oxide` editor CLI + `oxide ext search/pull/convert/inspect/list/serve` direct HTTP Handler API) | `04-ext-converter` | `crates/oxide-cli` | `T013` | `[x]` | Working CLI commands + `axum` local HTTP Handler API (`/v1/extensions/...`) |
| `T015` | Run full toolchain verification (`cargo fmt`, `cargo clippy`, `cargo test`) on host with Rust installed | `08-qa-compat` | Workspace | `T014` | `[x]` | Zero warnings, 100% unit tests passing + live Open VSX pull verified by user |

---

## Phase 1 — Core Editor Parity & Tier 0/1 Native Extensions

| ID | Task | Owner | Target Crate | Deps | Status | Acceptance Criteria |
| :--- | :--- | :--- | :--- | :--- | :---: | :--- |
| `T020` | Upgrade `PieceTreeTextBuffer` to full balanced Red-Black Tree with 64 KiB chunked streaming load | `02-editor-engine` | `oxide-editor` | `T015` | `[x]` | Verified on `master`: 400-step differential fuzz + RB invariant verifier passing |
| `T021` | Implement multi-cursor editing, word-boundary motion, bracket auto-close & `language-configuration.json` rules | `02-editor-engine` | `oxide-editor` | `T020` | `[x]` | Verified on `master`: atomic multi-cursor undo, `Ctrl+D`, JSONC `LanguageConfiguration` |
| `T022` | Implement `DecorationStore`, soft-wrap `ViewModel`, folding ranges, and Myers line/inline diff engine | `02-editor-engine` | `oxide-editor` | `T020` | `[x]` | Verified on `master`: stickiness tracking, `#region`+indent folding, Myers O(ND) |
| `T023` | Build dual syntax highlighter: Tree-sitter capture mapper + TextMate `.tmLanguage.json` incremental tokenizer & scope matcher | `02-editor-engine` | `oxide-editor` | `T020` | `[x]` | Verified on `master`: built-in Rust grammar, 5 ms line budget, VS Code scope specificity |
| `T024` | Implement `FileService` with `file://` atomic writes, `untitled:`, BOM detection & pluggable `FileSystemProvider` schemes | `01-base-platform` | `oxide-platform` | `T015` | `[x]` | Verified on `master`: atomic temp-rename writes + UTF-8/UTF-16 BOM round-trip |
| `T025` | Compile Tier 0 Color Themes (`include` inheritance + JSONC), Icon Themes, Grammars, Snippets & Language Configs into `.rvx` + mount live in Workbench | `04-ext-converter` | `oxide-ext-converter`, `oxide-workbench` | `T015` | `[x]` | Verified live: `dracula-theme.theme-dracula` v2.25.1 pulled & compiled in 26 ms |
| `T026` | Implement `extensionPack` and `extensionDependencies` recursive DAG resolver with cycle protection | `04-ext-converter` | `oxide-ext-converter`, `oxide-cli` | `T015` | `[x]` | Verified on `master`: topological sort + `--with-deps` + `POST /v1/extensions/pull-pack` |

---

## Phase 2 — GPU Workbench Shell & Essential Developer Workflow

| ID | Task | Owner | Target Crate | Deps | Status | Acceptance Criteria |
| :--- | :--- | :--- | :--- | :--- | :---: | :--- |
| `T030` | Integrate feature-gated GPU Desktop Workbench shell (`desktop-ui` via `eframe`/`egui` per ADR-0013) behind `oxide-workbench::ui` | `03-workbench-ui` | `oxide-workbench`, `oxide-cli` | `T023` | `[x]` | Verified & approved on `master`: Activity Bar, Sidebars, Tabs, Bottom Panel, Status Bar + `--headless` mode |
| `T031` | Build GPU `EditorView` (line gutter, TextMate + `ThemeScopeMatcher` syntax highlighting, live `.rvx` theme styling, undo/redo/save) | `03-workbench-ui` | `oxide-workbench` | `T030` | `[x]` | Verified & approved on `master`: Clippy `--all-features` & headless checks green |
| `T032` | Build Command Palette (`QuickPickModel`), File Explorer (`ExplorerTreeModel`), `NotificationCenter`, and full Workbench wiring | `03-workbench-ui` | `oxide-workbench` | `T030` | `[x]` | Verified & approved on `master`: fuzzy scoring & tree tests passing |
| `T033` | Implement isolated debounced `FileWatcherService` (`notify` + storm exclusion) | `06-lsp-dap-term` | `oxide-workbench` | `T024` | `[x]` | Verified & approved on `master`: coalescing & exclusion tests passing |
| `T034` | Implement native Ripgrep Workspace Search & Replace (`grep-searcher` + `grep-regex` + `ignore`) | `06-lsp-dap-term` | `oxide-workbench` | `T032` | `[x]` | Verified & approved on `master`: `.gitignore` search & Replace All tests passing |
| `T035` | Implement isolated `PtyHostService` (`portable-pty` ConPTY/POSIX + `vt100` emulator) + Terminal Panel | `06-lsp-dap-term` | `oxide-workbench` | `T030` | `[x]` | Verified & approved on `master`: VT100 ANSI snapshot & multi-session tests passing |
| `T036` | Implement `GitScmService` (status, stage/unstage, commit, Myers diff hunks) & persistent `redb` `StorageService` | `06-lsp-dap-term` | `oxide-platform`, `oxide-workbench` | `T032` | `[x]` | Verified & approved on `master`: temp Git repo & `redb` reopen ACID tests passing |

---

## Phase 3 — Isolated Extension Host & P0 `vscode.*` APIs + Native LSP 3.17

| ID | Task | Owner | Target Crate | Deps | Status | Acceptance Criteria |
| :--- | :--- | :--- | :--- | :--- | :---: | :--- |
| `T040` | Implement OS IPC transport in `oxide-rpc` (Windows Named Pipes + Unix Domain Sockets + duplex `RpcPeer`) & cancellation | `05-ext-host-rpc` | `oxide-rpc`, `oxide-ext-host` | `T015` | `[x]` | Verified & approved on `master`: bidirectional 13-byte binary framing & cancellation passing |
| `T041` | Implement isolated supervised JS Extension Host process (`ProcessJsHostBackend`, `$ping` watchdog, auto-respawn, `stderr` log isolation) | `05-ext-host-rpc` | `oxide-ext-host` | `T040` | `[x]` | Verified & approved on `master`: spawns isolated JS host over binary `oxide-rpc` (ADR-0014) |
| `T042` | Implement embedded JS `vscode` API shim (`Module._load` + ESM `Module.registerHooks`) wired over `oxide-rpc` for P0 namespaces | `05-ext-host-rpc` | `oxide-ext-host`, `oxide-rpc` | `T041` | `[x]` | Verified & approved on `master`: live CJS (`errorlens`) + ESM (`prettier-vscode` v12) passing |
| `T043` | Implement Workbench `MainThread*` P0 handlers (`Commands`, `Documents`, `BulkEdits`, `Diagnostics`, `LanguageFeatures`, `MessageService`, `QuickOpen`, `StatusBar`, `OutputService`, `TreeViews`, `Configuration`) + `oxide ext activate` | `05-ext-host-rpc` | `oxide-workbench`, `oxide-cli` | `T032`, `T042` | `[x]` | Verified & approved on `master`: full `.vsix` -> `.rvx` -> JS -> live `OxideWorkbench` E2E passing |
| `T044` | Implement native LSP 3.17 JSON-RPC 2.0 client (`LspClient` + Tier 1 `LspManager` presets) & live Desktop Problems/Output/StatusBar/Ext UI hooks | `06-lsp-dap-term` | `oxide-workbench` | `T043` | `[x]` | Verified & approved on `master`: full duplex LSP 3.17 lifecycle + `publishDiagnostics` -> `DiagnosticStore` passing |

---

## Phase 4 — Tier 4 Native Addons, DAP Debugging, SecretStorage, SCM & Tasks

| ID | Task | Owner | Target Crate | Deps | Status | Acceptance Criteria |
| :--- | :--- | :--- | :--- | :--- | :---: | :--- |
| `T050` | Implement Rust ops for Known-Native Replacement Table (`@vscode/ripgrep`, `node-pty`, `vscode-oniguruma`, `keytar`, `@parcel/watcher`) | `04-ext-converter` | `oxide-ext-host`, `oxide-workbench` | `T041` | `[~]` | Implemented & unit-tested (awaiting user Phase 4 approval): CJS+ESM interception routed over binary `oxide-rpc` with zero `.node` FFI |
| `T051` | Build Tier 4 Isolated N-API Sidecar Extension Host (`SidecarNapiHostBackend`) speaking identical `oxide-rpc` protocol | `05-ext-host-rpc` | `oxide-ext-host` | `T042` | `[~]` | Implemented & unit-tested (awaiting user Phase 4 approval): distinct OS PID + crash-respawn isolation verified |
| `T052` | Implement AEAD `SecretStorageService` (`ChaCha20-Poly1305` + `redb`) + `AuthenticationService` + `MainThreadSecretState` / `MainThreadAuthentication` | `01-base-platform` | `oxide-platform`, `oxide-workbench` | `T043` | `[~]` | Implemented & unit-tested (awaiting user Phase 4 approval): encrypted persistence & tamper rejection verified |
| `T053` | Implement native DAP 1.65 Debug Engine (`DapClient` + `DebugManager`), Breakpoints, Call Stack, Variables UI & `vscode.debug` RPC | `06-lsp-dap-term` | `oxide-workbench` | `T043` | `[~]` | Implemented & unit-tested (awaiting user Phase 4 approval): duplex DAP 1.65 lifecycle + live Desktop Run & Debug / Console UI |
| `T054` | Implement `TaskService`, `ScmProviderStore`, `TestControllerStore`, `CommentThreadStore`, and `vscode.{tasks,scm,tests,comments}` RPC proxies | `06-lsp-dap-term` | `oxide-workbench`, `oxide-ext-host` | `T043` | `[~]` | Implemented & unit-tested (awaiting user Phase 4 approval): full Phase 4 E2E extension test passing across all stores |

---

## Phase 5 — Tier 5 WebViews, Custom Editors, Notebooks & AI/MCP APIs

| ID | Task | Owner | Target Crate | Deps | Status | Acceptance Criteria |
| :--- | :--- | :--- | :--- | :--- | :---: | :--- |
| `T060` | Build isolated `oxide-webview` crate (`wry`: WebView2 / WKWebView / WebKitGTK) with `oxide-webview-resource://` scheme & CSP | `07-webview-nb` | `oxide-webview` | `T030` | `[ ]` | Passes `localResourceRoots` escape security tests |
| `T061` | Implement `acquireVsCodeApi()` preload bridge + live `--vscode-*` CSS theme variable sync + `MainThreadWebviews` RPC | `07-webview-nb` | `oxide-webview`, `oxide-rpc` | `T060`, `T043` | `[ ]` | Markdown Preview & `hediet.vscode-drawio` render and message cleanly |
| `T062` | Implement Custom Editors (`CustomTextEditorProvider` / `CustomEditorProvider`) & Notebook UI (`vscode.notebooks`, `.ipynb`) | `07-webview-nb` | `oxide-workbench`, `oxide-webview` | `T061` | `[ ]` | Jupyter notebooks open, execute cells, and render rich outputs |
| `T063` | Implement modern P2 APIs (`vscode.lm`, `vscode.chat`, `chatAgents`, `languageModelTools`, `mcpServerDefinitionProviders`) | `05-ext-host-rpc` | `oxide-rpc`, `oxide-ext-host`, `oxide-workbench` | `T061` | `[ ]` | MCP servers & chat participant extensions register and respond |

---

## Phase 6 — Remote Development, Accessibility, Golden Top-100 Certification & v1.0

| ID | Task | Owner | Target Crate | Deps | Status | Acceptance Criteria |
| :--- | :--- | :--- | :--- | :--- | :---: | :--- |
| `T070` | Implement `oxide-server` headless Remote SSH / WSL / Container server multiplexing `oxide-rpc` + remote `ptyHost`/`fileWatcher` | `05-ext-host-rpc` | `oxide-server` | `T054` | `[ ]` | Remote workspace opens & runs remote extensions over SSH tunnel |
| `T071` | Full AccessKit screen-reader & keyboard-only navigation audit across all Workbench parts | `03-workbench-ui` | `oxide-workbench` | `T062` | `[ ]` | Passes WCAG AA keyboard & screen reader checks |
| `T072` | Build & run **Golden Top-100 Open VSX Extension Compatibility Harness** across Windows, macOS, and Linux | `08-qa-compat` | `tests/`, CI | `T063` | `[ ]` | >= 95% pass rate across all 6 tiers; published compat dashboard |
| `T073` | Complete `cargo-fuzz` security audit (VSIX unpacker, manifest parser, `when`-clause parser, `oxide-rpc` decoder) & benchmarks | `08-qa-compat` | `fuzz/`, `benches/` | `T072` | `[ ]` | Zero fuzz crashes across 10M iterations; all North Star SLAs green |
| `T074` | Signed native installers (Windows MSI/MSIX, macOS universal DMG, Linux AppImage/deb/rpm) & v1.0 release | `00-orchestrator` | Release pipeline | `T073` | `[ ]` | Reproducible signed v1.0 artifacts published |
