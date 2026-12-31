//! Authentic VS Code Terminal Split Groups, Tree Connectors, ANSI Palette & VT100 Key Encoder (`T140`).
//!
//! Modeled directly on `microsoft/vscode/src/vs/workbench/contrib/terminal/browser/`:
//! - `terminalGroupService.ts`: A `TerminalGroup` owns 1..N side-by-side split `TerminalPane`s.
//!   Clicking `+` creates a new standalone group; clicking `Split Terminal` splits inside the
//!   SAME group side-by-side with draggable vertical Sashes.
//! - `terminalTabsList.ts`: Split panes within a group render together with `┌` / `├` / `└`
//!   tree connectors; clicking any split pane focuses it while keeping the entire split group
//!   visible side-by-side; killing a pane removes only that split pane cleanly.

use crate::TerminalColor;
use egui::{Color32, Key, Modifiers};

/// Individual PTY terminal pane living inside a [`TerminalGroup`].
#[derive(Debug, Clone)]
pub struct TerminalPane {
    pub id: u64,
    pub title: String,
    /// Relative horizontal width weight when this group has 2+ side-by-side split panes.
    pub weight: f32,
}

/// Group of 1 or more side-by-side split terminals shown together in the Terminal viewport.
#[derive(Debug, Clone, Default)]
pub struct TerminalGroup {
    pub panes: Vec<TerminalPane>,
}

/// VS Code Terminal Tabs List tree-connector glyph shape for split panes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalTreeConnector {
    /// Standalone unsplit terminal (group of 1 pane).
    Standalone,
    /// First pane in a split group (`┌`).
    SplitFirst,
    /// Middle pane in a 3+ pane split group (`├`).
    SplitMiddle,
    /// Final pane in a split group (`└`).
    SplitLast,
}

/// Flattened row entry used to render the right-side VS Code Terminal Tabs List.
#[derive(Debug, Clone)]
pub struct TerminalTabRow {
    pub id: u64,
    pub title: String,
    pub group_idx: usize,
    pub pane_idx: usize,
    pub connector: TerminalTreeConnector,
    pub in_active_group: bool,
    pub is_focused_pane: bool,
}

/// Manages all Terminal Groups, side-by-side split panes, weights, and active pane focus.
#[derive(Debug, Clone, Default)]
pub struct TerminalGroupManager {
    pub groups: Vec<TerminalGroup>,
    pub active_terminal_id: Option<u64>,
}

impl TerminalGroupManager {
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    /// Adds a brand-new standalone Terminal Group (`+` New Terminal) and focuses it.
    pub fn add_new_group(&mut self, id: u64, title: impl Into<String>) {
        self.groups.push(TerminalGroup {
            panes: vec![TerminalPane {
                id,
                title: title.into(),
                weight: 1.0,
            }],
        });
        self.active_terminal_id = Some(id);
    }

    /// Splits `target_id` **side-by-side inside the SAME `TerminalGroup`** (VS Code `Split Terminal`),
    /// inserting `new_id` immediately to the right of `target_id` and focusing `new_id`.
    pub fn split_pane(&mut self, target_id: u64, new_id: u64, title: impl Into<String>) {
        for group in &mut self.groups {
            if let Some(pos) = group.panes.iter().position(|p| p.id == target_id) {
                let half = (group.panes[pos].weight * 0.5).max(0.2);
                group.panes[pos].weight = half;
                group.panes.insert(
                    pos + 1,
                    TerminalPane {
                        id: new_id,
                        title: title.into(),
                        weight: half,
                    },
                );
                self.active_terminal_id = Some(new_id);
                return;
            }
        }
        // Fallback if target wasn't found
        self.add_new_group(new_id, title);
    }

