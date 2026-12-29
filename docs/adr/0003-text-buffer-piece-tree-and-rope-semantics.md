# ADR-0003: Text Buffer Architecture — UTF-8 PieceTree with O(log N) UTF-16 Index

- **Status**: Accepted
- **Date**: 2026-12-29
- **Deciders**: Editor Engine Agent (`agents.d/02-editor-engine-agent.md`)
- **Affected Crates**: `crates/oxide-editor`

## Context
VS Code replaced its original line-array buffer with `PieceTreeTextBuffer` (a red-black tree piece table over immutable chunks + append-only add buffer) to open huge files quickly with minimal heap fragmentation. However, JS strings are UTF-16 internally, whereas Rust strings, Tree-sitter, ripgrep, and OS files are UTF-8. Meanwhile, **every** VS Code extension (`vscode.Position`, `vscode.Range`, `TextDocumentContentChangeEvent`) and LSP 3.17 server expects **0-based UTF-16 code-unit columns**.

## Decision
Implement a native Rust **`PieceTreeTextBuffer`** in `crates/oxide-editor` with the following architecture:
1. **UTF-8 Internal Storage**: Immutable 64 KiB original file chunks (`Arc<str>`) plus an append-only edit buffer (`String`), indexed by a balanced piece-tree tracking per-node `byte_len`, `lf_count`, and `utf16_len` metadata.
2. **Exact LF / CRLF Preservation**: Store document `EndOfLine` (`LF` or `CRLF`) explicitly, normalize line breaks cleanly on insert per document EOL setting, and never split `\r\n` across chunk boundaries.
3. **Lossless UTF-8 <-> UTF-16 Coordinate Translation**: Provide `position_to_byte_offset(Position)` and `byte_offset_to_position(usize)` in `O(log N + line_scan)` with a fast-path `is_ascii()` check (zero-cost O(1) when a line is pure ASCII, which covers >98% of source code lines).
4. **Versioned `TextModel` & Transactional Undo/Redo**: Every edit increments `version_id`, generates VS Code-compatible `TextModelContentChangedEvent` payloads (including both byte range and UTF-16 range/length), and supports grouped undo stops (`push_stack_element`).

## Alternatives Considered
1. **Wrapping `ropey::Rope` directly**: Excellent general-purpose B-tree rope, and `ropey` supports UTF-16 conversions, but building our own `PieceTreeTextBuffer` lets us embed VS Code-exact line-start metadata, original-chunk zero-copy mmap/loading, and custom decoration/tree-sitter invalidation hooks directly in tree nodes (while keeping the internal representation encapsulated so `ropey` or a custom B-tree could back benchmarks if desired).
2. **UTF-16 internal storage (`Vec<u16>`)**: Doubles RAM for ASCII code and forces full UTF-8 re-encoding on every Tree-sitter parse, ripgrep search, and file save. Rejected.

## Consequences
- **Positive**: Native Rust UTF-8 performance + 100% lossless VS Code & LSP UTF-16 coordinate parity; opening 100 MB files requires zero per-line heap allocations.
- **Negative**: Requires rigorous property-based testing around multi-byte Unicode (4-byte emoji = 2 UTF-16 code units) and CRLF chunk seams.
- **Verification**: Unit + `proptest` differential test suite comparing `PieceTreeTextBuffer` against a reference `String` + UTF-16 oracle on random edits.
