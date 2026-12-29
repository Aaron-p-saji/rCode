# Handoff 0006 — Phase 5: Tier 5 WebViews, Custom Editors, Notebooks (.ipynb) & AI/MCP APIs

- **Date**: 2026-12-29
- **Integration Branch**: `phase-5/webviews-notebooks-and-ai-mcp` -> merged into `master` via `--no-ff`
- **Architecture Decision**: [`ADR-0016`](file:///d:/Other%20Proj/rust-vscode/docs/adr/0016-phase5-webviews-notebooks-and-ai-mcp.md)
- **Verification**: `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings` (0 warnings), `cargo check --no-default-features`, `cargo test --workspace --all-features` (**64 passed, 0 failed**)

## Delivered Branches (`T060`–`T063`)
- `phase-5/bootstrap-phase4-done-and-adr0016`
- `phase-5/T060-T061-webview-sandbox-and-bridge`: `WebviewResourcePolicy`, `build_vscode_theme_css`, `ACQUIRE_VSCODE_API_JS`, `WebviewPanelStore`, `CustomEditorRegistration`
- `phase-5/T062-notebooks-and-custom-editors`: Lossless `.ipynb` v4 parser/serializer & `NotebookService`
- `phase-5/T063-ai-mcp-and-phase5-rpc`: `AiMcpRegistry` (`vscode.lm`, `vscode.chat`, `vscode.mcp`) + all Phase 5 `MainThread*` RPC proxies & JS shims + E2E test
