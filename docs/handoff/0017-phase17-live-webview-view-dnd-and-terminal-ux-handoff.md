# Phase 17 Handoff: Native Embedded Extension WebViews (WebView2), Real SVG/PNG Extension Logos, VS Code View Drag-and-Drop Placement & Terminal Tabs List UX (`T136`–`T138`)

> **Date**: 2026-12-30
> **Integration Branch**: `phase-17/live-webview-and-vscode-view-dnd` -> merged `--no-ff` into `master`
> **Verification Status**: `cargo fmt --all -- --check` PASS | `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings` PASS (0 warnings) | `cargo check --workspace --no-default-features --offline` PASS | `cargo test --workspace --all-features --offline` PASS (**127 passed, 0 failed**)

---

## 1. Objectives Delivered

### `T136` — Live Embedded Extension WebViews (`wry` WebView2), `WebviewViewProvider` RPC Bridge, Real SVG/PNG Logos & Antigravity Runtime Fixes
- **True OS Embedded WebViews (`crates/oxide-workbench/src/ui/native_webview.rs`)**:
  - Added `wry = "0.56"` (`os-webview`, native Microsoft Edge WebView2 on Windows, WKWebView on macOS, WebKitGTK on Linux, 100% `#![forbid(unsafe_code)]`) under the `desktop-ui` feature.
  - Built `NativeWebviewHost` mounting a native child WebView (`build_as_child(frame)`) synced frame-by-frame to any extension WebviewView rectangle (whether docked in Primary Side Bar, Secondary Side Bar, or Bottom Panel).
  - Serves extension HTML over the custom protocol `http://oxide-webview.localhost/__host/<handle>` (giving WebView2 a real origin so `localStorage`, CORS, and localhost iframes such as Antigravity's `agy.exe --hub` `http://127.0.0.1:<PORT>` work natively), injects `acquireVsCodeApi()` + live `--vscode-*` CSS theme variables, enforces `WebviewResourcePolicy`, and auto-hides whenever any egui popup, menu, quick pick, modal, snap layout, or drag overlay is open.
- **Complete `WebviewViewProvider` & VS Code JS Shim Expansion (`oxide-ext-host`, `oxide-workbench`)**:
  - Implemented `vscode.window.registerWebviewViewProvider`, `ExtHostWebviews (113)` (`$resolveWebviewView`, `$onMessage`, `$onDidChangeVisibility`, `$onDispose`), and `$initializeWorkspace` across `js_shim.rs`, `process_host.rs`, `supervisor.rs`, `contrib/webview.rs`, and `rpc_handlers.rs`.
  - Fixed both runtime JS errors seen with live `google.google-antigravity`: added full `wrapTextEditor` (`setDecorations`, `edit`, `insertSnippet`, `revealRange`, `selection`/`selections`/`visibleRanges`) and `vscode.FileChangeType = { Changed: 1, Created: 2, Deleted: 3 }` plus 16 standard VS Code enums in `js_shim.rs`.
  - Added VS Code 1.74+ implicit `onView:<id>` activation indexing in `ExtensionHostSupervisor::register_converted`, and eliminated concurrent Extension Host temp bootstrap file truncation races in `process_host.rs` & `sidecar_host.rs` using atomic per-worker sequence IDs.
- **Real Extension SVG/PNG Logos (`crates/oxide-workbench/src/ui/extension_sidebar.rs`)**:
  - Added pure-Rust `resvg = "0.45"` SVG rasterizer (`load_container_icon_texture` + `rasterize_svg_icon`) supporting VS Code's `currentColor` monochrome mask tinting alongside PNG/JPEG/WEBP icons, replacing generated monogram badges with each extension's authentic logo (e.g., Antigravity's `img/logo.svg`).

### `T137` — VS Code `ViewDescriptorService` Reordering & Cross-Workspace Placement
- **Persistent Layout Store (`crates/oxide-workbench/src/ui/view_layout.rs`)**:
  - Modeled directly on `microsoft/vscode/src/vs/workbench/services/views/browser/viewDescriptorService.ts` and `compositeBar.ts`, persisting `ViewContainerLocation` (`Sidebar`, `AuxiliaryBar`, `Panel`) and per-region order to `%APPDATA%/OxideCode/User/views.json`.
- **Drag-and-Drop Reordering & Workspace Placement (`crates/oxide-workbench/src/ui/app.rs`, `icons.rs`)**:
  - Upgraded Activity Bar icons (built-in + `.rvx` extensions) and moved dock tabs to `Sense::click_and_drag()` with crisp 2px `#0078D4` insertion lines for in-bar drag-to-reorder (vertical in Activity Bar, horizontal in Secondary Side Bar).
  - Added cross-workspace `CompositeDragAndDrop` translucent `#0078D4` drop zone overlay allowing any built-in or extension view (including live WebView2 panels) to be dragged and docked into `Primary Side Bar`, `Secondary Side Bar`, or `Bottom Panel` even when collapsed.
  - Added right-click `Move Up`/`Move Down`/`Move Left`/`Move Right`, `Move to Primary Side Bar` / `Secondary Side Bar` / `Bottom Panel`, `Reset Location`, and Command Palette `"View: Reset View Locations"`, plus unified `render_view_container_body` and location-aware `switch_activity`.

### `T138` — VS Code Terminal Tabs List UX (Hover Split/Delete, Process Details Hover Card, Draggable Sash & Drag-to-Reorder)
- **Live PTY Process Metadata (`crates/oxide-workbench/src/contrib/terminal.rs`)**:
  - Added `TerminalProcessInfo` (`id`, `title`, `pid`, `executable`, `command_line`, `cwd`, `alive`, `rows`, `cols`, `shell_integration`) captured directly from `portable_pty::Child::process_id()` and resolved shell executable paths, with `format_command_line(show_detailed)` matching `microsoft/vscode/src/vs/workbench/contrib/terminal/browser/terminalTooltip.ts` 1:1.
- **Interactive Terminal Tabs List (`crates/oxide-workbench/src/ui/app.rs`)**:
  - Added a draggable 6px vertical VS Code `#0078D4` hover Sash between the Terminal output stream and Terminal Tabs List (`ResizeHorizontal` cursor, clamped `92px..48%`, double-click resets to `148px`).
  - Added hover-revealed inline **Split Terminal (`Codicon::SplitRight`)** and **Kill / Delete Terminal (`Codicon::Trash`)** icon buttons per row (killing the specific hovered terminal cleanly), smart label truncation (`Pow...`) so text never collides with hover icons, and drag-to-reorder terminal rows with 2px `#0078D4` insertion lines.
  - Added the authentic dark VS Code **Process Details Hover Card** anchored cleanly to the left of the hovered terminal row displaying Shell Title, `Process ID (PID)`, `Command line`, `Working directory`, `Shell integration: Rich`, and interactive blue `Show Environment Contributions` + `Show Details` / `Hide Details` toggle links.

---

## 2. Verification Evidence

- `cargo fmt --all -- --check`: **PASS**
- `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings`: **PASS (0 warnings)**
- `cargo check --workspace --no-default-features --offline`: **PASS**
- `cargo test --workspace --all-features --offline`: **PASS (127 passed, 0 failed)**:
  - `oxide-base`: 6 passed
  - `oxide-editor`: 14 passed
  - `oxide-ext-converter`: 6 passed
  - `oxide-ext-host`: 4 passed
  - `oxide-platform`: 12 passed
  - `oxide-rpc`: 3 passed
  - `oxide-workbench` (lib): 79 passed (incl. live `google.google-antigravity` WebviewView resolution to 13,480 bytes HTML with 0 JS errors, `webview_view_provider_resolves_html_and_exchanges_bidirectional_messages`, `view_layout_supports_reordering_cross_region_placement_persistence_and_reset`, `terminal_process_info_formats_short_and_detailed_command_line`, and `terminal_list_sash_clamp_and_drag_reorder_work_accurately`)
  - `oxide-workbench` (`phase6_certification`): 3 passed
