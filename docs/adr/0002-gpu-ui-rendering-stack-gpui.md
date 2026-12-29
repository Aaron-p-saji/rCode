# ADR-0002: GPU UI Rendering Stack — GPUI + Taffy Behind Workbench State Abstraction

- **Status**: Accepted
- **Date**: 2026-12-29
- **Deciders**: Chief Architect, Workbench UI Agent (`agents.d/03-workbench-ui-agent.md`)
- **Affected Crates**: `crates/oxide-workbench`, `crates/oxide-cli`

## Context
Electron/Chromium is the single largest contributor to VS Code's RAM consumption (400 MB–1.5 GB baseline) and cold startup latency. To deliver a true native Rust VS Code rebuild capable of 120 FPS rendering (8.33 ms frame budget) across Windows (DirectX), macOS (Metal), Linux (Vulkan/wgpu), and optional WebAssembly builds, we must select a Rust GPU UI architecture.

## Decision
1. Adopt **`gpui`** (the standalone Apache-2.0 GPU UI crate spun out of Zed, using **Taffy** for Flexbox layout and native DirectX/Metal/Vulkan GPU scene batching) as OxideCode's primary desktop UI rendering backend in Phase 2+.
2. Enforce a **strict separation** inside `oxide-workbench`:
   - `oxide-workbench::state` (Layout grid, Editor Groups, Tabs, TreeViews, QuickPick, Notifications, Theme tokens, Command Palette) MUST remain 100% pure, framework-agnostic Rust state machines with zero `gpui` imports.
   - `oxide-workbench::ui` (feature-gated `gpui-ui`) is a thin reactive presentation layer rendering `state` into GPUI `Element`s and forwarding user actions back as typed commands.

## Alternatives Considered
1. **Iced (`wgpu`)**: Mature MVU architecture, but Elm-style single-message routing becomes high-friction for a massive IDE with hundreds of independent panels, virtualized editor canvases, and dynamic extension TreeViews.
2. **Custom raw `wgpu` + `Taffy` + `cosmic-text` + `winit` + `accesskit`**: Total control, but requires 6–12 months of graphics/text-shaping/IME/accessibility boilerplate before rendering a usable workbench.
3. **Tauri / WebView shell (HTML/CSS UI)**: Re-introduces Chromium/WebKit DOM overhead for the main editor, defeating the core goal of rebuilding VS Code natively in Rust. (Note: `wry` is used *strictly* for isolated Tier 5 extension WebViews per ADR-0010, never for the main editor.)

## Consequences
- **Positive**: Battle-tested 120 FPS IDE rendering, native IME/font shaping, Tailwind-like composable styling, and clean separation that allows headless CI testing of all workbench logic without a GPU.
- **Negative**: `gpui` is pre-1.0 and APIs evolve; confining GPUI strictly behind `oxide-workbench::ui` insulates 85% of the codebase from breaking upstream changes.
- **Verification**: All `oxide-workbench` state unit tests run headless (`cargo test -p oxide-workbench`); Phase 2 frame-time benchmark enforces <= 8.33 ms p99.
