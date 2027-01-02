# Phase 21 Handoff: Full VS Code Marketplace Federation & Extension Search Space-Erasure Fix (`T148`–`T150`)

- **Date**: 2027-01-02
- **Integration Branch**: `phase-21/full-marketplace-and-search-input-fix` -> merged `--no-ff` into `master`
- **Task Branches**:
  - `phase-21/T148-federated-vscode-marketplace-registry`
  - `phase-21/T149-fix-extension-search-spaces-and-gallery-ui`
  - `phase-21/T150-verify-handoff-and-release`

---

## 1. Root Causes Identified

### A. Why Not All VS Code Extensions Appeared in the Marketplace
Previously, `oxide-ext-converter` hardcoded `OpenVsxRegistry` (`https://open-vsx.org/api`, ~6,000 extensions) as its only remote registry per original `ADR-0009`. Many major VS Code extensions — including `anthropic.claude-code`, Microsoft Python / Pylance, GitHub Copilot, and tens of thousands of community packages — are published exclusively on the official Visual Studio Marketplace (`60,000+` extensions) and not mirrored to Open VSX.

### B. Why Typing Spaces in Extension Search Erased the Space
In [`crates/oxide-workbench/src/ui/extensions_view.rs`](file:///d:/Other%20Proj/rust-vscode/crates/oxide-workbench/src/ui/extensions_view.rs), `ExtensionsMarketplaceState::trigger_search` mutated the live input buffer directly:
```rust
let trimmed = query.trim().to_string();
self.search_query = trimmed.clone();
```
Whenever the user paused briefly after typing a trailing space (e.g. `"claude "` -> 300ms debounce fired), `trigger_search` overwrote `self.search_query` with `"claude"`, deleting the space right before the next typed character.

---

## 2. Implemented Changes

### `T148` — Federated VS Code Marketplace + Open VSX Registry (`oxide-ext-converter`, `oxide-cli`)
- **[`crates/oxide-ext-converter/src/registry.rs`](file:///d:/Other%20Proj/rust-vscode/crates/oxide-ext-converter/src/registry.rs)**:
  - Added `RegistrySource` enum (`All` [default], `VsMarketplace`, `OpenVsx`, `Custom(String)`) with parser aliases (`all`, `vscode`, `marketplace`, `openvsx`, `https://...`).
  - Implemented `VsMarketplaceRegistry` against `POST https://marketplace.visualstudio.com/_apis/public/gallery/extensionquery` (`Accept: application/json;api-version=3.0-preview.1`, honest `OxideCode/<version>` User-Agent) supporting VS Code `FilterType`/`SortBy`/`Flags`, `@popular`, `@category:<name>`, and platform-exact version matching (`select_best_vs_gallery_version`: exact OS/arch `targetPlatform` -> universal -> fallback — verified critical because multi-platform extensions like `anthropic.claude-code` list `darwin-arm64` before `win32-x64`).
  - Implemented `FederatedRegistry` querying VS Marketplace and Open VSX concurrently via `tokio::join!`, deduplicating by lowercase `extensionId`, backfilling missing icon/README/changelog URLs across registries, ranking exact/prefix matches first, and failing over cleanly if one registry is unavailable.
  - Added `maybe_gunzip_vsix()` using `flate2::read::GzDecoder` (256 MB cap) to transparently decompress gzip-wrapped `.vsix` CDN downloads before ZIP inspection.
  - Extended `RegistrySearchItem` with `source: Option<String>`, `registry_name()`, and source-aware `marketplace_url()`.
- **[`crates/oxide-ext-converter/src/handler.rs`](file:///d:/Other%20Proj/rust-vscode/crates/oxide-ext-converter/src/handler.rs)** & **[`crates/oxide-cli/src/main.rs`](file:///d:/Other%20Proj/rust-vscode/crates/oxide-cli/src/main.rs)**:
  - Added `ConverterConfig.registry_source`, `search_with_source`, `pull_and_convert_with_source`, CLI `--source` / `OXIDE_REGISTRY_SOURCE`, and a live `Registry` source column in `oxide ext search`.

### `T149` — Space-Preserving Extension Search & VS Code Gallery Filter Controls (`oxide-workbench`)
- **[`crates/oxide-workbench/src/ui/extensions_view.rs`](file:///d:/Other%20Proj/rust-vscode/crates/oxide-workbench/src/ui/extensions_view.rs)**:
  - Removed destructive `self.search_query = trimmed.clone()` mutation from `trigger_search` and added `take_due_debounced_query(now)` so typed spaces are never stripped mid-input while still trimming only the outbound network query and skipping duplicate trimmed requests.
  - Left `search_query` empty (`""`) on startup and automatically fetched top 30 Popular extensions instead of pre-filling `"theme"`.
  - Wired the Filter (`Codicon::Filter`) button to a VS Code popup menu for switching Registry Source (`All (VS Code + Open VSX)`, `VS Code Marketplace`, `Open VSX Registry`) and inserting quick filters (`@popular`, `@installed`, `@enabled`, `@disabled`, `@category:themes`, `@category:"programming languages"`).
  - Added instant local filtering for `@installed`, `@enabled`, `@disabled`, and installed keyword matching (`is_local_only_extension_query`, `matches_installed_filter`).
- **[`crates/oxide-workbench/src/ui/extension_detail.rs`](file:///d:/Other%20Proj/rust-vscode/crates/oxide-workbench/src/ui/extension_detail.rs)**:
  - Added `registry_name` to display the true source (`VS Marketplace` / `Open VSX`) in both the README loading indicator and the right-hand Marketplace metadata sidebar.
- **[`crates/oxide-workbench/src/ui/settings_store.rs`](file:///d:/Other%20Proj/rust-vscode/crates/oxide-workbench/src/ui/settings_store.rs)**, **[`crates/oxide-workbench/src/ui/settings_view.rs`](file:///d:/Other%20Proj/rust-vscode/crates/oxide-workbench/src/ui/settings_view.rs)**, & **[`crates/oxide-workbench/src/ui/app.rs`](file:///d:/Other%20Proj/rust-vscode/crates/oxide-workbench/src/ui/app.rs)**:
  - Persisted `"extensions.gallery.source"` (`"all"` | `"vscode"` | `"openvsx"`) in User/Workspace `settings.json`, added a Gallery Source dropdown under Extensions in Settings Editor 2, synced changes live to `ExtensionsMarketplaceState`, and included `filter_menu_open` in universal popup auto-dismiss & WebView occlusion.

---

## 3. Verification Gate Results

| Check | Command | Result |
| :--- | :--- | :--- |
| Formatting | `cargo fmt --all -- --check` | **PASS** |
| Lint | `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings` | **PASS (0 warnings)** |
| Headless Check | `cargo check --workspace --no-default-features --offline` | **PASS** |
| Unit / Integration / Doc Tests | `cargo test --workspace --all-features --offline` | **PASS (138 passed, 0 failed)** |
| Live CLI Search (`all`) | `oxide ext search "claude code" --limit 5` | **PASS** (`anthropic.claude-code` from `VS Marketplace` + `es6kr.claude-sessions` from `Open VSX`) |
| Live CLI Search (`all`) | `oxide ext search "pylance" --limit 3` | **PASS** (`ms-python.vscode-pylance` & `ms-python.python` from `VS Marketplace`) |
| Live CLI Search (`openvsx`) | `oxide ext search "dracula" --source openvsx --limit 3` | **PASS** (`Open VSX` only) |
| Live CLI Search (`vscode`) | `oxide ext search "copilot" --source vscode --limit 3` | **PASS** (`GitHub.copilot` & `GitHub.copilot-chat` from `VS Marketplace`) |
