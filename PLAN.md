# OxideCode Master Engineering Plan (`PLAN.md`)

> **Mission**: Rebuild open-source Visual Studio Code (`microsoft/vscode` / Code-OSS) cleanly from first principles in **Rust**, AND ship a built-in **Universal VS Code Extension Handler & 6-Tier Converter** (`oxide-ext-converter` + `oxide-ext-host`) so any user can pull any VS Code extension directly via API/CLI/UI and run it seamlessly inside our Rust IDE within seconds to minutes—with zero manual porting.

---

## 1. Executive Summary & Architectural Thesis

Open-source Visual Studio Code (`microsoft/vscode`) succeeded because of four foundational architectural properties:
1. **Strict Layered Modularity** (`base` -> `platform` -> `editor` -> `workbench` -> `code`/`server`).
2. **Process Isolation** (Renderer UI isolated from Extension Host, PTY Host, File Watcher, and Utility Processes over typed IPC).
3. **High-Performance Core Data Structures** (`PieceTreeTextBuffer` + incremental highlighting + service DI).
4. **An Enormous Extension Ecosystem** governed by declarative `package.json` contribution points, `.vsix` packaging, and the `vscode.d.ts` / `MainThread*` <-> `ExtHost*` RPC boundary.

Its primary structural limitation is the **Electron + Chromium + Node.js renderer tax**: high baseline RAM (400 MB–1.5 GB+), cold startup overhead, GC pauses under large workspaces, and DOM layout ceilings.

**OxideCode** keeps VS Code's winning architecture and 100% ecosystem compatibility while replacing the entire core runtime with **native Rust**:
- **GPU-Accelerated Native Workbench & Editor** (`GPUI` + `Taffy` + Rust `PieceTreeTextBuffer` + Tree-sitter / Oniguruma dual highlighter): < 250 ms cold start, < 8.33 ms (120 FPS) frame times, 5x–10x lower memory footprint.
- **Universal Extension Handler & 6-Tier Converter (`.vsix` -> `.rvx`)**: A direct-API pipeline (`pull` -> `verify` -> `unpack` -> `analyze/classify` -> `convert/compile` -> `audit` -> `hot-activate`) that natively compiles declarative extensions into zero-JS Rust assets in milliseconds, executes pure-JS/Web/Node extensions in an isolated Rust-embedded V8 (`deno_core` + Node compat) host, swaps well-known native addons (`ripgrep`, `node-pty`, `oniguruma`, `keytar`) for zero-overhead Rust equivalents, isolates arbitrary third-party `.node` addons in an optional N-API sidecar worker speaking the exact `oxide-rpc` wire protocol, and hosts WebViews in OS-native `wry` views.

---

## 2. Structural Mapping: `microsoft/vscode` -> OxideCode Rust Workspace

| `microsoft/vscode` Layer | Role in Code-OSS | OxideCode Rust Crate(s) | Key Rust Crates / Primitives |
| :--- | :--- | :--- | :--- |
| `src/vs/base/` | URI, Disposable, Events, Cancellation, Buffers, Collections | `crates/oxide-base` | Pure Rust, `serde`, `tokio::sync`, `bytes` |
| `src/vs/platform/` | DI (`InstantiationService`), Commands, Config, Context Keys, Keybindings, Files, Trust, Storage, Secrets | `crates/oxide-platform` | TypeMap DI, `serde_json`, `sqlx`/`rusqlite`, `keyring` |
| `src/vs/editor/` | Monaco Core (`PieceTreeTextBuffer`, `TextModel`, Cursors, Decorations, Diff, Folding, Tokenization) | `crates/oxide-editor` | Custom `PieceTree`, `tree-sitter`, `onig`/`syntect`, `similar` |
| `src/vs/workbench/api/common/extHost.protocol.ts` & `rpcProtocol.ts` | Bidirectional `$`-prefixed RPC shapes (`MainContext` / `ExtHostContext`) & binary framing | `crates/oxide-rpc` | Typed binary/JSON framing, `tokio` channels, UDS / Named Pipes |
| **NEW — Extension Converter & Pull Handler** | Direct API pull from Open VSX / custom registries / `.vsix`, static analysis, 6-tier `.rvx` compilation & audit | `crates/oxide-ext-converter` | `reqwest`, `zip`, `sha2`, `roxmltree`, `oxc`/static AST analyzer |
| `src/vs/workbench/api/node/` & `services/extensions/` | Isolated Extension Host, activation events, `vscode.*` API surface | `crates/oxide-ext-host` | Native Tier 0 loader + `deno_core` (V8) + Tier 4 N-API Sidecar |
| `src/vs/workbench/` | Layout Shell (Activity Bar, Sidebars, Editor Groups, Panel, Status Bar), QuickPick, TreeView, Contribs | `crates/oxide-workbench` | `gpui` (GPU UI) + `taffy` + `wry` (WebView) + `portable-pty` + `grep-searcher` + `gix` |
| `src/vs/code/` & `src/vs/server/` | Desktop app entrypoint, CLI (`code --install-extension`), Remote Dev Server | `crates/oxide-cli` (+ future `oxide-app`, `oxide-server`) | `clap`, `axum` (local Extension Handler HTTP API) |

