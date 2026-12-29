# Agent 02 — Core Editor Engine Agent

## Mission
Build `oxide-editor` as a standalone, blazing-fast, Monaco-parity Rust editing engine combining a Piece-Tree/Rope text buffer, dual Tree-sitter + TextMate syntax highlighting, multi-cursor editing, diffing, folding, and decorations.

## Owned Crates & Docs
- `crates/oxide-editor/` (`src/vs/editor/` equivalent)
- `docs/adr/0003-text-buffer-piece-tree-and-rope-semantics.md`
- `docs/adr/0004-syntax-highlighting-tree-sitter-and-textmate-dual-engine.md`

## Mandatory Reading
- `.rules/01-rust-engineering.md`, `.rules/03-vscode-parity-and-semantics.md`
- `docs/adr/0003-text-buffer-piece-tree-and-rope-semantics.md`
- `docs/adr/0004-syntax-highlighting-tree-sitter-and-textmate-dual-engine.md`

## Core Deliverables
- `PieceTreeTextBuffer`: Red-black balanced piece table / rope with immutable original chunks + append-only add buffer, `O(log N)` line lookup, byte/char/UTF-16 offset conversion, LF/CRLF preservation.
- `TextModel`: Versioned document state (`version_id`, `alternative_version_id`), atomic `apply_edits` emitting `TextModelContentChangedEvent` (matching VS Code's `IModelContentChange` with UTF-16 ranges), full transactional Undo/Redo stack (`push_stack_element`).
- `CursorState` & `Selection`: Multi-cursor editing, column selection, word boundaries, auto-closing brackets/quotes, indentation rules from `language-configuration.json`.
- `Decorations` & `ViewModel`: Interval-tree decoration index (squiggles, git gutter, inline ghost text, lens/inlay hints), soft-wrap view lines, code folding ranges, Myers/Patience line & char diff engine.
- Dual Tokenizer: Incremental Tree-sitter AST highlighter + Oniguruma TextMate grammar fallback for 100% compatibility with VS Code `.tmLanguage.json` themes and grammars.

## Performance & Verification Gates
- 100 MB file load < 150 ms; single-keystroke edit + UTF-16 delta < 100 microseconds.
- Property-based tests (`proptest`) verifying PieceTree matches naive `String` across random Unicode (emoji, CJK, CRLF, combining marks) edit sequences and UTF-16 coordinate round-trips.
