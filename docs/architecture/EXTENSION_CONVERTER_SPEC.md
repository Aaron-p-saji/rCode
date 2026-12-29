# Universal VS Code Extension Handler & 6-Tier Converter Specification

> **Crate**: `crates/oxide-ext-converter` & `crates/oxide-cli` (`oxide ext ...` + local HTTP/IPC Handler API)
> **Goal**: Given *any* VS Code extension ID (e.g., `dracula-theme.theme-dracula`, `esbenp.prettier-vscode`, `rust-lang.rust-analyzer`, `eamodio.gitlens`) or `.vsix` package URL/path, pull it via direct API, verify and analyze it, convert it into a deterministic OxideCode **`.rvx`** bundle, audit its security capabilities, and make it usable inside OxideCode within seconds to minutes.

---

## 1. End-to-End 8-Stage Conversion Pipeline

```mermaid
flowchart LR
    S1["1. Pull<br/>Open VSX / Custom API / Local VSIX"] --> S2["2. Verify & Unpack<br/>SHA-256 + Zip-Slip/Bomb Guard"]
    S2 --> S3["3. Manifest Parse<br/>package.json + .vsixmanifest + Implicit Activations"]
    S3 --> S4["4. Static Analyzer<br/>JS/TS Imports, vscode.* APIs, .node Binaries, WebViews"]
    S4 --> S5["5. 6-Tier Classifier<br/>Assign Tier 0..5 + Native Swaps"]
    S5 --> S6["6. .rvx Compiler<br/>Emit Compiled Assets + Shims + Metadata"]
    S6 --> S7["7. Capability Auditor<br/>Risk Score + Trust Policy + Compat Report"]
    S7 --> S8["8. Register & Hot-Activate<br/>Atomic Store + Live Workbench Mount"]
```

### Stage 1: Direct API Pull (`ExtensionRegistry`)
- **Default Registry**: **Open VSX** (`https://open-vsx.org/api/{namespace}/{name}` and target-platform download URLs).
- **Platform Selection**: Automatically matches host triple to VS Code target platforms (`win32-x64`, `win32-arm64`, `darwin-arm64`, `darwin-x64`, `linux-x64`, `linux-arm64`, falling back to `universal` / `web`).
- **Transitive Resolution**: Resolves `extensionDependencies` and `extensionPack` graphs with cycle detection and deduplication.
- **Additional Ingestion Modes**:
  - Local `.vsix` file (`oxide ext convert ./my-ext.vsix`)
  - Enterprise private gallery URL (`--registry https://extensions.internal.corp/api`)
  - Unpacked extension directory (for extension authors developing locally)

### Stage 2: Archive Verification & Hardened Extraction
- Computes SHA-256 of raw `.vsix` bytes before unpacking.
- Enforces strict archive safety bounds (`Rule 04`):
  - Rejects path traversal (`..`, absolute paths, Windows drive prefixes, symlinks escaping root).
  - Enforces max file count (`25,000`), max total uncompressed bytes (`512 MiB`), and max single-file size (`128 MiB`).
- Parses OPC `extension.vsixmanifest` (XML) to cross-check Publisher, ID, Version, and TargetPlatform against `extension/package.json`.

### Stage 3: Full Manifest Normalization & Implicit Activation Synthesis
- Parses all 38 standard & modern VS Code `contributes` sections into strongly typed Rust structs while preserving unknown/proposed keys in `extra_contributes`.
- Implements VS Code 1.74+ **Implicit Activation Event Synthesis**:
  - Every `contributes.commands[*].command` -> implicit `onCommand:<id>`
  - Every `contributes.views.*[*].id` -> implicit `onView:<id>`
  - Every `contributes.languages[*].id` -> implicit `onLanguage:<id>`
  - Every `contributes.customEditors[*].viewType` -> implicit `onCustomEditor:<viewType>`
  - Every `contributes.authentication[*].id` -> implicit `onAuthenticationRequest:<id>`
  - Every `contributes.notebooks[*].type` -> implicit `onNotebook:<type>`
  - Every `contributes.terminal.profiles[*].id` -> implicit `onTerminalProfile:<id>`

### Stage 4: Static Code, Dependency & Binary Analyzer
Scans the unpacked `extension/` directory **without executing untrusted code**:
1. **Entrypoint Discovery**: Inspects `main` (Node entrypoint), `browser` (Web entrypoint), `type` (`commonjs` vs `module`).
2. **Static JS/MJS/CJS Scanner**: Scans entrypoint & bundled JS files for:
   - `require("vscode")` / `import ... from "vscode"` and specific namespace usages (`vscode.window.createWebviewPanel`, `vscode.languages.*`, `vscode.debug.*`, `vscode.scm.*`, `vscode.notebooks.*`, `vscode.lm.*`).
   - Node.js built-in module imports (`fs`, `path`, `child_process`, `net`, `http`, `https`, `crypto`, `os`, `worker_threads`, `vm`, `inspector`, `tls`, `dns`, `stream`, `zlib`).
   - LSP/DAP client patterns (`vscode-languageclient`, `LanguageClient`, `DebugAdapterExecutable`).
   - Dynamic native loading (`process.dlopen`, `node-gyp-build`, `bindings`, `.node` files).
3. **Binary & Asset Inventory**:
   - Enumerates all `.node` shared libraries, `.wasm` modules, bundled executables (`bin/`, `server/`), `.tmLanguage`/`.tmLanguage.json` grammars, `.json` color/icon themes, snippet files, and `nls.json` localization packs.