---

## 3. The Universal Extension Handler & 6-Tier Converter Strategy

Users expect: *"Give the API an extension ID (e.g., `esbenp.prettier-vscode` or `rust-lang.rust-analyzer`) and within minutes it is working inside OxideCode."*

Because VS Code extensions are NOT homogeneous (some are pure JSON themes; some spawn native language servers; some are Webpack bundles calling Node's `child_process`; some ship C++ `.node` binaries; some render React apps in WebViews), a single execution model either breaks half the marketplace or drags in all of Electron.

OxideCode solves this via an **Automated 6-Tier Conversion Pipeline** (detailed in [EXTENSION_CONVERTER_SPEC.md](file:///d:/Other%20Proj/rust-vscode/docs/architecture/EXTENSION_CONVERTER_SPEC.md) and [ADR-0006](file:///d:/Other%20Proj/rust-vscode/docs/adr/0006-universal-vsix-extension-converter-and-6-tier-pipeline.md)):

| Tier | Extension Archetype | Conversion Output (`.rvx` Bundle) | Runtime Engine | Target Ready Time |
| :--- | :--- | :--- | :--- | :--- |
| **Tier 0** | Declarative only (Themes, Icon Themes, Grammars, Snippets, Keymaps, Language Configs, JSON Schemas, Localizations) | Precompiled native Rust asset tables (`theme.rvx.json`, compiled grammar metadata, indexed snippets) — **Zero JS** | Native `oxide-workbench` / `oxide-editor` | **< 2 s** (convert < 100 ms) |
| **Tier 1** | Thin Tooling / LSP / DAP Wrappers (spawns external server binary + config) | Extracted declarative server spec + JS fallback bundle | Native Rust LSP/DAP supervisor (or auto-fallback to Tier 2/3) | **< 5 s** |
| **Tier 2** | Web / Pure JS Extensions (`browser` entry or CJS/ESM with no Node built-ins) | Normalized ESM/CJS bundle + injected `oxide:vscode` API shim + manifest index | Embedded Rust V8 (`deno_core`) / QuickJS isolate | **< 10 s** |
| **Tier 3** | Full Node.js JS/TS Extensions (`fs`, `path`, `child_process`, `net`, `http`, `crypto`, `worker_threads`) | Rewritten bundle + Node-compat capability manifest + known-native swaps | Isolated `oxide-ext-host` (`deno_core` + `deno_node` Rust ops) | **< 30 s** |
| **Tier 4** | Native Addon Extensions (contains `.node` C++/Rust N-API binaries) | Known-native addons mapped to Rust crates (`ripgrep`, `pty`, `onig`, `keytar`); unknown `.node` routed to Sidecar spec | Native Rust shim OR Isolated Tier 4 N-API Sidecar over `oxide-rpc` | **< 60–120 s** |
| **Tier 5** | WebView / Custom Editor / Notebook Renderer Extensions | Extracted WebView asset manifest + CSP/resource-root policy + JS host bundle | `oxide-ext-host` + OS-native `wry` WebView (`acquireVsCodeApi()` bridge) | **< 60 s** |

---

## 4. Phased Implementation Roadmap (Phases 0–6)

### Phase 0 — Architecture, Governance, Foundation Workspace & Converter Core *(Current Phase — Bootstrapped in this Repo)*
- **Objective**: Establish complete repository governance (`RULES.md`, `.rules/`, `AGENTS.md`, `agents.d/`, `HANDOFF.md`, `TASKS.md`, ADRs 0001–0012, full architecture & API docs) AND build the compiling Rust multi-crate foundation (`oxide-base`, `oxide-platform`, `oxide-editor`, `oxide-rpc`, `oxide-ext-converter`, `oxide-ext-host`, `oxide-workbench`, `oxide-cli`).
- **Exit Gate**: Full Cargo workspace compiles cleanly (`cargo check`, `cargo clippy`, `cargo test`), `oxide-editor` PieceTree passes UTF-16 & undo/redo parity tests, and `oxide ext convert` converts real `.vsix` archives into `.rvx` bundles with deterministic 6-tier classification and compatibility reports.

### Phase 1 — Core Editor Parity & Tier 0/1 Native Extensions (Weeks 1–6)
- **Objective**: Productionize `oxide-editor` (full red-black `PieceTreeTextBuffer`, multi-cursor, incremental Tree-sitter + Oniguruma TextMate dual highlighter, folding, Myers diff, decorations) and live-load **100% of Tier 0 extensions** (Color Themes, Icon Themes, TextMate Grammars, Snippets, Keymaps, Language Configs) directly from Open VSX via `oxide ext pull`.
- **Exit Gate**: Open a 100 MB file in < 150 ms; pull & apply `dracula-theme.theme-dracula`, `PKief.material-icon-theme`, and 20 top grammar/snippet/keymap packs in < 3 seconds each.

### Phase 2 — GPU Workbench UI Shell & Essential Developer Workflow (Weeks 7–14)
- **Objective**: Wire `GPUI` + `Taffy` desktop windowing into `oxide-workbench`: Activity Bar, Primary/Secondary Sidebars, Split Editor Groups, Tabs, Breadcrumbs, Command Palette (`QuickPick`), Status Bar, Notifications, Settings UI, File Explorer (`notify` file watcher utility), Ripgrep Workspace Search (`grep-searcher`), Integrated Terminal (`ptyHost` with `portable-pty` + `alacritty_terminal`), and Native Git SCM (`gix`).
- **Exit Gate**: OxideCode becomes self-hosting (developers can edit, search, git-commit, and run `cargo test` inside OxideCode itself at 120 FPS).

### Phase 3 — Extension Host v1 (`deno_core`/V8) & P0 `vscode.*` APIs (Weeks 15–22)
- **Objective**: Embed `deno_core` (V8 + `deno_node` compat layer) in isolated `oxide-ext-host` process connected via `oxide-rpc` binary framing. Implement P0 `vscode.*` namespaces (`commands`, `window`, `workspace`, `languages`, `env`, `extensions`, `l10n`) and full LSP 3.17 bridge (`vscode-languageclient` compatibility).
- **Exit Gate**: Pull via API and run Tier 2 & Tier 3 real-world extensions seamlessly: `rust-lang.rust-analyzer`, `esbenp.prettier-vscode`, `dbaeumer.vscode-eslint`, `usernamehw.errorlens`, `vscodevim.vim`, `golang.go`.

### Phase 4 — Tier 4 Native Addons, Debugging (DAP), SCM & Tasks (Weeks 23–30)
- **Objective**: Ship the **Known-Native Rust Replacement Table** (`vscode-ripgrep`, `node-pty`, `vscode-oniguruma`, `keytar`, `tree-sitter`) AND the isolated **Tier 4 N-API Sidecar Extension Host** for arbitrary `.node` binaries. Implement P1 `vscode.*` namespaces (`debug`, `tasks`, `scm`, `authentication`, `comments`, `tests`) + full DAP debugging UI.
- **Exit Gate**: Pull and run complex Node/native extensions (`eamodio.gitlens`, `vadimcn.vscode-lldb`, `ms-python.debugpy` / Open VSX equivalents, `humao.rest-client`) within 2 minutes of API pull.

### Phase 5 — Tier 5 WebViews, Custom Editors, Notebooks & AI/MCP APIs (Weeks 31–38)
- **Objective**: Ship OS-native isolated WebViews (`wry`) with `acquireVsCodeApi()`, CSP enforcement, `localResourceRoots`, live `--vscode-*` CSS theme syncing, Custom Editors, Interactive Notebooks (`.ipynb`), and modern VS Code 2025–2026 P2 APIs (`vscode.lm`, `vscode.chat`, `mcpServerDefinitionProviders`).
- **Exit Gate**: Pull and run WebView/Notebook extensions (`hediet.vscode-drawio`, Markdown Preview, Jupyter notebooks, GitGraph, MCP tool extensions).

### Phase 6 — Remote Development, Polish, Golden Top-100 Certification & v1.0 (Weeks 39–46)
- **Objective**: Ship `oxide-server` (Remote SSH / WSL / DevContainer headless Extension Host + File Watcher + PTY Host over multiplexed `oxide-rpc`), Accessibility (AccessKit audit), crash telemetry/diagnostics, packaging (MSI/MSIX, DMG, AppImage/deb/rpm), and pass **>= 95% pass rate on the Golden Top-100 Open VSX Extension Compatibility Suite**.
- **Exit Gate**: Public v1.0 release with published compatibility matrix and benchmark report vs Code-OSS.

---

## 5. Key Risks & Concrete Mitigations

| Risk | Severity | Mitigation |
| :--- | :--- | :--- |
| **Extension uses undocumented Node.js internals or obscure C++ `.node` binary** | High | Tier 4 Isolated N-API Sidecar Worker speaks identical `oxide-rpc` wire protocol; Known-Native Replacement Table intercepts the top 10 native modules in pure Rust. |
| **Microsoft VS Marketplace Terms of Service blocks third-party IDEs** | Critical | Default registry is **Open VSX** ([ADR-0009](file:///d:/Other%20Proj/rust-vscode/docs/adr/0009-extension-registry-open-vsx-and-marketplace-tos.md)); pluggable `ExtensionRegistry` trait supports local `.vsix` sideloading and private enterprise galleries with zero ToS violations. |
| **GPUI pre-1.0 API churn** | Medium | Strict abstraction in `oxide-workbench`: all workbench state machines (`LayoutState`, `EditorGroupModel`, `QuickPickModel`, `TreeModel`) live in framework-agnostic Rust modules; GPUI is confined to the thin `ui/` view layer ([ADR-0002](file:///d:/Other%20Proj/rust-vscode/docs/adr/0002-gpu-ui-rendering-stack-gpui.md)). |
| **UTF-8 vs UTF-16 off-by-one bugs corrupting LSP/extension edits** | High | Dedicated `Utf16LineIndex` in `oxide-editor` verified via `proptest` fuzzing across emoji, surrogate pairs, CJK, and CRLF boundaries (`Rule 03`). |
| **Malicious `.vsix` archive or extension hijacking host system** | Critical | Zip-slip/zip-bomb hardening, SHA-256 verification, Capability Auditor, Workspace Trust gating, WebView CSP, and isolated OS process boundaries ([ADR-0012](file:///d:/Other%20Proj/rust-vscode/docs/adr/0012-security-sandboxing-capability-audit-and-supply-chain.md)). |
| **Large binary size from embedding V8 (`deno_core`)** | Low-Med | Feature-gated runtime (`--features v8-host`); `oxide-ext-host` ships as a separate worker binary launched on-demand only when a Tier 2/3 extension activates (Tier 0 users incur zero V8 RAM). |

---

## 6. Success Metrics (North Star SLAs)

| Metric | Code-OSS (Electron) Baseline | OxideCode Target |
| :--- | :--- | :--- |
| Cold startup (empty window) | 800–1,800 ms | **< 250 ms** |
| Idle memory (1 workspace + 5 Tier 0/2 exts) | 450–900 MB | **< 120 MB** |
| Typing latency (p99, 10k-line file) | 12–30 ms | **< 8.33 ms (120 FPS)** |
| Open 100 MB log/source file | 1,200–4,000 ms | **< 150 ms** |
| Tier 0 Extension Pull -> Usable | 5–10 s | **< 2 s** (conversion < 100 ms) |
| Tier 2/3/4 Extension Pull -> Usable | 10–30 s | **< 30–120 s** (cached reload < 150 ms) |
| Golden Top-100 Extension Compatibility | 100% (reference) | **>= 95% automated pass rate by v1.0** |

---

## Phase 7 — Visual Studio Code UI Parity & Live Extensions Marketplace (`T080`–`T086`)

- **Specification**: [VSCODE_UI_PARITY_PLAN.md](file:///d:/Other%20Proj/rust-vscode/docs/architecture/VSCODE_UI_PARITY_PLAN.md) | **ADR**: [ADR-0018](file:///d:/Other%20Proj/rust-vscode/docs/adr/0018-phase7-vscode-visual-ui-parity-and-marketplace-ux.md)
- Delivers 1:1 VS Code Modern Dark/Light shell geometry (34px Title/Menu & Command Center bar, 48px Vector Codicon Activity Bar with left active accent bar & badges, 35px Tabs with top active accent border, 22px Breadcrumbs, clickable Breakpoint Gutter, painted Code Minimap, Welcome Walkthrough, interactive Settings UI `Ctrl+,`, 22px Status Bar, and live Open VSX Marketplace Search + 1-Click Install `.rvx`).
