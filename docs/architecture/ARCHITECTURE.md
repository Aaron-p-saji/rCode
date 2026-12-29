# OxideCode System Architecture (`ARCHITECTURE.md`)

> Grounded directly in the open-source **`microsoft/vscode`** (`Code-OSS`) architecture, rebuilt in Rust with compile-time crate layering and an automated **Universal VS Code Extension Handler & 6-Tier Converter**.

---

## 1. High-Level Multi-Process Architecture

Like modern `microsoft/vscode`, OxideCode isolates untrusted or high-variance workloads from the GPU UI thread using dedicated OS processes communicating over framed binary/JSON IPC (Unix Domain Sockets on Linux/macOS, Named Pipes on Windows):

```mermaid
flowchart TB
    subgraph MainUI["Main / Workbench Process (Rust + GPUI + Taffy)"]
        Workbench["oxide-workbench<br/>Layout, Explorer, QuickPick, Themes, Settings"]
        Editor["oxide-editor<br/>PieceTree, Tree-sitter + TextMate, Diff, Cursors"]
        Platform["oxide-platform<br/>DI Registry, Commands, Config, Context Keys, Trust"]
        Base["oxide-base<br/>URI, Disposable, Events, Cancellation, VSBuffer"]
        RPCRouter["oxide-rpc MainThread Router<br/>MainThread* Proxies"]
        Workbench --> Editor
        Workbench --> Platform
        Workbench --> RPCRouter
        Editor --> Platform
        Platform --> Base
        RPCRouter --> Base
    end

    subgraph ExtConverter["Extension Handler & Converter Service (oxide-ext-converter)"]
        HandlerAPI["Direct Handler API (HTTP / IPC / CLI)<br/>pull -> verify -> classify -> convert -> activate"]
        Registry["Pluggable Registry Client<br/>Open VSX / Local VSIX / Custom Gallery"]
        Pipeline["6-Tier Converter Pipeline<br/>Zip-Safe Unpack -> Static AST -> .rvx Compiler -> Audit"]
        Cache[(".rvx Local Artifact Store<br/>SHA-256 Content-Addressed")]
        HandlerAPI --> Registry
        HandlerAPI --> Pipeline
        Pipeline --> Cache
    end

    subgraph ExtHosts["Isolated Extension Host Processes (oxide-ext-host)"]
        Tier0["Tier 0 Native Loader<br/>Zero-JS Themes, Grammars, Snippets, Keymaps"]
        V8Host["Embedded JS/TS Host (deno_core / V8)<br/>Tier 2 Web & Tier 3 Node-Compat Extensions"]
        SidecarHost["Tier 4 N-API Sidecar Worker<br/>Arbitrary .node Binary Addons"]
    end

    subgraph UtilityProcs["Isolated Utility Processes"]
        PtyHost["ptyHost (portable-pty + alacritty_terminal)"]
        FileWatcher["fileWatcher (notify + ignore)"]
        SearchWorker["searchWorker (grep-searcher / ripgrep)"]
        WebViewHost["webviewHost (wry OS WebView2/WKWebView/WebKitGTK)"]
    end

    Workbench <--> HandlerAPI
    Cache --> Tier0
    Cache --> V8Host
    Cache --> SidecarHost
    Tier0 --> Workbench
    RPCRouter <-->|"oxide-rpc (UDS / Named Pipe)"| V8Host
    RPCRouter <-->|"oxide-rpc (UDS / Named Pipe)"| SidecarHost
    Workbench <-->|"IPC"| PtyHost
    Workbench <-->|"IPC"| FileWatcher
    Workbench <-->|"IPC"| SearchWorker
    RPCRouter <-->|"acquireVsCodeApi() Bridge"| WebViewHost
```

---

## 2. Compile-Time Crate Dependency Graph

In `microsoft/vscode`, ESLint `import-restrictions` enforce that `base` cannot import `platform`, `editor` cannot import `workbench`, etc. OxideCode promotes those lint rules into **unbreakable Rust Cargo DAG constraints**:

```mermaid
flowchart BT
    Base["oxide-base<br/>(src/vs/base)"]
    Platform["oxide-platform<br/>(src/vs/platform)"]
    Editor["oxide-editor<br/>(src/vs/editor)"]
    Rpc["oxide-rpc<br/>(extHost.protocol.ts + rpcProtocol.ts)"]
    Converter["oxide-ext-converter<br/>(Universal VSIX -> .rvx Handler)"]
    ExtHost["oxide-ext-host<br/>(Extension Host + Activation Router)"]
    Workbench["oxide-workbench<br/>(src/vs/workbench)"]
    Cli["oxide-cli<br/>(src/vs/code + Handler HTTP/CLI API)"]

    Platform --> Base
    Editor --> Base
    Editor --> Platform
    Rpc --> Base
    Converter --> Base
    Converter --> Platform
    ExtHost --> Base
    ExtHost --> Platform
    ExtHost --> Rpc
    ExtHost --> Converter
    Workbench --> Base
    Workbench --> Platform
    Workbench --> Editor
    Workbench --> Rpc
    Workbench --> Converter
    Workbench --> ExtHost
    Cli --> Base
    Cli --> Platform
    Cli --> Editor
    Cli --> Rpc
    Cli --> Converter
    Cli --> ExtHost
    Cli --> Workbench
```

