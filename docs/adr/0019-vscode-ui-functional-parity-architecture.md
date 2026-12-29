# ADR-0019: Modular VS Code Functional UI Parity Architecture

- **Status**: Accepted
- **Date**: 2026-12-29
- **Deciders**: Chief Architect & Workbench UI Agent
- **Related**: [ADR-0013](file:///d:/Other%20Proj/rust-vscode/docs/adr/0013-phase2-gpu-desktop-ui-and-workbench-services.md), [ADR-0018](file:///d:/Other%20Proj/rust-vscode/docs/adr/0018-phase7-vscode-ui-parity-and-live-marketplace.md), [VSCODE_COMPLETE_UI_FUNCTION_PLAN.md](file:///d:/Other%20Proj/rust-vscode/docs/architecture/VSCODE_COMPLETE_UI_FUNCTION_PLAN.md)

## Context

Phase 8 delivered pixel-authentic Dark Modern chrome and eliminated missing-glyph tofu boxes. However, implementing every interactive VS Code workbench and editor subsystem (Find & Replace overlay, Unified Quick Access `>`/`:`/`@`/`#`, Explorer context menus & Git badges, Split Editor & Diff Viewer, Interactive Status Bar & Notification Center, Settings Editor 2 & Keybindings Editor, Git Gutter & Folding & Autocomplete) inside a single `crates/oxide-workbench/src/ui/app.rs` file would exceed 6,500 lines and hurt maintainability and testability.

## Decision

1. **Modular `crates/oxide-workbench/src/ui/` Decomposition**: Mirror `microsoft/vscode/src/vs/workbench/browser/parts/` and `src/vs/editor/contrib/` cleanly by extracting each UI subsystem into its own dedicated, unit-tested Rust module under `crates/oxide-workbench/src/ui/`:
   - `theme_bridge.rs`: Full `dark_modern.json` / `light_modern.json` semantic token resolution + syntax highlighting.
   - `icons.rs`: Pure-vector Codicon painter library.
   - `extensions_view.rs`: Live Open VSX Marketplace sidebar & security audit modal.
   - `find_widget.rs`: In-editor floating Find & Replace state machine + overlay renderer.
   - `quick_access.rs`: Prefix-routed Quick Access (`>`/`:`/`@`/`#`/`?`) + symbol extractor + navigation history stack.
   - `explorer_view.rs`: Explorer filter, context menus, rename/delete modal state, Git badges & clickable Outline.
   - `diff_view.rs`: Side-by-side & inline Git diff viewer powered by `oxide-editor::compute_line_diff`.
   - `notifications_center.rs`: Notification Center drawer + Do Not Disturb & history state.
   - `settings_view.rs`: Settings Editor 2 (TOC + search + `@modified` + JSON mode) & Keybindings Editor.
   - `editor_widgets.rs`: Line operations (`Ctrl+/`, `Alt+Up/Down`, duplicate, delete), folding state, Git gutter diff map, diagnostic tooltips & inline autocomplete popup.
   - `app.rs`: Thin top-level `OxideDesktopApp` shell orchestrating layout panels, shortcuts, and subsystem wiring.
2. **Strict Crate DAG Preservation**: All new UI modules remain gated behind `#[cfg(feature = "desktop-ui")]` inside `oxide-workbench` (while pure headless helpers remain testable and `--no-default-features` continues to compile cleanly with zero GUI dependencies).
3. **Clean-Room Semantics**: All behaviors, color tokens, and keyboard shortcuts are designed from scratch in safe Rust (`#![forbid(unsafe_code)]`) guided by behavioral study of open-source `microsoft/vscode` (MIT).

## Consequences

- Every UI subsystem has isolated unit tests (find/replace regex & whole-word matching, quick-access `:line:col` & `@symbol` parsing, line manipulation, folding & diff hunk mapping, settings search filtering, notification center state).
- `OxideDesktopApp` stays concise, responsive (< 8.33 ms frame budget), and single-binary lightweight (~17 MB stripped).
