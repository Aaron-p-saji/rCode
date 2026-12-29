# OxideCode Visual Studio Code UI & UX Parity Plan (`VSCODE_UI_PARITY_PLAN.md`)

> **Phase**: Phase 7 (`T080`–`T086`) | **ADR**: [ADR-0018](file:///d:/Other%20Proj/rust-vscode/docs/adr/0018-phase7-vscode-visual-ui-parity-and-marketplace-ux.md)
> **Goal**: Deliver a crisp, pixel-disciplined **Visual Studio Code Dark Modern / Light Modern** desktop experience in pure Rust (`eframe`/`egui` + custom vector `Painter` Codicons) with live **Open VSX Marketplace Search & 1-Click Install**, zero Chromium bloat, and full live `.rvx` theme synchronization.

---

## 1. Workbench Shell Wireframe (1:1 VS Code Layout)

```text
+---------------------------------------------------------------------------------------------------+
| [Ox] File  Edit  View  Go  Run  Terminal  Help    [ 🔍 oxidecode — Search files / >commands ]  [◧][◨][◫] |  <- 34px Title/Menu Bar
+----+------------------------+---------------------------------------------------------+-----------+
| ▌📄 | EXPLORER           ... | [RS] app.rs ● × | [MD] README.md × |          [Diff][Map] |           |  <- 35px Tab Bar
|  🔍 | v OXIDECODE            +---------------------------------------------------------+  MINIMAP  |
|  ⎇³ |   v crates             | oxidecode › crates › oxide-workbench › src › ui › app.rs |  (72px)   |  <- 22px Breadcrumbs
|  ▷  |     v oxide-workbench  +-----+---------------------------------------------------+           |
|  ⊞³ |       > src            | ● 1 | pub struct OxideDesktopApp {                      |  ██████   |
|     |   > docs               |   2 |     workbench: Arc<OxideWorkbench>,               |  ████     |
|     |   Cargo.toml           |   3 |     handler: Arc<ExtensionHandler>,               |  ███████  |
|     |   README.md            |   4 | }                                                 |  ██       |
|     |                        +-----+---------------------------------------------------+-----------+
|     |                        | PROBLEMS (0)   OUTPUT   DEBUG CONSOLE   TERMINAL          [×]       |  <- 210px Bottom Panel
|     |                        | > PS D:\Other Proj\rust-vscode> cargo test                          |
|  ⚙  |                        |                                                                     |
+----+------------------------+---------------------------------------------------------------------+
| >< | ⎇ master | ⊗ 0  ⚠ 0 | Exts: 3                    | Lines: 42 | Spaces: 4 | UTF-8 | Rust | 🔔 |  <- 22px Status Bar
+---------------------------------------------------------------------------------------------------+
  48px         270px                                   Flexible Editor Area
```

---

## 2. Exact Visual & Design System Specifications

### 2.1 VS Code Modern Dark & Light Color Tokens (`theme_bridge.rs`)
Every surface reads directly from the active VS Code `.rvx` Color Theme JSON (e.g., Dracula, Catppuccin, One Dark Pro) with authentic **VS Code Dark Modern** defaults:

| Surface Token | VS Code Theme Key | Dark Modern Default | Light Modern Default |
| :--- | :--- | :--- | :--- |
| Title / Menu Bar | `titleBar.activeBackground` | `#181818` | `#F8F8F8` |
| Activity Bar | `activityBar.background` | `#181818` | `#F8F8F8` |
| Activity Bar Active Indicator | `activityBar.activeBorder` | `#0078D4` | `#005FB8` |
| Primary Sidebar | `sideBar.background` | `#181818` | `#F8F8F8` |
| Editor Canvas | `editor.background` | `#1F1F1F` | `#FFFFFF` |
| Editor Gutter | `editorGutter.background` | `#1F1F1F` | `#FFFFFF` |
| Active Tab Background | `tab.activeBackground` | `#1F1F1F` | `#FFFFFF` |
| Active Tab Top Accent | `tab.activeBorderTop` | `#0078D4` | `#005FB8` |
| Inactive Tab Background | `tab.inactiveBackground` | `#181818` | `#F8F8F8` |
| Panel Background | `panel.background` | `#181818` | `#F8F8F8` |
| Status Bar | `statusBar.background` | `#181818` / `#007ACC` | `#F8F8F8` / `#007ACC` |
| Hairline Borders | `sideBar.border` / `panel.border` | `#2B2B2B` | `#E5E5E5` |
| Primary Action Button | `button.background` | `#0078D4` | `#005FB8` |
| Input Field Background | `input.background` | `#313131` | `#FFFFFF` |
| Hover Row Fill | `list.hoverBackground` | `#2A2D2E` | `#E8E8E8` |
| Active Selection Row | `list.activeSelectionBackground` | `#04395E` | `#0060C0` |

### 2.2 Custom Vector Codicons (`crates/oxide-workbench/src/ui/icons.rs`)
Zero icon-font bloat — every Activity Bar, Menu, Status Bar, and File Badge icon is rendered crisp at any DPI using `egui::Painter` geometric primitives:
- `Explorer` (overlapping files), `Search` (lens + handle), `SourceControl` (git branch nodes + arc), `RunAndDebug` (play triangle + bug silhouette), `Extensions` (4-tile grid with detached top-right tile), `SettingsGear` (toothed ring), `SidebarToggle`, `PanelToggle`, `MinimapToggle`, `Bell`, `RemoteArrows`.

---

## 3. Live Extensions Marketplace Search & Install UX (`T082`)

The Extensions Sidebar (`Ctrl+Shift+X`) delivers full end-to-end VS Code Marketplace parity powered by Open VSX + OxideCode's 6-Tier `.vsix -> .rvx` converter:

1. **Instant Marketplace Search Bar**:
   - Search box (`Search Extensions in Open VSX...`) triggered by pressing `Enter` or clicking **Search**, plus 1-click discovery chips (`Popular`, `Themes`, `Rust`, `Python`, `Git`, `Prettier`).
   - Calls `ExtensionHandler::search(query, 20, None)` asynchronously on the Tokio runtime with non-blocking loading indicator and error reporting.
2. **Rich Marketplace Extension Cards**:
   - Publisher color badge + bold Display Name + version tag (`v2.25.1`)
   - Canonical ID (`publisher.name`) + description snippet
   - **1-Click `Install` button** (VS Code primary blue): pulls `.vsix` -> verifies SHA-256 -> converts to `.rvx` -> mounts directly into live `OxideWorkbench`!
   - Automatically displays **`Installed`** / **`Apply Theme`** (for Tier 0 color themes!) / **`Activate`** (for JS/LSP/Sidecar extensions) once installed.
3. **Collapsible `INSTALLED (N)` Section & Inspector Modal**:
   - Filterable installed `.rvx` list showing Execution Tier badge (`T0 Native`..`T5 WebView`), Compatibility Score (`100/100`), live runtime state (`ACTIVE` / `Installed` / `Failed`), **Activate** button, **Apply Theme** button (when applicable), and **Audit** popup displaying capabilities, risk level, and SHA-256 hash.

---

## 4. Phase 7 Task Breakdown (`T080`–`T086`)

| ID | Task | Target Files | Acceptance Criteria |
| :--- | :--- | :--- | :--- |
| `T080` | VS Code Modern Dark/Light palette tokens, flat widget visuals, hairline borders & vector Codicon painter (`icons.rs`) | `ui/theme_bridge.rs`, `ui/icons.rs` | Zero bulky egui borders; sharp 1px dividers; crisp vector icons on Activity Bar & chrome |
| `T081` | VS Code Top Menu Bar (`File..Help`), Centered Command Center Search Pill & Layout Toggle Icons | `ui/app.rs` | Clicking Command Center opens Quick Open; all File/Edit/View/Run/Terminal menus work |
| `T082` | Full Live Open VSX Extensions Marketplace Sidebar (Search, Category Chips, Rich Cards, 1-Click Install, Apply Theme, Activate & Audit Inspector) | `ui/app.rs`, `ui/extensions_view.rs` | Search returns live Open VSX results; 1-click Install converts `.vsix`->`.rvx` & mounts immediately |
| `T083` | VS Code Activity Bar (left 2px accent indicator + live badges) & polished Explorer (New File / Refresh / colored file-type badges) | `ui/app.rs` | Exact 48px Activity Bar with vector icons, Git/Ext count badges, and bottom Settings gear |
| `T084` | VS Code Editor Tabs (active top border, dirty dot, file badges), Breadcrumbs, Clickable Breakpoint Gutter, Code Minimap & Welcome Screen | `ui/app.rs` | Tab bar + breadcrumbs + toggleable painted Minimap + clickable gutter breakpoints live |
| `T085` | Interactive VS Code Settings Tab (`Ctrl+,`) & Polished 22px Status Bar (`><` Remote pill, Git, `E/W`, Lines/UTF-8/Lang/Theme/Bell) | `ui/app.rs` | Live font size, minimap, word-wrap, theme switching persisted cleanly |
| `T086` | Full VS Code Keyboard Shortcuts (`Ctrl+Shift+E/F/G/D/X`, `Ctrl+,`, `Ctrl+W`, `Ctrl+J`), UI Unit Tests & Release Footprint Verification | `ui/mod.rs`, `ui/app.rs` | All shortcuts wired; `clippy --all-features -D warnings`, `--no-default-features`, and tests 100% green |
