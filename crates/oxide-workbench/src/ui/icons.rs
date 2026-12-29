//! Zero-Asset Vector Codicons, File-Type Badges & Painted Code Minimap (T080 / ADR-0018).
//!
//! Renders razor-sharp Visual Studio Code iconography directly via `egui::Painter`
//! geometric primitives at any DPI without bundling icon fonts or image assets.

use crate::ui::theme_bridge::ResolvedUiPalette;
use egui::{pos2, vec2, Color32, CornerRadius, FontId, Painter, Rect, Response, Sense, Stroke, Ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codicon {
    Explorer,
    Search,
    SourceControl,
    RunAndDebug,
    Extensions,
    Settings,
    SidebarToggle,
    PanelToggle,
    MinimapToggle,
}

/// Renders an interactive 48x46 VS Code Activity Bar button with 2px left active indicator
/// and optional circular notification/count badge.
pub fn activity_bar_icon_button(
    ui: &mut Ui,
    icon: Codicon,
    tooltip: &str,
    selected: bool,
    badge_count: usize,
    palette: &ResolvedUiPalette,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(48.0, 44.0), Sense::click());
    let hovered = resp.hovered();
    let painter = ui.painter();

    if selected {
        let bar = Rect::from_min_max(rect.min, pos2(rect.min.x + 2.5, rect.max.y));
        painter.rect_filled(bar, 0.0, palette.accent);
    }

    let color = if selected || hovered {
        palette.activity_bar_fg
    } else {
        palette.activity_bar_inactive_fg
    };
    let icon_rect = Rect::from_center_size(rect.center(), vec2(20.0, 20.0));
    paint_codicon(painter, icon_rect, icon, color);

    if badge_count > 0 {
        let badge_text = if badge_count > 99 {
            "99+".to_string()
        } else {
            badge_count.to_string()
        };
        let badge_center = pos2(rect.max.x - 12.0, rect.max.y - 12.0);
        let badge_radius = if badge_text.len() > 1 { 8.5 } else { 7.5 };
        painter.circle_filled(badge_center, badge_radius, palette.badge_bg);
        painter.text(
            badge_center,
            egui::Align2::CENTER_CENTER,
            badge_text,
            FontId::proportional(9.5),
            palette.badge_fg,
        );
    }

    resp.on_hover_text(tooltip)
}

/// Renders a compact 24x22 Title Bar layout toggle icon button (Sidebar / Panel / Minimap).
pub fn title_bar_toggle_button(
    ui: &mut Ui,
    icon: Codicon,
    tooltip: &str,
    active: bool,
    fg: Color32,
    hover_bg: Color32,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(26.0, 22.0), Sense::click());
    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(rect, CornerRadius::same(3), hover_bg);
    }
    let color = if active { fg } else { fg.gamma_multiply(0.55) };
    let icon_rect = Rect::from_center_size(rect.center(), vec2(14.0, 14.0));
    paint_codicon(painter, icon_rect, icon, color);
    resp.on_hover_text(tooltip)
}

