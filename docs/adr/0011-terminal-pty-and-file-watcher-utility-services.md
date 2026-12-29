# ADR-0011: Isolated `ptyHost`, `fileWatcher`, and Native Ripgrep Utility Services

- **Status**: Accepted
- **Date**: 2026-12-29
- **Deciders**: LSP/DAP/Terminal/SCM Agent (`agents.d/06-lsp-dap-terminal-scm-agent.md`)
- **Affected Crates**: `crates/oxide-workbench`, future `crates/oxide-pty`, `crates/oxide-search`, `crates/oxide-git`

## Context
VS Code relies on three high-throughput OS-level developer services:
1. **Integrated Terminal** (`ptyHost` utility process + `node-pty` + xterm.js).
2. **Workspace File Watcher** (`fileWatcher` utility process + `@parcel/watcher`).
3. **Workspace Search** (external `ripgrep` binary spawned over stdout JSON).

In OxideCode, we are already in Rust — home of `ripgrep`'s core libraries (`grep-searcher`, `ignore`), `alacritty_terminal`, `portable-pty`, `notify`, and `gix` (gitoxide)!

## Decision
1. **Integrated Terminal (`ptyHost`)**: Run PTY processes in an isolated Rust utility worker using **`portable-pty`** (ConPTY on Windows, POSIX `openpty` on Unix) paired with **`alacritty_terminal`** for VT100/xterm/OSC-633 shell integration state, streaming dirty terminal grids to GPUI with flow-control backpressure so flooded output never drops UI frames.
2. **Workspace File Watcher (`fileWatcher`)**: Run OS watchers (`ReadDirectoryChangesW`, `FSEvents`, `inotify`) via **`notify`** + `ignore` in a dedicated utility process with event coalescing/debouncing and correlated watcher routing (matching VS Code's correlated watcher design).
3. **In-Process / Worker Ripgrep Engine**: Link **`grep-searcher`** + **`ignore`** + **`rayon`** directly in Rust (no external `rg` subprocess spawn overhead!), and also expose it through the Known-Native Replacement Table when extensions import `@vscode/ripgrep`.
4. **Native Git SCM**: Use **`gix`** (pure-Rust gitoxide) with CLI `git` fallback for exotic hooks/signing, powering both the native Source Control sidebar and `vscode.git` API compatibility.

## Alternatives Considered
1. **Shell out to external `rg` and `git` for every keystroke**: Adds process-spawn latency on Windows and breaks hermetically packaged distributions. Linking `grep-searcher` and `gix` natively gives sub-10ms search and instant status diffs.

## Consequences
- **Positive**: Dramatically faster workspace search, zero-flicker GPU terminal rendering, crash-isolated shells, and zero external CLI dependencies for search/watch.
- **Negative**: Requires careful Windows ConPTY edge-case testing (Unicode wide chars, resize events, PowerShell/cmd/WSL shells).
- **Verification**: 100k-file search benchmark (< 100 ms first hit) and terminal flood stress test (>= 60 FPS).
