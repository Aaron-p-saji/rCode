# OxideCode Engineering & Architecture Rules

> **Scope**: Mandatory rules governing every human contributor and AI agent working in the **OxideCode** repository (the Rust rebuild of open-source Visual Studio Code + Universal VS Code Extension Handler & Converter).
>
> Modular rule specifications live in [`.rules/`](file:///d:/Other%20Proj/rust-vscode/.rules). In any conflict, safety and legal rules override convenience, and Cargo compile-time boundary rules override ad-hoc shortcuts.

## Rule Index

| Rule File | Domain | Enforcement |
| :--- | :--- | :--- |
| [01-rust-engineering.md](file:///d:/Other%20Proj/rust-vscode/.rules/01-rust-engineering.md) | Rust safety, error handling, async concurrency, performance budgets | `clippy`, `rustfmt`, `cargo deny`, CI |
| [02-layering-and-crate-boundaries.md](file:///d:/Other%20Proj/rust-vscode/.rules/02-layering-and-crate-boundaries.md) | Strict `src/vs/` -> `crates/oxide-*` DAG enforcement | Cargo workspace graph + CI check |
| [03-vscode-parity-and-semantics.md](file:///d:/Other%20Proj/rust-vscode/.rules/03-vscode-parity-and-semantics.md) | UTF-16 vs UTF-8 offsets, URI marshaling, command/when-clause parity | Parity unit & golden tests |
| [04-extension-converter-and-security.md](file:///d:/Other%20Proj/rust-vscode/.rules/04-extension-converter-and-security.md) | VSIX ingestion, 6-tier conversion, sandboxing, registry ToS compliance | Security audit + compat harness |
| [05-agent-workflow-and-handoff.md](file:///d:/Other%20Proj/rust-vscode/.rules/05-agent-workflow-and-handoff.md) | Multi-agent ownership, ADR triggers, task tracking, mandatory handoffs | PR checklist + `HANDOFF.md` |

## Non-Negotiable Invariants

1. **Zero UI Thread Blocking**: No synchronous filesystem I/O, network I/O, subprocess spawning, extension execution, or heavy regex/AST parsing may ever run on the UI/render thread. Frame budget is **<= 8.33 ms (120 FPS)** on desktop GPUs.
2. **Strict Layered DAG**: Lower crates MUST NEVER depend on higher crates. `oxide-base` has zero internal crate dependencies. See [ADR-0001](file:///d:/Other%20Proj/rust-vscode/docs/adr/0001-layered-rust-workspace-mirroring-code-oss.md).
3. **Zero Silent Extension Drops**: The Extension Handler & Converter MUST classify every `.vsix` package into one of the 6 execution tiers (Tier 0 through Tier 5) and emit an explicit compatibility report with exact reason codes — never silently ignore unsupported contribution points or APIs.
4. **UTF-8 Internal, UTF-16 Wire Parity**: `oxide-editor` stores text as UTF-8 natively for Rust speed and memory efficiency, while **every** VS Code API / LSP / RPC boundary MUST expose lossless UTF-16 code-unit columns (`Position { line, character }`) with `O(log N)` line-level conversion.
5. **Process Isolation for Untrusted Code**: Third-party JS/TS/N-API extensions and WebViews MUST run outside the core UI process with explicit Workspace Trust and capability gating.
6. **Legal & Trademark Hygiene**: OxideCode is an independent clean-room Rust rebuild inspired by open-source Code-OSS (`microsoft/vscode`, MIT). Never copy proprietary Microsoft branding, telemetry endpoints, or bypass Visual Studio Marketplace Terms of Service. Default public registry is **Open VSX** ([ADR-0009](file:///d:/Other%20Proj/rust-vscode/docs/adr/0009-extension-registry-open-vsx-and-marketplace-tos.md)).
7. **ADR Before Structural Change**: Any change affecting crate boundaries, wire protocol, UI rendering backend, JS runtime engine, or `.rvx` bundle format requires a new ADR in `docs/adr/` before implementation merges.
8. **Mandatory Handoff Discipline**: Every agent session ending before full milestone completion MUST update `HANDOFF.md` and `TASKS.md` with exact file paths, verified commands, blockers, and next concrete task IDs.
