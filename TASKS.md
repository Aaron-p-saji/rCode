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
| `T050` | Implement Rust ops for Known-Native Replacement Table (`@vscode/ripgrep`, `node-pty`, `vscode-oniguruma`, `keytar`, `@parcel/watcher`) | `04-ext-converter` | `oxide-ext-host`, `oxide-workbench` | `T041` | `[x]` | Verified & approved on `master`: CJS+ESM interception routed over binary `oxide-rpc` with zero `.node` FFI |
| `T051` | Build Tier 4 Isolated N-API Sidecar Extension Host (`SidecarNapiHostBackend`) speaking identical `oxide-rpc` protocol | `05-ext-host-rpc` | `oxide-ext-host` | `T042` | `[x]` | Verified & approved on `master`: distinct OS PID + crash-respawn isolation verified |
| `T052` | Implement AEAD `SecretStorageService` (`ChaCha20-Poly1305` + `redb`) + `AuthenticationService` + `MainThreadSecretState` / `MainThreadAuthentication` | `01-base-platform` | `oxide-platform`, `oxide-workbench` | `T043` | `[x]` | Verified & approved on `master`: encrypted persistence & tamper rejection verified |
| `T053` | Implement native DAP 1.65 Debug Engine (`DapClient` + `DebugManager`), Breakpoints, Call Stack, Variables UI & `vscode.debug` RPC | `06-lsp-dap-term` | `oxide-workbench` | `T043` | `[x]` | Verified & approved on `master`: duplex DAP 1.65 lifecycle + live Desktop Run & Debug / Console UI |
| `T054` | Implement `TaskService`, `ScmProviderStore`, `TestControllerStore`, `CommentThreadStore`, and `vscode.{tasks,scm,tests,comments}` RPC proxies | `06-lsp-dap-term` | `oxide-workbench`, `oxide-ext-host` | `T043` | `[x]` | Verified & approved on `master`: full Phase 4 E2E extension test passing across all stores |

---

## Phase 5 — Tier 5 WebViews, Custom Editors, Notebooks & AI/MCP APIs

| ID | Task | Owner | Target Crate | Deps | Status | Acceptance Criteria |
| :--- | :--- | :--- | :--- | :--- | :---: | :--- |
| `T060` | Build isolated WebView security sandbox (`WebviewResourcePolicy`, `oxide-webview-resource://`, strict nonce CSP) | `07-webview-nb` | `oxide-workbench` | `T030` | `[x]` | Verified on `master`: passes `localResourceRoots` path traversal & root escape tests |
| `T061` | Implement `acquireVsCodeApi()` preload bridge + live `--vscode-*` CSS theme variable sync + `MainThreadWebviews` RPC | `07-webview-nb` | `oxide-workbench`, `oxide-ext-host` | `T060`, `T043` | `[x]` | Verified on `master`: Dracula CSS variables, nonce CSP, and bidirectional messaging verified |
| `T062` | Implement Custom Editors (`CustomEditorRegistration`) & lossless Jupyter `.ipynb` v4 `NotebookService` (`vscode.notebooks`) | `07-webview-nb` | `oxide-workbench` | `T061` | `[x]` | Verified on `master`: `.ipynb` parse -> cell edit/output -> serialize round-trip passing |
| `T063` | Implement modern P2 APIs (`vscode.lm`, `vscode.chat`, `vscode.mcp`, `AiMcpRegistry` & `MainThread*` RPC) | `05-ext-host-rpc` | `oxide-workbench`, `oxide-ext-host` | `T061` | `[x]` | Verified on `master`: Phase 5 E2E `.vsix` -> `.rvx` -> JS -> binary RPC test passing (64/64) |

---

## Phase 6 — Remote Development, Accessibility, Golden 6-Tier Certification & Release Pipeline

| ID | Task | Owner | Target Crate | Deps | Status | Acceptance Criteria |
| :--- | :--- | :--- | :--- | :--- | :---: | :--- |
| `T070` | Implement headless Remote Server (`oxide remote serve`) multiplexing 13-byte binary `oxide-rpc` over authenticated TCP | `05-ext-host-rpc` | `oxide-workbench`, `oxide-cli` | `T054` | `[x]` | Verified on `master`: constant-time bearer auth + live TCP RPC round-trip passing |
| `T071` | WCAG AA Accessibility & keyboard-only navigation audit (`a11y.rs` + `accesskit_winit`) across all Workbench landmarks | `03-workbench-ui` | `oxide-workbench` | `T062` | `[x]` | Verified on `master`: 7 Workbench landmarks pass WCAG AA focus/shortcut audit |
| `T072` | Build & run **Golden 6-Tier Extension Compatibility Harness** (`tests/phase6_certification.rs`) | `08-qa-compat` | `oxide-workbench/tests` | `T063` | `[x]` | Verified on `master`: 100% pass rate across Tiers 0–5 (>= 95% SLA) |
| `T073` | Adversarial security fuzz suite (VSIX unpacker, `when`-clause parser, 13-byte `oxide-rpc` decoder) & PieceTree edit SLA benchmark | `08-qa-compat` | `oxide-workbench/tests` | `T072` | `[x]` | Verified on `master`: 3,200+ adversarial fuzz cases (0 panics) + 15k-line PieceTree < 5 ms SLA |
| `T074` | Cross-platform CI workflow (`.github/workflows/ci.yml`) & stripped LTO release packager (`scripts/package-release.ps1` + SHA-256) | `00-orchestrator` | Release pipeline | `T073` | `[x]` | Verified on `master`: Windows/macOS/Linux CI & reproducible single-binary packager ready |

