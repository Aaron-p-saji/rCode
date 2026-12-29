# OxideCode Documentation Portal

Welcome to the complete engineering documentation for **OxideCode** — the Rust rebuild of open-source Visual Studio Code (`microsoft/vscode`) with the Universal VS Code Extension Handler & 6-Tier Converter.

## Root Governance & Tracking
- [README.md](file:///d:/Other%20Proj/rust-vscode/README.md) — Project overview, crate layout, and quickstart
- [PLAN.md](file:///d:/Other%20Proj/rust-vscode/PLAN.md) — Full-fledged 7-phase rebuild plan & SLAs
- [TASKS.md](file:///d:/Other%20Proj/rust-vscode/TASKS.md) — Phased Work Breakdown Structure (WBS) with IDs & acceptance criteria
- [RULES.md](file:///d:/Other%20Proj/rust-vscode/RULES.md) & [`.rules/`](file:///d:/Other%20Proj/rust-vscode/.rules) — Mandatory Rust, layering, parity, security & workflow rules
- [AGENTS.md](file:///d:/Other%20Proj/rust-vscode/AGENTS.md) & [`agents.d/`](file:///d:/Other%20Proj/rust-vscode/agents.d) — Multi-agent operating charter & 9 specialized agent specs
- [HANDOFF.md](file:///d:/Other%20Proj/rust-vscode/HANDOFF.md) & [`docs/handoff/`](file:///d:/Other%20Proj/rust-vscode/docs/handoff) — Session/agent handoff protocol & snapshots
- [CONTRIBUTING.md](file:///d:/Other%20Proj/rust-vscode/CONTRIBUTING.md) & [SECURITY.md](file:///d:/Other%20Proj/rust-vscode/SECURITY.md)

## Architecture & Specifications
- [ARCHITECTURE.md](file:///d:/Other%20Proj/rust-vscode/docs/architecture/ARCHITECTURE.md) — Multi-process architecture, Crate DAG, data flows
- [VSCODE_PARITY_MATRIX.md](file:///d:/Other%20Proj/rust-vscode/docs/architecture/VSCODE_PARITY_MATRIX.md) — Complete `microsoft/vscode` (`src/vs/`, `vscode.d.ts`, 38 `contributes`) mapping
- [EXTENSION_CONVERTER_SPEC.md](file:///d:/Other%20Proj/rust-vscode/docs/architecture/EXTENSION_CONVERTER_SPEC.md) — 8-stage pipeline, 6-tier classifier, `.rvx` schema, Known-Native Replacement Table
- [RPC_PROTOCOL_SPEC.md](file:///d:/Other%20Proj/rust-vscode/docs/architecture/RPC_PROTOCOL_SPEC.md) — `MainThread*` <-> `ExtHost*` 13-byte binary framing & marshaling

## Architecture Decision Records (ADRs)
- [docs/adr/README.md](file:///d:/Other%20Proj/rust-vscode/docs/adr/README.md) — All 12 accepted ADRs (`ADR-0001` through `ADR-0012`) + standard template

## API Reference & Guides
- [EXTENSION_HANDLER_API.md](file:///d:/Other%20Proj/rust-vscode/docs/api/EXTENSION_HANDLER_API.md) — Direct CLI, HTTP/JSON, and Rust SDK API for pulling & converting extensions
- [GETTING_STARTED.md](file:///d:/Other%20Proj/rust-vscode/docs/guides/GETTING_STARTED.md) — Build, test, and run OxideCode locally
- [EXTENSION_COMPAT_TESTING.md](file:///d:/Other%20Proj/rust-vscode/docs/guides/EXTENSION_COMPAT_TESTING.md) — Golden Top-100 Extension Compatibility Harness
