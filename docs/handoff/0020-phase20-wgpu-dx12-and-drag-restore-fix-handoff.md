# Phase 20 Handoff — Native `wgpu` DirectX 12 Flip-Model SwapChain & Two-Stage Maximized Drag-to-Restore (`T145`–`T147`)

> **Date**: 2027-01-01
> **Integration Branch**: `phase-20/dx12-wgpu-and-titlebar-drag-fix` -> `master`
> **Verification**: **133 / 133 tests PASS**, **0 Clippy warnings (`-D warnings`)**, **`cargo fmt --check` PASS**, **`--no-default-features` headless check PASS**

---

## 1. Forensic Root Cause Analysis

Pixel-level inspection of the reported top-drag screenshots (`media_1798787514559_f9517920.png` and `media_1798611088442_9228bc0c.png`) compared against normal maximized rendering (`media_1798784537308_3cf9cee1.png`) proved two compounding bugs:

1. **Legacy OpenGL WGL (`glow`) DWM Stretching & Blur**:
   - In `eframe 0.31.1`'s default `glow` backend, `glutin::api::wgl::Surface::resize()` is an unimplemented no-op (`// This isn't supported with WGL.`).
   - On Windows 11 with Intel Graphics, transitioning between maximized (`1920x1032` client inside `1936x1048` frame) and dragged/restored states left DWM bilinearly stretching the stale WGL redirection surface by `1936 / 1920 = 1.0083x` — visibly smearing the crisp 1px `#2B2B2B` title-bar border across 2 rows (`#28282B` + `#24252C`) and widening the 256px sidebar to 258px and 458px search pill to 461px.
2. **Maximized `ViewportCommand::StartDrag` 16px Edge Clipping**:
   - Calling `ViewportCommand::StartDrag` directly while `self.is_maximized == true` invokes `winit 0.30.13`'s `handle_os_dragging(HTCAPTION)` (`PostMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION, &points as *const _ as LPARAM)`) while `WS_MAXIMIZE` and `WM_NCCALCSIZE` work-area clamping are active.
   - Instead of restoring to the `1480x900` floating window, Windows dragged the full-width frame down to `y = 55..65`, cleared `WS_MAXIMIZE` (`□` icon), and left the window permanently clipped by `16px` on the top (`35px -> 19px` title bar), left (`48px -> 32px` activity bar), and right (`X` close button shifted `16px` past the right edge) even after releasing the mouse.

---

## 2. Changes Delivered (`T145`–`T147`)

### `T145` — Native `wgpu` DirectX 12 Flip-Model SwapChain (`phase-20/T145-wgpu-dx12-swapchain-renderer`)
- [Cargo.toml](file:///d:/Other%20Proj/rust-vscode/Cargo.toml), [crates/oxide-workbench/Cargo.toml](file:///d:/Other%20Proj/rust-vscode/crates/oxide-workbench/Cargo.toml): Switched `eframe` from legacy `glow` (WGL) to `wgpu` and enabled `wgpu/dx12` + `wgsl` under `desktop-ui`.
- [crates/oxide-workbench/src/ui/app.rs](file:///d:/Other%20Proj/rust-vscode/crates/oxide-workbench/src/ui/app.rs): Configured `eframe::Renderer::Wgpu` with `WgpuConfiguration`:
  - `Backends::DX12 | Backends::VULKAN` on Windows (`WGPU_BACKEND` env override still honored), using native DXGI Flip-Model SwapChain (`IDXGISwapChain3::ResizeBuffers` synchronously on every `WM_SIZE`).
  - `PowerPreference::LowPower` for lean integrated-GPU IDE efficiency.
  - `PresentMode::AutoVsync` with `desired_maximum_frame_latency: Some(1)` for snappy low-latency frame pacing.
  - Automatic `SurfaceErrorAction::RecreateSurface` on `Outdated | Lost` surface transitions.

### `T146` — Two-Stage Maximized Drag-to-Restore & Frameless Frame Guard (`phase-20/T146-safe-maximized-drag-restore-and-frame-guard`)
- [crates/oxide-workbench/src/ui/app.rs](file:///d:/Other%20Proj/rust-vscode/crates/oxide-workbench/src/ui/app.rs):
  - Added genuine floating size tracking (`last_restored_size`, default `1480x900`), updated only when unmaximized and strictly smaller than the monitor work area.
  - Removed direct `ViewportCommand::StartDrag` while maximized; replaced with a deliberate `>= 5px` drag threshold and a race-free `RestoreDragPhase` state machine (`WaitingForUnmaximize` -> `WaitingForSettledBounds` -> floating `StartDrag`) so `ShowWindow(SW_RESTORE)`, `InnerSize`/`OuterPosition`, and DX12 SwapChain reconfiguration complete cleanly before floating OS drag begins.
  - Added pure helpers `clamp_restored_window_size`, `compute_restore_drag_outer_pos`, and `detect_frameless_frame_desync` (belt-and-suspenders guard that resyncs `InnerSize` if an unmaximized frameless window ever retains a stale `> 2.5px` non-client overhang).
  - Added unit tests `restored_window_size_and_drag_anchor_keep_floating_bounds_under_cursor` and `frameless_frame_desync_guard_catches_unmaximized_nonclient_overhang_only`.

### `T147` — Verification, Handoff & Release (`phase-20/T147-verify-handoff-and-release`)
- Updated [HANDOFF.md](file:///d:/Other%20Proj/rust-vscode/HANDOFF.md) and [TASKS.md](file:///d:/Other%20Proj/rust-vscode/TASKS.md).
- Verified full formatting, zero-warning Clippy, headless `--no-default-features`, 133/133 unit & integration tests, and stripped LTO release build.
