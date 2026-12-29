//! Side-by-Side & Inline Git Diff Editor modeled on
//! `microsoft/vscode/src/vs/editor/browser/widget/diffEditor/diffEditorWidget.ts`,
//! powered directly by `oxide-editor`'s Myers O(ND) [`compute_line_diff`] engine.

use crate::ui::icons::{icon_button, Codicon};
use crate::ui::theme_bridge::ResolvedUiPalette;
use egui::{
    pos2, vec2, Align, Color32, CornerRadius, FontId, Layout, Margin, RichText, ScrollArea, Stroke,
};
use oxide_editor::compute_line_diff;
use std::path::PathBuf;

/// Display mode of the VS Code Diff Editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DiffDisplayMode {
    #[default]
    SideBySide,
    Inline,
}

/// Active diff comparison document (`HEAD` vs Working Tree or any two text buffers).
#[derive(Debug, Clone)]
pub struct DiffDocument {
    pub title: String,
    pub original_label: String,
    pub modified_label: String,
    pub original_text: String,
    pub modified_text: String,
    pub file_path: Option<PathBuf>,
}

/// Classification of a single aligned row in the diff table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffRowKind {
    Unchanged,
    Added,
    Deleted,
    Modified,
}

/// Single aligned row for Side-by-Side and Inline diff rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLineRow {
    pub orig_line: Option<u32>,
    pub orig_text: String,
    pub mod_line: Option<u32>,
    pub mod_text: String,
    pub kind: DiffRowKind,
}

/// Summary statistics for the diff header (`+added / -removed`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiffStats {
    pub added_lines: usize,
    pub removed_lines: usize,
    pub hunk_count: usize,
}

/// Action returned from rendering the diff viewer.
#[derive(Debug, Default)]
pub struct DiffViewOutcome {
    pub close_diff: bool,
    pub open_file: Option<PathBuf>,
}

/// Builds synchronized side-by-side rows and diff stats using `oxide-editor::compute_line_diff`.
pub fn build_side_by_side_rows(original: &str, modified: &str) -> (Vec<DiffLineRow>, DiffStats) {
    let orig_lines: Vec<&str> = if original.is_empty() {
        Vec::new()
    } else {
        original.lines().collect()
    };
    let mod_lines: Vec<&str> = if modified.is_empty() {
        Vec::new()
    } else {
        modified.lines().collect()
    };

    let hunks = compute_line_diff(original, modified);
    let mut rows = Vec::new();
    let mut stats = DiffStats {
        hunk_count: hunks.len(),
        ..Default::default()
    };

    let mut orig_cursor: usize = 0;
    let mut mod_cursor: usize = 0;

    for hunk in hunks {
        let h_orig_start = (hunk.old_start as usize).min(orig_lines.len());
        let h_mod_start = (hunk.new_start as usize).min(mod_lines.len());

        // Emit unchanged lines preceding this hunk
        while orig_cursor < h_orig_start && mod_cursor < h_mod_start {
            rows.push(DiffLineRow {
                orig_line: Some(orig_cursor as u32 + 1),
                orig_text: orig_lines[orig_cursor].to_string(),
                mod_line: Some(mod_cursor as u32 + 1),
                mod_text: mod_lines[mod_cursor].to_string(),
                kind: DiffRowKind::Unchanged,
            });
            orig_cursor += 1;
            mod_cursor += 1;
        }

        let removed = hunk.old_count as usize;
        let added = hunk.new_count as usize;
        stats.removed_lines += removed;
        stats.added_lines += added;

        let span = removed.max(added);
        for i in 0..span {
            let has_orig = i < removed && (h_orig_start + i) < orig_lines.len();
            let has_mod = i < added && (h_mod_start + i) < mod_lines.len();
            let kind = match (has_orig, has_mod) {
                (true, true) => DiffRowKind::Modified,
                (true, false) => DiffRowKind::Deleted,
                (false, true) => DiffRowKind::Added,
                (false, false) => DiffRowKind::Unchanged,
            };
            rows.push(DiffLineRow {
                orig_line: if has_orig {
                    Some((h_orig_start + i) as u32 + 1)
                } else {
                    None
                },
                orig_text: if has_orig {
                    orig_lines[h_orig_start + i].to_string()
                } else {
                    String::new()
                },
                mod_line: if has_mod {
                    Some((h_mod_start + i) as u32 + 1)
                } else {
                    None
                },
                mod_text: if has_mod {
                    mod_lines[h_mod_start + i].to_string()
                } else {
                    String::new()
                },
                kind,
            });
        }

        orig_cursor = (h_orig_start + removed).min(orig_lines.len());
        mod_cursor = (h_mod_start + added).min(mod_lines.len());
    }

    // Emit trailing unchanged lines
    while orig_cursor < orig_lines.len() || mod_cursor < mod_lines.len() {
        let has_orig = orig_cursor < orig_lines.len();
        let has_mod = mod_cursor < mod_lines.len();
        rows.push(DiffLineRow {
            orig_line: if has_orig {
                Some(orig_cursor as u32 + 1)
            } else {
                None
            },
            orig_text: if has_orig {
                orig_lines[orig_cursor].to_string()
            } else {
                String::new()
            },
            mod_line: if has_mod {
                Some(mod_cursor as u32 + 1)
            } else {
                None
            },
            mod_text: if has_mod {
                mod_lines[mod_cursor].to_string()
            } else {
                String::new()
            },
            kind: DiffRowKind::Unchanged,
        });
        if has_orig {
            orig_cursor += 1;
        }
        if has_mod {
            mod_cursor += 1;
        }
    }

    (rows, stats)
}