/// Draws a crisp geometric VS Code Codicon inside `r`.
pub fn paint_codicon(painter: &Painter, r: Rect, icon: Codicon, color: Color32) {
    let stroke = Stroke::new(1.5_f32, color);
    let thin = Stroke::new(1.25_f32, color);
    let w = r.width();
    let h = r.height();
    let x = r.min.x;
    let y = r.min.y;

    match icon {
        Codicon::Explorer => {
            // Back page
            let back = Rect::from_min_max(
                pos2(x + w * 0.28, y + h * 0.08),
                pos2(x + w * 0.88, y + h * 0.74),
            );
            painter.rect_stroke(back, CornerRadius::same(1), thin, egui::StrokeKind::Inside);
            // Front page
            let front = Rect::from_min_max(
                pos2(x + w * 0.12, y + h * 0.26),
                pos2(x + w * 0.72, y + h * 0.92),
            );
            painter.rect_stroke(
                front,
                CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Inside,
            );
            // Folded corner hint
            painter.line_segment(
                [
                    pos2(x + w * 0.24, y + h * 0.48),
                    pos2(x + w * 0.58, y + h * 0.48),
                ],
                thin,
            );
            painter.line_segment(
                [
                    pos2(x + w * 0.24, y + h * 0.66),
                    pos2(x + w * 0.52, y + h * 0.66),
                ],
                thin,
            );
        }
        Codicon::Search => {
            let center = pos2(x + w * 0.43, y + h * 0.43);
            let rad = w * 0.30;
            painter.circle_stroke(center, rad, stroke);
            painter.line_segment(
                [
                    pos2(center.x + rad * 0.72, center.y + rad * 0.72),
                    pos2(x + w * 0.88, y + h * 0.88),
                ],
                Stroke::new(1.8_f32, color),
            );
        }
        Codicon::SourceControl => {
            let top_l = pos2(x + w * 0.28, y + h * 0.22);
            let bot_l = pos2(x + w * 0.28, y + h * 0.78);
            let top_r = pos2(x + w * 0.74, y + h * 0.32);
            let r_node = w * 0.12;
            painter.circle_stroke(top_l, r_node, stroke);
            painter.circle_stroke(bot_l, r_node, stroke);
            painter.circle_stroke(top_r, r_node, stroke);
            painter.line_segment(
                [
                    pos2(top_l.x, top_l.y + r_node),
                    pos2(bot_l.x, bot_l.y - r_node),
                ],
                stroke,
            );
            painter.line_segment(
                [pos2(top_r.x, top_r.y + r_node), pos2(top_r.x, y + h * 0.58)],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(top_r.x, y + h * 0.58),
                    pos2(bot_l.x + r_node, bot_l.y - r_node * 0.5),
                ],
                stroke,
            );
        }
        Codicon::RunAndDebug => {
            // Crisp play triangle + small side bug dots
            let pts = vec![
                pos2(x + w * 0.24, y + h * 0.16),
                pos2(x + w * 0.84, y + h * 0.50),
                pos2(x + w * 0.24, y + h * 0.84),
            ];
            painter.add(egui::Shape::closed_line(pts, stroke));
            painter.circle_filled(pos2(x + w * 0.16, y + h * 0.32), 1.4, color);
            painter.circle_filled(pos2(x + w * 0.16, y + h * 0.68), 1.4, color);
        }
        Codicon::Extensions => {
            // Iconic VS Code 4-squares with top-right detached square
            let s = w * 0.36;
            let tl = Rect::from_min_size(pos2(x + w * 0.10, y + h * 0.14), vec2(s, s));
            let bl = Rect::from_min_size(pos2(x + w * 0.10, y + h * 0.54), vec2(s, s));
            let br = Rect::from_min_size(pos2(x + w * 0.50, y + h * 0.54), vec2(s, s));
            let tr = Rect::from_min_size(pos2(x + w * 0.56, y + h * 0.08), vec2(s, s));
            for sq in [tl, bl, br, tr] {
                painter.rect_stroke(sq, CornerRadius::same(1), stroke, egui::StrokeKind::Inside);
            }
        }
        Codicon::Settings => {
            let c = r.center();
            painter.circle_stroke(c, w * 0.30, stroke);
            painter.circle_stroke(c, w * 0.12, thin);
            for i in 0..8 {
                let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
                let p1 = pos2(c.x + ang.cos() * w * 0.30, c.y + ang.sin() * h * 0.30);
                let p2 = pos2(c.x + ang.cos() * w * 0.44, c.y + ang.sin() * h * 0.44);
                painter.line_segment([p1, p2], stroke);
            }
        }
        Codicon::SidebarToggle => {
            painter.rect_stroke(r, CornerRadius::same(1), thin, egui::StrokeKind::Inside);
            let split = x + w * 0.34;
            painter.rect_filled(
                Rect::from_min_max(r.min, pos2(split, r.max.y)),
                CornerRadius::same(1),
                color.gamma_multiply(0.45),
            );
            painter.line_segment([pos2(split, y), pos2(split, y + h)], thin);
        }
        Codicon::PanelToggle => {
            painter.rect_stroke(r, CornerRadius::same(1), thin, egui::StrokeKind::Inside);
            let split = y + h * 0.64;
            painter.rect_filled(
                Rect::from_min_max(pos2(x, split), r.max),
                CornerRadius::same(1),
                color.gamma_multiply(0.45),
            );
            painter.line_segment([pos2(x, split), pos2(x + w, split)], thin);
        }
        Codicon::MinimapToggle => {
            painter.rect_stroke(r, CornerRadius::same(1), thin, egui::StrokeKind::Inside);
            let split = x + w * 0.68;
            painter.line_segment([pos2(split, y), pos2(split, y + h)], thin);
            for i in 0..3 {
                let ly = y + h * (0.28 + (i as f32) * 0.22);
                painter.line_segment([pos2(split + 2.0, ly), pos2(x + w - 2.0, ly)], thin);
            }
        }
    }
}

