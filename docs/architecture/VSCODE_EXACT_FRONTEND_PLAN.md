# OxideCode Phase 10 Plan — Exact `microsoft/vscode` Frontend & Native UX

> **Governing ADR**: [ADR-0020](file:///d:/Other%20Proj/rust-vscode/docs/adr/0020-codicon-seti-fonts-and-exact-vscode-frontend.md)
> **Clean-Room Source Reference**: `d:\Other Proj\vscode-ref` (`microsoft/vscode`, MIT)
> **Task Tracker**: [TASKS.md](file:///d:/Other%20Proj/rust-vscode/TASKS.md) (`T110`–`T116`)

---

## 1. Core Gaps Identified & Addressed

| User Requirement | Authentic `microsoft/vscode` Implementation | OxideCode Phase 10 Solution |
| :--- | :--- | :--- |
| **Exact VS Code icons & file icons (not approximations)** | `@vscode/codicons` (`codicon.ttf`, 500+ icons) + `extensions/theme-seti` (`seti.woff` + `vs-seti-icon-theme.json`) | **`T110`**: Embed MIT `codicon.ttf` (146 KB) + lossless `seti.ttf` (55 KB) directly into `egui::FontDefinitions` (`ui/fonts.rs`) + load native OS `Segoe UI` & `Cascadia Mono`/`Consolas` dynamically (0 KB bloat). Render real Codicon & Seti glyphs everywhere. |
| **Exact VS Code spacing, typography & flat widgets** | `dark_modern.json` + `workbench.css` (`Segoe UI` 13px, 22px tree rows, 35px title/tab bars, 22px status bar, flat `#313131` inputs with `#0078D4` focus ring, ZERO native dropdown widgets in Status Bar) | **`T111`**: Overhaul `theme_bridge.rs` + `app.rs` spacing, padding, active focus borders, flat buttons, and crisp 1px `#2B2B2B` dividers. |
| **Click `master` → Create/Switch Branch Popup & all Status Bar Quick Picks** | `extensions/git/src/commands.ts` (`git.checkout`: `+ Create new branch...`, `+ Create new branch from...`, local/remote branches) + `editorStatus.ts` (Quick Picks for Indentation, Encoding, EOL, Language, Color Theme with live preview, Remote) | **`T112`**: Remove ALL `ComboBox` widgets from Status Bar. Build `ui/quick_pick_popups.rs` + add `list_branches`, `checkout_branch`, `create_branch`, `fetch` to `GitScmService`. Every Status Bar item opens its real VS Code Quick Pick at top-center! |
| **Debounced Search (NO "Find" button) + exact VS Code Search spacing** | `src/vs/workbench/contrib/search/browser/{searchView,searchWidget}.ts` (220ms debounced on-type background search, expandable Replace chevron, inline `Aa`/`ab`/`.*` & `AB` toggles, `...` `files to include` / `files to exclude`, collapsible file tree results) | **`T113`**: Build `ui/search_view.rs` with zero "Find" button, non-blocking background search thread with stale-query cancellation, subtle progress bar, include/exclude glob filters, inline Codicon toggles, and grouped collapsible results. |
| **Remove "Oxide Chat"; host Antigravity & Claude Code in Secondary Side Bar** | `src/vs/workbench/browser/parts/auxiliarybar/auxiliaryBarPart.ts` (collapsed by default, hosts extension-contributed view containers & WebView Views) | **`T114`**: Delete `"Oxide Assistant"` / `"Oxide Chat"` completely. Build `ui/auxiliary_bar.rs` implementing VS Code's `AuxiliaryBarPart` with extension-contributed view hosting + native **Antigravity** and **Claude Code** agent slots/connectors. |
| **Full Codicon + Seti polish across SCM, Explorer, Panel, Welcome & Extensions** | `scmViewPane.ts`, `explorerView.ts`, `panelPart.ts`, `gettingStarted.ts` | **`T115`**: Upgrade Source Control (collapsible Staged/Changes + hover Codicons: Open File, Discard, Stage, Unstage), Explorer (real Seti file icons + Codicon folders), Panel tabs/actions, and Welcome screen. |
| **Certification, Handoff & Release Build** | Workspace verification gates | **`T116`**: Full `fmt`, `clippy --all-features -- -D warnings`, headless `--no-default-features`, full `cargo test`, Phase 10 handoff, `--no-ff` merge to `master`, push to `origin`, stripped release build. |