    /// Removes only `id` from its group. If sibling split panes remain in that group, keeps the
    /// group open and focuses an adjacent sibling; if the group becomes empty, removes the group.
    pub fn remove_pane(&mut self, id: u64) {
        let mut next_focus = self.active_terminal_id;
        let mut empty_group_idx: Option<usize> = None;

        for (g_idx, group) in self.groups.iter_mut().enumerate() {
            if let Some(pos) = group.panes.iter().position(|p| p.id == id) {
                group.panes.remove(pos);
                if group.panes.is_empty() {
                    empty_group_idx = Some(g_idx);
                    if next_focus == Some(id) {
                        next_focus = None;
                    }
                } else if next_focus == Some(id) {
                    let sib_idx = pos.min(group.panes.len() - 1);
                    next_focus = Some(group.panes[sib_idx].id);
                }
                break;
            }
        }

        if let Some(g_idx) = empty_group_idx {
            self.groups.remove(g_idx);
        }

        if next_focus.is_none() {
            next_focus = self
                .groups
                .last()
                .and_then(|g| g.panes.last())
                .map(|p| p.id);
        }
        self.active_terminal_id = next_focus;
    }

    /// Returns `(group_idx, &TerminalGroup)` containing `active_terminal_id`.
    pub fn active_group(&self) -> Option<(usize, &TerminalGroup)> {
        if let Some(active_id) = self.active_terminal_id {
            if let Some((idx, g)) = self
                .groups
                .iter()
                .enumerate()
                .find(|(_, g)| g.panes.iter().any(|p| p.id == active_id))
            {
                return Some((idx, g));
            }
        }
        self.groups.first().map(|g| (0, g))
    }

    /// Resizes the horizontal split sash between `left_idx` and `left_idx + 1` inside `group_idx`.
    pub fn resize_split(
        &mut self,
        group_idx: usize,
        left_idx: usize,
        delta_px: f32,
        total_width_px: f32,
    ) {
        let Some(group) = self.groups.get_mut(group_idx) else {
            return;
        };
        if left_idx + 1 >= group.panes.len() || total_width_px <= 1.0 {
            return;
        }
        let total_weight: f32 = group.panes.iter().map(|p| p.weight.max(0.05)).sum();
        let delta_w = (delta_px / total_width_px) * total_weight;
        let combined = group.panes[left_idx].weight + group.panes[left_idx + 1].weight;
        let min_w = (total_weight * 0.14).min(combined * 0.45);
        let new_left = (group.panes[left_idx].weight + delta_w).clamp(min_w, combined - min_w);
        group.panes[left_idx].weight = new_left;
        group.panes[left_idx + 1].weight = combined - new_left;
    }

    /// Equalizes all split pane widths inside `group_idx` (triggered on double-clicking a split sash).
    pub fn equalize_group(&mut self, group_idx: usize) {
        if let Some(group) = self.groups.get_mut(group_idx) {
            for p in &mut group.panes {
                p.weight = 1.0;
            }
        }
    }

    /// Reorders terminal panes/groups when dragged vertically inside the Terminal Tabs List.
    pub fn reorder_pane(&mut self, dragged_id: u64, target_id: u64, insert_after: bool) {
        if dragged_id == target_id {
            return;
        }
        let Some((src_g, src_p)) = self.find_coords(dragged_id) else {
            return;
        };
        let Some((dst_g, dst_p)) = self.find_coords(target_id) else {
            return;
        };

        if src_g == dst_g {
            // Reorder split pane order within the same group
            let group = &mut self.groups[src_g];
            let pane = group.panes.remove(src_p);
            let adj_dst = if src_p < dst_p { dst_p - 1 } else { dst_p };
            let insert_idx = if insert_after { adj_dst + 1 } else { adj_dst };
            group.panes.insert(insert_idx.min(group.panes.len()), pane);
        } else {
            // Reorder entire group relative to target group
            let moved_group = self.groups.remove(src_g);
            let adj_dst = if src_g < dst_g { dst_g - 1 } else { dst_g };
            let insert_idx = if insert_after { adj_dst + 1 } else { adj_dst };
            self.groups
                .insert(insert_idx.min(self.groups.len()), moved_group);
        }
    }

