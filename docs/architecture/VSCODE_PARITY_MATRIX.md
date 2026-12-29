# Open-Source VS Code (`microsoft/vscode`) Parity Matrix

> Comprehensive architectural mapping from **`microsoft/vscode`** subsystems, `vscode.d.ts` API namespaces, and `package.json` contribution points to **OxideCode** Rust crates, target phases, and verification strategy.

---

## 1. Core Subsystem Parity (`src/vs/` -> `crates/`)

| Code-OSS Source Path | Subsystem | OxideCode Target | Phase | Parity Status |
| :--- | :--- | :--- | :--- | :--- |
| `src/vs/base/common/uri.ts` | URI parsing, normalization, `$mid: 1` serialization | `oxide-base::uri` | Phase 0 | **Implemented (Core)** |
| `src/vs/base/common/lifecycle.ts` | `IDisposable`, `DisposableStore` | `oxide-base::disposable` | Phase 0 | **Implemented (Core)** |
| `src/vs/base/common/event.ts` | `Emitter<T>`, `Event<T>` | `oxide-base::event` | Phase 0 | **Implemented (Core)** |
| `src/vs/base/common/cancellation.ts` | `CancellationTokenSource`, `CancellationToken` | `oxide-base::cancellation` | Phase 0 | **Implemented (Core)** |
| `src/vs/base/common/buffer.ts` | `VSBuffer` byte buffer | `oxide-base::buffer` | Phase 0 | **Implemented (Core)** |
| `src/vs/platform/instantiation/` | `InstantiationService` DI container | `oxide-platform::di` | Phase 0 | **Implemented (Core)** |
| `src/vs/platform/commands/` | `CommandRegistry` | `oxide-platform::commands` | Phase 0 | **Implemented (Core)** |
| `src/vs/platform/configuration/` | Cascading Config (Default/User/Workspace/Language) | `oxide-platform::config` | Phase 0 | **Implemented (Core)** |
| `src/vs/platform/contextkey/` | `ContextKeyService` & `when`-clause AST/evaluator | `oxide-platform::context_key` | Phase 0 | **Implemented (Core)** |
| `src/vs/platform/keybinding/` | Chords, platform overrides, `when`-gated dispatch | `oxide-platform::keybindings` | Phase 0 | **Implemented (Core)** |
| `src/vs/platform/workspace/common/workspaceTrust.ts` | Workspace Trust gating | `oxide-platform::trust` | Phase 0 | **Implemented (Core)** |
| `src/vs/platform/files/` | Virtual `FileSystemProvider` dispatch, atomic writes, BOM detection | `oxide-platform::files` | Phase 1 | **Implemented (Phase 1)** |
| `src/vs/platform/storage/` | Persistent ACID KV `StorageService` (`redb` Global + Workspace) | `oxide-platform::storage` | Phase 2 | **Implemented (Phase 2)** |
| `src/vs/platform/secrets/` & `authentication/` | AEAD ChaCha20-Poly1305 `SecretStorageService` (`ring` + `redb`) & `AuthenticationService` | `oxide-platform::{secrets,auth}` | Phase 4 | **Implemented (Phase 4)** |
| `src/vs/editor/common/model/pieceTreeTextBuffer/` | Balanced Red-Black `PieceTreeTextBuffer` + `O(log N)` UTF-16 index + streaming builder | `oxide-editor::piece_tree` | Phase 0–1 | **Implemented (Phase 1)** |
| `src/vs/editor/common/model/textModel.ts` | `TextModel`, atomic edits, undo/redo, version IDs | `oxide-editor::model` | Phase 0–1 | **Implemented (Phase 1)** |
| `src/vs/editor/common/core/` & `cursor/` | `Position`, `Range`, `Selection`, `MultiCursorState`, `LanguageConfiguration` | `oxide-editor::{position,cursor,lang_config}` | Phase 0–1 | **Implemented (Phase 1)** |
| `src/vs/editor/common/diff/` & `viewModel/` | `DecorationStore`, `FoldingModel`, soft-wrap `ViewModel`, Myers O(ND) diff | `oxide-editor::{decorations,folding,view_model,diff}` | Phase 1 | **Implemented (Phase 1)** |
| `src/vs/editor/common/languages/` | Dual Tree-sitter scope map + TextMate `.tmLanguage.json` tokenizer & `ThemeScopeMatcher` | `oxide-editor::highlight` | Phase 1 | **Implemented (Phase 1)** |
| `src/vs/workbench/api/common/extHost.protocol.ts` | `MainContext` & `ExtHostContext` RPC proxy shapes + live `MainThread*` P0 bindings | `oxide-rpc::protocol`, `oxide-workbench::rpc_handlers` | Phase 0–3 | **Implemented (Phase 3)** |
| `src/vs/workbench/services/extensions/common/rpcProtocol.ts` | Framed 13-byte binary `RpcPeer`, OS Named Pipe / UDS transports, request/cancel/reply mux | `oxide-rpc::{framing,transport}` | Phase 0–3 | **Implemented (Phase 3)** |
| `src/vs/workbench/api/node/extHostExtensionService.ts` | Isolated JS Host (`ProcessJsHostBackend`), Tier 4 N-API Sidecar (`SidecarNapiHostBackend`), Known-Native Replacements (`keytar`, `@vscode/ripgrep`, `node-pty`, `vscode-oniguruma`, `@parcel/watcher`) & CJS/ESM `vscode` shim | `oxide-ext-host::{process_host,sidecar_host,js_shim}` | Phase 3–4 | **Implemented (Phase 4)** |
| `src/vs/workbench/contrib/languages/` & LSP client | Native Tier 1 LSP 3.17 JSON-RPC 2.0 client (`LspClient`, `LspManager`) + `DiagnosticStore`/`OutputChannelStore`/`StatusBarStore` | `oxide-workbench::{contrib::lsp,diagnostics,output}` | Phase 3 | **Implemented (Phase 3)** |
| `src/vs/workbench/browser/layout.ts` | GPU Desktop Workbench shell (`desktop-ui`), QuickPick, Explorer, Notifications | `oxide-workbench::{layout,quick_open,explorer,notifications,ui}` | Phase 0–2 | **Implemented (Phase 2)** |
| `src/vs/workbench/contrib/search/` | Native Ripgrep global search & Replace All (`grep-searcher` + `ignore`) | `oxide-workbench::contrib::search` | Phase 2 | **Implemented (Phase 2)** |
| `src/vs/workbench/contrib/terminal/` + `ptyHost` | Isolated ConPTY/POSIX `PtyHostService` + `vt100` emulator | `oxide-workbench::contrib::terminal` | Phase 2 | **Implemented (Phase 2)** |
| `src/vs/workbench/contrib/git/` | `GitScmService` (status, stage/unstage, commit, Myers diff hunks) | `oxide-workbench::contrib::git` | Phase 2–4 | **Implemented (Phase 2)** |
| `src/vs/platform/files/node/watcher/` | Debounced workspace `FileWatcherService` (`notify`) | `oxide-workbench::contrib::watcher` | Phase 2 | **Implemented (Phase 2)** |
| `src/vs/workbench/contrib/debug/` | Native DAP 1.65 `DapClient` + `DebugManager`, Breakpoints, Call Stack, Variables, Run & Debug UI & Debug Console | `oxide-workbench::contrib::dap` | Phase 4 | **Implemented (Phase 4)** |
| `src/vs/workbench/contrib/{tasks,testing,comments,scm}/` | Native `TaskService`, `ScmProviderStore`, `TestControllerStore`, `CommentThreadStore` & `MainThread*` RPC | `oxide-workbench::contrib::{tasks,testing}` | Phase 4 | **Implemented (Phase 4)** |
| `src/vs/workbench/contrib/webview/` & `notebook/` | Tier 5 WebView CSP/`localResourceRoots` sandbox, `--vscode-*` CSS bridge, `acquireVsCodeApi()`, Custom Editors, `.ipynb` Notebooks & AI/MCP (`lm`, `chat`, `mcp`) | `oxide-workbench::contrib::{webview,notebook,ai_mcp}` | Phase 5 | **Implemented (Phase 5)** |
| `src/vs/server/` | Headless authenticated TCP binary-RPC Remote Server (`oxide remote serve`) & WCAG AA Accessibility Audit | `oxide-workbench::{contrib::remote,a11y}` | Phase 6 | **Implemented (Phase 6)** |