---

## Phase 7 — Visual Studio Code UI Parity & Live Extensions Marketplace (`VSCODE_UI_PARITY_PLAN.md`)

| ID | Task | Owner | Target Crate | Deps | Status | Acceptance Criteria |
| :--- | :--- | :--- | :--- | :--- | :---: | :--- |
| `T080` | Upgrade `ResolvedUiPalette` to full VS Code Modern Dark/Light tokens, flat chrome visuals, hairline borders & vector Codicon painter (`ui/icons.rs`) | `03-workbench-ui` | `oxide-workbench` | `T074` | `[x]` | Verified on `master`: sharp 1px VS Code chrome + crisp painted vector icons with zero asset bloat |
| `T081` | Build VS Code 34px Top Menu Bar (`File..Help`), Centered Command Center Search Pill & Layout Toggle Buttons | `03-workbench-ui` | `oxide-workbench` | `T080` | `[x]` | Verified on `master`: interactive menus, Command Center quick-open pill, and sidebar/panel/minimap toggles |
| `T082` | Build Live Open VSX Extensions Marketplace Sidebar (Search, Category Chips, Rich Cards, 1-Click Install `.rvx`, Apply Theme, Activate & Audit Modal) | `03-workbench-ui` | `oxide-workbench` | `T080` | `[x]` | Verified on `master`: async Open VSX search + rich cards + 1-click Install/Activate/Apply Theme/Audit |
| `T083` | Upgrade 48px Activity Bar (2px left accent bar + live Git/Ext badges + bottom Settings Gear) & Explorer (colored file badges + New File) | `03-workbench-ui` | `oxide-workbench` | `T080` | `[x]` | Verified on `master`: authentic 48px VS Code Activity Bar + Explorer with inline New File |
| `T084` | Upgrade Editor Tabs (top active accent border, file-type badges, dirty dot), Breadcrumbs, Clickable Breakpoint Gutter, Code Minimap & Welcome Screen | `03-workbench-ui` | `oxide-workbench` | `T081` | `[x]` | Verified on `master`: 35px tabs + 22px breadcrumbs + painted 72px Minimap + clickable gutter breakpoints + Welcome |
| `T085` | Build Interactive Settings UI Tab (`Ctrl+,`) & Authentic 22px Status Bar (`><` Remote pill, Git, `E/W`, Lines/UTF-8/Lang/Theme/Bell) | `03-workbench-ui` | `oxide-workbench` | `T084` | `[x]` | Verified on `master`: live font size, minimap, word-wrap, tab size, theme & notifications controls |
| `T086` | Wire complete VS Code keyboard shortcuts (`Ctrl+Shift+E/F/G/D/X`, `Ctrl+,`, `Ctrl+W`, `Ctrl+J`), UI unit tests & verify release build | `03-workbench-ui` | `oxide-workbench` | `T085` | `[x]` | Verified on `master`: 71/71 tests passing, 0 Clippy warnings, `--no-default-features` & stripped release binary verified |

## Phase 8 — Pixel-Authentic `microsoft/vscode` Dark Modern UI Redesign (`phase-8/vscode-pixel-ui-redesign`)

| Task ID | Description | Owner | Crate(s) | Deps | Status | Verification Evidence |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `T090` | Build 40+ pure-vector `Codicon` painter icons (zero tofu boxes) & exact `dark_modern.json` / `light_modern.json` theme registry + harmonious third-party fallback | `03-workbench-ui` | `oxide-workbench` | `T086` | `[x]` | 73/73 tests passing (`dark_modern_default_and_legacy_alias_resolve`, `dark_modern_exact_chrome_and_third_party_harmony`) |
| `T091` | Implement frameless 35px Dark Title Bar (3-zone true-centered Command Center, 4 layout toggles, native min/max/close, drag strips & 8-way edge resize handles) | `03-workbench-ui` | `oxide-workbench` | `T090` | `[x]` | Verified via `clippy --all-features -- -D warnings` & `cargo test` |
| `T092` | Match `microsoft/vscode` Workbench Grid 1:1 (Explorer 4-icon bar + bottom Outline/Timeline, Secondary Sidebar Oxide Assistant, center-contained 6-tab Bottom Panel + terminal switcher, Welcome tab cards) | `03-workbench-ui` | `oxide-workbench` | `T091` | `[x]` | Verified on `master`: 73/73 tests passing, 0 Clippy warnings, headless `--no-default-features` green |

## Phase 9 — Complete Function-by-Function VS Code UI Parity (`phase-9/vscode-ui-functional-parity`)