/// Renders the VS Code Side-by-Side or Inline Diff Editor inside the central editor area.
pub fn render_diff_editor(
    ui: &mut egui::Ui,
    doc: &DiffDocument,
    mode: &mut DiffDisplayMode,
    font_size: f32,
    palette: &ResolvedUiPalette,
) -> DiffViewOutcome {
    let mut outcome = DiffViewOutcome::default();
    let (rows, stats) = build_side_by_side_rows(&doc.original_text, &doc.modified_text);

    // Diff Header Bar (Title, +added / -removed stats, Side-by-Side | Inline toggle, Open File, Close)
    egui::Frame::new()
        .fill(palette.sidebar_bg)
        .inner_margin(Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let hr = ui.max_rect();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(&doc.title)
                        .size(12.5)
                        .strong()
                        .color(palette.editor_fg),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!("+{}", stats.added_lines))
                        .monospace()
                        .size(11.5)
                        .color(palette.gutter_added),
                );
                ui.label(
                    RichText::new(format!("-{}", stats.removed_lines))
                        .monospace()
                        .size(11.5)
                        .color(palette.gutter_deleted),
                );
                ui.label(
                    RichText::new(format!("({} hunks)", stats.hunk_count))
                        .size(11.0)
                        .color(palette.muted_fg),
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(
                        ui,
                        Codicon::CloseX,
                        20.0,
                        11.0,
                        "Close Diff View",
                        palette.muted_fg,
                        palette.hover_bg,
                    )
                    .clicked()
                    {
                        outcome.close_diff = true;
                    }
                    if let Some(fp) = &doc.file_path {
                        if ui.small_button("Open File").clicked() {
                            outcome.open_file = Some(fp.clone());
                        }
                    }
                    ui.selectable_value(mode, DiffDisplayMode::Inline, "Inline");
                    ui.selectable_value(mode, DiffDisplayMode::SideBySide, "Side-by-Side");
                });
            });
            ui.painter().line_segment(
                [hr.left_bottom(), hr.right_bottom()],
                Stroke::new(1.0_f32, palette.border),
            );
        });

    let del_bg = Color32::from_rgba_unmultiplied(0xF8, 0x51, 0x49, 0x2A);
    let add_bg = Color32::from_rgba_unmultiplied(0x2E, 0xA0, 0x43, 0x2A);
    let row_h = (font_size + 4.5).max(17.0);
    let mono = FontId::monospace(font_size - 1.0);

    match *mode {
        DiffDisplayMode::SideBySide => {
            // Sub-headers (`Original (HEAD)` | `Modified (Working Tree)`)
            let half_w = (ui.available_width() * 0.5).max(160.0);
            egui::Frame::new()
                .fill(palette.tab_inactive_bg)
                .inner_margin(Margin::symmetric(8, 3))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            vec2(half_w - 10.0, 16.0),
                            egui::Label::new(
                                RichText::new(&doc.original_label)
                                    .size(11.0)
                                    .color(palette.muted_fg),
                            ),
                        );
                        ui.add_sized(
                            vec2(half_w - 10.0, 16.0),
                            egui::Label::new(
                                RichText::new(&doc.modified_label)
                                    .size(11.0)
                                    .color(palette.muted_fg),
                            ),
                        );
                    });
                });

            ScrollArea::both()
                .id_salt("oxide_diff_sbs_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    let total_w = ui.available_width().max(560.0);
                    let col_w = total_w * 0.5;

                    for row in &rows {
                        let (rect, _) =
                            ui.allocate_exact_size(vec2(total_w, row_h), egui::Sense::hover());
                        let left_rect = egui::Rect::from_min_size(rect.min, vec2(col_w, row_h));
                        let right_rect = egui::Rect::from_min_size(
                            pos2(rect.min.x + col_w, rect.min.y),
                            vec2(col_w, row_h),
                        );

                        if matches!(row.kind, DiffRowKind::Deleted | DiffRowKind::Modified)
                            && row.orig_line.is_some()
                        {
                            ui.painter()
                                .rect_filled(left_rect, CornerRadius::ZERO, del_bg);
                        }
                        if matches!(row.kind, DiffRowKind::Added | DiffRowKind::Modified)
                            && row.mod_line.is_some()
                        {
                            ui.painter()
                                .rect_filled(right_rect, CornerRadius::ZERO, add_bg);
                        }

                        // Center hairline
                        ui.painter().line_segment(
                            [right_rect.left_top(), right_rect.left_bottom()],
                            Stroke::new(1.0_f32, palette.border),
                        );

                        let cy = rect.center().y;
                        if let Some(ln) = row.orig_line {
                            ui.painter().text(
                                pos2(left_rect.min.x + 38.0, cy),
                                egui::Align2::RIGHT_CENTER,
                                ln.to_string(),
                                mono.clone(),
                                palette.line_number_fg,
                            );
                            let marker =
                                if matches!(row.kind, DiffRowKind::Deleted | DiffRowKind::Modified)
                                {
                                    "-"
                                } else {
                                    " "
                                };
                            ui.painter().text(
                                pos2(left_rect.min.x + 44.0, cy),
                                egui::Align2::LEFT_CENTER,
                                format!("{marker} {}", row.orig_text),
                                mono.clone(),
                                palette.editor_fg,
                            );
                        }

                        if let Some(ln) = row.mod_line {
                            ui.painter().text(
                                pos2(right_rect.min.x + 38.0, cy),
                                egui::Align2::RIGHT_CENTER,
                                ln.to_string(),
                                mono.clone(),
                                palette.line_number_fg,
                            );
                            let marker =
                                if matches!(row.kind, DiffRowKind::Added | DiffRowKind::Modified) {
                                    "+"
                                } else {
                                    " "
                                };
                            ui.painter().text(
                                pos2(right_rect.min.x + 44.0, cy),
                                egui::Align2::LEFT_CENTER,
                                format!("{marker} {}", row.mod_text),
                                mono.clone(),
                                palette.editor_fg,
                            );
                        }
                    }
                });
        }
        DiffDisplayMode::Inline => {
            ScrollArea::both()
                .id_salt("oxide_diff_inline_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    let total_w = ui.available_width().max(420.0);
                    for row in &rows {
                        match row.kind {
                            DiffRowKind::Unchanged => {
                                paint_inline_row(
                                    ui,
                                    total_w,
                                    row_h,
                                    row.orig_line,
                                    row.mod_line,
                                    " ",
                                    &row.mod_text,
                                    None,
                                    &mono,
                                    palette,
                                );
                            }
                            DiffRowKind::Deleted => {
                                paint_inline_row(
                                    ui,
                                    total_w,
                                    row_h,
                                    row.orig_line,
                                    None,
                                    "-",
                                    &row.orig_text,
                                    Some(del_bg),
                                    &mono,
                                    palette,
                                );
                            }
                            DiffRowKind::Added => {
                                paint_inline_row(
                                    ui,
                                    total_w,
                                    row_h,
                                    None,
                                    row.mod_line,
                                    "+",
                                    &row.mod_text,
                                    Some(add_bg),
                                    &mono,
                                    palette,
                                );
                            }
                            DiffRowKind::Modified => {
                                if row.orig_line.is_some() {
                                    paint_inline_row(
                                        ui,
                                        total_w,
                                        row_h,
                                        row.orig_line,
                                        None,
                                        "-",
                                        &row.orig_text,
                                        Some(del_bg),
                                        &mono,
                                        palette,
                                    );
                                }
                                if row.mod_line.is_some() {
                                    paint_inline_row(
                                        ui,
                                        total_w,
                                        row_h,
                                        None,
                                        row.mod_line,
                                        "+",
                                        &row.mod_text,
                                        Some(add_bg),
                                        &mono,
                                        palette,
                                    );
                                }
                            }
                        }
                    }
                });
        }
    }

    outcome
}