---

## 2. `src/vscode-dts/vscode.d.ts` Extension API Namespace Matrix

| `vscode.*` Namespace | Priority | RPC Proxies (`MainThread*` / `ExtHost*`) | Target Phase |
| :--- | :--- | :--- | :--- |
| `vscode.commands` | **P0** | `MainThreadCommands` / `ExtHostCommands` | Phase 0 / 3 |
| `vscode.workspace` | **P0** | `MainThreadWorkspace`, `MainThreadDocuments`, `MainThreadFileSystem`, `MainThreadConfiguration` | Phase 1 / 3 |
| `vscode.window` (editors, messages, quickPick, inputBox, statusBar, outputChannel, treeView) | **P0** | `MainThreadWindow`, `MainThreadEditors`, `MainThreadMessageService`, `MainThreadQuickOpen`, `MainThreadStatusBar`, `MainThreadOutputService`, `MainThreadTreeViews` | Phase 2 / 3 |
| `vscode.languages` (LSP providers, diagnostics, semantic tokens, inlay hints, code actions) | **P0** | `MainThreadLanguageFeatures`, `MainThreadDiagnostics` | Phase 3 |
| `vscode.env` & `vscode.extensions` & `vscode.l10n` | **P0** | `MainThreadClipboard`, `MainThreadExtensionService`, `ExtHostExtensionService` | Phase 3 |
| `vscode.window` (terminals & shell integration) | **P1** | `MainThreadTerminalService`, `MainThreadTerminalShellIntegration` | Phase 3 / 4 |
| `vscode.debug` | **P1** | `MainThreadDebugService` / `ExtHostDebugService` | Phase 4 |
| `vscode.tasks` | **P1** | `MainThreadTask` / `ExtHostTask` | Phase 4 |
| `vscode.scm` | **P1** | `MainThreadSCM` / `ExtHostSCM` | Phase 4 |
| `vscode.authentication` & `ExtensionContext.secrets` | **P1** | `MainThreadAuthentication`, `MainThreadSecretState` | Phase 4 |
| `vscode.tests` & `vscode.comments` | **P1** | `MainThreadTesting`, `MainThreadComments` | Phase 4 |
| `vscode.window` (WebView panels & WebView views) & Custom Editors | **P2** | `MainThreadWebviews`, `MainThreadWebviewPanels`, `MainThreadCustomEditors` | Phase 5 |
| `vscode.notebooks` | **P2** | `MainThreadNotebook`, `MainThreadNotebookKernels`, `MainThreadNotebookRenderers` | Phase 5 |
| `vscode.lm`, `vscode.chat`, `vscode.mcp` | **P2** | `MainThreadLanguageModels`, `MainThreadChatAgents2`, `MainThreadLanguageModelTools`, `MainThreadMcp` | Phase 5 |