    /// Produces the ordered list of rows for VS Code's right-side Terminal Tabs List.
    pub fn flattened_rows(&self) -> Vec<TerminalTabRow> {
        let active_group_idx = self.active_group().map(|(i, _)| i);
        let mut out = Vec::new();
        for (g_idx, group) in self.groups.iter().enumerate() {
            let n = group.panes.len();
            let in_active_group = active_group_idx == Some(g_idx);
            for (p_idx, pane) in group.panes.iter().enumerate() {
                let connector = if n <= 1 {
                    TerminalTreeConnector::Standalone
                } else if p_idx == 0 {
                    TerminalTreeConnector::SplitFirst
                } else if p_idx + 1 == n {
                    TerminalTreeConnector::SplitLast
                } else {
                    TerminalTreeConnector::SplitMiddle
                };
                out.push(TerminalTabRow {
                    id: pane.id,
                    title: pane.title.clone(),
                    group_idx: g_idx,
                    pane_idx: p_idx,
                    connector,
                    in_active_group,
                    is_focused_pane: self.active_terminal_id == Some(pane.id),
                });
            }
        }
        out
    }

    fn find_coords(&self, id: u64) -> Option<(usize, usize)> {
        for (g_idx, g) in self.groups.iter().enumerate() {
            if let Some(p_idx) = g.panes.iter().position(|p| p.id == id) {
                return Some((g_idx, p_idx));
            }
        }
        None
    }
}

/// Maps VT100/ANSI 16-color, 256-color, and 24-bit RGB codes to authentic VS Code Dark Modern colors.
pub fn ansi_color_to_egui(color: TerminalColor, bold: bool, default_fg: Color32) -> Color32 {
    match color {
        TerminalColor::Default => default_fg,
        TerminalColor::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
        TerminalColor::Indexed(mut idx) => {
            if bold && idx < 8 {
                idx += 8;
            }
            match idx {
                0 => Color32::from_rgb(0x00, 0x00, 0x00),
                1 => Color32::from_rgb(0xCD, 0x31, 0x31),
                2 => Color32::from_rgb(0x0D, 0xBC, 0x79),
                3 => Color32::from_rgb(0xE5, 0xE5, 0x10),
                4 => Color32::from_rgb(0x24, 0x72, 0xC8),
                5 => Color32::from_rgb(0xBC, 0x3F, 0xBC),
                6 => Color32::from_rgb(0x11, 0xA8, 0xCD),
                7 => Color32::from_rgb(0xE5, 0xE5, 0xE5),
                8 => Color32::from_rgb(0x66, 0x66, 0x66),
                9 => Color32::from_rgb(0xF1, 0x4C, 0x4C),
                10 => Color32::from_rgb(0x23, 0xD1, 0x8B),
                11 => Color32::from_rgb(0xF5, 0xF5, 0x43),
                12 => Color32::from_rgb(0x3B, 0x8E, 0xEA),
                13 => Color32::from_rgb(0xD6, 0x70, 0xD6),
                14 => Color32::from_rgb(0x29, 0xB8, 0xDB),
                15 => Color32::from_rgb(0xFF, 0xFF, 0xFF),
                16..=231 => {
                    let n = idx - 16;
                    let r = n / 36;
                    let g = (n % 36) / 6;
                    let b = n % 6;
                    let to_u8 = |c: u8| if c == 0 { 0 } else { 55 + c * 40 };
                    Color32::from_rgb(to_u8(r), to_u8(g), to_u8(b))
                }
                232..=255 => {
                    let v = 8 + (idx - 232) * 10;
                    Color32::from_rgb(v, v, v)
                }
            }
        }
    }
}

