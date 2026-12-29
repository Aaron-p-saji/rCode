# ADR-0006: Universal VSIX Extension Handler & 6-Tier `.rvx` Conversion Pipeline

- **Status**: Accepted
- **Date**: 2026-12-29
- **Deciders**: Chief Architect, Extension Converter Agent (`agents.d/04-extension-converter-agent.md`)
- **Affected Crates**: `crates/oxide-ext-converter`, `crates/oxide-ext-host`, `crates/oxide-cli`

## Context
The user requirement is unambiguous:
> *"Make a handler what it do it make a converter through which every extension for vscode can be directly integrated with our rust based system so that from direct api itself user can pull the extension and within minutes that can be usable in our system."*

Naively trying to transpile arbitrary JavaScript/TypeScript VS Code extensions directly into Rust source code and compiling them with `rustc` is technically impossible for dynamic JS/npm/C++ `.node` packages. Conversely, running every extension inside a heavy Node.js process throws away Rust's performance benefits for the ~45% of extensions that are purely declarative (themes, icons, grammars, snippets, keymaps) or thin LSP launchers.

## Decision
Design and build a **Universal Extension Handler & 6-Tier `.rvx` Converter** (`crates/oxide-ext-converter`) exposed via direct HTTP API, IPC, Rust library API, and CLI (`oxide ext pull <id>`):
- **Single Unified Pipeline**: `Pull -> SHA-256 Verify -> Zip-Safe Unpack -> Manifest & Implicit Activation Parse -> Static AST/Binary Scan -> 6-Tier Classification -> .rvx Compilation -> Capability Audit -> Atomic Install & Hot-Activate`.
- **6 Deterministic Execution Tiers**:
  - **Tier 0 (`Declarative`)**: Zero-JS AOT compilation of themes, icon themes, grammars, snippets, keymaps, language configs, JSON schemas, localizations into native Rust `.rvx` tables (< 100 ms convert, 0 MB JS RAM).
  - **Tier 1 (`ToolingWrapper`)**: Static detection of thin LSP/DAP wrappers with native Rust server launch spec + automatic JS fallback.
  - **Tier 2 (`WebJs`)**: Pure JS/Web extensions normalized with injected `oxide:vscode` shim for embedded Rust JS isolate.
  - **Tier 3 (`NodeRuntime`)**: Full Node.js extensions compiled with Node-compat descriptors + **Known-Native Rust Replacements** (`vscode-ripgrep`, `node-pty`, `vscode-oniguruma`, `keytar`, `@parcel/watcher`).
  - **Tier 4 (`NativeAddon`)**: Extensions containing unmapped `.node` binaries routed automatically to the isolated **Tier 4 N-API Sidecar Extension Host** speaking `oxide-rpc`.
  - **Tier 5 (`WebviewHybrid`)**: Extensions with WebViews, Custom Editors, or Notebook Renderers compiled with CSP/resource-root manifests for OS-native `wry` views.
- **Deterministic `.rvx` Output**: Every converted extension produces `rvx.manifest.json`, `contributes.compiled.json`, `compat.report.json` (0–100 score + itemized capability & API audit), and generated `shims/entry.wrapper.mjs`.

## Alternatives Considered
1. **JS-to-Rust transpiler / Wasm-only extensions (like Zed's native extension model)**: Great speed, but requires every extension author to rewrite their VS Code extension from scratch—fails the core requirement of pulling existing VS Code extensions directly via API and using them within minutes. Rejected.
2. **Always run unmodified Node.js for every extension**: Wastes RAM on themes/grammars, offers zero capability auditing, and prevents incremental Rustification of hot native modules. Rejected.

## Consequences
- **Positive**: Delivers **both** zero-JS Rust speed for declarative extensions AND out-of-the-box compatibility across the full VS Code extension ecosystem within seconds to minutes of pulling from the API.
- **Negative**: Maintaining the static analyzer, Known-Native Replacement Table, and compatibility scoring heuristics requires disciplined golden-suite testing (`Agent 08`).
- **Verification**: Automated conversion tests across synthetic & real `.vsix` fixtures for all 6 tiers + Golden Top-100 Extension Harness.
