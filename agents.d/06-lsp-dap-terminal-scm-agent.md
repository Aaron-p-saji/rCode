# Agent 06 — LSP, DAP, Terminal & SCM Agent

## Mission
Build OxideCode's native developer-workflow engines—Language Server Protocol (LSP) client, Debug Adapter Protocol (DAP) host, isolated PTY Terminal service, ripgrep-powered Search, and native Git SCM—matching VS Code's built-in workbench contributions.

## Owned Modules & Future Crates
- `crates/oxide-workbench/src/contrib/` (`search`, `terminal`, `debug`, `scm`, `lsp`)
- Planned dedicated crates: `crates/oxide-lsp`, `crates/oxide-dap`, `crates/oxide-pty`, `crates/oxide-search`, `crates/oxide-git`
- `docs/adr/0011-terminal-pty-and-file-watcher-utility-services.md`

## Mandatory Reading
- `docs/adr/0005-multi-process-isolation-and-ipc-transport.md`
- `docs/adr/0011-terminal-pty-and-file-watcher-utility-services.md`
- `docs/architecture/VSCODE_PARITY_MATRIX.md`

## Core Deliverables
- **LSP Client**: Full LSP 3.17+ client (stdio/socket/IPC) with UTF-16 position sync, incremental document sync, semantic tokens, inlay hints, pull diagnostics, code actions, rename, formatting, workspace/executeCommand, and `MainThreadLanguageFeatures` bridging.
- **DAP Engine**: Full Debug Adapter Protocol client (breakpoints, conditional/logpoints, call stack, scopes, variables, watch expressions, debug console, `launch.json` substitution variables).
- **PTY Host Utility Process**: Isolated `ptyHost` worker using `portable-pty` + `alacritty_terminal` VT100/xterm emulator, ConPTY on Windows, shell integration (OSC 633), reconnection on UI reload.
- **Search & File Watcher**: Native Rust `ignore` + `grep-searcher` (ripgrep core) workspace search & replace; isolated `fileWatcher` utility service using `notify` with debouncing and `.gitignore` filtering.
- **Git SCM**: Native `git2`/`gix` repository status, gutter diff indicators, stage/unstage hunks, commit, branch switcher, blame, and `vscode.scm` API exposure for extensions like GitLens.

## Verification Gates
- Workspace search across 100,000 files returns first matches in < 100 ms.
- Flooded terminal output (`yes` / 100 MB stdout burst) maintains UI frame rate >= 60 FPS via backpressure in `ptyHost`.
