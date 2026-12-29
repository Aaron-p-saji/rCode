# Golden Top-100 VS Code Extension Compatibility Harness

> **Owner**: `agents.d/08-qa-compat-benchmark-agent.md`
> **Purpose**: Continuously measure and certify OxideCode's end-to-end compatibility across real-world VS Code extensions spanning all 6 converter tiers.

---

## 1. Stratified Golden Test Matrix

The compatibility harness pulls real extensions from Open VSX across every architectural tier so no subsystem silently regresses:

| Tier | Representative Golden Extensions (Open VSX IDs) | Automated Verification Assertion |
| :---: | :--- | :--- |
| **Tier 0 (Declarative)** | `dracula-theme.theme-dracula`, `Catppuccin.catppuccin-vsc`, `PKief.material-icon-theme`, `ms-vscode.sublime-keybindings`, `tamasfe.even-better-toml` (grammar) | Pull -> Convert < 100 ms; 0 JS files executed; theme colors & TextMate scopes mount cleanly in `oxide-workbench` |
| **Tier 1 (LSP / Tooling Wrapper)** | `rust-lang.rust-analyzer`, `llvm-vs-code-extensions.vscode-clangd`, `golang.go`, `redhat.vscode-yaml` | Pull -> Convert -> Activate on language open -> Hover & Diagnostics returned via `oxide-rpc` |
| **Tier 2 (Pure Web / JS)** | `usernamehw.errorlens`, `Gruntfuggly.todo-tree`, `streetsidesoftware.code-spell-checker` | Runs inside embedded Rust JS isolate with 0 Node native calls; decorations & tree views populate |
| **Tier 3 (Full Node JS/TS)** | `esbenp.prettier-vscode`, `dbaeumer.vscode-eslint`, `vscodevim.vim`, `yzhang.markdown-all-in-one`, `bradlc.vscode-tailwindcss` | Runs in isolated `oxide-ext-host` (`deno_core` + `deno_node`); format/lint/motion commands succeed |
| **Tier 4 (Native `.node` Addons)** | `eamodio.gitlens`, `vadimcn.vscode-lldb`, extensions bundling `@vscode/ripgrep` / `node-pty` / `keytar` | Known-Native Rust replacements intercepted cleanly; arbitrary `.node` runs in isolated Tier 4 sidecar |
| **Tier 5 (WebView / Notebook)** | `hediet.vscode-drawio`, `mhutchie.git-graph`, `humao.rest-client`, Jupyter `.ipynb` extensions | `wry` WebView renders with strict CSP, `--vscode-*` CSS theme vars synced, `acquireVsCodeApi()` round-trip passes |

---

## 2. Five-Stage Smoke Gate Per Extension

Every extension in the Golden Suite is graded on 5 binary checkpoints:
1. **`PULL_OK`**: Registry lookup + SHA-256 download succeeds for current OS/arch.
2. **`CONVERT_OK`**: Zip-safe unpack + manifest parse + 6-tier classification + `.rvx` emission succeeds with zero panics.
3. **`AUDIT_OK`**: Capability audit completes and computes accurate risk level & native replacement mapping.
4. **`ACTIVATE_OK`**: Extension activates cleanly on its declared/implicit `ActivationEvent` without crashing `oxide-ext-host`.
5. **`SMOKE_OK`**: At least one representative command, theme load, diagnostic, formatting edit, or WebView message completes within SLA.

## 3. SLA & Regression Budgets
- **Target v1.0 Pass Rate**: `>= 95%` across all 100 golden extensions (`100%` for Tier 0).
- **Regression Gate**: Any PR reducing pass count by even 1 extension blocks merge unless an explicit ADR/waiver is approved by `Agent 00`.