/// Encodes an interactive `egui::Key` + `Modifiers` press into standard xterm/VT100 bytes for ConPTY/PTY.
pub fn encode_egui_key_to_pty(key: Key, mods: Modifiers) -> Option<Vec<u8>> {
    // Ctrl+<letter> -> ASCII control bytes 0x01..0x1A (Ctrl+C = 0x03, Ctrl+D = 0x04, Ctrl+L = 0x0C, etc.)
    if mods.ctrl && !mods.alt && !mods.shift {
        let ctrl_byte = match key {
            Key::A => Some(0x01),
            Key::B => Some(0x02),
            Key::C => Some(0x03),
            Key::D => Some(0x04),
            Key::E => Some(0x05),
            Key::F => Some(0x06),
            Key::G => Some(0x07),
            Key::H => Some(0x08),
            Key::K => Some(0x0B),
            Key::L => Some(0x0C),
            Key::N => Some(0x0E),
            Key::P => Some(0x10),
            Key::R => Some(0x12),
            Key::U => Some(0x15),
            Key::W => Some(0x17),
            Key::Z => Some(0x1A),
            _ => None,
        };
        if let Some(b) = ctrl_byte {
            return Some(vec![b]);
        }
    }

    if mods.ctrl || mods.command {
        return None;
    }

    let bytes: &[u8] = match key {
        Key::Enter => b"\r",
        Key::Backspace => b"\x7f",
        Key::Tab => {
            if mods.shift {
                b"\x1b[Z"
            } else {
                b"\t"
            }
        }
        Key::Escape => b"\x1b",
        Key::ArrowUp => b"\x1b[A",
        Key::ArrowDown => b"\x1b[B",
        Key::ArrowRight => b"\x1b[C",
        Key::ArrowLeft => b"\x1b[D",
        Key::Home => b"\x1b[H",
        Key::End => b"\x1b[F",
        Key::Delete => b"\x1b[3~",
        Key::PageUp => b"\x1b[5~",
        Key::PageDown => b"\x1b[6~",
        _ => return None,
    };
    Some(bytes.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_pane_joins_same_group_and_tree_connectors_match_vscode() {
        let mut mgr = TerminalGroupManager::default();
        mgr.add_new_group(1, "powershell");
        mgr.add_new_group(2, "powershell");
        assert_eq!(mgr.groups.len(), 2);

        // Splitting terminal 2 keeps panes 2 and 3 side-by-side in Group 1!
        mgr.split_pane(2, 3, "powershell");
        assert_eq!(mgr.groups.len(), 2);
        assert_eq!(mgr.groups[1].panes.len(), 2);
        assert_eq!(mgr.active_terminal_id, Some(3));

        let rows = mgr.flattened_rows();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].connector, TerminalTreeConnector::Standalone);
        assert_eq!(rows[1].connector, TerminalTreeConnector::SplitFirst);
        assert_eq!(rows[2].connector, TerminalTreeConnector::SplitLast);
        assert!(rows[1].in_active_group && rows[2].in_active_group);
        assert!(!rows[1].is_focused_pane && rows[2].is_focused_pane);

        // Dragging the split sash updates relative pane weights cleanly
        mgr.resize_split(1, 0, 100.0, 1000.0);
        assert!(mgr.groups[1].panes[0].weight > mgr.groups[1].panes[1].weight);

        // Closing split pane 3 leaves pane 2 alive & focused in Group 1
        mgr.remove_pane(3);
        assert_eq!(mgr.groups.len(), 2);
        assert_eq!(mgr.groups[1].panes.len(), 1);
        assert_eq!(mgr.active_terminal_id, Some(2));
        assert_eq!(
            mgr.flattened_rows()[1].connector,
            TerminalTreeConnector::Standalone
        );
    }

    #[test]
    fn pty_key_encoder_emits_standard_vt100_sequences() {
        let mut ctrl = Modifiers::NONE;
        ctrl.ctrl = true;
        assert_eq!(encode_egui_key_to_pty(Key::C, ctrl), Some(vec![0x03]));
        assert_eq!(
            encode_egui_key_to_pty(Key::ArrowUp, Modifiers::NONE),
            Some(b"\x1b[A".to_vec())
        );
        assert_eq!(
            encode_egui_key_to_pty(Key::Enter, Modifiers::NONE),
            Some(b"\r".to_vec())
        );
        assert_eq!(
            encode_egui_key_to_pty(Key::Backspace, Modifiers::NONE),
            Some(b"\x7f".to_vec())
        );
    }
}
