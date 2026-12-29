# ADR-0009: Extension Registry Strategy — Open VSX Default & Marketplace ToS Compliance

- **Status**: Accepted
- **Date**: 2026-12-29
- **Deciders**: Chief Architect, Extension Converter Agent
- **Affected Crates**: `crates/oxide-ext-converter`, `crates/oxide-cli`

## Context
Microsoft's Visual Studio Marketplace (`marketplace.visualstudio.com`) Terms of Use restrict direct API access and certain proprietary extensions (such as Pylance and C/C++ IntelliSense) exclusively to official Microsoft Visual Studio / VS Code builds. Open-source forks such as VSCodium and Eclipse Theia avoid legal and operational risk by defaulting to the **Eclipse Open VSX Registry** (`https://open-vsx.org/api`).

At the same time, enterprise users frequently host private internal VSIX registries, and individual developers often want to install local `.vsix` files they built or downloaded directly.

## Decision
1. **Default Public Registry = Open VSX (`https://open-vsx.org/api`)**: All out-of-the-box `oxide ext search` and `oxide ext pull <publisher.name>` calls query the public, vendor-neutral Open VSX REST API (`GET /api/-/search`, `GET /api/{namespace}/{name}`, platform-specific `.vsix` download endpoints).
2. **Pluggable `ExtensionRegistry` Trait**: Abstract registry communication behind `ExtensionRegistry` so OxideCode natively supports:
   - `OpenVsxRegistry` (default public or self-hosted Open VSX instance)
   - `LocalVsixRegistry` (local `.vsix` file paths and offline corporate `.vsix` folder mirrors)
   - `CustomGalleryRegistry` (user-configured enterprise registry URL via `OXIDE_EXTENSION_REGISTRY` or `settings.json`, without bundling Microsoft proprietary keys or spoofing Microsoft client identities).
3. **Clear License & Compatibility Transparency**: Surface extension license metadata (`license` field from Open VSX / `package.json`) in `ConversionReport` and CLI output before activation.

## Alternatives Considered
1. **Hardcode Microsoft `marketplace.visualstudio.com/_apis/public/gallery/extensionquery` as default**: Violates Microsoft Marketplace Terms of Service for non-Microsoft IDEs and risks IP blocking / takedowns. Rejected.
2. **Build a brand-new OxideCode-only marketplace**: Rebuilds an ecosystem from zero and contradicts the user requirement to pull existing VS Code extensions via direct API immediately. Rejected.

## Consequences
- **Positive**: 100% open-source legally clean distribution, immediate access to thousands of popular VS Code extensions on Open VSX (`rust-analyzer`, `Prettier`, `ESLint`, `GitLens`, `Dracula`, `Vim`, `Go`, `Tailwind`, `Draw.io`, etc.), plus instant support for local `.vsix` sideloading and private corporate mirrors.
- **Negative**: A small set of closed-source Microsoft-exclusive extensions (e.g., Pylance) are not published on Open VSX; users rely on open-source equivalents (`basedpyright` / `pyright`) or local `.vsix` where their own license permits.
- **Verification**: Integration tests mocking Open VSX API responses and testing local `.vsix` directory ingestion.
