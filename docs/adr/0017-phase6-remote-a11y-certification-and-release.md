# ADR-0017: Phase 6 Headless Remote Server, Accessibility Audit, Certification Harness & Release Pipeline

- **Status**: Accepted
- **Date**: 2026-12-29
- **Deciders**: Chief Architect (`00-orchestrator`), ExtHost/RPC Squad (`05`), QA/Compat Squad (`08`)
- **Extends**: ADR-0005, ADR-0008, ADR-0012

---

## Decisions

1. **Authenticated TCP Binary `oxide-rpc` Remote Server (`oxide remote serve`, `T070`)**:
   - Reuse OxideCode's exact 13-byte binary `RpcPeer` directly over SSH-tunneled or loopback TCP sockets (`oxide-workbench::contrib::remote`).
   - Protect connections with a per-session bearer token handshake (`OXIDE-REMOTE-V1 <token>\n`) verified using constant-time byte comparison before upgrading the stream to `RpcPeer`.
   - Zero extra network protocol crates — built purely on `tokio::net::TcpListener` / `TcpStream`.

2. **WCAG AA Accessibility & Keyboard Navigation Audit (`T071`)**:
   - Pair `egui`/`eframe`'s built-in `accesskit_winit` tree with an executable `audit_workbench_accessibility()` verification model (`oxide-workbench::a11y`) asserting unique focus order, non-empty accessible labels, and keyboard shortcut reachability across all primary Workbench regions.

3. **Executable Golden 6-Tier Extension Compatibility & Adversarial Security Harness (`T072`–`T073`)**:
   - Add `crates/oxide-workbench/tests/phase6_certification.rs` running an end-to-end 6-tier compatibility suite (Tier 0 through Tier 5) plus randomized adversarial fuzz-style torture suites against the VSIX unpacker, manifest parser, `when`-clause parser, `oxide-rpc` binary frame decoder, and `PieceTreeTextBuffer` edit SLAs.

4. **CI & Reproducible Release Packaging (`T074`)**:
   - Ship `.github/workflows/ci.yml` and `scripts/package-release.ps1` building stripped LTO single-binary artifacts with SHA-256 checksum manifests.