---

## 3. `package.json` Contribution Points Matrix (All 38 Standard & Modern Points)

| Category | Contribution Points | Converter Tier | Support Strategy |
| :--- | :--- | :--- | :--- |
| **Themes & Icons** | `themes`, `iconThemes`, `productIconThemes`, `colors` | **Tier 0** | Compiled AOT to native OxideCode theme JSON/binary tables |
| **Languages & Syntax** | `languages`, `grammars`, `snippets`, `semanticTokenTypes`, `semanticTokenModifiers`, `semanticTokenScopes`, `jsonValidation` | **Tier 0** | Compiled AOT to native Rust language registry + TextMate/Tree-sitter tables |
| **UI, Menus & Shortcuts** | `commands`, `menus`, `submenus`, `keybindings`, `viewsContainers`, `views`, `viewsWelcome`, `walkthroughs`, `resourceLabelFormatters` | **Tier 0 + Host** | Declarative UI registered immediately on install; callbacks lazily activate host |
| **Config & Localization** | `configuration`, `configurationDefaults`, `localizations` | **Tier 0** | Merged directly into `ConfigurationService` schema & i18n bundle |
| **Tasks, Debug, Terminal** | `breakpoints`, `debuggers`, `taskDefinitions`, `problemMatchers`, `problemPatterns`, `terminal`, `typescriptServerPlugins` | **Tier 1 / 3** | Declarative schema registered natively; adapter execution via DAP/PTY/Host |
| **WebViews & Notebooks** | `customEditors`, `notebooks`, `notebookRenderer` | **Tier 5** | Asset manifests & CSP policies compiled into `.rvx`; rendered via `wry` |
| **Auth, AI & MCP** | `authentication`, `chatAgents`, `chatInstructions`, `chatPromptFiles`, `chatSkills`, `languageModelChatProviders`, `languageModelTools`, `mcpServerDefinitionProviders` | **Tier 2 / 3 / 5** | Parsed by `oxide-ext-converter` manifest model; routed via P1/P2 RPC proxies |
