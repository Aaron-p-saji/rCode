# Phase 13 Handoff: Window Drag & Sharpness Polish, Exact Bottom Panel Sash & Native Built-In GitLens Pro (`T125`–`T128`)

> **Date**: 2026-12-30
> **Integration Branch**: `phase-13/window-polish-and-native-gitlens-pro` -> merged `--no-ff` into `master`
> **Verification Status**: `cargo fmt --all -- --check` PASS · `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings` PASS · `cargo check --workspace --no-default-features --offline` PASS · `cargo test --workspace --all-features --offline` **111 passed, 0 failed**

---

## 1. Delivered Tasks & Root-Cause Resolutions

### `T125` — Window Top-Drag Clipping, Drag/Unfocus Blurriness & Bottom Panel Height Sash (`phase-13/T125-fix-drag-clip-blur-and-bottom-sash`)
- **Fixed Title Bar Top-Drag Clipping**: Removed the premature `ViewportCommand::Maximized(false)` call immediately before `ViewportCommand::StartDrag` in [`crates/oxide-workbench/src/ui/app.rs`](file:///d:/Other%20Proj/rust-vscode/crates/oxide-workbench/src/ui/app.rs). Firing both in the same frame invoked Win32 `ShowWindow(SW_RESTORE)` right before Windows entered the modal `WM_ENTERSIZEMOVE` drag loop, leaving the OpenGL swapchain stuck at the old maximized dimensions (chopping off the top half of the title bar and causing DWM bilinear scaling blur). Native `WM_NCLBUTTONDOWN(HTCAPTION)` inside `StartDrag` now handles Aero Drag-to-Restore smoothly under the cursor.
- **Fixed Top Resize Collision & Unfocused First-Drag**: Started title bar drag strips 4px below the top edge when unmaximized (avoiding collision with the 3px North resize edge), tightened the left menu zone boundary (`336px`) to eliminate the dead drag zone after `Help`, and added `pending_focus_drag` so dragging an unfocused window works cleanly on first grab.
- **Fixed Drag & Unfocused Blurriness**: Configured `eframe::NativeOptions` with `dithering: false`, `multisampling: 0`, `centered: true`, overrode opaque `clear_color`, enabled `round_text_to_pixels = true`, `round_line_segments_to_pixels = true`, and `feathering_size_in_pixels = 0.75`, and added multi-frame crisp repaint triggers whenever viewport size, focus, maximize state, or DPI scale changes.
- **Fixed Terminal / Bottom Panel Height Reset**: Replaced `TopBottomPanel::bottom("oxide_bottom_panel").resizable(true)` (which snapped back to minimal content height) with `.resizable(false).exact_height(self.bottom_panel_height)`, a 5px VS Code `#0078D4` hover horizontal Sash (drag up/down persists exact height clamped to `110px..=72%`, double-click resets to `240px`), and a Maximize/Restore Panel chevron (`^`/`v`) button.

### `T126` — Native Rust GitLens Pro Engine (`phase-13/T126-native-git-pro-engine`)
- Created [`crates/oxide-workbench/src/contrib/git_pro.rs`](file:///d:/Other%20Proj/rust-vscode/crates/oxide-workbench/src/contrib/git_pro.rs) (`#![forbid(unsafe_code)]`, 100% built-in free with zero JS extension overhead):
  - Multi-lane topological DAG Commit Graph (`load_commit_graph` + `compute_graph_lanes`) with lane reuse, merge edge forks, converging edges, and structured `HeadBranch` / `LocalBranch` / `RemoteBranch` / `Tag` ref badges.
  - Commit Inspector (`inspect_commit`, `commit_file_diff_pair`, `file_at_commit`) with `--numstat` + `--name-status` for instant Side-by-Side `parent..commit` diffs.
  - Per-line Git Blame & normalized Age Heatmap (`blame_file`, `parse_blame_porcelain`) mapping commit timestamps onto `0.0..=1.0` heat values with uncommitted-line handling.
  - Rename-aware File History (`file_history` via `--follow`), Cursor Line History (`line_history` via `-L`), full Stashes (`list`/`push`/`apply`/`pop`/`drop`), Tags, Remotes, Git Worktrees, Search & Compare References (`compare_refs`), Contributor Insights (`contributor_stats`), and direct Pull/Push/Fetch/Cherry-Pick/Revert/Merge/Branch-Delete/Checkout actions.
  - Verified with full real-Git-repository integration tests (`full_git_pro_lifecycle_graph_blame_history_stashes_tags_compare_and_insights`).

### `T127` — Full Native GitLens Pro UI, Curved DAG Graph, Inline Blame & Heatmap Gutter (`phase-13/T127-native-gitlens-pro-ui`)
- Added verified official VS Code Codicons from `microsoft/vscode/src/vs/base/common/codiconsLibrary.ts` to [`crates/oxide-workbench/src/ui/icons.rs`](file:///d:/Other%20Proj/rust-vscode/crates/oxide-workbench/src/ui/icons.rs) and added `ActivityView::GitLens` in [`crates/oxide-workbench/src/layout.rs`](file:///d:/Other%20Proj/rust-vscode/crates/oxide-workbench/src/layout.rs).
- Created [`crates/oxide-workbench/src/ui/git_pro_view.rs`](file:///d:/Other%20Proj/rust-vscode/crates/oxide-workbench/src/ui/git_pro_view.rs) backed by zero-blocking background Git worker threads:
  1. **Source Control Sidebar Bottom `Graph` + `> GitLens`**: Collapsible `Graph` (`Auto`, Open Full Graph, Fetch, Pull, Push, Refresh toolbar, curved Bezier multi-lane DAG rails, `◉ master` blue pill, purple remote cloud badge) + collapsible `> GitLens` Pro quick launcher matching VS Code Source Control Graph.
  2. **Full-Screen Center `Commit Graph` Tab**: Live commit search, multi-column curved DAG table (`Graph | Commit Message & Refs | Author | Date | SHA`), and right-side Commit Inspector (`+A -D` files -> 1-click Side-by-Side Diff, Checkout, Branch Here, Tag Here, Cherry-Pick, Revert, Copy SHA).
  3. **Dedicated Activity Bar `GitLens` Pro Sidebar**: 9 full Pro views (`Commits`, `File`, `Line`, `Branches`, `Stashes`, `Tags`, `Worktrees`, `Compare`, `Insights`).
  4. **In-Editor Blame & Heatmap**: Background-cached Current-Line Inline Blame bar (`Inspect Commit` & `Diff` links), clickable Status Bar Blame pill, toggleable 3px Age Heatmap + Author Gutter (hot orange -> cool slate), Editor Tab Bar quick toggles (`GitCommit`, `Flame`, `Graph`), `Ctrl+Shift+P` commands, and persistent `gitlens.currentLine.enabled` & `gitlens.heatmap.enabled` settings in User/Workspace `settings.json` ([`settings_store.rs`](file:///d:/Other%20Proj/rust-vscode/crates/oxide-workbench/src/ui/settings_store.rs), [`settings_view.rs`](file:///d:/Other%20Proj/rust-vscode/crates/oxide-workbench/src/ui/settings_view.rs)).

---

## 2. Verification Evidence

- `cargo fmt --all -- --check`: PASS
- `cargo clippy --workspace --all-targets --all-features --offline -- -D warnings`: PASS (0 warnings across all 8 crates)
- `cargo check --workspace --no-default-features --offline`: PASS (headless build clean)
- `cargo test --workspace --all-features --offline`: **111 passed, 0 failed, 0 ignored**
  - `oxide-base`: 6 · `oxide-editor`: 14 · `oxide-ext-converter`: 6 · `oxide-ext-host`: 4 · `oxide-platform`: 11 · `oxide-rpc`: 3 · `oxide-workbench`: 64 unit + 3 certification integration tests
