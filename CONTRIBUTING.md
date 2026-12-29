# Contributing to OxideCode

Thank you for contributing to **OxideCode**! Both human engineers and AI coding agents follow the exact same engineering standards to keep the Rust codebase clean, fast, safe, and faithfully compatible with the VS Code extension ecosystem.

## 1. Required Reading Before Submitting Code
1. [RULES.md](file:///d:/Other%20Proj/rust-vscode/RULES.md) and all modular rules in [`.rules/`](file:///d:/Other%20Proj/rust-vscode/.rules).
2. [AGENTS.md](file:///d:/Other%20Proj/rust-vscode/AGENTS.md) and the owning role spec under [`agents.d/`](file:///d:/Other%20Proj/rust-vscode/agents.d).
3. Relevant Architecture Decision Records in [`docs/adr/`](file:///d:/Other%20Proj/rust-vscode/docs/adr).

## 2. Pull Request Checklist
- [ ] References an explicit Task ID in [`TASKS.md`](file:///d:/Other%20Proj/rust-vscode/TASKS.md) (e.g., `T020`).
- [ ] Respects Cargo crate layering boundaries (`Rule 02` / `ADR-0001`).
- [ ] Preserves `#![forbid(unsafe_code)]` in safe crates; documents `// SAFETY:` invariants in FFI crates (`Rule 01`).
- [ ] Includes unit tests and VS Code semantic parity tests (`Rule 03`).
- [ ] Passes `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`.
- [ ] Includes a new/updated ADR in `docs/adr/` if introducing structural, protocol, or `.rvx` schema changes.
- [ ] Updates [`HANDOFF.md`](file:///d:/Other%20Proj/rust-vscode/HANDOFF.md) and [`TASKS.md`](file:///d:/Other%20Proj/rust-vscode/TASKS.md) if closing a milestone or handing off work.

## 3. Clean-Room & Licensing Policy
OxideCode is an independent clean-room Rust implementation inspired by open-source Code-OSS (`microsoft/vscode`, MIT License). Do not paste proprietary/closed-source code, proprietary Microsoft branding assets, or Microsoft Marketplace API secrets into this repository. New Rust crate dependencies MUST use permissive open-source licenses compatible with MIT / Apache-2.0.
