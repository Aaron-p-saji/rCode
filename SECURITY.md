# Security Policy (`SECURITY.md`)

## Threat Model

Because OxideCode pulls and executes third-party VS Code extensions directly via API within minutes, security is treated as a first-class architectural pillar (see [ADR-0012](file:///d:/Other%20Proj/rust-vscode/docs/adr/0012-security-sandboxing-capability-audit-and-supply-chain.md)):

1. **Archive & Supply-Chain Integrity (`oxide-ext-converter`)**:
   - All `.vsix` archives undergo strict Zip-Slip traversal validation, symlink escape rejection, decompression size caps (512 MiB total / 128 MiB per file / 25,000 files), and SHA-256 content digest verification.
2. **Pre-Execution Static Capability Auditing**:
   - Before any Tier 1–5 extension executes, `oxide-ext-converter` produces a `CapabilityManifest` and risk score highlighting filesystem access, subprocess execution, network calls, native `.node` binaries, WebViews, and secret storage usage.
3. **Workspace Trust & Restricted Mode (`oxide-platform::trust`)**:
   - Untrusted folders run in Restricted Mode by default, honoring `capabilities.untrustedWorkspaces` in `package.json` to block automatic execution of tasks, debuggers, and untrusted extensions.
4. **Process & WebView Isolation**:
   - Tier 2/3 JS extensions run in an isolated `oxide-ext-host` process; Tier 4 native `.node` addons run in a separate isolated sidecar; Tier 5 WebViews run in OS-native `wry` views enforcing strict CSP, unique origins, and `localResourceRoots` allowlists.
   - Local Extension Handler HTTP API (`oxide ext serve`) binds strictly to `127.0.0.1` loopback by default.

## Reporting a Vulnerability
Please report security issues (especially Zip-Slip bypasses, WebView `localResourceRoots` escapes, RPC framing panics, or Workspace Trust bypasses) privately via the repository's security advisory channel before public disclosure, including a minimal reproduction (e.g., synthetic `.vsix` or RPC frame hex dump).