### Stage 5: Deterministic 6-Tier Classification Algorithm
Given the manifest and static scan results, the classifier assigns the exact minimal tier required:

1. **Tier 0 (`Tier0Declarative`)**:
   - No `main` AND no `browser` entrypoint (pure declarative `contributes`: themes, icons, grammars, snippets, keymaps, languages, jsonValidation, localizations).
   - **Action**: Zero JS runtime required! Assets compiled AOT to native `.rvx` tables.
2. **Tier 5 (`Tier5WebviewHybrid`)**:
   - Extension registers `customEditors`, `notebookRenderer`, `views` with `type: "webview"`, OR statically invokes `createWebviewPanel` / `registerWebviewViewProvider`.
   - **Action**: Requires both JS Extension Host (Tier 2/3/4) AND OS-native `wry` WebView sandbox bridge.
3. **Tier 4 (`Tier4NativeAddon`)**:
   - Contains `.node` binary files OR `process.dlopen` / `node-gyp-build` that are **NOT** 100% covered by the **Known-Native Rust Replacement Table**.
   - **Action**: Routes unmapped `.node` modules to the isolated **Tier 4 N-API Sidecar Extension Host** speaking `oxide-rpc`.
4. **Tier 3 (`Tier3NodeRuntime`)**:
   - Has a `main` entrypoint importing Node.js built-ins (`fs`, `child_process`, `net`, etc.) AND any `.node` addons found are 100% satisfied by the Known-Native Rust Replacement Table.
   - **Action**: Runs inside `oxide-ext-host` (`deno_core` / V8 + `deno_node` Rust ops + native Rust shims).
5. **Tier 1 (`Tier1ToolingWrapper`)**:
   - Special fast-path tag when an extension is a pure declarative LSP/DAP server wrapper (detected via `vscode-languageclient` + static server command/args + zero custom UI middleware); emits a native Rust LSP/DAP launch descriptor with automatic Tier 3 fallback if dynamic middleware is invoked.
6. **Tier 2 (`Tier2WebJs`)**:
   - Has `browser` entrypoint OR pure JS `main` entrypoint with zero Node.js built-in imports and zero `.node` addons.
   - **Action**: Runs inside lightweight embedded V8/QuickJS isolate with minimal startup latency.

---

## 2. Known-Native Rust Replacement Table

Many popular VS Code extensions bundle a handful of well-known C++/native `.node` addons. Instead of requiring a Tier 4 Node sidecar for these, `oxide-ext-converter` automatically binds them to memory-safe, zero-copy Rust implementations exposed as `oxide-ext-host` ops:

| Original VS Code / npm Native Package | OxideCode Native Rust Replacement | Capability Preserved |
| :--- | :--- | :--- |
| `@vscode/ripgrep` / `vscode-ripgrep` | `grep-searcher` + `ignore` crate | Fast regex & gitignore workspace search |
| `node-pty` | `portable-pty` via `ptyHost` | Cross-platform ConPTY / POSIX PTY |
| `vscode-oniguruma` / `oniguruma` | `onig` / `fancy-regex` native op | Exact TextMate regex tokenization |
| `keytar` | `oxide-platform::secrets` (`keyring`) | OS Keychain / DPAPI / libsecret |
| `@parcel/watcher` / `nsfw` | `notify` via `fileWatcher` utility | Correlated OS file watching |
| `vscode-sqlite3` / `better-sqlite3` | `rusqlite` op shim (planned) | Embedded SQLite extension storage |

---

## 3. The `.rvx` Converted Artifact Format (Schema v1)

Every converted extension is stored atomically at:
`<OXIDE_DATA_DIR>/extensions/<publisher>.<name>-<version>-<sha256_prefix>/`

```text
<publisher>.<name>-<version>-<hash>/
├── rvx.manifest.json         # Schema v1: identity, tier, capabilities, compat score, activation index, native swaps
├── contributes.compiled.json # Normalized & pre-indexed contributions (commands, menus, keybindings, themes, grammars, settings)
├── compat.report.json        # Human & machine-readable compatibility score, warnings, API coverage breakdown
├── shims/
│   ├── entry.wrapper.mjs     # Generated OxideCode bootstrapper wiring require('vscode') -> oxide-rpc proxy
│   └── native-swaps.json     # Module redirect table (e.g., node-pty -> oxide:pty)
└── payload/                  # Verified, zip-safe unpacked extension payload (or stripped to compiled assets for Tier 0)
```

---

## 4. Compatibility Scoring Model (0–100)

`oxide-ext-converter` computes a transparent `CompatibilityScore` for every converted extension:
- Starts at **100**.
- Deducts weighted points for:
  - Proposed API usage (`enabledApiProposals` not yet implemented in `oxide-rpc`): `-10` per missing proposal.
  - Unimplemented `vscode.*` API namespace calls detected statically (e.g., `vscode.notebooks` prior to Phase 5): `-15` per missing namespace.
  - Unmapped `.node` binary requiring Tier 4 sidecar fallback when sidecar is disabled: `-25`.
  - Deprecated Electron-only renderer hacks (monkey-patching DOM/CSS): `-50` (flagged as **Unsupported Renderer Hack**).
- Emits a clear verdict: `NativeReady` (>= 90), `CompatibleWithBridge` (70–89), `PartialCompatibility` (40–69), or `RequiresSidecarOrManualReview` (< 40).
