# ADR-0001: Layered Rust Workspace Mirroring Code-OSS `src/vs/`

- **Status**: Accepted
- **Date**: 2026-12-29
- **Deciders**: Chief Architect (`agents.d/00-orchestrator.md`)
- **Affected Crates**: All crates under `crates/`

## Context
Open-source Visual Studio Code (`microsoft/vscode`) enforces a strict 5-layer architecture under `src/vs/` (`base` -> `platform` -> `editor` -> `workbench` -> `code`/`server`) using custom ESLint import rules. This layering is the primary reason Monaco Editor can be embedded independently, tests run without spinning up Electron, and remote servers share core services without UI code.

In a large multi-agent Rust rewrite, putting all code in a monolithic crate leads to circular dependencies, slow incremental compile times, and accidental coupling between headless components (like the Extension Converter or RPC protocol) and GPU/windowing frameworks.

## Decision
Structure OxideCode as a **Cargo Workspace** whose crate DAG mirrors `microsoft/vscode/src/vs/` at compile time:
1. `oxide-base` (`src/vs/base`) — zero internal crate dependencies.
2. `oxide-platform` (`src/vs/platform`) — depends only on `oxide-base`.
3. `oxide-editor` (`src/vs/editor`) — depends only on `oxide-base`, `oxide-platform`.
4. `oxide-rpc` (`extHost.protocol.ts` + `rpcProtocol.ts`) — depends only on `oxide-base`.
5. `oxide-ext-converter` (Universal VSIX -> `.rvx` Handler) — depends only on `oxide-base`, `oxide-platform`.
6. `oxide-ext-host` (Extension Host + Activation Router) — depends on `oxide-base`, `oxide-platform`, `oxide-rpc`, `oxide-ext-converter`.
7. `oxide-workbench` (`src/vs/workbench`) — composes editor, platform, rpc, converter, and host.
8. `oxide-cli` (`src/vs/code` CLI + Direct Handler HTTP API) — binary entrypoint.

## Alternatives Considered
1. **Single monolithic Rust crate with module visibility**: Faster initial bootstrap, but fails to prevent accidental coupling of GUI dependencies into headless CLI/converter/server binaries and hurts parallel multi-agent builds.
2. **Micro-crate explosion (50+ crates on day 1)**: Mirrors every `src/vs/platform/*` directory as its own crate; rejected initially due to boilerplate overhead. Subsystems like `oxide-pty`, `oxide-git`, `oxide-webview`, and `oxide-lsp` will split out cleanly in Phases 2–5 once APIs stabilize.

## Consequences
- **Positive**: Compile-time DAG enforcement, fast incremental rebuilds, headless testability of editor/converter/RPC without GPU drivers, and crisp single-writer ownership per `agents.d/` agent.
- **Negative**: Cross-cutting types must be placed intentionally in `oxide-base` or `oxide-rpc` rather than ad-hoc re-exports.
- **Verification**: `cargo tree --workspace --duplicates` and CI crate-boundary audit per [Rule 02](file:///d:/Other%20Proj/rust-vscode/.rules/02-layering-and-crate-boundaries.md).
