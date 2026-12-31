# Phase 18 Handoff: Antigravity Live `jetski-frame` Fix, VS Code Consolas Terminal & Side-by-Side Split Groups, and Source Control Parity (`T139`–`T141`)

> **Date**: 2026-12-31
> **Integration Branch**: `phase-18/antigravity-terminal-and-scm-polish` -> merged `--no-ff` into `master`
> **Verification Status**: `cargo fmt --all -- --check` PASS | `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings` PASS (0 warnings) | `cargo check --workspace --no-default-features --offline` PASS | `cargo test --workspace --all-features --offline` PASS (**129 passed, 0 failed**)

---

## 1. Objectives Delivered

### `T139` — Fix Antigravity Stuck `"Setting up Antigravity server..."`, WebView2 `page_ready` Queue & Windows Verbatim Path Normalization
- **Root Cause Fixed (`crates/oxide-ext-host/src/js_shim.rs`)**:
  - After `agy.exe --hub` reported `READY`, Antigravity's `bX`/`dX` startup handshake called `vscode.env.asExternalUri(Uri.parse("http://127.0.0.1:<PORT>"))`, which was missing from `js_shim.rs` and threw `TypeError` before `renderJetskiIframe` could swap out the loading screen.
  - Implemented `vscode.env.asExternalUri(uri)` and upgraded `vscode.env.openExternal(uri)` to launch validated `http://`/`https://`/`mailto:` URLs in the OS default browser (enabling OAuth sign-in flows).
  - Verified live in `real_installed_store_extensions_activate_cleanly_when_present`: `google.google-antigravity` now transitions past `"Setting up Antigravity server..."` to `html_version=2` (26,694 bytes, `has_jetski_iframe=true`, `[Jetski] Loading iframe URL: http://127.0.0.1:<PORT>/...`) in ~1 second!
- **Zero-Drop WebView2 IPC Queue (`crates/oxide-workbench/src/ui/native_webview.rs`)**:
  - Added `page_ready` handshake (`__oxide_internal: "page_ready"`), `pending_messages` buffer, `Cache-Control: no-store`, and JS error logging so host->WebView `postMessage` calls are never lost during initial WebView2 load or `html_version` reloads.
- **Clean Windows Paths (`crates/oxide-workbench/src/workbench.rs`, `crates/oxide-cli/src/main.rs`)**:
  - Added `normalize_fs_path()` stripping Windows `\\?\` and `\\?\UNC\` verbatim prefixes returned by `fs::canonicalize()`, eliminating both `PS Microsoft.PowerShell.Core\FileSystem::\\?\...` in PowerShell prompts and `--add-dir=//?/...` in Antigravity CLI flags.

### `T140` — VS Code Consolas Terminal Typography, ANSI Cell Colors, Direct Interactive PTY & True Side-by-Side Split Terminal Groups
- **Crisp VS Code Windows Monospace Typography (`crates/oxide-workbench/src/ui/fonts.rs`)**:
  - Prioritized static Regular `Consolas` (`C:\Windows\Fonts\consola.ttf`) on Windows — matching VS Code's exact default Windows terminal/editor font instead of Windows 11's variable-font `CascadiaMono.ttf` outline.
- **Per-Cell VT100 ANSI Color Spans (`crates/oxide-workbench/src/contrib/terminal.rs`)**:
  - Added `TerminalColor` (`Default`, `Indexed(u8)`, `Rgb(u8, u8, u8)`) and `TerminalCellSpan` runs in `TerminalSnapshot::styled_lines`, mapped to authentic VS Code Dark Modern 16/256/RGB ANSI colors.
- **True Side-by-Side Split Terminal Groups (`crates/oxide-workbench/src/ui/terminal_groups.rs`, `app.rs`)**:
  - Built `TerminalGroupManager` mirroring `microsoft/vscode/src/vs/workbench/contrib/terminal/browser/terminalGroupService.ts` & `terminalTabsList.ts`:
    - `+` (`New Terminal`) creates a new standalone `TerminalGroup`.
    - `Split Terminal` (`Ctrl+Shift+5`, toolbar icon, or hover Split icon) splits side-by-side **inside the SAME `TerminalGroup`** with draggable 5px `#0078D4` vertical Sashes between panes (double-click equalizes) and VS Code vertical tree connectors (`┌`, `├`, `└`) in the Terminal Tabs List.
    - Clicking Trash kills only that individual split pane while preserving sibling panes in the group.
- **Direct Interactive xterm-style Keyboard Input (`crates/oxide-workbench/src/ui/app.rs`)**:
  - Replaced the separate fake bottom input bar with direct keyboard forwarding on focused terminal panes (UTF-8 typing, Paste, Enter, Backspace, Tab completion, Up/Down arrow history, `Ctrl+C`/`D`/`L`/`Z`), dynamic OS PTY `rows × cols` resizing, and live cursor rendering.

### `T141` — Authentic VS Code Source Control Panel Parity
- **Git Operations (`crates/oxide-workbench/src/contrib/git.rs`)**:
  - Added `unstage_all()`, `discard_all()`, `commit_amend()`, `pull()`, and `push()` plus VS Code-style Smart Commit auto-staging when committing with unstaged changes and no staged files.
- **Exact VS Code Source Control UI (`crates/oxide-workbench/src/ui/app.rs`, `git_pro_view.rs`, `icons.rs`)**:
  - Added official `@vscode/codicons` `Remove` (`0xEB3B`, `-`) icon for Unstage.
  - Rebuilt `render_git_panel` edge-to-edge: clean `Source Control` header (`...`), collapsible `v Changes` bar with `Pull` / `Checkout Branch` / `Commit ✓` / `Refresh ↻` / `...` toolbar, branch-aware `Message (Ctrl+Enter to commit on "<branch>")` input, full-width `#0078D4` Split Primary Commit button (`[ ✓ Commit | v ]` with `Commit`, `Commit & Push`, `Commit & Sync`, `Commit (Amend)` dropdown), collapsible `v Staged Changes` & `v Changes` lists with rounded count pills, hover section actions (`-` Unstage All, `Discard All`, `+` Stage All), crisp bright-filename + dimmed-path rows with right-click SCM file context menu, and a **draggable 5px horizontal `#0078D4` Sash** resizing `Changes` vs bottom `v Graph` + `> Git History`.

---

## 2. Verification Evidence

- `cargo fmt --all -- --check`: **PASS**
- `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings`: **PASS (0 warnings)**
- `cargo check --workspace --no-default-features --offline`: **PASS**
- `cargo test --workspace --all-features --offline`: **PASS (129 passed, 0 failed)**:
  - `oxide-base`: 6 passed
  - `oxide-editor`: 14 passed
  - `oxide-ext-converter`: 6 passed
  - `oxide-ext-host`: 4 passed
  - `oxide-platform`: 12 passed
  - `oxide-rpc`: 3 passed
  - `oxide-workbench` (lib): 81 passed (incl. live `google.google-antigravity` `jetski-frame` transition, `split_pane_joins_same_group_and_tree_connectors_match_vscode`, `pty_key_encoder_emits_standard_vt100_sequences`)
  - `oxide-workbench` (`phase6_certification`): 3 passed
