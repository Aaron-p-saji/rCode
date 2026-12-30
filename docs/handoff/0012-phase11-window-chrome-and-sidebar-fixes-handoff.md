# OxideCode Phase 11 Handoff — `microsoft/vscode` `main` Sync, Frameless Title Bar / Minimize / Maximize & Sidebar Width Lock Fixes (`T117`–`T119`)

> **Date**: 2026-12-30
> **VS Code Reference**: Pulled `https://github.com/microsoft/vscode` `main` (`19d8695`) in `d:\Other Proj\vscode-ref`
> **Integration Branch**: `phase-11/window-chrome-and-sidebar-fixes` (merged `--no-ff` into `master`)

---

## 1. Root Causes Diagnosed & Fixed

| Bug Reported | Root Cause | Exact Fix Delivered |
| :--- | :--- | :--- |
| **Title Bar buttons (`Layout`, `Minimize`, `Maximize`, `Close`) clipped in half at the top** | In [app.rs](file:///d:/Other%20Proj/rust-vscode/crates/oxide-workbench/src/ui/app.rs), `ui.with_layout(Layout::right_to_left(Align::Center), ...)` inside a top-down `UiBuilder` vertically centered 35px buttons around `spacing.interact_size.y / 2` (`9px`) instead of `35 / 2` (`17.5px`), pushing buttons to `y = -8.5..26.5`. | Passed `.layout(Layout::right_to_left(Align::Center))` and `.layout(Layout::left_to_right(Align::Center))` directly on `UiBuilder::new().max_rect(...)` + clipped each zone (`set_clip_rect`) so every Codicon & `46×35` window control aligns squarely inside `y = 0..35`. |
| **Minimize / Maximize / Restore bugs** | (1) `handle_frameless_window_resize` intercepted `primary_pressed()` on top/right 5px borders directly over `Minimize`/`Maximize`/`Close`, firing `BeginResize` instead of clicking the button. (2) Local `self.is_maximized` drifted out of sync with OS `viewport().maximized`. (3) Windows `SW_MINIMIZE` collapsed `screen_rect` to `0×0` for a frame, corrupting persisted `SidePanel` widths. (4) `min_inner_size` was `900×560`, breaking Windows Snap half-screen on 125%/150% DPI displays. | (1) Added `detect_frameless_resize_dir` excluding the top-right `252×35` window controls & layout buttons + regression test. (2) Synced `self.is_maximized` every frame from authoritative `ctx.input(\|i\| i.viewport().maximized)` and unmaximize before `StartDrag` when dragging a maximized title bar. (3) Guarded `eframe::App::update` when minimized or `< 64×64`. (4) Set `with_min_inner_size([600.0, 360.0])` matching `microsoft/vscode` `WIDTH_WITH_VERTICAL_PANEL`. |
| **Opening Extensions tab auto-resized sidebar width & clipped `Install` / `Audit` off-screen** | `SidePanel::left("oxide_primary_sidebar")` had no `.width_range(...)` or child width lock, and `extensions_view.rs` used unbounded `ui.horizontal` -> `ui.vertical` -> `ui.label` cards whose long descriptions stretched `min_rect().width()` to 700–900px, forcing `egui::SidePanel` to permanently expand. | Locked `oxide_primary_sidebar` (`170..=45%`), `oxide_secondary_sidebar` (`220..=45%`), and `oxide_bottom_panel` (`120..=65%`) with exact `panel_rect` reservation + clipped isolated `UiBuilder` child UIs, and rebuilt [extensions_view.rs](file:///d:/Other%20Proj/rust-vscode/crates/oxide-workbench/src/ui/extensions_view.rs) Installed (`68px`) & Marketplace (`72px`) rows directly from `microsoft/vscode` `main` `extensionsList.ts` & `extension.css` with exact painter clipping and right-pinned `Install` / `Activate` / `Theme` / Audit gear controls. |

---

## 2. Verification Gate Results

- `cargo fmt --all -- --check`: **PASS**
- `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings`: **PASS (0 warnings)**
- `cargo check --workspace --no-default-features --offline`: **PASS**
- `cargo test --workspace --all-features --offline`: **PASS — 101 passed, 0 failed**:
  - `oxide-base`: 6 passed
  - `oxide-editor`: 14 passed
  - `oxide-ext-converter`: 6 passed
  - `oxide-ext-host`: 4 passed
  - `oxide-platform`: 11 passed
  - `oxide-rpc`: 3 passed
  - `oxide-workbench` unit tests: 54 passed (includes `frameless_resize_never_hijacks_minimize_maximize_or_close_buttons` & `truncates_long_extension_ids_without_expanding_sidebar`)
  - `oxide-workbench` `phase6_certification`: 3 passed
