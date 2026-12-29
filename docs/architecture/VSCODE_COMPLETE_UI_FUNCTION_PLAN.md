# OxideCode Complete VS Code UI Functional Parity Plan (Phase 9)

> **Reference Source**: Clean-room architectural & behavioral study of open-source `microsoft/vscode` (`d:\Other Proj\vscode-ref`, MIT License) — zero verbatim code copying, 100% pure safe Rust (`#![forbid(unsafe_code)]`) over `eframe`/`egui` GPU rendering.
> **Governing ADR**: [ADR-0019](file:///d:/Other%20Proj/rust-vscode/docs/adr/0019-vscode-ui-functional-parity-architecture.md)
> **Task Tracker**: [TASKS.md](file:///d:/Other%20Proj/rust-vscode/TASKS.md) (`T100`–`T108`)

---

## 1. Objective

Deliver **function-by-function interactive UI parity** with open-source Visual Studio Code (`microsoft/vscode`) inside OxideCode's lightweight single-binary Rust shell (`~17 MB`, zero Chromium/Electron bloat), tackling every UI subsystem sequentially across dedicated feature branches (`phase-9/T100..T108`) merged via `--no-ff` into `phase-9/vscode-ui-functional-parity` and `master`.

---

## 2. Subsystem-by-Subsystem Execution Roadmap

| Task ID | Branch | `microsoft/vscode` Reference Source | OxideCode Target Module(s) | Functional Acceptance Criteria |
| :--- | :--- | :--- | :--- | :--- |
| **`T100`** | `phase-9/T100-plan-adr0019-and-tokens` | `extensions/theme-defaults/themes/{dark,light}_modern.json` | `themes.rs`, `ui/theme_bridge.rs`, `docs/adr/0019-...md` | Full semantic token coverage (`statusBarItem.remoteBackground`, `editorLineNumber.*`, `editorGutter.{added,modified,deleted}Background`, `editor.findMatchBackground`, `editorWidget.background`, `inputOption.active*`, `settings.modifiedItemIndicator`, `welcomePage.tileBackground`) + unit tests. |
| **`T101`** | `phase-9/T101-editor-find-replace-widget` | `src/vs/editor/contrib/find/browser/findWidget.ts` | `ui/find_widget.rs`, `ui/app.rs` | Top-right floating Find & Replace widget (`Ctrl+F` / `Ctrl+H`), expandable Replace row, `Aa` Case / `ab` Whole Word / `.*` Regex toggles, live `"i of N"` / `"No results"` counter, Prev/Next navigation (`Enter`/`Shift+Enter`/`F3`/`Shift+F3`), Replace & Replace All with Undo support, match highlights in code editor, `Esc` dismiss + unit tests. |
| **`T102`** | `phase-9/T102-unified-quick-access-router` | `src/vs/workbench/contrib/codeEditor/browser/quickaccess/{gotoLine,gotoSymbol}QuickAccess.ts`, `commandsQuickAccess.ts` | `ui/quick_access.rs`, `ui/app.rs` | Unified prefix-routed Quick Access modal: Files (`Ctrl+P`), `>` Commands (`Ctrl+Shift+P`), `:` Go to Line/Column (`Ctrl+G`, e.g. `:42:5`), `@` Go to Symbol in Editor (`Ctrl+Shift+O`), `#` Workspace Symbols (`Ctrl+T`), `?` Help; full `Up`/`Down`/`Enter`/`Esc` keyboard navigation; working Back/Forward editor location stack (`Alt+Left`/`Alt+Right` + Title Bar `← →`) + unit tests. |
| **`T103`** | `phase-9/T103-explorer-context-menu-and-file-ops` | `src/vs/workbench/contrib/files/browser/views/explorerView.ts`, `fileActions.ts` | `ui/explorer_view.rs`, `ui/app.rs` | Filter-on-type search box in Explorer, full right-click context menu (`Open`, `Open to the Side`, `New File`, `New Folder`, `Rename (F2)`, `Delete`, `Copy Path`, `Copy Relative Path`, `Reveal in File Explorer`), inline rename input, delete confirmation dialog, Git status letters (`M`/`A`/`U`/`D`) painted on file rows, and clickable Outline symbols jumping directly to lines + unit tests. |
| **`T104`** | `phase-9/T104-editor-tabs-split-and-diff-viewer` | `src/vs/workbench/browser/parts/editor/{editorGroupView,tabsTitleControl}.ts`, `src/vs/editor/browser/widget/diffEditor/diffEditorWidget.ts` | `ui/diff_view.rs`, `ui/app.rs` | Tab right-click context menu (`Close`, `Close Others`, `Close to the Right`, `Close Saved`, `Close All`, `Pin/Unpin`, `Copy Path`, `Split Right`), middle-click close, dirty dot (`●`) -> `×` hover, real **Side-by-Side Split Editor** (`Ctrl+\` & Split icon) with independent active file, and authentic **Side-by-Side / Inline Git Diff Viewer** (`Compare with HEAD`) backed by `oxide-editor::compute_line_diff` + unit tests. |
| **`T105`** | `phase-9/T105-interactive-statusbar-and-notifications-center` | `src/vs/workbench/browser/parts/statusbar/statusbarPart.ts`, `src/vs/workbench/browser/parts/notifications/notificationsCenter.ts` | `ui/notifications_center.rs`, `ui/app.rs` | Official `#0078D4` Remote pill on far left, live tracked `Ln X, Col Y` clicking into `:` Go to Line, interactive `Spaces: N` indent picker (2/4/8), interactive `LF`/`CRLF` EOL converter, clickable `UTF-8` encoding & Language Mode picker, and clickable Notifications Bell with unread count opening the full **Notification Center Drawer** (history, Do Not Disturb, Dismiss, Clear All) + unit tests. |
| **`T106`** | `phase-9/T106-settings-editor2-and-keybindings-ui` | `src/vs/workbench/contrib/preferences/browser/{settingsEditor2,settingsLayout,keybindingsEditor}.ts` | `ui/settings_view.rs`, `ui/app.rs` | Authentic **Settings Editor 2** (`Ctrl+,`): live search bar (`@modified` filter), `User | Workspace` tabs, 200px left Table of Contents (`Commonly Used`, `Text Editor`, `Workbench`, `Terminal`, `Features`, `Extensions`), modified-indicator stripe + Reset button, and **"Open Settings (JSON)"** live JSON editor; plus searchable **Keyboard Shortcuts Editor** (`Ctrl+K Ctrl+S`) with keycap badges and click-to-execute + unit tests. |
| **`T107`** | `phase-9/T107-editor-ergonomics-gutter-hover-and-autocomplete` | `src/vs/editor/contrib/{folding,hover,suggest,comment,linesOperations,bracketMatching}` | `ui/editor_widgets.rs`, `ui/app.rs` | Active-line highlight + active line-number color (`#CCCCCC` vs `#6E7681`), **Git Gutter Diff Bars** (`#2EA043` added / `#0078D4` modified / `#F85149` deleted), **Code Folding** chevrons backed by `oxide-editor::compute_folding_ranges`, **Line Operations** (`Ctrl+/` toggle comment, `Alt+Up/Down` move line, `Shift+Alt+Down` duplicate line, `Ctrl+Shift+K` delete line), **Inline Autocomplete Popup** (`Ctrl+Space` with Up/Down/Enter/Tab insertion), and **Diagnostic Squiggles + Hover Tooltip** + unit tests. |
| **`T108`** | `phase-9/T108-menus-terminal-search-and-release-verify` | `src/vs/workbench/contrib/{terminal,search,welcomeGettingStarted}` | `ui/app.rs`, `docs/handoff/0010-...md`, `HANDOFF.md`, `TASKS.md` | Complete wiring of all 8 Title Bar menus (`File..Help`), interactive Breadcrumb path & symbol dropdowns, ANSI color rendering + Clear/Kill actions in Integrated Terminal, full `cargo fmt` + `cargo clippy --all-features -- -D warnings` + `--no-default-features` + full test suite + stripped release binary build & final handoff. |

---

## 3. Non-Negotiable Quality Gates (Per Task)

Every single task (`T100`–`T108`) MUST pass:
1. `#![forbid(unsafe_code)]` and zero `.unwrap()` / `.expect()` outside `#[cfg(test)]`.
2. Unit tests covering every new pure state machine / parser / transform.
3. `cargo fmt --all -- --check`
4. `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings`
5. `cargo check --workspace --no-default-features --offline`
6. `cargo test --workspace --all-features --offline`
7. Dedicated task branch merged `--no-ff` into `phase-9/vscode-ui-functional-parity` -> `master` and pushed to `origin`.
