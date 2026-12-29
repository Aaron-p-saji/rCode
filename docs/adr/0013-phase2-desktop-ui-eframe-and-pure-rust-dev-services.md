# ADR-0013: Phase 2 Desktop GPU UI Backend (`eframe`/`egui`) & Pure-Rust Developer Services

- **Status**: Accepted (Extends [ADR-0002](file:///d:/Other%20Proj/rust-vscode/docs/adr/0002-gpu-ui-rendering-stack-gpui.md) and [ADR-0011](file:///d:/Other%20Proj/rust-vscode/docs/adr/0011-terminal-pty-and-file-watcher-utility-services.md))
- **Date**: 2026-12-29
- **Deciders**: Chief Architect (`agents.d/00-orchestrator.md`), Workbench UI Agent, Terminal/SCM Agent
- **Affected Crates**: `Cargo.toml`, `crates/oxide-platform`, `crates/oxide-workbench`, `crates/oxide-cli`

## Context
In [ADR-0002](file:///d:/Other%20Proj/rust-vscode/docs/adr/0002-gpu-ui-rendering-stack-gpui.md), we established a strict boundary between pure, framework-agnostic Rust workbench state machines (`oxide-workbench`) and the thin GPU presentation layer (`oxide-workbench::ui`), selecting standalone `gpui` as the long-term retained-scene renderer.

During Phase 2 execution on Windows MSVC (`Edition 2021`, Rust `1.101.0`), `gpui 0.3` requires Edition 2024 and carries rapid pre-1.0 API churn, whereas our immediate Phase 2 goal is a **fast-compiling, zero-friction, hardware-accelerated desktop IDE shell** that lets engineers immediately edit files, apply live `.rvx` VS Code Color Themes (such as Dracula), run Ripgrep searches, stage Git diffs, pull Open VSX extensions from the GUI, and use an integrated ConPTY/POSIX terminal.

Similarly, for persistent key-value storage (`T036`) and Git SCM, compiling bundled SQLite C amalgamations or the full `gix` kitchen-sink graph slows clean Windows MSVC builds significantly.

## Decision
1. **Feature-Gated GPU Desktop UI (`desktop-ui` via `eframe 0.31` / `egui 0.31`)**:
   - Keep 100% of workbench state (`WorkbenchLayout`, `QuickPickModel`, `ExplorerTreeModel`, `NotificationCenter`, `ThemeRegistry`, `WorkspaceSearchService`, `GitScmService`, `PtyHostService`, `FileWatcherService`) completely free of GUI crate imports.
   - Implement the Phase 2 GPU desktop window inside `crates/oxide-workbench/src/ui/` behind the `desktop-ui` Cargo feature using hardware-accelerated `eframe`/`egui` (`glow` GPU backend — compiles cleanly on Windows/macOS/Linux with zero external shader toolchains).
   - Retain ADR-0002's pluggable `ui/` architecture so an optional `gpui-ui` backend can be mounted alongside `desktop-ui` in Phase 6 without touching workbench state or editor internals.
2. **Pure-Rust ACID Persistent Storage (`redb 2`)**:
   - Implement `oxide-platform::storage::StorageService` on top of `redb` (pure-Rust copy-on-write B-tree with full ACID transactions and zero C compiler overhead), storing Global and Workspace VS Code key-value scopes cleanly on disk with an in-memory fallback for tests.
3. **Pure-Rust Ripgrep, Debounced Watcher, ConPTY/POSIX PTY & Lightweight Git SCM**:
   - Search (`T034`): BurntSushi's `ignore` + `grep-regex` + `grep-searcher` linked natively in Rust.
   - File Watcher (`T033`): `notify` + `ignore` debounced watcher service.
   - Integrated Terminal (`T035`): `portable-pty` (ConPTY on Windows, `openpty` on Unix) + `vt100` terminal parser with bounded channel backpressure.
   - Git SCM (`T036`): Fast `GitScmService` combining `oxide-editor`'s Myers diff engine with repository inspection, status, staging, unstaging, branch switching, and commit operations without `gix`'s heavy compile footprint.

## Consequences
- **Positive**: Fast Windows/macOS/Linux compilation, zero C/C++ build breakage, an immediately launchable interactive GPU desktop IDE (`cargo run -p oxide-cli -- open .`), and headless CI testability preserved (`--no-default-features`).
- **Negative**: Immediate-mode `egui` requires explicit viewport line virtualization on giant files (implemented in `EditorView` by rendering only visible rows in the scroll clip rect).
- **Verification**: All pure-Rust workbench services pass headless `cargo test --workspace`; `cargo clippy --workspace --all-targets -- -D warnings` passes with both default (`desktop-ui`) and `--no-default-features`.
