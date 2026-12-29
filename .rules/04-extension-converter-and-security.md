# Rule 04 — Extension Converter & Security Rules

## 1. Direct-API Extension Ingestion & ToS Compliance
- Default registry endpoint MUST be **Open VSX** (`https://open-vsx.org/api`).
- Registry clients MUST be pluggable via the `ExtensionRegistry` trait so enterprises can point to private internal registries, local VSIX directories, or user-configured mirrors.
- Never hardcode Microsoft proprietary keys or spoof Microsoft Visual Studio Code user-agents against endpoints whose Terms of Service forbid non-Microsoft clients. See [ADR-0009](file:///d:/Other%20Proj/rust-vscode/docs/adr/0009-extension-registry-open-vsx-and-marketplace-tos.md).

## 2. VSIX Unpacking & Archive Safety
- Enforce **Zip-Slip protection**: reject any archive entry containing `..`, absolute paths, drive prefixes, or symlinks escaping the extraction root.
- Enforce **Zip-Bomb limits**: enforce max uncompressed archive size (default 512 MB), max file count (default 25,000), and max compression ratio thresholds before inflating.
- Compute and record SHA-256 content digests of both the raw `.vsix` archive and the emitted `.rvx` converted bundle for deterministic caching and integrity verification.

## 3. Deterministic 6-Tier Classification & Conversion
- Every extension MUST receive a deterministic `ConversionReport` containing:
  - `extension_id` (`publisher.name`), `version`, `target_platform`, `vsix_sha256`
  - Assigned `ExecutionTier` (`Tier0Declarative` .. `Tier5WebviewHybrid`)
  - Extracted `CapabilityManifest` (filesystem, network, subprocess, native `.node` binaries, secret storage, proposed APIs, webviews)
  - `CompatibilityScore` (0..=100) + itemized warnings / fallbacks / native-replacement mappings
- Never silently drop a `.node` native addon: either map it via the audited **Known-Native Rust Replacement Table** (e.g., `vscode-ripgrep`, `node-pty`, `vscode-oniguruma`, `keytar`) OR mark it for **Tier 4 Isolated N-API Sidecar Execution**.

## 4. Sandboxing & Workspace Trust
- Untrusted workspaces MUST restrict extension activation strictly according to `capabilities.untrustedWorkspaces` in `package.json` (`supported: true | false | "limited"`).
- Tier 2/3/4/5 extensions MUST NEVER access OS credentials directly; all secrets route through `MainThreadSecretState` backed by OS Keychain/DPAPI/libsecret.
- WebViews (Tier 5) MUST enforce strict Content-Security-Policy (CSP), unique origin isolation, and explicit `localResourceRoots` allowlists.
