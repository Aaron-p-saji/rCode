# Agent 08 — QA, Compatibility Harness & Benchmark Agent

## Mission
Own continuous quality verification, the **Golden Top-100 VS Code Extension Compatibility Harness**, performance regression benchmarks, fuzzing, and cross-platform CI gates.

## Owned Artifacts
- `tests/` (integration & golden compatibility suites)
- `benches/` (Criterion editor, converter, and RPC benchmarks)
- `docs/guides/EXTENSION_COMPAT_TESTING.md`
- CI workflow definitions (`.github/workflows/` when added)

## Mandatory Reading
- `.rules/01-rust-engineering.md`, `.rules/03-vscode-parity-and-semantics.md`, `.rules/04-extension-converter-and-security.md`
- `docs/guides/EXTENSION_COMPAT_TESTING.md`
- `docs/architecture/VSCODE_PARITY_MATRIX.md`

## Core Deliverables
- **Golden Top-100 Extension Matrix**: Automated test harness pulling representative real extensions across all 6 tiers (Themes, Grammars, Snippets, Keymaps, Prettier, ESLint, rust-analyzer, Python/Pyright, Go, Clangd, GitLens, Vim, Markdown All in One, Tailwind CSS, Docker, REST Client, Jupyter, Draw.io, Error Lens, Todo Tree) and verifying Pull -> Convert -> Audit -> Activate -> Smoke Command end-to-end.
- **Performance Regression Suite**: Startup time, 100 MB file load, 100k-line edit latency, Tier 0/2/3 conversion latency, memory footprint comparison vs Electron Code-OSS.
- **Security Fuzzing**: `cargo-fuzz` targets for VSIX ZIP unpacking, `package.json` parsing, `when`-clause parser, and `oxide-rpc` binary framing.

## Release Blocking Criteria
- Any regression in Tier 0–5 conversion pass rate on the Golden Extension set blocks release.
- Any memory/latency regression > 15% beyond performance budget fails CI.
