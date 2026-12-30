# OxideCode Phase 16 Handoff — `rCode` Logo, Windows 11 Snap Layouts, Extension Sidebar Views, Full VS Code Menus, Parallel SIMD Search & Native Markdown/MDX Preview

> **Date**: 2026-12-30  
> **Tasks**: `T131`–`T135` (`phase-16/vscode-logo-snap-menus-search-markdown` -> `master`)  
> **Verification**: `123 passed; 0 failed` across all 8 workspace crates, `0` Clippy warnings (`--all-targets --all-features -- -D warnings`), `cargo check --workspace --no-default-features` clean, `cargo fmt --all -- --check` clean.

## 1. Delivered Capabilities

1. **`T131` — Official `rCode` Brand Logo & Windows 11 Snap Layouts Flyout (`ui/icons.rs`, `ui/snap_layouts.rs`, `ui/app.rs`)**:
   - Embedded `rCode.png` & `rCode.svg` into `crates/oxide-workbench/assets/logo/`.
   - Set `rCode.png` as the OS window/taskbar icon via `ViewportBuilder::with_icon` and rendered the official `#E45B32` geometric chevron logo across the Title Bar, Welcome Tab, Welcome Page hero header, and vector fallback.
   - Built a pure `#![forbid(unsafe_code)]` Windows 11 Snap Layouts hover flyout anchored beneath the frameless Maximize/Restore (`□`/`❐`) button with all 6 canonical layouts (`50/50`, `66/34`, `33/33/33`, `50|25/25`, `2×2 Quad`, `25/50/25`) and instant work-area snapping.

2. **`T132` — Automatic Extension Activity Bar Containers & Activity Bar Right-Click Menu (`rvx.rs`, `ui/extension_sidebar.rs`, `ui/app.rs`)**:
   - Extended `.rvx` `CompiledContributes` with `views_containers`, `views`, `menus`, and `submenus` (`#[serde(default)]`) plus automatic fallback parsing of `payload/extension/package.json` for already-installed store bundles.
   - Every installed extension contributing `viewsContainers.activitybar` or custom `views` (e.g., `google.google-antigravity`, Containers, etc.) automatically gets an Activity Bar icon and full interactive Primary Side Bar view hosting its status, views, live WebView panels, and clickable commands.
   - Added VS Code's right-click Activity Bar context menu with checkmarked view visibility toggles (built-in + extensions), Accounts toggle, Activity Bar Position (`Side` / `Top` / `Hidden`), Activity Bar Size (`48px` / `38px`), and `Move Primary Side Bar Right / Left`.

3. **`T133` — Complete 8-Menu VS Code Header Menu Bar & Text Editor Right-Click Context Menu (`ui/menus.rs`, `ui/app.rs`)**:
   - Replaced basic `egui::menu::bar` items with a full dark VS Code 8-menu Header Menu Bar (`File`, `Edit`, `Selection`, `View`, `Go`, `Run`, `Terminal`, `Help`) featuring hover-switching, checkmarks, right-aligned shortcuts, and nested submenus (`Open Recent`, `Preferences`, `Appearance`, `Editor Layout`, `Switch Editor`).
   - Built VS Code's `MenuId.EditorContext` right-click menu on the code editor (`Go to Definition`, `Peek >`, `Rename Symbol`, `Change All Occurrences`, `Refactor...`, `Format Document`, `Open Changes >`, Markdown Preview actions, `Cut` / `Copy` / `Copy As >` / `Paste`, dynamic installed `.rvx` extension `menus["editor/context"]` submenus, and `Command Palette...`).

4. **`T134` — Parallel Multi-Core SIMD Ripgrep Workspace Search & VS Code `Preserve Case` Find/Replace (`contrib/search.rs`, `ui/find_widget.rs`, `ui/search_view.rs`)**:
   - Upgraded `WorkspaceSearchService::search` to multi-threaded `WalkBuilder::build_parallel()` with thread-local `Searcher` instances, atomic result caps, deterministic sorting, and SIMD `memchr::memmem` span highlighting.
   - Ported VS Code's `buildReplaceStringWithCasePreserved` (`src/vs/base/common/search.ts`) 1:1 (UPPER, lower, TitleCase, camelCase, kebab-case, snake_case) into both Workspace Replace All and In-Editor Find & Replace (`AB` Preserve Case button).
   - Upgraded `FindReplaceWidget` with SIMD `memchr` newline indexing, SIMD `memmem` literal fast-path, and content-fingerprint sync (fixing same-length edit detection).

5. **`T135` — Built-In Native Markdown (`.md`) & MDX (`.mdx`) Live Preview / Reader & Split Editor (`ui/markdown_preview.rs`, `ui/app.rs`, `keybindings_store.rs`)**:
   - Full Markdown & MDX renderer supporting YAML frontmatter pills, collapsible MDX `import`/`export` header, styled JSX `<Component>` cards, `H1`–`H6` headings with toggleable TOC, inline bold/italic/strike/code/clickable local links, syntax-styled code blocks with one-click Copy, GFM tables, interactive task checkboxes (`- [x]`/`- [ ]` mutating the source buffer live), and color-coded GitHub Callout alerts (`[!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]`, `[!CAUTION]`).
   - Added Editor Tab Bar `Open Preview to the Side (Ctrl+K V)` and `Open Preview (Ctrl+Shift+V)` buttons (bringing built-in VS Code shortcuts to **150**).

## 2. Verification Summary

- `cargo fmt --all -- --check`: **PASS**
- `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings`: **PASS (0 warnings)**
- `cargo check --workspace --no-default-features --offline`: **PASS**
- `cargo test --workspace --all-features --offline`: **PASS (`123 passed; 0 failed`)**
