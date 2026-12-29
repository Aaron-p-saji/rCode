# Direct VS Code Extension Handler & Converter API (`EXTENSION_HANDLER_API.md`)

> **Implementation**: `crates/oxide-ext-converter` (Rust SDK) & `crates/oxide-cli` (`oxide ext ...` CLI + local HTTP API server)
> **Purpose**: Pull **any** VS Code extension directly by ID or `.vsix` source, automatically verify, classify (Tiers 0–5), convert into a native `.rvx` OxideCode bundle, audit capabilities, and activate inside OxideCode within seconds to minutes.

---

## 1. CLI Interface (`oxide ext`)

### Pull, Convert & Install Directly From Registry API
```bash
# Pull latest version for current OS/arch from Open VSX, convert to .rvx, and register:
oxide ext pull dracula-theme.theme-dracula
oxide ext pull esbenp.prettier-vscode
oxide ext pull rust-lang.rust-analyzer --version 0.3.2200

# Recursively resolve and convert transitive extensionDependencies & extensionPack graphs:
oxide ext pull rust-lang.rust-analyzer --with-deps

# Use a custom/enterprise Open VSX compatible registry:
oxide ext pull myorg.internal-tool --registry https://extensions.internal.corp/api

# Enforce strict security policy (e.g., deny unmapped native .node addons):
oxide ext pull some.extension --deny-native-addons
```

### Search Registry
```bash
oxide ext search "rust" --limit 10
```

### Convert a Local `.vsix` File Offline
```bash
oxide ext convert ./path/to/extension.vsix --out ./converted-store
```

### Inspect Compatibility & Security Audit Report
```bash
oxide ext inspect dracula-theme.theme-dracula
```

### List Installed `.rvx` Extensions
```bash
oxide ext list --json
```

### Start the Local Direct HTTP Handler API Server
```bash
oxide ext serve --bind 127.0.0.1:7842 --store ./oxide-extensions
```

---

## 2. Direct HTTP / JSON API (`oxide ext serve`)

Default base URL: `http://127.0.0.1:7842/v1` (bound strictly to loopback `127.0.0.1` by default for security).

### `GET /v1/health`
Returns server version, store path, supported `.rvx` schema version, and loaded extension count.

### `GET /v1/registry/search?q=<query>&limit=<n>`
Queries the configured `ExtensionRegistry` (default: Open VSX) and returns matching extension summaries.

### `POST /v1/extensions/pull`
Pulls an extension from the registry API, runs the full 8-stage converter pipeline, writes the `.rvx` bundle atomically, and registers it for immediate activation.

**Request Body:**
```json
{
  "extensionId": "esbenp.prettier-vscode",
  "version": null,
  "registryUrl": null,
  "autoActivate": true,
  "allowNativeSidecar": true
}
```

**Response (`200 OK`):**
```json
{
  "extensionId": "esbenp.prettier-vscode",
  "version": "11.0.0",
  "rvxPath": "/data/oxide/extensions/esbenp.prettier-vscode-11.0.0-9f4a21c8",
  "tier": "Tier3NodeRuntime",
  "compatibilityScore": 94,
  "verdict": "NativeReady",
  "conversionDurationMs": 842,
  "capabilities": {
    "filesystemAccess": true,
    "subprocessSpawn": false,
    "networkAccess": false,
    "nativeAddons": [],
    "nativeReplacements": [],
    "webviews": false,
    "riskLevel": "Medium"
  },
  "activationEvents": [
    "onCommand:prettier.forceFormatDocument",
    "onLanguage:javascript",
    "onLanguage:typescript"
  ],
  "warnings": []
}
```

### `POST /v1/extensions/convert-local`
Converts a local `.vsix` file on disk into an `.rvx` bundle and registers it.

**Request Body:**
```json
{
  "vsixPath": "/downloads/my-extension-1.2.3.vsix",
  "allowNativeSidecar": true
}
```

### `GET /v1/extensions`
Lists all installed `.rvx` bundles with their assigned `ExecutionTier`, `CompatibilityScore`, and activation state.

### `GET /v1/extensions/{id}`
Returns the full `RvxManifest` and `ConversionReport` for an installed extension (`publisher.name`).

---

## 3. Rust SDK Usage (`oxide-ext-converter`)

```rust
use oxide_ext_converter::{
    ConverterConfig, ExtensionHandler, PullRequest,
};

# async fn example() -> Result<(), Box<dyn std::error::Error>> {
let handler = ExtensionHandler::new(ConverterConfig::default())?;

// Pull directly from Open VSX API -> Verify -> Classify -> Convert -> Register:
let result = handler.pull_and_convert(PullRequest::by_id("dracula-theme.theme-dracula")).await?;

println!(
    "Ready in {}ms | Tier: {:?} | Compat: {}/100 ({:?})",
    result.report.conversion_duration_ms,
    result.manifest.execution_tier,
    result.report.compatibility_score,
    result.report.verdict,
);
# Ok(())
# }
```