#[allow(clippy::too_many_arguments)]
fn paint_inline_row(
    ui: &mut egui::Ui,
    w: f32,
    h: f32,
    orig_ln: Option<u32>,
    mod_ln: Option<u32>,
    marker: &str,
    text: &str,
    bg: Option<Color32>,
    mono: &FontId,
    palette: &ResolvedUiPalette,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), egui::Sense::hover());
    if let Some(fill) = bg {
        ui.painter().rect_filled(rect, CornerRadius::ZERO, fill);
    }
    let cy = rect.center().y;
    if let Some(n) = orig_ln {
        ui.painter().text(
            pos2(rect.min.x + 36.0, cy),
            egui::Align2::RIGHT_CENTER,
            n.to_string(),
            mono.clone(),
            palette.line_number_fg,
        );
    }
    if let Some(n) = mod_ln {
        ui.painter().text(
            pos2(rect.min.x + 74.0, cy),
            egui::Align2::RIGHT_CENTER,
            n.to_string(),
            mono.clone(),
            palette.line_number_fg,
        );
    }
    let mcol = match marker {
        "+" => palette.gutter_added,
        "-" => palette.gutter_deleted,
        _ => palette.muted_fg,
    };
    ui.painter().text(
        pos2(rect.min.x + 84.0, cy),
        egui::Align2::LEFT_CENTER,
        marker,
        mono.clone(),
        mcol,
    );
    ui.painter().text(
        pos2(rect.min.x + 98.0, cy),
        egui::Align2::LEFT_CENTER,
        text,
        mono.clone(),
        palette.editor_fg,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_accurate_side_by_side_diff_rows_and_stats() {
        let orig = "line1\nline2\nline3\n";
        let modi = "line1\nline2_changed\nline3\nline4_added\n";
        let (rows, stats) = build_side_by_side_rows(orig, modi);

        assert_eq!(stats.removed_lines, 1);
        assert_eq!(stats.added_lines, 2);
        assert_eq!(stats.hunk_count, 2);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].kind, DiffRowKind::Unchanged);
        assert_eq!(rows[1].kind, DiffRowKind::Modified);
        assert_eq!(rows[1].orig_text, "line2");
        assert_eq!(rows[1].mod_text, "line2_changed");
        assert_eq!(rows[2].kind, DiffRowKind::Unchanged);
        assert_eq!(rows[3].kind, DiffRowKind::Added);
        assert_eq!(rows[3].mod_text, "line4_added");
    }

    #[test]
    fn identical_documents_produce_zero_hunks() {
        let text = "a\nb\nc\n";
        let (rows, stats) = build_side_by_side_rows(text, text);
        assert_eq!(stats.hunk_count, 0);
        assert_eq!(stats.added_lines, 0);
        assert_eq!(stats.removed_lines, 0);
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|r| r.kind == DiffRowKind::Unchanged));
    }
}
