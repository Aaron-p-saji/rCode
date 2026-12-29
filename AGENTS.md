# OxideCode Multi-Agent Operating Guide (`AGENTS.md`)

> **Purpose**: Canonical entrypoint for AI coding agents and engineering squads building **OxideCode** — the clean-room Rust rebuild of open-source Visual Studio Code (`microsoft/vscode`) with the Universal VS Code Extension Handler & Converter (`.vsix` -> `.rvx`).

## Mandatory Startup Sequence (Every Agent, Every Session)

1. Read [RULES.md](file:///d:/Other%20Proj/rust-vscode/RULES.md) and the modular rules in [`.rules/`](file:///d:/Other%20Proj/rust-vscode/.rules).
2. Read [HANDOFF.md](file:///d:/Other%20Proj/rust-vscode/HANDOFF.md) to get current build status, active blockers, and verified state.
3. Read [PLAN.md](file:///d:/Other%20Proj/rust-vscode/PLAN.md) and [TASKS.md](file:///d:/Other%20Proj/rust-vscode/TASKS.md) to locate your assigned milestone and task IDs.
4. Load your specific role charter from [`agents.d/`](file:///d:/Other%20Proj/rust-vscode/agents.d).

## Agent Roster (`agents.d/`)

| Role File | Agent Role | Primary Crate Ownership | VS Code Equivalent (`src/vs/`) |
| :--- | :--- | :--- | :--- |
| [00-orchestrator.md](file:///d:/Other%20Proj/rust-vscode/agents.d/00-orchestrator.md) | Chief Architect & Orchestrator | Workspace root, ADRs, `TASKS.md`, `HANDOFF.md` | Cross-cutting architecture |
| [01-base-platform-agent.md](file:///d:/Other%20Proj/rust-vscode/agents.d/01-base-platform-agent.md) | Base & Platform Systems Agent | `crates/oxide-base`, `crates/oxide-platform` | `src/vs/base`, `src/vs/platform` |
| [02-editor-engine-agent.md](file:///d:/Other%20Proj/rust-vscode/agents.d/02-editor-engine-agent.md) | Core Editor Engine Agent | `crates/oxide-editor` | `src/vs/editor` (Monaco core) |
| [03-workbench-ui-agent.md](file:///d:/Other%20Proj/rust-vscode/agents.d/03-workbench-ui-agent.md) | Workbench & GPU UI Agent | `crates/oxide-workbench`, `crates/oxide-cli` (UI shell) | `src/vs/workbench`, `src/vs/code` |
| [04-extension-converter-agent.md](file:///d:/Other%20Proj/rust-vscode/agents.d/04-extension-converter-agent.md) | Extension Handler & Converter Agent | `crates/oxide-ext-converter`, `crates/oxide-cli` (`ext` API) | *OxideCode Innovation* (`.vsix` -> `.rvx`) |
| [05-extension-host-rpc-agent.md](file:///d:/Other%20Proj/rust-vscode/agents.d/05-extension-host-rpc-agent.md) | Extension Host & RPC Protocol Agent | `crates/oxide-rpc`, `crates/oxide-ext-host` | `src/vs/workbench/api`, `services/extensions` |
| [06-lsp-dap-terminal-scm-agent.md](file:///d:/Other%20Proj/rust-vscode/agents.d/06-lsp-dap-terminal-scm-agent.md) | LSP, DAP, Terminal & SCM Agent | `oxide-workbench` contrib services, future `oxide-pty`/`oxide-git` | `src/vs/workbench/contrib/{terminal,debug,git,search}` |
| [07-webview-notebook-agent.md](file:///d:/Other%20Proj/rust-vscode/agents.d/07-webview-notebook-agent.md) | WebView & Notebook Agent | Tier 5 WebView bridge (`wry`), Custom Editors, Notebooks | `src/vs/workbench/contrib/{webview,customEditor,notebook}` |
| [08-qa-compat-benchmark-agent.md](file:///d:/Other%20Proj/rust-vscode/agents.d/08-qa-compat-benchmark-agent.md) | QA, Parity & Benchmark Agent | Golden Top-100 Extension Harness, benches, fuzzers | `test/` & smoke suite |

## Cross-Agent Coordination Protocol

- **Single-Writer Crate Ownership**: Only the owning agent edits files inside its owned crates unless an explicit cross-crate handoff packet is issued by the Orchestrator.
- **Contract-First Integration**: Any change to `oxide-base` types (`Uri`, `Disposable`, `Event`), `oxide-rpc` wire frames, or `.rvx` manifest schemas MUST be proposed via an ADR and approved by the Orchestrator before downstream crates adapt.
- **Verification Gate**: No task may be marked `DONE` in `TASKS.md` without passing its declared acceptance criteria and updating `HANDOFF.md`.