/// Returns a compact colored language badge (`("RS", Color32)`) for Explorer rows & Editor tabs.
pub fn file_type_badge(filename: &str) -> (&'static str, Color32) {
    let ext = filename
        .rsplit('.')
        .next()
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "rs" => ("RS", Color32::from_rgb(0xDE, 0xA5, 0x84)),
        "ts" | "tsx" => ("TS", Color32::from_rgb(0x31, 0x78, 0xC6)),
        "js" | "jsx" | "mjs" | "cjs" => ("JS", Color32::from_rgb(0xF1, 0xE0, 0x5A)),
        "json" | "jsonc" => ("{}", Color32::from_rgb(0xCB, 0xCB, 0x41)),
        "toml" => ("TM", Color32::from_rgb(0xC6, 0x78, 0xDD)),
        "md" | "markdown" => ("MD", Color32::from_rgb(0x51, 0x9A, 0xBA)),
        "py" => ("PY", Color32::from_rgb(0x35, 0x72, 0xA5)),
        "go" => ("GO", Color32::from_rgb(0x00, 0xAD, 0xD8)),
        "ipynb" => ("NB", Color32::from_rgb(0xF3, 0x76, 0x26)),
        "html" | "htm" => ("<>", Color32::from_rgb(0xE3, 0x4C, 0x26)),
        "css" => ("#", Color32::from_rgb(0x56, 0x9C, 0xD6)),
        "yml" | "yaml" => ("YM", Color32::from_rgb(0xCB, 0x17, 0x1E)),
        "ps1" | "sh" | "bash" => (">_", Color32::from_rgb(0x89, 0xE0, 0x51)),
        "c" | "h" | "cpp" | "hpp" => ("C+", Color32::from_rgb(0x55, 0x99, 0xEE)),
        _ => ("·", Color32::from_rgb(0x8A, 0x8A, 0x8A)),
    }
}

/// Paints an authentic 72px VS Code right-hand Code Minimap overview of `content`.
pub fn paint_code_minimap(
    ui: &mut Ui,
    content: &str,
    bg: Color32,
    border: Color32,
    fg: Color32,
    accent: Color32,
) {
    let avail_h = ui.available_height().max(120.0);
    let (rect, _resp) = ui.allocate_exact_size(vec2(72.0, avail_h), Sense::hover());
    let painter = ui.painter();

    painter.rect_filled(rect, 0.0, bg);
    painter.line_segment(
        [rect.left_top(), rect.left_bottom()],
        Stroke::new(1.0_f32, border),
    );

    let max_lines = ((avail_h - 12.0) / 3.0).max(1.0) as usize;
    let total_lines = content.lines().count().max(1);
    let step = (total_lines / max_lines).max(1);

    let mut y = rect.min.y + 6.0;
    for (idx, line) in content.lines().enumerate() {
        if idx % step != 0 {
            continue;
        }
        if y + 2.0 > rect.max.y - 4.0 {
            break;
        }
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            let indent = line
                .chars()
                .take_while(|c| c.is_whitespace())
                .count()
                .min(20) as f32;
            let len = trimmed.len().min(64) as f32;
            let x0 = rect.min.x + 6.0 + indent * 0.9;
            let x1 = (x0 + len * 0.85).min(rect.max.x - 4.0);
            let tint = if trimmed.starts_with("//") || trimmed.starts_with('#') {
                Color32::from_rgba_unmultiplied(0x6A, 0x99, 0x55, 160)
            } else if trimmed.starts_with("pub ")
                || trimmed.starts_with("fn ")
                || trimmed.starts_with("struct ")
                || trimmed.starts_with("impl ")
                || trimmed.starts_with("class ")
                || trimmed.starts_with("function ")
            {
                accent.gamma_multiply(0.75)
            } else {
                fg.gamma_multiply(0.32)
            };
            painter.line_segment([pos2(x0, y), pos2(x1, y)], Stroke::new(1.5_f32, tint));
        }
        y += 3.0;
    }

    // Subtle viewport slider band at top
    let slider_h = (avail_h * 0.22).clamp(28.0, 96.0);
    let slider = Rect::from_min_max(
        pos2(rect.min.x + 1.0, rect.min.y),
        pos2(rect.max.x, rect.min.y + slider_h),
    );
    painter.rect_filled(slider, 0.0, fg.gamma_multiply(0.06));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_common_source_extensions_to_badges() {
        assert_eq!(file_type_badge("piece_tree.rs").0, "RS");
        assert_eq!(file_type_badge("index.tsx").0, "TS");
        assert_eq!(file_type_badge("package.json").0, "{}");
        assert_eq!(file_type_badge("demo.ipynb").0, "NB");
    }
}
