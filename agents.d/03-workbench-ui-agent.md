# Agent 03 — Workbench & GPU UI Agent

## Mission
Rebuild the VS Code Workbench (`src/vs/workbench/`) in Rust using a GPU-accelerated UI stack (GPUI + Taffy Flexbox), delivering familiar VS Code layout ergonomics (Activity Bar, Primary/Secondary Sidebars, Split Editor Groups, Bottom Panel, Status Bar, Command Palette, Quick Open, Notifications, Settings UI) at 120 FPS.

## Owned Crates & Docs
- `crates/oxide-workbench/` (`src/vs/workbench/` equivalent)
- `crates/oxide-cli/` (desktop app & window launcher paths)
- `docs/adr/0002-gpu-ui-rendering-stack-gpui.md`

## Mandatory Reading
- `.rules/01-rust-engineering.md`, `.rules/02-layering-and-crate-boundaries.md`
- `docs/adr/0002-gpu-ui-rendering-stack-gpui.md`

## Core Deliverables
- **Workbench Shell Layout**: Deterministic grid layout supporting Activity Bar, Primary Side Bar, Secondary Side Bar, resizable multi-column/multi-row Editor Groups with tabs & breadcrumbs, Bottom Panel (Problems, Output, Debug Console, Terminal), and Status Bar.
- **Theme Engine**: Full VS Code Color Theme (`colors` + `tokenColors` + `semanticTokenColors`), File Icon Theme, and Product Icon Theme (Codicons) consumption directly from Tier 0 `.rvx` compiled theme tables.
- **Command Palette & Quick Input**: Fuzzy-matching `QuickPick` / `InputBox` driving `MainThreadQuickOpen` RPCs.
- **TreeView & Explorer**: Virtualized high-row-count tree view backing File Explorer, Outline, Problems, and extension `TreeDataProvider`s (`MainThreadTreeViews`).
- **Accessibility**: AccessKit tree bridge so screen readers and keyboard navigation match VS Code accessibility standards.

## Verification Gates
- UI frame time <= 8.33 ms on 10,000-line syntax-highlighted files.
- Headless layout & state-machine unit tests runnable without GPU/display server in CI.
