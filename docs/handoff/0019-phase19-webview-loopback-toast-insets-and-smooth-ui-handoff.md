# Phase 19 Handoff: Loopback `127.0.0.1` WebView2 Origin Fix, Toast Visibility Around Sidebars/WebViews & Zero-Lag Cached UI + Smooth Header Menus (`T142`–`T144`)

> **Date**: 2027-01-01
> **Integration Branch**: `phase-19/antigravity-origin-toast-and-smooth-ui` -> merged `--no-ff` into `master`
> **Verification Status**: `cargo fmt --all -- --check` PASS | `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings` PASS (0 warnings) | `cargo check --workspace --no-default-features --offline` PASS | `cargo test --workspace --all-features --offline` PASS (**131 passed, 0 failed**)

---

## 1. Objectives Delivered

### `T142` — Local Loopback `127.0.0.1` WebView2 Host Server (`frame-ancestors` & `isAllowedExtensionOrigin` Fix)
- **Root Cause Fixed**: `agy.exe` serves its Jetski iframe with `Content-Security-Policy: frame-ancestors 'self' http://localhost:* https://localhost:* http://127.0.0.1:* https://127.0.0.1:* vscode-webview: vscode-file:` and enforces `isAllowedExtensionOrigin()`, which rejected `http://oxide-webview.localhost` and caused `"Couldn't load this view"` after 15s connect timeout.
- **Implementation (`crates/oxide-workbench/src/ui/native_webview.rs`, `crates/oxide-ext-host/src/js_shim.rs`)**:
  - Added a pure `#![forbid(unsafe_code)]` loopback-only (`127.0.0.1:0`) HTTP/1.1 server inside `NativeWebviewHost` serving `/__host/<handle>` (rewriting `asWebviewUri` script/style assets onto same-origin `http://127.0.0.1:<port>/__res/...`) and `/__res/<encoded>` strictly gated by `WebviewResourcePolicy`, `Cache-Control: no-store`, and `Access-Control-Allow-Origin: *`.
  - Updated `cspSource` in `js_shim.rs` to allow `http://127.0.0.1:* http://localhost:*`.
  - Cached prepared WebView HTML & `resource_roots` by `(html_version, theme.id)` so `sync_frame` performs zero redundant string/Vec rebuilds on mouse-move frames.

### `T143` — Fix Toast Notifications Hidden Behind Open Secondary Side Bar / WebView2
- **Implementation (`crates/oxide-workbench/src/ui/notifications_center.rs`, `crates/oxide-workbench/src/ui/app.rs`)**:
  - Added `compute_toast_safe_insets(screen, right_sidebar_width, active_webview_rect)` and passed live sidebar + active WebView2 bounds from `render_notifications()`.
  - Floating toasts automatically offset to the left of an open right-side sidebar / WebView2 panel (or above a Bottom-Panel-docked WebView2) with wrapped text and shadow so toasts are never sliced off or occluded behind native Win32 child HWNDs.

### `T144` — Zero-Lag Cached UI & Instant Smooth Header Menus (`File..Help`)
- **Root Cause Fixed**: On every single mouse-move frame, `app.rs` previously invoked `discover_extension_activity_containers` ~8×/frame (~25–30 synchronous `package.json` disk reads + JSON parses/frame), cloned `ColorTheme` and recompiled all TextMate `ThemeScopeMatcher` rules from JSON + rebuilt egui `Visuals`, cloned all `LoadedExtension` manifests via `list_extensions().len()`, and cloned 27 KB WebView HTML strings in `auxiliary_bar.rs`.
- **Implementation (`oxide-ext-host/src/supervisor.rs`, `settings_store.rs`, `webview.rs`, `auxiliary_bar.rs`, `menus.rs`, `app.rs`)**:
  - Added lock-free `AtomicU64` `extensions_revision()` + zero-clone `extension_count()` on `ExtensionHostSupervisor`, `revision()` on `SettingsStore`, and zero-clone `panel_count()` on `WebviewPanelStore`.
  - Cached `ExtensionActivityContainer` discovery, `ExtensionEditorContextEntry` discovery, `AuxiliaryBarState` extension views, and `(ColorTheme, ResolvedUiPalette, ThemeScopeMatcher)` in O(1) revision caches — dropping per-frame disk I/O, JSON parsing, TextMate recompilation, and manifest cloning to **zero**.
  - Upgraded `HeaderMenuBarState::render_buttons` & `render_dropdown` (`ui/menus.rs`) with direct pointer-rect hit-testing for instant zero-stutter hover switching across `File | Edit | Selection | View | Go | Run | Terminal | Help`, immediate `request_repaint()` on switch, persisted `submenu_y` anchoring (fixing submenu vertical jumping), and clean dismissal when hovering non-submenu items.

---

## 2. Verification Evidence

- `cargo fmt --all -- --check`: **PASS**
- `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings`: **PASS (0 warnings)**
- `cargo check --workspace --no-default-features --offline`: **PASS**
- `cargo test --workspace --all-features --offline`: **PASS (131 passed, 0 failed)**:
  - `oxide-base`: 6 passed
  - `oxide-editor`: 14 passed
  - `oxide-ext-converter`: 6 passed
  - `oxide-ext-host`: 4 passed
  - `oxide-platform`: 12 passed
  - `oxide-rpc`: 3 passed
  - `oxide-workbench` (lib): 83 passed (incl. `loopback_server_serves_webview_html_and_enforces_resource_policy`, `toast_insets_clear_right_sidebar_and_bottom_webview`, and live `google.google-antigravity` `jetski-frame` transition)
  - `oxide-workbench` (`phase6_certification`): 3 passed
