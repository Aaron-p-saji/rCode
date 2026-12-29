# ADR-0012: Security Sandboxing, Capability Auditing & Supply-Chain Hardening

- **Status**: Accepted
- **Date**: 2026-12-29
- **Deciders**: Chief Architect, Extension Converter Agent, Extension Host Agent
- **Affected Crates**: `crates/oxide-platform`, `crates/oxide-ext-converter`, `crates/oxide-ext-host`, `crates/oxide-workbench`

## Context
Pulling third-party VS Code extensions directly via API and running them automatically within minutes introduces a critical supply-chain attack surface: malicious `.vsix` archives (Zip-Slip, Zip-Bombs), credential theft (`~/.ssh`, env vars, cloud tokens), arbitrary shell execution in untrusted cloned repositories, and XSS/local-file exfiltration inside WebViews.

## Decision
Bake **defense-in-depth security** into every stage of the Extension Handler & Runtime:
1. **Archive Hardening (`oxide-ext-converter`)**:
   - Strict Zip-Slip canonical path validation (no `..`, no absolute paths, no escaping symlinks).
   - Strict Zip-Bomb caps (max 512 MiB uncompressed, 25,000 files, 128 MiB per file).
   - Mandatory SHA-256 content addressing for every pulled `.vsix` and emitted `.rvx` artifact.
2. **Pre-Activation Capability Audit (`CapabilityManifest`)**:
   - Before any Tier 1–5 extension executes a single line of JS, static analysis surfaces a transparent `CapabilityManifest` (filesystem access, subprocess spawning, network access, native `.node` binaries, secret storage, proposed APIs, WebViews) and risk level (`Low`, `Medium`, `Elevated`, `High`).
   - Users & enterprise policies can configure allow/deny rules (e.g., `--deny-native-addons`, `--tier0-only`, `--require-approval-above medium`).
3. **Workspace Trust Parity (`oxide-platform::trust`)**:
   - Mirrors VS Code's `capabilities.untrustedWorkspaces`: untrusted repositories default to Restricted Mode, blocking automatic extension activation, tasks, debug adapters, and workspace settings overrides until the user explicitly trusts the folder.
4. **OS-Backed Secrets & Process Isolation**:
   - `SecretStorage` routes exclusively through OS credential stores (Windows DPAPI/Credential Manager, macOS Keychain, Linux Secret Service).
   - Tier 2–4 extensions execute in isolated child processes; Tier 5 WebViews enforce strict CSP + `localResourceRoots` + unique origins.

## Alternatives Considered
1. **Trust extensions implicitly on install**: Unacceptable for an automated API pull-and-convert pipeline where users install packages rapidly.

## Consequences
- **Positive**: Makes OxideCode *more* transparent and auditable than vanilla VS Code—users see an exact static capability report before an extension runs.
- **Negative**: Static regex/AST capability detection can have occasional false positives on minified/obfuscated bundles (reported clearly as `OpaqueBundleWarning` rather than false safety).
- **Verification**: Security unit tests for Zip-Slip, Zip-Bomb, Restricted Workspace Trust blocking, and WebView root escape prevention.
