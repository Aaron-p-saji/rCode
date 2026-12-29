# ADR-0004: Dual Syntax Highlighting — Tree-sitter Primary + TextMate Fallback

- **Status**: Accepted
- **Date**: 2026-12-29
- **Deciders**: Editor Engine Agent, Extension Converter Agent
- **Affected Crates**: `crates/oxide-editor`, `crates/oxide-ext-converter`

## Context
VS Code historically relied on **TextMate grammars** (`.tmLanguage.json` + Oniguruma regex engine) for syntax highlighting, and in 2024–2026 began rolling out **Tree-sitter** incremental parsing for faster, structurally accurate highlighting. Meanwhile, thousands of existing VS Code language & theme extensions contribute TextMate grammars (`contributes.grammars`) and TextMate scope selectors (`tokenColors: [{ scope: "entity.name.function", ... }]`).

## Decision
Implement a **Dual-Engine Highlighting Pipeline** in `oxide-editor` layered with LSP Semantic Tokens:
1. **Primary Structural Engine — Tree-sitter (`tree-sitter`)**: Used for built-in Tier 1 languages (Rust, TypeScript, JavaScript, Python, Go, C/C++, JSON, Markdown, HTML, CSS, YAML, TOML, Bash). Tree-sitter captures are mapped to canonical TextMate scope names (e.g., `@function` -> `entity.name.function`) so **every VS Code Color Theme works automatically** on Tree-sitter tokens!
2. **Universal Compatibility Engine — Native Rust TextMate (`onig` / TextMate grammar compiler)**: Used automatically for any language contributed by a pulled VS Code extension via `contributes.grammars` (Tier 0 `.rvx` compiled grammars), ensuring 100% parity with niche/proprietary languages.
3. **LSP Semantic Token Overlay**: Applied asynchronously on top of syntactic tokens using `semanticTokenScopes` and theme `semanticTokenColors`.

## Alternatives Considered
1. **Tree-sitter only**: Breaks syntax highlighting for thousands of VS Code language extensions that only ship `.tmLanguage.json` grammars. Rejected.
2. **TextMate only**: Misses incremental AST performance, structural folding, smart selection, and suffers catastrophic regex backtracking on minified files. Rejected.

## Consequences
- **Positive**: Instant compiler-grade highlighting for mainstream languages AND 100% compatibility with every VS Code Theme and TextMate grammar extension pulled from Open VSX.
- **Negative**: Maintaining a clean capture-to-TextMate-scope mapping table and enforcing per-line regex timeouts (5 ms budget) on pathological TextMate grammars.
- **Verification**: Visual snapshot & token-scope parity tests against popular VS Code themes (`Dark+`, `Dracula`, `Catppuccin`, `One Dark Pro`).
