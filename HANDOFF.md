# OxideCode Live Session Handoff (`HANDOFF.md`)

> **Last Updated**: 2026-12-30
> **Active Phase**: **ALL PHASES (0–13) COMPLETE — Window Drag/Sharpness Polish, Exact Bottom Panel Sash & Full Built-In Free Native Rust GitLens Pro Verified**
> **Snapshot Archive**:
> - [`0001-phase0-foundation-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0001-phase0-foundation-handoff.md)
> - [`0002-phase1-core-editor-and-tier0-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0002-phase1-core-editor-and-tier0-handoff.md)
> - [`0003-phase2-workbench-and-dev-workflow-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0003-phase2-workbench-and-dev-workflow-handoff.md)
> - [`0004-phase3-extension-host-and-lsp-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0004-phase3-extension-host-and-lsp-handoff.md)
> - [`0005-phase4-tier4-dap-secrets-and-tasks-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0005-phase4-tier4-dap-secrets-and-tasks-handoff.md)
> - [`0006-phase5-webviews-notebooks-and-ai-mcp-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0006-phase5-webviews-notebooks-and-ai-mcp-handoff.md)
> - [`0007-phase6-remote-certification-and-release-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0007-phase6-remote-certification-and-release-handoff.md)
> - [`0008-phase7-vscode-ui-parity-and-marketplace-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0008-phase7-vscode-ui-parity-and-marketplace-handoff.md)
> - [`0009-phase8-vscode-pixel-ui-redesign-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0009-phase8-vscode-pixel-ui-redesign-handoff.md)
> - [`0010-phase9-complete-vscode-ui-parity-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0010-phase9-complete-vscode-ui-parity-handoff.md)
> - [`0011-phase10-exact-vscode-frontend-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0011-phase10-exact-vscode-frontend-handoff.md)
> - [`0012-phase11-window-chrome-and-sidebar-fixes-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0012-phase11-window-chrome-and-sidebar-fixes-handoff.md)
> - [`0013-phase12-settings-extensions-and-polish-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0013-phase12-settings-extensions-and-polish-handoff.md)
> - [`0014-phase13-window-polish-and-native-gitlens-pro-handoff.md`](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0014-phase13-window-polish-and-native-gitlens-pro-handoff.md)

---

## 1. Completed Milestones Summary (Phases 0–13 on `master`)

- **Phase 0–1**: Layered 8-crate Rust workspace (`#![forbid(unsafe_code)]`), balanced Red-Black `PieceTreeTextBuffer` + UTF-16 index, Multi-cursor, Decorations, Folding, Diff, Dual TextMate/Tree-sitter Highlighter, Virtual `FileService`, Universal `.vsix` -> `.rvx` 6-Tier Converter, Tier 0 AOT asset compiler, transitive Dependency DAG resolver, and local Direct HTTP Handler API.
- **Phase 2**: GPU Desktop Shell, Ripgrep Workspace Search/Replace, isolated ConPTY/POSIX `PtyHostService` + `vt100`, debounced `FileWatcherService`, `GitScmService`, `redb` `StorageService`, QuickPick, Explorer, and Notifications.
- **Phase 3**: Bidirectional 13-byte binary `RpcPeer` (Named Pipes / UDS / duplex), supervised isolated JS Extension Host (`ProcessJsHostBackend`), CJS + ESM `require/import('vscode')` P0 shim (live verified on real `dracula-theme`, `usernamehw.errorlens`, and `esbenp.prettier-vscode` v12 ESM), `MainThread*` handlers, and pure-Rust LSP 3.17 client (`LspClient` + `LspManager`).
- **Phase 4**: Known-Native Replacement CJS/ESM interceptors (`keytar`, `@vscode/ripgrep`, `node-pty`, `vscode-oniguruma`, `@parcel/watcher`), crash-isolated Tier 4 N-API Sidecar (`SidecarNapiHostBackend`), ChaCha20-Poly1305 AEAD `SecretStorageService` & `AuthenticationService`, native DAP 1.65 client (`DapClient` + `DebugManager`), `TaskService`, `ScmProviderStore`, `TestControllerStore`, and `CommentThreadStore`.
- **Phase 5**: Tier 5 WebView `localResourceRoots` + nonce CSP sandbox (`WebviewResourcePolicy`), live `--vscode-*` CSS theme bridge, `acquireVsCodeApi()` preload, Custom Editors, lossless Jupyter `.ipynb` v4 `NotebookService`, and `AiMcpRegistry` (`vscode.lm`, `vscode.chat`, `vscode.mcp`).
- **Phase 6**: Authenticated TCP binary-RPC headless Remote Server (`oxide remote serve`), WCAG AA Accessibility audit (`a11y.rs`), Golden 6-Tier Extension Compatibility Harness (100% pass rate), 3,200+ adversarial fuzz cases (0 panics), 15k-line PieceTree < 5 ms edit SLA, GitHub Actions multi-OS CI (`.github/workflows/ci.yml`), and stripped LTO release packager (`scripts/package-release.ps1`).
- **Phase 7–9**: Live Open VSX Extensions Marketplace, frameless Dark Modern desktop shell, Floating Find & Replace, Unified Quick Access (`>`/`:`/`@`/`#`/`?`), Explorer Filter/Context Menus/F2 Rename/Outline, Split Editor & Git Diff Viewer, Settings Editor 2 & Keybindings Editor, Git Gutter Diff Bars, Code Folding, and Inline Autocomplete.
- **Phase 10**: **Exact `microsoft/vscode` Frontend (`T110`–`T116`)** ([0011-phase10-exact-vscode-frontend-handoff.md](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0011-phase10-exact-vscode-frontend-handoff.md), [ADR-0020](file:///d:/Other%20Proj/rust-vscode/docs/adr/0020-codicon-seti-fonts-and-exact-vscode-frontend.md)): Official MIT `@vscode/codicons` (`codicon.ttf`) & Seti File Icons (`seti.ttf`) + runtime OS `Segoe UI`/`Cascadia Mono` font loader (`ui/fonts.rs`), top-center VS Code Quick Pick Popups (`ui/quick_pick_popups.rs`) for Git Branch Checkout/Create (`master` click), live-preview Color Themes, Language/Encoding/EOL/Indentation/Remote (zero Status Bar ComboBoxes), debounced Search (`ui/search_view.rs`, zero Find button, 220ms worker, include/exclude globs) and debounced Extensions Marketplace (`ui/extensions_view.rs`, zero Find button, 300ms debounce), complete removal of `"Oxide Chat"` replaced by VS Code `AuxiliaryBarPart` (`ui/auxiliary_bar.rs`) hosting **Antigravity**, **Claude Code**, and `.rvx` extension views, plus SCM `STAGED CHANGES`/`CHANGES` hover Codicons and Seti file icons throughout Explorer, Tabs, Search, SCM, Welcome, and Quick Open.
- **Phase 11**: **Window Chrome, Minimize/Maximize & Sidebar Width Lock Fixes (`T117`–`T119`)** ([0012-phase11-window-chrome-and-sidebar-fixes-handoff.md](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0012-phase11-window-chrome-and-sidebar-fixes-handoff.md)): Synced against latest `microsoft/vscode` `main` (`19d8695`), fixed Title Bar right-zone vertical clipping (`Layout::right_to_left(Align::Center)` on `UiBuilder`), synced `is_maximized` with OS `viewport().maximized`, guarded minimized `0×0` frames from corrupting persisted panel sizes, excluded top-right window controls from `detect_frameless_resize_dir`, and rebuilt Extensions rows (`68px`/`72px`) to exact `extensionsList.ts` clipped layout.
- **Phase 12**: **Dedicated `settings.json`, Real Extension Icons & README Tab, Manage/Extension Gear Menus & Universal Popup Auto-Dismiss (`T120`–`T124`)** ([0013-phase12-settings-extensions-and-polish-handoff.md](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0013-phase12-settings-extensions-and-polish-handoff.md)): Replaced egui `SidePanel` auto-grow with `.exact_width(...)` + VS Code `#0078D4` hover Sash handles, fixed Title Bar zone overlap & 22px Status Bar alignment, added bottom-left Manage Gear popup menu, wired universal popup auto-dismiss on click-outside/Escape/shortcuts, created persistent User & Workspace `settings.json` store (`ui/settings_store.rs`) with `workbench.colorCustomizations` & dynamic `.rvx` extension settings, decoded real PNG/JPEG extension icons into GPU textures, built the full `Extension: <Name> ×` README/Features/Changelog/Audit tab (`ui/extension_detail.rs`), and added the full VS Code Extension Gear (`⚙`) context menu with live Uninstall & Enable/Disable.
- **Phase 13**: **Window Drag/Sharpness Polish, Exact Bottom Panel Sash & Native Built-In GitLens Pro (`T125`–`T128`)** ([0014-phase13-window-polish-and-native-gitlens-pro-handoff.md](file:///d:/Other%20Proj/rust-vscode/docs/handoff/0014-phase13-window-polish-and-native-gitlens-pro-handoff.md)): Fixed top-drag maximized clipping (native `HTCAPTION` drag without premature `SW_RESTORE`), eliminated drag/unfocus blur (`dithering: false`, `multisampling: 0`, `round_text_to_pixels`, crisp repaint triggers), locked Bottom Panel height with a 5px VS Code `#0078D4` hover Sash & Maximize chevron, and built 100% free native Rust **GitLens Pro** (`contrib/git_pro.rs` + `ui/git_pro_view.rs`): Source Control multi-lane curved Bezier `Graph` + `> GitLens`, Full-Screen `Commit Graph` & Commit Inspector tab (1-click Side-by-Side Diff, Checkout, Branch/Tag Here, Cherry-Pick, Revert), Activity Bar `GitLens` Pro sidebar (9 views: Commits, File History, Line History, Branches, Stashes, Tags/Remotes, Worktrees, Search & Compare, Contributor Insights), and In-Editor Current-Line Blame + Blame Heatmap Gutter persisted in `settings.json`.

---

## 2. Verification & Launch Commands

```powershell
# 1. Run the full 111-test workspace suite:
cargo test --workspace --all-features

# 2. Launch the complete frameless VS Code Dark Modern OxideCode Desktop IDE:
.\target\release\oxide.exe open .
```
