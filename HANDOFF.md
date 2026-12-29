# OxideCode Live Session Handoff (`HANDOFF.md`)

> **Last Updated**: 2026-12-29
> **Active Phase**: **Phase 2 COMPLETE — Awaiting User Interactive Desktop Testing & Approval Gate before Phase 3**
> **Current Owner**: Handed off to User for Phase 2 Verification (`T030`–`T036`)
> **Snapshot Archive**:
> - [`0001-phase0-foundation-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0001-phase0-foundation-handoff.md)
> - [`0002-phase1-core-editor-and-tier0-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0002-phase1-core-editor-and-tier0-handoff.md)
> - [`0003-phase2-workbench-and-dev-workflow-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0003-phase2-workbench-and-dev-workflow-handoff.md)

---

## 1. Current State Summary

**Phase 0**, **Phase 1**, and **Phase 2 (GPU Desktop Workbench Shell & Essential Developer Workflow)** are implemented, verified (`44/44` unit tests + strict Clippy `--all-features` + headless `--no-default-features` + `rustfmt`), merged into `master` via multi-branch `--no-ff` merges, and pushed to `origin`:

- **Phase 2 Branches Merged (`phase-2/gpu-workbench-and-dev-workflow` -> `master`)**:
  - `phase-2/bootstrap-deps-and-adr0013` — ADR-0013 + Phase 0/1 completion markers + Phase 2 deps.
  - `phase-2/T036-storage-and-git-scm` — `redb` ACID `StorageService` + `GitScmService` with Myers diff hunks.
  - `phase-2/T033-file-watcher-service` — Debounced `notify` `FileWatcherService`.
  - `phase-2/T034-ripgrep-workspace-search` — Native Ripgrep `WorkspaceSearchService` & `replace_all`.
  - `phase-2/T035-pty-terminal-host` — Isolated ConPTY/POSIX `PtyHostService` + `vt100` emulator.
  - `phase-2/T032-quickpick-explorer-notifications` — Fuzzy `QuickPickModel`, `ExplorerTreeModel`, `NotificationCenter`, and full `OxideWorkbench` integration.
  - `phase-2/T030-T031-desktop-gpu-workbench-ui` — Hardware-accelerated Desktop IDE Window (`eframe`/`egui` behind `desktop-ui`), syntax-highlighted `EditorView`, live Open VSX pull panel, integrated terminal panel, and `oxide open .` launcher.

---

## 2. Verification Status & User Interactive Testing Checklist (Phase 2 Gate)

- **Verified Automatically on Rust `1.101.0`**:
  - `cargo fmt --all -- --check` — **PASS**
  - `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings` — **PASS (0 warnings)**
  - `cargo check --workspace --no-default-features --offline` — **PASS**
  - `cargo test --workspace --all-features --offline` — **PASS (`44 passed, 0 failed`)**

### Interactive Desktop Smoke Test (Run on Your Machine)
```powershell
# 1. Launch the live OxideCode GPU Desktop IDE on this repository!
cargo run -p oxide-cli -- open .

# Inside the OxideCode window, try:
# - Explorer sidebar: click `crates` -> `oxide-editor` -> `src` -> `piece_tree.rs` (syntax highlighted!)
# - Status Bar (bottom-right theme dropdown) or Ctrl+Shift+P: switch to Dracula Theme (loaded live from your .rvx!)
# - Extensions sidebar (EXT): pull `Catppuccin.catppuccin-vsc` live from Open VSX inside the GUI!
# - Search sidebar (SRC): run a native Ripgrep search for `PieceTreeTextBuffer`
# - Source Control sidebar (GIT): view live branch & working tree status
# - Ctrl+` (or TRM button): run `git status` or `dir` inside the live ConPTY PowerShell terminal!
# - Ctrl+P: fuzzy Quick Open any workspace file; Ctrl+S to save; Ctrl+Z / Ctrl+Y undo/redo!

# 2. Verify headless CI mode still works without launching a window:
cargo run -p oxide-cli -- open . --headless
```

---

## 3. Next Phase (Blocked Pending User Approval)
Upon your approval of Phase 2, **Phase 3 — Isolated Extension Host (`deno_core`/V8) & P0 `vscode.*` APIs** (`T040`–`T044` on `phase-3/extension-host-and-lsp`) will implement:
- `T040`: OS IPC transport (Windows Named Pipes / Unix Domain Sockets) + Extension Host process watchdog
- `T041`: Embedded JS/TS Extension Host runtime executing real CommonJS/ESM VS Code extensions
- `T042`: JS `vscode` API shim (`commands`, `window`, `workspace`, `languages`, `env`, `extensions`, `l10n`) wired over `oxide-rpc`
- `T043`: Workbench `MainThread*` P0 RPC handlers
- `T044`: Native LSP 3.17 client & `vscode-languageclient` integration (`rust-analyzer`, `prettier`, `eslint`)
