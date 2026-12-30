# OxideCode Phase 15 Handoff — Complete VS Code (148+) & `.rvx` Extension Keyboard Shortcuts

> **Date**: 2026-12-30  
> **Task**: `T130` (`phase-15/complete-vscode-and-extension-keybindings` -> `master`)  
> **Verification**: `116 passed; 0 failed` across all 8 workspace crates, `0` Clippy warnings (`--all-targets --all-features -- -D warnings`), `cargo check --workspace --no-default-features` clean, `cargo fmt --all -- --check` clean.

## 1. What Was Delivered

1. **Upgraded Multi-Chord `KeybindingResolver` (`crates/oxide-platform/src/keybindings.rs`)**:
   - Canonical chord/stroke normalization (`normalize_stroke`, `normalize_chord`, `format_chord_display`) sorting modifiers (`ctrl+shift+alt+meta+<key>`) and mapping VS Code aliases (`cmd`, `cmdorctrl`, `return`, `esc`, `del`, `pgup`, `pgdn`, `oem_*`, etc.).
   - Two-key chord prefix detection (`has_chord_prefix`) so strokes like `Ctrl+K` cleanly enter VS Code's chord-wait state only when an active `when`-eligible chord exists.
   - Full VS Code `-command` unbind/removal semantics and source precedence (`Default < Extension < User`), plus `replace_source`, `remove_source`, `list_entries`, and `resolve_detailed`.

2. **148 Built-In VS Code Shortcuts + Persistent User `keybindings.json` Store (`crates/oxide-workbench/src/ui/keybindings_store.rs`)**:
   - `BUILTIN_VSCODE_KEYBINDINGS`: **148 authentic `microsoft/vscode` default shortcuts** spanning General, Basic Editing, Navigation, Search & Replace, Multi-Cursor & Languages, Editor Management, File Management, Display & Views, Debug (DAP 1.65), Integrated Terminal, and Git Graph/SCM.
   - Persistent JSONC store at `%APPDATA%/OxideCode/User/keybindings.json` (macOS/Linux equivalents supported) with `rebind_command` (writes `-command` removal + new user binding), `remove_keybinding`, `reset_command`, and hot-reload on `Ctrl+S`.
   - Automatic OS-specific (`win` / `mac` / `linux`, fallback `key`) `.rvx` extension `contributes.keybindings` synchronization (`sync_to_workbench` + `mount_converted_extension` + immediate cleanup on live uninstall).

3. **Live Multi-Chord Dispatcher, Focus Context Keys & Editor Actions (`crates/oxide-workbench/src/ui/app.rs`, `editor_widgets.rs`)**:
   - Replaced static hardcoded key checks with unified `KeybindingResolver` dispatch across all 148 built-ins, User `keybindings.json` overrides, and every mounted `.rvx` extension's `contributes.keybindings` (routing extension commands straight to the isolated JS Extension Host).
   - Focus-aware `sync_context_keys` accurately tracks `editorTextFocus` (primary code editor vs sidebar/search/find inputs), `findWidgetVisible`, `inQuickOpen`, `inDebugMode`, `sideBarVisible`, `auxiliaryBarVisible`, `panelVisible`, `editorLangId`, and OS flags.
   - Zero-leak event consumption (`consume_captured_key_events`) ensures second chord keys (e.g., `Z` in `Ctrl+K Z`) never type characters into open editors, while preserving native `TextEdit` `Ctrl+C`/`Ctrl+X`/`Ctrl+V`.
   - Status Bar displays `"(Ctrl+K) was pressed. Waiting for second key of chord..."` with automatic 2.5s timeout expiry.
   - Added real editing operations (`duplicate_line_up`, `insert_line_below`, `insert_line_above`, `indent_line`, `outdent_line`, `add_line_comment`, `remove_line_comment`, `toggle_block_comment`, `trim_trailing_whitespace_all`) and DAP `step_in` / `step_out` wiring.

4. **Upgraded Keyboard Shortcuts Editor (`Ctrl+K Ctrl+S`) (`crates/oxide-workbench/src/ui/settings_view.rs`)**:
   - Unified table displaying all 148 built-ins, all installed `.rvx` extension shortcuts (with command titles and extension IDs), and User `keybindings.json` overrides.
   - Filter chips (`All`, `Default`, `Extensions`, `User`) and full VS Code query syntax (`@source:user`, `@source:default`, `@source:extension`, `@ext:<id>`, `"ctrl+k"`), `Open keybindings.json` button, per-row `Run` / `Edit` / `Remove` / `Reset` actions, and an interactive **single- and two-chord Key Recorder modal**.

## 2. Verification Results

- `cargo fmt --all -- --check`: **PASS**
- `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings`: **PASS (0 warnings)**
- `cargo check --workspace --no-default-features --offline`: **PASS**
- `cargo test --workspace --all-features --offline`: **PASS (`116 passed; 0 failed`)**
  - Includes new unit tests covering multi-chord normalization & `-command` removals (`oxide-platform`), 148-shortcut catalog & persistent `keybindings.json` roundtrip, full end-to-end `.vsix` -> `.rvx` extension `contributes.keybindings` resolution/filtering/rebinding/uninstall (`oxide-workbench`), and expanded editor line/comment/indent/trim actions.