---

## 3. Data & Control Flows

### 3.1 Keystroke -> Editor Edit -> Extension Notification -> GPU Render
1. **OS Event (`winit`/GPUI)** captures keystroke on the UI thread.
2. **`KeybindingResolver` (`oxide-platform`)** evaluates active `ContextKeyService` (`when` clauses) and dispatches the resolved command (e.g. `type` or `editor.action.commentLine`).
3. **`TextModel` (`oxide-editor`)** applies an atomic edit to `PieceTreeTextBuffer` (O(log N)), increments `version_id`, updates undo stack, and emits `TextModelContentChangedEvent` with both UTF-8 byte ranges and exact UTF-16 `Range` deltas.
4. **Incremental Highlighter** updates Tree-sitter tree / TextMate line-state cache asynchronously for visible viewport lines first.
5. **`MainThreadDocuments` (`oxide-rpc`)** streams `$acceptModelChanged` asynchronously over IPC to `oxide-ext-host` (never blocking the UI thread).
6. **GPUI Scene Builder** rasterizes updated glyph runs and decorations inside the 8.33 ms frame budget.

### 3.2 Direct-API Extension Pull -> Convert -> Live Activation Flow
```mermaid
sequenceDiagram
    actor User as User / API Client
    participant API as oxide-cli / Handler HTTP API
    participant Conv as oxide-ext-converter
    participant Reg as Open VSX / Custom Registry
    participant Store as .rvx Cache Store
    participant WB as oxide-workbench
    participant Host as oxide-ext-host

    User->>API: POST /v1/extensions/pull { id: "esbenp.prettier-vscode" }
    API->>Conv: pull_and_convert(request)
    Conv->>Reg: GET /api/esbenp/prettier-vscode (platform + version)
    Reg-->>Conv: Metadata + .vsix download URL
    Conv->>Reg: Stream .vsix archive (SHA-256 verified)
    Conv->>Conv: Zip-safe unpack -> Parse package.json + extension.vsixmanifest
    Conv->>Conv: Static AST/Bundle scan + 6-Tier Classifier + Capability Audit
    Conv->>Conv: Compile Tier 0..5 artifacts -> Emit .rvx bundle + ConversionReport
    Conv->>Store: Persist .rvx atomically (content-addressed)
    Conv-->>API: ConversionReport (tier, score, warnings, capabilities)
    API->>WB: Register contributions (commands, themes, grammars, menus, settings)
    WB->>Host: Register ActivationEvents (onLanguage, onCommand, implicit)
    Note over WB,Host: User formats a .ts file -> triggers activation
    WB->>Host: $activateByEvent("onCommand:prettier.forceFormatDocument")
    Host-->>WB: Extension active & formatting applied!
```

---

## 4. Built-in Extensions Strategy (`microsoft/vscode/extensions/`)

In `microsoft/vscode`, `extensions/` ships ~90 built-in extensions (language grammars, themes, `git`, `typescript-language-features`, `markdown-language-features`, `emmet`, `json-language-features`, `merge-conflict`, etc.).

OxideCode handles them in two clean categories:
1. **Replaced by Zero-Overhead Native Rust Modules**:
   - `git` -> Native `gix` SCM provider + `vscode.git` API compatibility shim for extensions like GitLens.
   - `search-result` / ripgrep -> Native `grep-searcher` crate.
   - Default Dark+/Light+ themes & core TextMate grammars -> Precompiled Tier 0 `.rvx` assets embedded at build time.
   - `emmet`, `merge-conflict`, `json-language-features` -> Native Rust workbench contributions.
2. **Consumed Unmodified Through Our Own `.rvx` Converter**:
   - Language-feature extensions (`typescript-language-features`, `css-language-features`, `html-language-features`, `markdown-language-features`) can be ingested directly through `oxide-ext-converter`, acting as continuous dogfooding proof of our extension compatibility layer!

---

## 5. Cross-References
- [VSCODE_PARITY_MATRIX.md](file:///d:/Other%20Proj/rust-vscode/docs/architecture/VSCODE_PARITY_MATRIX.md)
- [EXTENSION_CONVERTER_SPEC.md](file:///d:/Other%20Proj/rust-vscode/docs/architecture/EXTENSION_CONVERTER_SPEC.md)
- [RPC_PROTOCOL_SPEC.md](file:///d:/Other%20Proj/rust-vscode/docs/architecture/RPC_PROTOCOL_SPEC.md)
- [ADRs Index](file:///d:/Other%20Proj/rust-vscode/docs/adr/README.md)
