# Getting Started with OxideCode

## 1. Prerequisites

- **Rust Toolchain**: Stable Rust (>= 1.82) via [rustup.rs](https://rustup.rs/)
  - Windows: `winget install Rustlang.Rustup` (plus Visual Studio C++ Build Tools)
  - macOS / Linux: `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`
- **Git**: Any recent version (`git --version`)
- **Optional (Tier 4 N-API Sidecar only)**: Node.js 20+ LTS (`node --version`) ONLY if running extensions containing unmapped third-party C++ `.node` binaries.

## 2. Build & Verify the Workspace

```powershell
# Format check
cargo fmt --all -- --check

# Compile all 8 layered crates
cargo check --workspace --all-targets

# Run all unit & synthetic VSIX conversion tests
cargo test --workspace

# Strict lint gate
cargo clippy --workspace --all-targets -- -D warnings
```

## 3. Try the Direct VS Code Extension Handler & Converter

### Pull & Convert Directly from Open VSX API
```powershell
# Tier 0 Declarative Theme (converts to zero-JS Rust assets in < 100 ms)
cargo run -p oxide-cli -- ext pull dracula-theme.theme-dracula

# Tier 3 Formatter Extension
cargo run -p oxide-cli -- ext pull esbenp.prettier-vscode

# Search Open VSX registry
cargo run -p oxide-cli -- ext search "rust analyzer" --limit 5
```

### Convert an Offline `.vsix` Package
```powershell
cargo run -p oxide-cli -- ext convert .\my-extension.vsix
```

### Start the Local Direct Handler HTTP API Server
```powershell
cargo run -p oxide-cli -- ext serve --bind 127.0.0.1:7842
```

Then pull and convert an extension directly over HTTP:
```powershell
Invoke-RestMethod -Method Post -Uri "http://127.0.0.1:7842/v1/extensions/pull" `
  -ContentType "application/json" `
  -Body '{"extensionId":"dracula-theme.theme-dracula","autoActivate":true}'
```

## 4. Next Steps for Contributors & AI Agents
- Read [`AGENTS.md`](file:///d:/Other%20Proj/rust-vscode/AGENTS.md) and [`RULES.md`](file:///d:/Other%20Proj/rust-vscode/RULES.md).
- Check [`HANDOFF.md`](file:///d:/Other%20Proj/rust-vscode/HANDOFF.md) and pick an open task in [`TASKS.md`](file:///d:/Other%20Proj/rust-vscode/TASKS.md).
