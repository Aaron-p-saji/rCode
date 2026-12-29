# ADR-0007: Extension Host Runtime — `deno_core` (V8) + Tier 4 N-API Sidecar

- **Status**: Accepted
- **Date**: 2026-12-29
- **Deciders**: Extension Host Agent (`agents.d/05-extension-host-rpc-agent.md`), Chief Architect
- **Affected Crates**: `crates/oxide-ext-host`, `crates/oxide-ext-converter`

## Context
VS Code extensions written for Tiers 2–5 are real-world JavaScript/TypeScript bundles compiled for Node.js (CommonJS and ESM) or Browser WebWorkers. To execute them inside a Rust-based IDE with minimal overhead and high ecosystem compatibility, we must choose how JavaScript executes inside `oxide-ext-host`.

## Decision
Adopt a **Tri-Mode Pluggable Extension Host Architecture** behind the `ExtensionRuntimeBackend` trait:
1. **Native Tier 0 Loader (In-Process / Zero JS)**: Directly mounts `.rvx` compiled declarative contributions (themes, grammars, snippets, keymaps, languages, config schemas) into `oxide-workbench` and `oxide-editor` with zero JS engine instantiation.
2. **Primary JS/TS Engine — `deno_core` (Rusty V8 + `deno_node` compat ops) for Tiers 2 & 3**:
   - Embedded inside the isolated `oxide-ext-host` Rust worker binary (feature-gated `v8-host`).
   - Provides full ECMAScript + WebAssembly + high-throughput JIT V8 performance + mature Rust-backed Node.js compatibility (`fs`, `path`, `child_process`, `net`, `http`, `crypto`, `stream`, `buffer`, `worker_threads`) + custom Rust `#[op2]` bindings for `oxide-rpc` and the Known-Native Replacement Table (`ripgrep`, `pty`, `oniguruma`, `keytar`).
   - Injects a virtual `vscode` module (`require("vscode")` / `import * as vscode from "vscode"`) backed by `oxide-rpc` proxies.
3. **Compatibility Escape Hatch — Tier 4 Isolated N-API Sidecar Worker (`oxide-ext-sidecar`)**:
   - Spawned strictly on-demand ONLY when an extension bundles unmapped third-party C++/Rust `.node` N-API binaries (or calls undocumented V8/Node C++ internals).
   - Speaks the **exact same `oxide-rpc` wire protocol** over UDS/Named Pipe to `oxide-workbench`, using a tiny ~200-line bootstrap shim that loads the `.rvx` entrypoint and proxies `require('vscode')` over `oxide-rpc`.

## Alternatives Considered
1. **QuickJS (`rquickjs`) / Boa only**: Tiny binary footprint, but lacks V8 JIT speed (noticeable lag on TypeScript/ESLint/Prettier AST passes) and lacks full Node.js standard library parity (`child_process`, `net`, `tls`, `crypto`, `zlib`, `worker_threads`), causing >60% of real-world Tier 3 extensions to fail. *(Note: QuickJS remains an optional lightweight feature backend for Tier 2 web-only low-RAM deployments.)*
2. **Require Node.js sidecar for everything**: Simpler initially, but forces an external Node.js install even for pure-JS Tier 2/3 extensions and prevents deep Rust op integration.

## Consequences
- **Positive**: Zero external dependencies for Tiers 0–3, full V8 JIT speed for heavy JS extensions (Prettier, ESLint, Vim), and near-100% ecosystem compatibility including arbitrary `.node` addons via the Tier 4 sidecar.
- **Negative**: `deno_core` adds compile time and ~30–40 MB to the optional `oxide-ext-host` worker binary (kept completely out of the core `oxide` UI binary and behind a Cargo feature flag).
- **Verification**: Extension Host runtime trait contract tests + Prettier/ESLint/rust-analyzer integration suite in Phase 3–4.