| Task ID | Description | Owner | Crate(s) | Deps | Status | Verification Evidence |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `T100` | Author `VSCODE_COMPLETE_UI_FUNCTION_PLAN.md`, `ADR-0019`, and complete `dark_modern.json` / `light_modern.json` semantic color tokens in `themes.rs` & `theme_bridge.rs` | `03-workbench-ui` | `oxide-workbench` | `T092` | `[x]` | Verified on `phase-9/T100-plan-adr0019-and-tokens`: 73/73 tests, 0 Clippy warnings |
| `T101` | Implement floating In-Editor Find & Replace Overlay Widget (`Ctrl+F`, `Ctrl+H`, `Aa`/`ab`/`.*`, `i of N`, Replace/Replace All, match highlights) | `03-workbench-ui` | `oxide-workbench` | `T100` | `[x]` | Verified on `phase-9/T101-editor-find-replace-widget`: unit tests + clippy + headless green |
| `T102` | Implement Unified Quick Access Router (`Ctrl+P` files, `>` commands, `:` Go to Line `Ctrl+G`, `@` Go to Symbol `Ctrl+Shift+O`, `#` workspace symbols) & working Back/Forward history (`Alt+Left/Right`) | `03-workbench-ui` | `oxide-workbench` | `T101` | `[x]` | Verified on `phase-9/T102-unified-quick-access-router`: unit tests + clippy + headless green |
| `T103` | Implement full Explorer View (`ui/explorer_view.rs`): filter-on-type, right-click context menu (`Rename F2`, `Delete`, `Copy Path`, `Reveal`, `Open to Side`), delete confirmation, Git status badges & clickable Outline | `03-workbench-ui` | `oxide-workbench` | `T102` | `[x]` | Verified on `phase-9/T103-explorer-context-menu-and-file-ops`: unit tests + clippy + headless green |
| `T104` | Implement Tab Context Menu, middle-click close, dirty dot, real Side-by-Side Split Editor (`Ctrl+\`), and Side-by-Side / Inline Git Diff Viewer (`ui/diff_view.rs`) | `03-workbench-ui` | `oxide-workbench` | `T103` | `[x]` | Verified on `phase-9/T104-editor-tabs-split-and-diff-viewer`: unit tests + clippy + headless green |
| `T105` | Implement Interactive Status Bar (`#0078D4` Remote pill, clickable `Ln/Col`, `Spaces`, `LF/CRLF`, Language picker) & Notification Center Drawer (`ui/notifications_center.rs`) | `03-workbench-ui` | `oxide-workbench` | `T104` | `[x]` | Verified on `phase-9/T105-interactive-statusbar-and-notifications-center`: unit tests + clippy + headless green |
| `T106` | Implement Settings Editor 2 (`Ctrl+,`: search, `@modified`, User/Workspace tabs, 200px TOC, Open JSON) & Keyboard Shortcuts Editor (`Ctrl+K Ctrl+S`) (`ui/settings_view.rs`) | `03-workbench-ui` | `oxide-workbench` | `T105` | `[x]` | Verified on `phase-9/T106-settings-editor2-and-keybindings-ui`: unit tests + clippy + headless green |
| `T107` | Implement Code Editor UX & Intelligence (`ui/editor_widgets.rs`): active line, Git gutter diff bars, Code Folding, line operations (`Ctrl+/`, `Alt+Up/Down`, duplicate, delete), Inline Autocomplete (`Ctrl+Space`), diagnostic hover | `03-workbench-ui` | `oxide-workbench` | `T106` | `[x]` | Verified on `phase-9/T107-editor-ergonomics-gutter-hover-and-autocomplete`: unit tests + clippy + headless green |
| `T108` | Wire all 8 Title Bar menus, interactive Breadcrumb dropdowns, ANSI-colored Terminal (`Clear`/`Kill`), full test suite, Phase 9 handoff & stripped release build | `03-workbench-ui` | `oxide-workbench`, `oxide-cli` | `T107` | `[x]` | Verified on `master`: 91/91 tests passing, 0 Clippy warnings, `--no-default-features` & stripped release binary verified |

## Phase 10 — Exact `microsoft/vscode` Frontend, Codicon/Seti Fonts, Git Branch Popups, Debounced Search & AuxiliaryBar Agents (`phase-10/exact-vscode-frontend`)

| Task ID | Description | Owner | Crate(s) | Deps | Status | Verification Evidence |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `T110` | Author `VSCODE_EXACT_FRONTEND_PLAN.md`, `ADR-0020`, `THIRD_PARTY_NOTICES.md`; embed MIT `codicon.ttf` & `seti.ttf` + runtime OS `Segoe UI`/`Cascadia Mono` loader (`ui/fonts.rs`) and upgrade `ui/icons.rs` | `03-workbench-ui` | `oxide-workbench` | `T108` | `[x]` | Verified on `phase-10/T110-plan-adr0020-codicon-seti-fonts`: Codicon/Seti SFNT + glyph tests + clippy + headless green |
| `T111` | Overhaul VS Code visual spacing, typography metrics, flat `#313131` inputs with `#0078D4` focus rings, crisp `22px`/`35px`/`48px` part heights (`theme_bridge.rs` & `app.rs`) | `03-workbench-ui` | `oxide-workbench` | `T110` | `[x]` | Verified on `phase-10/T111-vscode-spacing-and-flat-widgets`: clippy + headless green |
| `T112` | Implement real VS Code top-center Quick Pick Popups (`ui/quick_pick_popups.rs`) for Git Branch Checkout/Create (`master` click), Sync, Indentation, Encoding, EOL, Language, Color Theme (live preview) & Remote + `GitScmService` branch methods | `03-workbench-ui`, `06-lsp-dap-terminal-scm` | `oxide-workbench` | `T111` | `[x]` | Verified on `phase-10/T112-git-branch-and-statusbar-quickpicks`: branch checkout/create + Quick Pick tests green |
| `T113` | Replace button-triggered Search with authentic VS Code Debounced Search View (`ui/search_view.rs`): zero Find button, 220ms background worker, `files to include/exclude`, expandable Replace, inline Codicon toggles, collapsible file tree | `03-workbench-ui` | `oxide-workbench` | `T112` | `[x]` | Verified on `phase-10/T113-debounced-vscode-search-view`: glob filter + debounce tests + clippy + headless green |
| `T114` | Remove `"Oxide Chat"` / `"Oxide Assistant"` completely; implement VS Code `AuxiliaryBarPart` (`ui/auxiliary_bar.rs`) hosting extension-contributed views + **Antigravity** and **Claude Code** agent slots | `03-workbench-ui` | `oxide-workbench` | `T113` | `[x]` | Verified on `phase-10/T114-remove-oxide-chat-add-auxiliary-bar-agents`: unit tests + clippy + headless green |
| `T115` | Upgrade Explorer, Source Control (Staged/Changes sections + hover Codicons), Bottom Panel, Run & Debug, Extensions (debounced) & Welcome/Quick Open to 100% real Codicon + Seti icons and VS Code spacing | `03-workbench-ui` | `oxide-workbench` | `T114` | `[x]` | Verified on `phase-10/T115-scm-explorer-panel-codicon-polish`: debounced Marketplace + SCM Staged/Changes + Codicons + Seti green |
| `T116` | Run full verification (`fmt`, `clippy --all-features -- -D warnings`, headless `--no-default-features`, full `cargo test`), Phase 10 handoff, merge `--no-ff` to `master`, push `origin` & build release binary | `00-orchestrator`, `03-workbench-ui` | workspace | `T115` | `[x]` | Verified on `master`: 99/99 workspace tests passing, 0 Clippy warnings, headless `--no-default-features` clean, Phase 10 merged & pushed |

## Phase 11 — `microsoft/vscode` `main` Sync, Frameless Window Chrome & Sidebar Width Lock Fixes (`phase-11/window-chrome-and-sidebar-fixes`)

| Task ID | Description | Owner | Crate(s) | Deps | Status | Verification Evidence |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `T117` | Pull latest `microsoft/vscode` `main` (`19d8695`); fix Title Bar right-zone vertical clipping, OS `viewport().maximized` sync, minimized `0x0` layout guard, drag-to-restore, and frameless resize exclusion over Minimize/Maximize/Close | `03-workbench-ui` | `oxide-workbench` | `T116` | `[x]` | Verified on `phase-11/T117-fix-titlebar-minimize-maximize-resize`: `frameless_resize_never_hijacks_minimize_maximize_or_close_buttons` + clippy + headless green |
| `T118` | Hard-lock Primary/Secondary `SidePanel` and Bottom Panel bounds with isolated clipped `UiBuilder` rects (`width_range` / `height_range`) and rebuild `extensions_view.rs` rows (`68px`/`72px`) to `extensionsList.ts` clipped layout | `03-workbench-ui` | `oxide-workbench` | `T117` | `[x]` | Verified on `phase-11/T118-fix-sidebar-width-and-extensions-cards`: `truncates_long_extension_ids_without_expanding_sidebar` + 101/101 workspace tests green |
| `T119` | Author Phase 11 handoff, update `HANDOFF.md`/`TASKS.md`, merge `--no-ff` into `master`, push `origin`, and verify release build | `00-orchestrator`, `03-workbench-ui` | workspace | `T118` | `[x]` | Verified on `master`: 101/101 tests passing, 0 Clippy warnings, headless build clean, pushed to `origin` |

## Phase 12 — Dedicated `settings.json`, Real Extension Icons & README Tab, Manage/Extension Gear Menus & Universal Popup Auto-Dismiss (`phase-12/vscode-settings-extensions-and-polish`)

| Task ID | Description | Owner | Crate(s) | Deps | Status | Verification Evidence |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `T120` | Replace egui resizable `SidePanel` auto-grow with `.exact_width(...)` + `#0078D4` VS Code hover Sash, fix Title Bar overlap & 22px Status Bar alignment, load `Segoe UI Semibold`, add bottom-left Manage Gear menu & universal popup auto-dismiss | `03-workbench-ui` | `oxide-workbench` | `T119` | `[x]` | Verified on `phase-12/T120-exact-sidebar-sash-titlebar-statusbar-popups`: clippy + headless + 57 workbench tests green |
| `T121` | Build dedicated persistent User (`%APPDATA%/OxideCode/User/settings.json`) & Workspace (`.vscode/settings.json`) store (`ui/settings_store.rs`), `workbench.colorCustomizations` live overrides, full 22+ VS Code settings + dynamic `.rvx` `contributes.configuration` UI & `Ctrl+S` hot-reload | `03-workbench-ui` | `oxide-workbench` | `T120` | `[x]` | Verified on `phase-12/T121-dedicated-settings-json-and-extension-config`: JSONC + colorCustomizations + config sync tests green |
| `T122` | Add optional PNG/JPEG `image` decoder (`desktop-ui` only), fetch/decode local `.rvx` & Open VSX real extension icon textures, and build full `Extension: <Name> ×` Detail/README/Features/Changelog/Audit Editor Tab (`ui/extension_detail.rs`) | `03-workbench-ui`, `04-extension-converter`, `05-extension-host-rpc` | `oxide-ext-converter`, `oxide-ext-host`, `oxide-workbench` | `T121` | `[x]` | Verified on `phase-12/T122-real-extension-icons-and-readme-detail-tab`: PNG icon decode + Markdown sanitizer + 60 workbench tests green |
| `T123` | Implement full VS Code Extension Gear (`⚙`) Context Menu (Enable/Disable User & Workspace, Auto Update, Set Theme/Icon Theme, Activate, live Uninstall, Copy/ID/Link, Extension Settings `@ext:`, README, Audit, `.vscode/extensions.json` Recommendations) | `03-workbench-ui` | `oxide-workbench` | `T122` | `[x]` | Verified on `phase-12/T123-extension-gear-context-menu-and-uninstall`: 104/104 workspace tests + clippy + headless green |
| `T124` | Author Phase 12 handoff, update `HANDOFF.md`/`TASKS.md`, merge `--no-ff` into `master`, push `origin`, and build stripped release binary | `00-orchestrator`, `03-workbench-ui` | workspace | `T123` | `[x]` | Verified on `master`: 104/104 tests passing, 0 Clippy warnings, headless build clean, pushed to `origin` |

---

## Phase 13: Window Drag/Sharpness Polish, Exact Bottom Panel Sash & Native Built-In GitLens Pro (`T125`–`T128`)

| Task ID | Title | Owner Agent | Crate(s) | Dependencies | Status | Acceptance Criteria |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `T125` | Fix titlebar top-drag clipping, drag/unfocus blur & lock Bottom Panel height with VS Code `#0078D4` Sash + Maximize chevron | `03-workbench-ui` | `oxide-workbench` | `T124` | `[x]` | Native `HTCAPTION` drag without premature `SW_RESTORE`; `dithering: false`, pixel-snapped crisp repaints; Bottom Panel height persists cleanly on drag |
| `T126` | Build native `#![forbid(unsafe_code)]` Rust GitLens Pro engine (`contrib/git_pro.rs`): multi-lane DAG graph, commit inspector, blame heatmap, file/line history, stashes, tags, remotes, worktrees, compare refs & contributor insights | `06-lsp-dap-terminal-scm` | `oxide-workbench` | `T125` | `[x]` | Real temp-Git-repo integration tests verify multi-lane merge DAG, blame age heatmap, commit diff pairs, history, stashes, tags, worktrees, compare & insights |
| `T127` | Build full native GitLens Pro UI (`ui/git_pro_view.rs`): SCM curved Bezier `Graph` + `> GitLens`, Full-Screen `Commit Graph` & Inspector tab, Activity Bar `GitLens` Pro 9-view sidebar, Inline Blame & Blame Heatmap Gutter | `03-workbench-ui`, `06-lsp-dap-terminal-scm` | `oxide-workbench` | `T126` | `[x]` | Background worker threads prevent UI blocking; official VS Code Codicons; `gitlens.currentLine.enabled` & `gitlens.heatmap.enabled` persisted in `settings.json` |
| `T128` | Author Phase 13 handoff, update `HANDOFF.md`/`TASKS.md`, merge `--no-ff` into `master`, push `origin`, and build stripped release binary | `00-orchestrator`, `03-workbench-ui` | workspace | `T127` | `[x]` | Verified on `master`: 111/111 tests passing, 0 Clippy warnings, headless build clean, pushed to `origin` |

---

## Phase 14: Exact VS Code `scmHistory.ts` Swimlane Graph Curves, `Git Graph` Rebrand & Extension Host Shim Polish (`T129`)

| Task ID | Title | Owner Agent | Crate(s) | Dependencies | Status | Acceptance Criteria |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `T129` | Port exact VS Code `scmHistory.ts` swimlane algorithm & quarter-circle arc renderer (`Auto`/`All` toggle, zero drooping loops/stubs), replace bar-chart icon with circular `GitGraphIcon`, rebrand all `"GitLens"`/`"Pro"` UI & settings cleanly to `Git Graph` / `Git History` / `Git Blame`, and add `setContext` + `window`/`workspace` JS shim APIs for real `google.google-antigravity` activation | `03-workbench-ui`, `05-extension-host-rpc`, `06-lsp-dap-terminal-scm` | `oxide-workbench`, `oxide-ext-host` | `T128` | `[x]` | Verified on `master`: 111/111 tests passing (including live `google.google-antigravity`), 0 Clippy warnings, headless clean, pushed to `origin` |
| `T130` | Complete VS Code keyboard shortcuts system: 148 built-in shortcuts across 11 categories, upgraded multi-chord `KeybindingResolver` (`-command` removals, `when` clauses, `has_chord_prefix`), persistent User `keybindings.json` JSONC store with hot-reload, live `.rvx` extension `contributes.keybindings` (`win`/`mac`/`linux` + live uninstall sync), focus-aware `editorTextFocus` & zero-leak chord dispatch, Status Bar chord prompt, and interactive Keyboard Shortcuts Editor (`Ctrl+K Ctrl+S`) with `@source:`/`@ext:` filters & live 1/2-chord Key Recorder modal | `01-base-platform`, `03-workbench-ui` | `oxide-platform`, `oxide-workbench` | `T129` | `[x]` | Verified on `master`: 116/116 tests passing (incl. E2E `.vsix`->`.rvx` extension keybindings), 0 Clippy warnings, headless clean, pushed to `origin` |
| `T131` | Embed official `rCode.png` / `rCode.svg` logo across OS window/taskbar icon, Title Bar, Welcome Tab & Welcome screen, and add pure-Rust Windows 11 Snap Layouts hover flyout on Maximize/Restore button (6 canonical layouts with live work-area snapping) | `03-workbench-ui` | `oxide-workbench` | `T130` | `[x]` | Merged & verified: `rCode` logo active everywhere + `snap_zone_geometries` test passing |
| `T132` | Serialize `viewsContainers`, `views`, `menus`, and `submenus` into `.rvx` `CompiledContributes` with legacy `package.json` fallback, auto-add installed UI extensions to the Activity Bar & Primary Side Bar (`ui/extension_sidebar.rs`), and add authentic VS Code Activity Bar right-click customization menu (view visibility, Accounts, Position Side/Top/Hidden, Size 48/38px, Move Sidebar Left/Right) | `03-workbench-ui`, `04-extension-converter` | `oxide-ext-converter`, `oxide-workbench` | `T131` | `[x]` | Merged & verified: `.vsix` -> `.rvx` container/menu discovery E2E test passing |
| `T133` | Replace basic header menus with complete dark 8-menu VS Code Header Menu Bar (`File`, `Edit`, `Selection`, `View`, `Go`, `Run`, `Terminal`, `Help`, hover-switching & nested submenus) and add authentic VS Code Text Editor right-click context menu (`ui/menus.rs`, with Peek, Open Changes, Copy As, Change All Occurrences & dynamic extension `editor/context` submenus) | `03-workbench-ui` | `oxide-workbench` | `T132` | `[x]` | Merged & verified: all 8 header menus + EditorContext menu + word extraction test passing |
| `T134` | Upgrade `WorkspaceSearchService` to multi-core parallel SIMD Ripgrep (`WalkBuilder::build_parallel`) + SIMD `memchr`/`memmem` Find & Replace fast-path + content-fingerprint sync + VS Code 1:1 `buildReplaceStringWithCasePreserved` (`Preserve Case`) in both Workspace Search and In-Editor Find/Replace | `03-workbench-ui`, `06-lsp-dap-terminal-scm` | `oxide-workbench` | `T133` | `[x]` | Merged & verified: parallel search, SIMD Find & `Preserve Case` tests passing |
| `T135` | Build native Markdown (`.md`) & MDX (`.mdx`) live preview/reader & side-by-side split editor (`ui/markdown_preview.rs`) with YAML frontmatter, MDX imports/JSX component cards, GFM tables, interactive task checkboxes, GitHub alerts, code copy, TOC, tab bar preview buttons, and `Ctrl+Shift+V` / `Ctrl+K V` shortcuts (150 built-ins total) | `03-workbench-ui` | `oxide-workbench` | `T134` | `[x]` | Verified on `master`: 123/123 tests passing, 0 Clippy warnings, headless clean, pushed to `origin` |

---

## Phase 17: Live Embedded Extension WebViews (WebView2), Real SVG Logos, VS Code View Drag-and-Drop Placement & Terminal Tabs UX (`T136`–`T138`)

| Task ID | Title | Owner Agent | Crate(s) | Dependencies | Status | Acceptance Criteria |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `T136` | Embed native OS WebView2 (`wry 0.56`) child windows (`ui/native_webview.rs`) for real extension WebviewViews (with `registerWebviewViewProvider`, `ExtHostWebviews` RPC bridge, custom-protocol origin, `acquireVsCodeApi()`, `--vscode-*` CSS theme vars & popup occlusion auto-hide), add pure-Rust `resvg` real SVG/PNG extension Activity Bar logos (`ui/extension_sidebar.rs`), and fix live `google.google-antigravity` JS runtime errors (`setDecorations`, `FileChangeType`, implicit `onView:<id>` activation) | `03-workbench-ui`, `05-extension-host-rpc`, `07-webview-notebook` | `oxide-ext-host`, `oxide-workbench` | `T135` | `[x]` | Verified: live `google.google-antigravity` resolves `antigravity.panel` (13,480 bytes real HTML, 0 JS errors) + `webview_view_provider` E2E test passes |
| `T137` | Implement persistent VS Code `ViewDescriptorService` layout (`views.json`, `ui/view_layout.rs`), in-bar drag-to-reorder (Activity Bar & Secondary Side Bar), cross-workspace `CompositeDragAndDrop` drop zones (`Primary Side Bar` <-> `Secondary Side Bar` <-> `Bottom Panel` even when collapsed), right-click Move/Reset menus, and location-aware `switch_activity` | `03-workbench-ui` | `oxide-workbench` | `T136` | `[x]` | Verified: `view_layout_supports_reordering_cross_region_placement_persistence_and_reset` passes + 0 Clippy warnings |
| `T138` | Upgrade Terminal Tabs List UX (`contrib/terminal.rs`, `ui/app.rs`): live `TerminalProcessInfo` (OS PID, resolved executable, command line, cwd, shell integration), draggable vertical `#0078D4` Sash separator, drag-to-reorder terminal rows, hover-revealed inline Split & Kill/Delete buttons, VS Code Process Details Hover Card (`Show Details`/`Show Environment Contributions`), and concurrent ExtHost bootstrap isolation | `03-workbench-ui`, `05-extension-host-rpc`, `06-lsp-dap-terminal-scm` | `oxide-ext-host`, `oxide-workbench` | `T137` | `[x]` | Verified on `master`: 127/127 tests passing, 0 Clippy warnings, headless clean, pushed to `origin` |

---

## Phase 18: Antigravity Live `jetski-frame` Fix, VS Code Consolas Terminal & Side-by-Side Split Groups, and Source Control Parity (`T139`–`T141`)

| Task ID | Title | Owner Agent | Crate(s) | Dependencies | Status | Acceptance Criteria |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `T139` | Implement missing `vscode.env.asExternalUri` & real browser-launching `openExternal` (`js_shim.rs`), add WebView2 `page_ready` message queue + `Cache-Control: no-store` (`native_webview.rs`), and add `normalize_fs_path` stripping Windows `\\?\` verbatim canonicalize prefixes (`workbench.rs`, `main.rs`) | `03-workbench-ui`, `05-extension-host-rpc`, `07-webview-notebook` | `oxide-ext-host`, `oxide-workbench`, `oxide-cli` | `T138` | `[x]` | Verified live: `google.google-antigravity` transitions past `"Setting up Antigravity server..."` into `jetski-frame` (`html_version=2`, 26,694 bytes, ~1s) |
| `T140` | Switch Windows monospace font priority to static Regular `Consolas` (`ui/fonts.rs`), emit per-cell VT100 ANSI color spans (`contrib/terminal.rs`), build `TerminalGroupManager` (`ui/terminal_groups.rs`) for true side-by-side Split Terminal Groups with draggable vertical sashes & `┌`/`├`/`└` tree connectors, and wire direct interactive xterm-style keyboard typing + dynamic PTY resizing (`ui/app.rs`) | `03-workbench-ui`, `06-lsp-dap-terminal-scm` | `oxide-workbench` | `T139` | `[x]` | Verified: 5/5 terminal unit tests pass (`split_pane_joins_same_group_and_tree_connectors_match_vscode`, `pty_key_encoder_emits_standard_vt100_sequences`) + 0 Clippy warnings |
| `T141` | Rebuild Source Control panel (`contrib/git.rs`, `ui/icons.rs`, `ui/git_pro_view.rs`, `ui/app.rs`) to exact VS Code layout & feel: full-bleed `Source Control` + `v Changes` headers, branch-aware `Ctrl+Enter` smart commit input, `#0078D4` Split Primary Commit button (`[ ✓ Commit | v ]`), hover section/file actions, right-click SCM file menu, and draggable horizontal `#0078D4` Sash resizing `Changes` vs bottom `v Graph` | `03-workbench-ui`, `06-lsp-dap-terminal-scm` | `oxide-workbench` | `T140` | `[x]` | Verified on `master`: 129/129 tests passing, 0 Clippy warnings, headless clean, pushed to `origin` |

---

## Phase 19: Loopback `127.0.0.1` WebView2 Origin Fix, Safe Toast Insets & Zero-Lag Cached UI + Smooth Header Menus (`T142`–`T144`)

| Task ID | Title | Owner Agent | Crate(s) | Dependencies | Status | Acceptance Criteria |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `T142` | Add loopback-only `127.0.0.1:0` WebView2 host & `WebviewResourcePolicy`-sandboxed asset server (`ui/native_webview.rs`) + matching `cspSource` (`js_shim.rs`) satisfying `agy.exe`'s `frame-ancestors http://127.0.0.1:*` & `isAllowedExtensionOrigin()`, plus `(html_version, theme.id)` HTML cache | `03-workbench-ui`, `05-extension-host-rpc`, `07-webview-notebook` | `oxide-ext-host`, `oxide-workbench` | `T141` | `[x]` | Verified: `loopback_server_serves_webview_html_and_enforces_resource_policy` passes + live Antigravity `jetski-frame` loads cleanly |
| `T143` | Offset floating notification toasts clear of open right-side sidebars & native WebView2 child HWNDs (`compute_toast_safe_insets` in `ui/notifications_center.rs` & `ui/app.rs`) with text wrapping and shadow | `03-workbench-ui` | `oxide-workbench` | `T142` | `[x]` | Verified: `toast_insets_clear_right_sidebar_and_bottom_webview` passes + 0 Clippy warnings |
| `T144` | Eliminate per-frame disk I/O (~30 `package.json` reads/frame), TextMate `ThemeScopeMatcher` recompilation, and repeated manifest/HTML clones via O(1) revision caches (`supervisor.rs`, `settings_store.rs`, `webview.rs`, `auxiliary_bar.rs`, `app.rs`) and upgrade `HeaderMenuBarState` (`ui/menus.rs`) with instant pointer hover switching & pinned `submenu_y` anchoring across `File..Help` | `03-workbench-ui`, `05-extension-host-rpc` | `oxide-ext-host`, `oxide-workbench` | `T143` | `[x]` | Verified on `master`: 131/131 tests passing, 0 Clippy warnings, headless clean, pushed to `origin` |

---

## Phase 20 — Native `wgpu` DirectX 12 Flip-Model SwapChain & Two-Stage Maximized Drag-to-Restore (`T145`–`T147`)

| ID | Task | Owner Role | Crates | Depends On | Status | Verification Evidence |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `T145` | Switch `eframe` desktop renderer from legacy WGL OpenGL (`glow`, no-op `Surface::resize`) to native `wgpu` with `dx12` DXGI Flip-Model SwapChain (`AutoVsync`, `desired_maximum_frame_latency = 1`, `RecreateSurface` on `Outdated`/`Lost`, `LowPower` GPU preference) eliminating DWM `1.0083x` bilinear blur | `03-workbench-ui` | `Cargo.toml`, `oxide-workbench` | `T144` | `[x]` | Verified: zero-warning `cargo clippy --all-targets --all-features` + DX12 backend compiled cleanly |
| `T146` | Replace direct maximized `ViewportCommand::StartDrag` with race-free two-stage `RestoreDragPhase` state machine (`WaitingForUnmaximize` -> `WaitingForSettledBounds` -> floating `StartDrag`), genuine `last_restored_size` tracking, and `detect_frameless_frame_desync()` non-client overhang guard | `03-workbench-ui` | `oxide-workbench` | `T145` | `[x]` | Verified via `restored_window_size_and_drag_anchor_keep_floating_bounds_under_cursor` & `frameless_frame_desync_guard_catches_unmaximized_nonclient_overhang_only` |
| `T147` | Complete full workspace verification gate (`fmt`, `clippy -D warnings`, headless `--no-default-features`, 133/133 tests), update `HANDOFF.md` / `TASKS.md` / `0020` snapshot, merge `--no-ff` to `master`, push to `origin`, and build stripped LTO release binary | `00-orchestrator`, `08-qa-compat-benchmark` | Workspace | `T146` | `[x]` | Verified on `master`: 133/133 tests passing, 0 Clippy warnings, headless clean, pushed to `origin` |

---

## Phase 21 — Full Federated VS Code Marketplace + Open VSX Catalog & Extension Search Space-Erasure Fix (`T148`–`T150`)

| ID | Task | Owner Role | Crates | Depends On | Status | Verification Evidence |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `T148` | Implement `VsMarketplaceRegistry`, concurrent deduplicating `FederatedRegistry` (VS Marketplace + Open VSX), `RegistrySource` (`all`/`vscode`/`openvsx`/custom URL), exact `targetPlatform` version matching, transparent `flate2` gzip-magic `.vsix` decompression, and CLI `--source` / `OXIDE_REGISTRY_SOURCE` | `04-extension-converter` | `Cargo.toml`, `oxide-ext-converter`, `oxide-cli` | `T147` | `[x]` | Verified: 9/9 converter tests passing + live CLI searches returning `anthropic.claude-code`, `ms-python.vscode-pylance`, `GitHub.copilot`, and `Open VSX` results |
| `T149` | Fix Extensions search box erasing typed spaces on every 300ms debounce tick (`take_due_debounced_query` without mutating `search_query`), load popular extensions on empty startup input, wire Extensions Filter dropdown (`All`/`VS Code Marketplace`/`Open VSX` + `@popular`/`@installed`/`@enabled`/`@disabled`/`@category`), persist `extensions.gallery.source` in `settings.json` & Settings Editor 2, and show true Registry name in Extension Detail tab | `03-workbench-ui` | `oxide-workbench` | `T148` | `[x]` | Verified via `typing_spaces_and_debounced_search_never_erases_spaces_in_query` & `local_installed_filters_handle_enabled_disabled_and_keywords` (138/138 tests passing, 0 Clippy warnings) |
| `T150` | Update `ADR-0009` addendum, `HANDOFF.md`, `TASKS.md`, and `0021` snapshot; merge all Phase 21 task & integration branches `--no-ff` into `master`; push to `origin`; build stripped LTO release binary `target\release\oxide.exe` | `00-orchestrator`, `08-qa-compat-benchmark` | Workspace | `T149` | `[x]` | Verified on `master`: 138/138 tests passing, 0 Clippy warnings, headless clean, live Marketplace verified, pushed to `origin` |
