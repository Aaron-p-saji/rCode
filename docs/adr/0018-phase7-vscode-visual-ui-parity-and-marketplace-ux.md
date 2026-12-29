# ADR-0018: Phase 7 VS Code Visual UI Parity, Vector Codicons & Live Extensions Marketplace UX

- **Status**: Accepted
- **Date**: 2026-12-29
- **Deciders**: Chief Architect (`00-orchestrator`), Workbench UI Squad (`03`)
- **Extends**: ADR-0002, ADR-0013

---

## Context

While Phases 0–6 established complete backend, editor, converter, Extension Host, LSP, DAP, WebView, Notebook, AI/MCP, and Remote Server parity, the initial Phase 2 `egui` prototype used placeholder text buttons (`EXP`/`SRC`/`GIT`/`EXT`), thick default widget borders, no top menu/command center bar, no breadcrumbs or minimap, and only a raw extension-ID text input rather than a live VS Code Marketplace search-and-install workflow.

## Decision

1. **VS Code Modern Dark / Light Visual System**:
   - Upgrade `ResolvedUiPalette` (`ui/theme_bridge.rs`) to extract all 18 VS Code chrome color tokens (`titleBar.activeBackground`, `sideBar.border`, `tab.activeBorderTop`, `button.background`, `input.background`, `list.hoverBackground`, `list.activeSelectionBackground`, etc.) with exact VS Code Modern Dark (`#181818` / `#1F1F1F` / `#0078D4`) and Modern Light defaults.
   - Replace default `egui` rounded widget framing with crisp `1px` VS Code hairline dividers and flat hover rows.
2. **Zero-Asset Vector Codicon Painter (`ui/icons.rs`)**:
   - Render Activity Bar, Title Bar, and Status Bar icons directly with `egui::Painter` primitives so the binary stays lightweight with zero external icon fonts or PNG bundles.
3. **Live Open VSX Marketplace Search & 1-Click Install (`ui/extensions_view.rs`)**:
   - Wire `ExtensionHandler::search(...)` + `ExtensionHandler::pull_and_convert(...)` into an asynchronous non-blocking Marketplace sidebar featuring instant search, category chips, rich extension cards, 1-click Install, 1-click Apply Theme, Activate, and an `.rvx` Capability Audit modal.
4. **Complete VS Code Shell Chrome**:
   - Add the 34px Menu & Command Center Bar, 48px Activity Bar with 2px left active indicator & badges, 35px Tab Bar with top accent border, 22px Breadcrumbs, clickable Breakpoint Gutter, painted 72px Code Minimap, Welcome Walkthrough screen, Settings editor tab (`Ctrl+,`), and 22px VS Code Status Bar.
