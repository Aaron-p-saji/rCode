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

---

## Addendum (2027-01-02 — Phase 21: Configurable Federated Marketplace & User Choice)

In Phase 21 (`T148`–`T150`), users requested direct access to the full ~60,000+ VS Code extension catalog (including extensions such as `anthropic.claude-code` that are published on Visual Studio Marketplace but not yet mirrored to Open VSX) while keeping Open VSX and self-hosted mirrors first-class citizens.

### Updated Decision
1. **Configurable `RegistrySource` (`extensions.gallery.source`)**:
   - `all` *(default)*: `FederatedRegistry` queries **Visual Studio Marketplace** (`https://marketplace.visualstudio.com/_apis/public/gallery/extensionquery`) and **Eclipse Open VSX** (`https://open-vsx.org/api`) concurrently, deduplicates by lowercase `publisher.name`, backfills missing icon/README/changelog assets across registries, selects exact platform-targeted `.vsix` builds (`win32-x64` -> universal -> fallback), and transparently handles gzip-encoded CDN `.vsix` streams.
   - `vscode`: Queries Visual Studio Marketplace only.
   - `openvsx`: Queries Eclipse Open VSX only (strict 100% open-source / ToS-neutral mode).
   - Custom URL (`https://...`): Queries a private enterprise Open VSX or VS Gallery mirror.
2. **Honest Identity & ToS Transparency**:
   - `VsMarketplaceRegistry` identifies itself honestly via `User-Agent: OxideCode/<version>` (zero Microsoft client spoofing, zero bundled proprietary keys).
   - The UI displays the exact registry source (`VS Marketplace` vs `Open VSX`) in both CLI search output and the Extension Detail tab, and lets users switch instantly between `All`, `VS Code Marketplace`, and `Open VSX Registry` from the Extensions sidebar Filter menu, `settings.json` (`"extensions.gallery.source"`), or CLI (`--source` / `OXIDE_REGISTRY_SOURCE`).
   - Proprietary Microsoft-exclusive extensions (e.g., `ms-python.vscode-pylance`) remain governed by Microsoft's own extension license and Marketplace Terms of Use; users who require strict Open VSX compliance can set `"extensions.gallery.source": "openvsx"` at any time.
