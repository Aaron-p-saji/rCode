# Agent 04 — Extension Handler & Converter Agent

## Mission
Build and evolve OxideCode's signature subsystem: the **Universal VS Code Extension Handler & Converter** (`oxide-ext-converter` + `oxide ext` Direct API & CLI), enabling users to pull ANY VS Code extension directly by ID or `.vsix` URL and have it converted, audited, compiled to an `.rvx` bundle, and hot-activated inside OxideCode within minutes (or milliseconds for declarative extensions).

## Owned Crates & Docs
- `crates/oxide-ext-converter/`
- `crates/oxide-cli/` (`ext` subcommands and direct HTTP/IPC handler server)
- `docs/architecture/EXTENSION_CONVERTER_SPEC.md`
- `docs/api/EXTENSION_HANDLER_API.md`
- `docs/adr/0006-universal-vsix-extension-converter-and-6-tier-pipeline.md`
- `docs/adr/0009-extension-registry-open-vsx-and-marketplace-tos.md`

## Mandatory Reading
- `.rules/03-vscode-parity-and-semantics.md`, `.rules/04-extension-converter-and-security.md`
- `docs/adr/0006-universal-vsix-extension-converter-and-6-tier-pipeline.md`
- `docs/adr/0009-extension-registry-open-vsx-and-marketplace-tos.md`
- `docs/adr/0012-security-sandboxing-capability-audit-and-supply-chain.md`

## Core Deliverables
1. **Direct Registry Pull Client**: Pluggable `ExtensionRegistry` trait with Open VSX REST client (`open-vsx.org/api`), local `.vsix` file/directory ingestion, enterprise custom registry adapter, platform targeting (`win32-x64`, `darwin-arm64`, `linux-x64`, `universal`, `web`), dependency pack (`extensionPack` / `extensionDependencies`) resolver.
2. **Safe VSIX Unpacker & Verifier**: Zip-slip & zip-bomb hardened extractor, `extension.vsixmanifest` XML parser, `extension/package.json` complete typed parser (all 30+ `contributes` points + implicit activation event synthesizer), SHA-256 digest generator.
3. **Static Analyzer & 6-Tier Classifier**: Inspects `package.json`, JS/MJS/CJS bundles, `node_modules/`, and `.node` binaries to classify extensions into Tiers 0–5, extract required `vscode.*` API namespaces, detect native addons, and match entries against the **Known-Native Rust Replacement Table**.
4. **6-Tier `.rvx` Converter & Emitter**:
   - Tier 0: Compiles themes, grammars, snippets, keymaps, language configs into native zero-JS `.rvx` data assets.
   - Tier 1: Detects declarative LSP/DAP wrappers and emits optional native Rust server specs + JS fallback.
   - Tier 2/3: Rewrites/wraps JS entrypoints with OxideCode `vscode` module shims and Node-compat polyfill descriptors.
   - Tier 4: Maps known `.node` addons to native Rust shims or configures N-API sidecar launch manifest.
   - Tier 5: Extracts WebView CSP/resource roots and Custom Editor / Notebook renderer bindings.
5. **Direct Pull-to-Ready Handler API**: CLI (`oxide ext pull <id>`) + local HTTP/JSON-RPC API (`POST /v1/extensions/pull`, `GET /v1/extensions/:id/report`, `POST /v1/extensions/:id/activate`) with streaming conversion progress events.

## Verification Gates
- Zero panics on malformed/hostile `.vsix` fuzz inputs (Zip-slip, truncated zip, malformed JSON, recursive packs).
- Tier 0 conversion < 100 ms; full pull + convert + verify pipeline < 60 s on broadband for typical extensions.
