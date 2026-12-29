# Rule 02 — Layering & Crate Boundaries

OxideCode reproduces `microsoft/vscode/src/vs/` strict architectural layering at **compile time** using Cargo workspace crates.

## Permitted Dependency Direction (Strict DAG)

```text
Layer 5 (Entrypoint):     oxide-cli  /  oxide-app (desktop binary)
                               │
Layer 4 (Workbench/Host): oxide-workbench ───────► oxide-ext-host ◄── oxide-ext-converter
                               │                        │                   │
Layer 3 (Protocol/Core):  oxide-editor             oxide-rpc ───────────────┘
                               │                        │
Layer 2 (Platform):       oxide-platform ───────────────┘
                               │
Layer 1 (Foundation):     oxide-base (ZERO internal crate dependencies)
```

## Hard Prohibitions
1. **`oxide-base`** MUST NOT depend on any other `oxide-*` crate, GUI libraries, HTTP clients, or OS-specific UI APIs.
2. **`oxide-platform`** MUST NOT depend on `oxide-editor`, `oxide-workbench`, or GPU/windowing frameworks.
3. **`oxide-editor`** MUST NOT depend on `oxide-workbench`, `oxide-ext-host`, or `oxide-ext-converter`. It must remain embeddable standalone (matching Monaco Editor's independence in `microsoft/vscode/src/vs/editor`).
4. **`oxide-rpc`** MUST ONLY depend on `oxide-base` (and optionally pure types from `oxide-platform`). It defines the canonical `MainContext` and `ExtHostContext` wire contracts without pulling in UI or JS engines.
5. **`oxide-ext-converter`** MUST NOT depend on `oxide-workbench` or any GUI crate so it can run headless in CI, CLI (`oxide ext convert`), remote dev servers, or background utility workers.
6. **Runtime-Target Isolation**: Just as VS Code separates `common/`, `browser/`, `node/`, and `electron-main/`, platform-specific OS bindings (Win32, Cocoa, X11/Wayland) MUST be isolated behind traits in `platform/` or `sys/` submodules with `#[cfg(target_os = "...")]` gates.
