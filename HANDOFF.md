# OxideCode Live Session Handoff (`HANDOFF.md`)

> **Last Updated**: 2026-12-29
> **Active Phase**: **Phase 1 COMPLETE — Awaiting User Testing & Approval Gate before Phase 2**
> **Current Owner**: Handed off to User for Phase 1 Verification (`T015`, `T020`–`T026`)
> **Snapshot Archive**:
> - [`0001-phase0-foundation-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0001-phase0-foundation-handoff.md)
> - [`0002-phase1-core-editor-and-tier0-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0002-phase1-core-editor-and-tier0-handoff.md)

---

## 1. Current State Summary

Both **Phase 0 (Governance, Architecture & Layered Foundation)** and **Phase 1 (Core Editor Parity & Tier 0/1 Native Extensions)** have been implemented across dedicated feature branches, merged via `--no-ff` into `master`, and prepared for user testing:

- **Phase 0 Branches Merged**: `phase-0/core-layers`, `phase-0/extension-converter-and-cli`.
- **Phase 1 Branches Merged (`phase-1/core-editor-and-tier0` -> `master`)**:
  - `phase-1/T020-piece-tree-rbtree` — Balanced Red-Black `PieceTreeTextBuffer` + `O(log N)` UTF-16 index + streaming `PieceTreeBuilder`.
  - `phase-1/T021-multi-cursor-and-lang-config` — `MultiCursorState` (`Ctrl+D`, auto-closing/surrounding pairs, word motion) + JSONC `LanguageConfiguration`.
  - `phase-1/T022-decorations-folding-diff` — `DecorationStore`, `FoldingModel`, soft-wrap `ViewModel`, Myers O(ND) line & char diff.
  - `phase-1/T023-dual-syntax-highlighter` — Tree-sitter scope mapper + pure-Rust TextMate `.tmLanguage.json` incremental tokenizer + `ThemeScopeMatcher`.
  - `phase-1/T024-virtual-file-service` — Scheme-dispatched `FileService` (`file://` atomic saves, `untitled:`, UTF-8/UTF-16 BOM detection).
  - `phase-1/T025-tier0-asset-compiler` — AOT Tier 0 compiler (themes with `include` inheritance, icon themes, grammars, snippets, lang configs) + live `OxideWorkbench` mounting.
  - `phase-1/T026-extension-pack-dag-resolver` — Transitive `extensionPack` / `extensionDependencies` cycle-safe DAG resolver + `--with-deps` + `POST /v1/extensions/pull-pack`.

---

## 2. Verification Status & User Testing Checklist (Phase 1 Gate)

- **Verified Passing (Rust `1.101.0` `x86_64-pc-windows-msvc`, 0 errors / 0 warnings)**:
  - `cargo check --workspace --all-targets` — **PASS** (all 8 crates)
  - `cargo clippy --workspace --all-targets -- -D warnings` — **PASS** (all 8 crates)
  - `cargo fmt --all -- --check` — **PASS**
- **Pending Host Linker (`link.exe`)**:
  - `cargo test --workspace` compiled all crates and failed only at linking (`linker link.exe not found` inside sandbox / requires Visual Studio C++ Build Tools `Desktop development with C++` on Windows).

Once `link.exe` (Visual Studio C++ Build Tools) is available in your shell, run:

```powershell
# 1. Run all unit & differential fuzz tests across all 8 crates
cargo test --workspace

# 2. Smoke-test Direct Open VSX Extension Pull & Tier 0 AOT Compilation
cargo run -p oxide-cli -- ext pull dracula-theme.theme-dracula
cargo run -p oxide-cli -- ext pull PKief.material-icon-theme
cargo run -p oxide-cli -- ext list

# 3. Smoke-test Direct HTTP Handler API
cargo run -p oxide-cli -- ext serve --bind 127.0.0.1:7842
```

---

## 3. Next Phase (Blocked Pending User Approval)
Upon your approval of Phase 1, the next phase is **Phase 2 — GPU Workbench Shell (GPUI) & Essential Developer Workflow** (`T030`–`T036` on `phase-2/gpu-workbench-and-dev-workflow`):
- `T030`: `gpui` + `taffy` desktop shell behind `oxide-workbench::ui`
- `T031`: GPU `EditorView` (virtualized lines, gutter, multi-cursor carets, squiggles)
- `T032`: Command Palette (`QuickPick`), Explorer TreeView, Settings UI, Notifications
- `T033`: Isolated `fileWatcher` utility worker (`notify`)
- `T034`: Native Ripgrep Workspace Search (`grep-searcher` + `ignore`)
- `T035`: Isolated `ptyHost` utility worker (`portable-pty` + `alacritty_terminal`)
- `T036`: Native Git SCM (`gix`) & SQLite `StorageService`
