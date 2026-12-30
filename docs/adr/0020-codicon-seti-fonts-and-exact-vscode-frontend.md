# ADR-0020: Embedded MIT Codicon/Seti Fonts, OS Native Typography & Authentic VS Code Quick Pick Frontend

- **Status**: Accepted
- **Date**: 2026-12-30
- **Deciders**: Chief Architect & Workbench UI Agent
- **Related**: [ADR-0018](file:///d:/Other%20Proj/rust-vscode/docs/adr/0018-phase7-vscode-ui-parity-and-live-marketplace.md), [ADR-0019](file:///d:/Other%20Proj/rust-vscode/docs/adr/0019-vscode-ui-functional-parity-architecture.md), [VSCODE_EXACT_FRONTEND_PLAN.md](file:///d:/Other%20Proj/rust-vscode/docs/architecture/VSCODE_EXACT_FRONTEND_PLAN.md)

## Context

Hand-painted vector approximations and 2-letter monospace file badges (`RS`, `MD`) fail to match Visual Studio Code's unmistakable icon language, while `egui`'s default embedded fonts and `ComboBox` controls diverge visually and behaviorally from VS Code's `Segoe UI` typography, top-center Quick Pick popups (`git.checkout`, Language/Theme/Indentation/EOL/Encoding pickers), debounced on-type Search view, and extension-hosted Secondary Side Bar (`AuxiliaryBarPart`).

## Decision

1. **Official MIT Icon Fonts (`+201 KB` total binary delta)**:
   - Embed `@vscode/codicons` (`codicon.ttf`, 146 KB, MIT) as `egui::FontFamily::Name("codicon")` for all 500+ official VS Code UI icons.
   - Embed `seti.ttf` (55 KB, MIT, decoded losslessly from `microsoft/vscode/extensions/theme-seti/icons/seti.woff`) as `egui::FontFamily::Name("seti")` mapped to `vs-seti-icon-theme.json` glyph codepoints and colors for all Explorer, Tab, Search, and Quick Open file icons.
   - Record MIT copyright notices in `THIRD_PARTY_NOTICES.md`.
2. **Runtime OS System Typography (`0 KB` binary delta)**:
   - Load native OS UI (`Segoe UI` / `SF Pro` / `DejaVu Sans`) and code (`Cascadia Mono` / `Cascadia Code` / `Consolas` / `Menlo` / `DejaVu Sans Mono`) fonts dynamically at startup in `crates/oxide-workbench/src/ui/fonts.rs`, falling back to `egui` built-in fonts if absent.
3. **Top-Center Quick Pick Popups Replacing Status Bar ComboBoxes**:
   - All Status Bar interactions (`master` branch checkout/create, Sync, `Ln/Col`, `Spaces`, `UTF-8`, `LF/CRLF`, Language Mode, Color Theme with live preview, Remote) open authentic VS Code top-center Quick Pick popups (`ui/quick_pick_popups.rs`).
4. **Debounced Background Workspace Search (`ui/search_view.rs`)**:
   - Eliminate the manual "Find" button; execute Ripgrep searches on a background worker thread after a 220 ms debounce with generation-based stale-result cancellation, preserving the `<= 8.33 ms` UI frame budget (Rule 1).
5. **Authentic `AuxiliaryBarPart` (`ui/auxiliary_bar.rs`)**:
   - Remove the placeholder `"Oxide Assistant"` chat panel; start the Secondary Side Bar collapsed by default and host extension-contributed views alongside first-class **Antigravity** and **Claude Code** integrations.

## Consequences

- Binary footprint grows by only ~0.2 MB (still ~17 MB stripped single binary, zero Electron/Chromium).
- UI iconography, file icons, typography, spacing, branch switching, debounced search, and Secondary Side Bar match real Visual Studio Code cleanly while keeping `#![forbid(unsafe_code)]` and headless `--no-default-features` unaffected.
