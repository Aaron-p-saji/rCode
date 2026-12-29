//! Zero-Tofu Pure-Vector VS Code Codicon Library, File Icons & Code Minimap (Phase 8).
//!
//! Renders EVERY workbench icon (Title Bar, Activity Bar, Explorer chevrons/folders/files,
//! Welcome Start/Walkthrough icons, Panel toolbars, Status Bar indicators, Window controls)
//! directly via crisp anti-aliased `egui::Painter` geometry — zero missing Unicode `□` boxes!

use crate::ui::theme_bridge::ResolvedUiPalette;
use egui::{pos2, vec2, Color32, CornerRadius, FontId, Painter, Rect, Response, Sense, Stroke, Ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codicon {
    OxideLogo,
    Explorer,
    Search,
    SourceControl,
    RunAndDebug,
    Extensions,
    Account,
    Settings,
    ArrowLeft,
    ArrowRight,
    LayoutCustomize,
    SidebarLeftToggle,
    PanelBottomToggle,
    SidebarRightToggle,
    MinimapToggle,
    WindowMinimize,
    WindowMaximize,
    WindowClose,
    ChevronRight,
    ChevronDown,
    FolderClosed,
    FolderOpen,
    NewFile,
    NewFolder,
    Refresh,
    CollapseAll,
    OpenFile,
    RemoteArrows,
    ErrorCircle,
    WarningTriangle,
    Bell,
    TerminalBox,
    Plus,
    SplitRight,
    MoreDots,
    Star,
    Lightbulb,
    Sparkle,
    SendArrow,
    Check,
    CloseX,
}

/// Interactive 48x46 VS Code Activity Bar button with 2px left active indicator & badge.
pub fn activity_bar_icon_button(
    ui: &mut Ui,
    icon: Codicon,
    tooltip: &str,
    selected: bool,
    badge_count: usize,
    palette: &ResolvedUiPalette,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(48.0, 46.0), Sense::click());
    let hovered = resp.hovered();
    let painter = ui.painter();

    if selected {
        let bar = Rect::from_min_max(rect.min, pos2(rect.min.x + 2.0, rect.max.y));
        painter.rect_filled(bar, 0.0, palette.activity_bar_fg);
    }

    let color = if selected || hovered {
        palette.activity_bar_fg
    } else {
        palette.activity_bar_inactive_fg
    };
    let icon_rect = Rect::from_center_size(rect.center(), vec2(22.0, 22.0));
    paint_codicon(painter, icon_rect, icon, color);

    if badge_count > 0 {
        let badge_text = if badge_count > 99 {
            "99+".to_string()
        } else {
            badge_count.to_string()
        };
        let badge_center = pos2(rect.max.x - 13.0, rect.max.y - 13.0);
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

/// Compact flat vector icon button (Title Bar toggles, Explorer actions, Panel toolbar).
pub fn icon_button(
    ui: &mut Ui,
    icon: Codicon,
    size: f32,
    icon_px: f32,
    tooltip: &str,
    fg: Color32,
    hover_bg: Color32,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(rect, CornerRadius::same(4), hover_bg);
    }
    let icon_rect = Rect::from_center_size(rect.center(), vec2(icon_px, icon_px));
    paint_codicon(painter, icon_rect, icon, fg);
    if tooltip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tooltip)
    }
}

/// Inline non-interactive vector icon (`12..18px`) placed right inside horizontal rows.
pub fn inline_icon(ui: &mut Ui, icon: Codicon, px: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(px, px), Sense::hover());
    paint_codicon(ui.painter(), rect, icon, color);
}

/// Native Windows-style frameless titlebar button (`Minimize`, `Maximize`, `Close`).
pub fn window_control_button(
    ui: &mut Ui,
    icon: Codicon,
    fg: Color32,
    hover_bg: Color32,
    hover_fg: Color32,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(44.0, 34.0), Sense::click());
    let painter = ui.painter();
    let color = if resp.hovered() {
        painter.rect_filled(rect, 0.0, hover_bg);
        hover_fg
    } else {
        fg
    };
    let icon_rect = Rect::from_center_size(rect.center(), vec2(11.0, 11.0));
    paint_codicon(painter, icon_rect, icon, color);
    resp
}

/// Paints any VS Code Codicon purely with crisp vector primitives.
pub fn paint_codicon(painter: &Painter, r: Rect, icon: Codicon, color: Color32) {
    let stroke = Stroke::new(1.35_f32, color);
    let thin = Stroke::new(1.15_f32, color);
    let bold = Stroke::new(1.6_f32, color);
    let w = r.width();
    let h = r.height();
    let x = r.min.x;
    let y = r.min.y;
    let c = r.center();

    match icon {
        Codicon::OxideLogo => {
            // Crisp VS Code-inspired ribbon chevron
            let pts = vec![
                pos2(x + w * 0.14, y + h * 0.30),
                pos2(x + w * 0.72, y + h * 0.86),
                pos2(x + w * 0.90, y + h * 0.76),
                pos2(x + w * 0.90, y + h * 0.24),
                pos2(x + w * 0.72, y + h * 0.14),
                pos2(x + w * 0.14, y + h * 0.70),
            ];
            painter.add(egui::Shape::line(pts, Stroke::new(2.0_f32, color)));
        }
        Codicon::Explorer => {
            let back = Rect::from_min_max(
                pos2(x + w * 0.30, y + h * 0.08),
                pos2(x + w * 0.88, y + h * 0.74),
            );
            painter.rect_stroke(back, CornerRadius::same(1), thin, egui::StrokeKind::Inside);
            let front = Rect::from_min_max(
                pos2(x + w * 0.12, y + h * 0.26),
                pos2(x + w * 0.70, y + h * 0.92),
            );
            painter.rect_stroke(
                front,
                CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    pos2(x + w * 0.24, y + h * 0.48),
                    pos2(x + w * 0.56, y + h * 0.48),
                ],
                thin,
            );
            painter.line_segment(
                [
                    pos2(x + w * 0.24, y + h * 0.66),
                    pos2(x + w * 0.50, y + h * 0.66),
                ],
                thin,
            );
        }
        Codicon::Search => {
            let center = pos2(x + w * 0.43, y + h * 0.43);
            let rad = w * 0.28;
            painter.circle_stroke(center, rad, stroke);
            painter.line_segment(
                [
                    pos2(center.x + rad * 0.72, center.y + rad * 0.72),
                    pos2(x + w * 0.88, y + h * 0.88),
                ],
                bold,
            );
        }
        Codicon::SourceControl => {
            let top_l = pos2(x + w * 0.28, y + h * 0.22);
            let bot_l = pos2(x + w * 0.28, y + h * 0.78);
            let top_r = pos2(x + w * 0.74, y + h * 0.30);
            let rn = w * 0.11;
            painter.circle_stroke(top_l, rn, stroke);
            painter.circle_stroke(bot_l, rn, stroke);
            painter.circle_stroke(top_r, rn, stroke);
            painter.line_segment(
                [pos2(top_l.x, top_l.y + rn), pos2(bot_l.x, bot_l.y - rn)],
                stroke,
            );
            painter.line_segment(
                [pos2(top_r.x, top_r.y + rn), pos2(top_r.x, y + h * 0.56)],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(top_r.x, y + h * 0.56),
                    pos2(bot_l.x + rn, bot_l.y - rn * 0.4),
                ],
                stroke,
            );
        }
        Codicon::RunAndDebug => {
            let pts = vec![
                pos2(x + w * 0.26, y + h * 0.16),
                pos2(x + w * 0.84, y + h * 0.50),
                pos2(x + w * 0.26, y + h * 0.84),
            ];
            painter.add(egui::Shape::closed_line(pts, stroke));
            painter.circle_filled(pos2(x + w * 0.16, y + h * 0.34), 1.3, color);
            painter.circle_filled(pos2(x + w * 0.16, y + h * 0.66), 1.3, color);
        }
        Codicon::Extensions => {
            let s = w * 0.36;
            for sq in [
                Rect::from_min_size(pos2(x + w * 0.10, y + h * 0.16), vec2(s, s)),
                Rect::from_min_size(pos2(x + w * 0.10, y + h * 0.54), vec2(s, s)),
                Rect::from_min_size(pos2(x + w * 0.48, y + h * 0.54), vec2(s, s)),
                Rect::from_min_size(pos2(x + w * 0.56, y + h * 0.08), vec2(s, s)),
            ] {
                painter.rect_stroke(sq, CornerRadius::same(1), stroke, egui::StrokeKind::Inside);
            }
        }
        Codicon::Account => {
            painter.circle_stroke(c, w * 0.42, thin);
            painter.circle_stroke(pos2(c.x, y + h * 0.38), w * 0.15, thin);
            painter.line_segment(
                [
                    pos2(x + w * 0.26, y + h * 0.74),
                    pos2(x + w * 0.74, y + h * 0.74),
                ],
                thin,
            );
        }
        Codicon::Settings => {
            painter.circle_stroke(c, w * 0.28, stroke);
            painter.circle_stroke(c, w * 0.11, thin);
            for i in 0..8 {
                let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
                painter.line_segment(
                    [
                        pos2(c.x + ang.cos() * w * 0.28, c.y + ang.sin() * h * 0.28),
                        pos2(c.x + ang.cos() * w * 0.43, c.y + ang.sin() * h * 0.43),
                    ],
                    stroke,
                );
            }
        }
        Codicon::ArrowLeft => {
            painter.line_segment([pos2(x + w * 0.85, c.y), pos2(x + w * 0.18, c.y)], thin);
            painter.line_segment(
                [pos2(x + w * 0.46, y + h * 0.22), pos2(x + w * 0.18, c.y)],
                thin,
            );
            painter.line_segment(
                [pos2(x + w * 0.46, y + h * 0.78), pos2(x + w * 0.18, c.y)],
                thin,
            );
        }
        Codicon::ArrowRight => {
            painter.line_segment([pos2(x + w * 0.15, c.y), pos2(x + w * 0.82, c.y)], thin);
            painter.line_segment(
                [pos2(x + w * 0.54, y + h * 0.22), pos2(x + w * 0.82, c.y)],
                thin,
            );
            painter.line_segment(
                [pos2(x + w * 0.54, y + h * 0.78), pos2(x + w * 0.82, c.y)],
                thin,
            );
        }
        Codicon::LayoutCustomize => {
            let s = w * 0.40;
            painter.rect_stroke(
                Rect::from_min_size(pos2(x + w * 0.08, y + h * 0.08), vec2(s, s)),
                CornerRadius::same(1),
                thin,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_min_size(pos2(x + w * 0.52, y + h * 0.08), vec2(s, s)),
                CornerRadius::same(1),
                thin,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_min_size(pos2(x + w * 0.08, y + h * 0.52), vec2(s, s)),
                CornerRadius::same(1),
                thin,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_min_size(pos2(x + w * 0.52, y + h * 0.52), vec2(s, s)),
                CornerRadius::same(1),
                thin,
                egui::StrokeKind::Inside,
            );
        }
        Codicon::SidebarLeftToggle => {
            painter.rect_stroke(r, CornerRadius::same(2), thin, egui::StrokeKind::Inside);
            let split = x + w * 0.36;
            painter.rect_filled(
                Rect::from_min_max(r.min, pos2(split, r.max.y)),
                CornerRadius::same(1),
                color,
            );
        }
        Codicon::PanelBottomToggle => {
            painter.rect_stroke(r, CornerRadius::same(2), thin, egui::StrokeKind::Inside);
            let split = y + h * 0.62;
            painter.rect_filled(
                Rect::from_min_max(pos2(x, split), r.max),
                CornerRadius::same(1),
                color,
            );
        }
        Codicon::SidebarRightToggle => {
            painter.rect_stroke(r, CornerRadius::same(2), thin, egui::StrokeKind::Inside);
            let split = x + w * 0.64;
            painter.rect_filled(
                Rect::from_min_max(pos2(split, y), r.max),
                CornerRadius::same(1),
                color,
            );
        }
        Codicon::MinimapToggle => {
            painter.rect_stroke(r, CornerRadius::same(2), thin, egui::StrokeKind::Inside);
            let split = x + w * 0.68;
            painter.line_segment([pos2(split, y), pos2(split, y + h)], thin);
        }
        Codicon::WindowMinimize => {
            painter.line_segment([pos2(x, c.y), pos2(x + w, c.y)], thin);
        }
        Codicon::WindowMaximize => {
            painter.rect_stroke(r, CornerRadius::ZERO, thin, egui::StrokeKind::Inside);
        }
        Codicon::WindowClose | Codicon::CloseX => {
            painter.line_segment(
                [
                    pos2(x + w * 0.15, y + h * 0.15),
                    pos2(x + w * 0.85, y + h * 0.85),
                ],
                thin,
            );
            painter.line_segment(
                [
                    pos2(x + w * 0.85, y + h * 0.15),
                    pos2(x + w * 0.15, y + h * 0.85),
                ],
                thin,
            );
        }
        Codicon::ChevronRight => {
            painter.line_segment(
                [pos2(x + w * 0.34, y + h * 0.20), pos2(x + w * 0.68, c.y)],
                thin,
            );
            painter.line_segment(
                [pos2(x + w * 0.68, c.y), pos2(x + w * 0.34, y + h * 0.80)],
                thin,
            );
        }
        Codicon::ChevronDown => {
            painter.line_segment(
                [pos2(x + w * 0.20, y + h * 0.36), pos2(c.x, y + h * 0.68)],
                thin,
            );
            painter.line_segment(
                [pos2(c.x, y + h * 0.68), pos2(x + w * 0.80, y + h * 0.36)],
                thin,
            );
        }
        Codicon::FolderClosed => {
            let pts = vec![
                pos2(x + w * 0.08, y + h * 0.22),
                pos2(x + w * 0.42, y + h * 0.22),
                pos2(x + w * 0.52, y + h * 0.34),
                pos2(x + w * 0.92, y + h * 0.34),
                pos2(x + w * 0.92, y + h * 0.84),
                pos2(x + w * 0.08, y + h * 0.84),
            ];
            painter.add(egui::Shape::closed_line(pts, thin));
        }
        Codicon::FolderOpen => {
            let pts = vec![
                pos2(x + w * 0.08, y + h * 0.22),
                pos2(x + w * 0.42, y + h * 0.22),
                pos2(x + w * 0.52, y + h * 0.34),
                pos2(x + w * 0.88, y + h * 0.34),
                pos2(x + w * 0.94, y + h * 0.84),
                pos2(x + w * 0.08, y + h * 0.84),
            ];
            painter.add(egui::Shape::closed_line(pts, thin));
            painter.line_segment(
                [
                    pos2(x + w * 0.14, y + h * 0.48),
                    pos2(x + w * 0.90, y + h * 0.48),
                ],
                thin,
            );
        }
        Codicon::NewFile | Codicon::OpenFile => {
            let doc = Rect::from_min_max(
                pos2(x + w * 0.18, y + h * 0.10),
                pos2(x + w * 0.82, y + h * 0.90),
            );
            painter.rect_stroke(doc, CornerRadius::same(1), thin, egui::StrokeKind::Inside);
            if matches!(icon, Codicon::NewFile) {
                painter.line_segment([pos2(c.x, y + h * 0.36), pos2(c.x, y + h * 0.68)], thin);
                painter.line_segment(
                    [
                        pos2(x + w * 0.34, y + h * 0.52),
                        pos2(x + w * 0.66, y + h * 0.52),
                    ],
                    thin,
                );
            } else {
                painter.line_segment(
                    [
                        pos2(x + w * 0.30, y + h * 0.42),
                        pos2(x + w * 0.70, y + h * 0.42),
                    ],
                    thin,
                );
                painter.line_segment(
                    [
                        pos2(x + w * 0.30, y + h * 0.62),
                        pos2(x + w * 0.60, y + h * 0.62),
                    ],
                    thin,
                );
            }
        }
        Codicon::NewFolder => {
            paint_codicon(painter, r, Codicon::FolderClosed, color);
            painter.line_segment([pos2(c.x, y + h * 0.46), pos2(c.x, y + h * 0.74)], thin);
            painter.line_segment(
                [
                    pos2(x + w * 0.36, y + h * 0.60),
                    pos2(x + w * 0.64, y + h * 0.60),
                ],
                thin,
            );
        }
        Codicon::Refresh => {
            painter.circle_stroke(c, w * 0.32, thin);
            painter.line_segment(
                [
                    pos2(x + w * 0.72, y + h * 0.16),
                    pos2(x + w * 0.84, y + h * 0.34),
                ],
                thin,
            );
            painter.line_segment(
                [
                    pos2(x + w * 0.64, y + h * 0.34),
                    pos2(x + w * 0.84, y + h * 0.34),
                ],
                thin,
            );
        }
        Codicon::CollapseAll => {
            let top = Rect::from_min_max(
                pos2(x + w * 0.14, y + h * 0.24),
                pos2(x + w * 0.74, y + h * 0.84),
            );
            painter.rect_stroke(top, CornerRadius::same(1), thin, egui::StrokeKind::Inside);
            painter.line_segment(
                [
                    pos2(x + w * 0.28, y + h * 0.54),
                    pos2(x + w * 0.60, y + h * 0.54),
                ],
                thin,
            );
            painter.line_segment(
                [
                    pos2(x + w * 0.30, y + h * 0.14),
                    pos2(x + w * 0.86, y + h * 0.14),
                ],
                thin,
            );
            painter.line_segment(
                [
                    pos2(x + w * 0.86, y + h * 0.14),
                    pos2(x + w * 0.86, y + h * 0.70),
                ],
                thin,
            );
        }
        Codicon::RemoteArrows => {
            // Iconic `><` remote chevrons
            painter.line_segment(
                [pos2(x + w * 0.12, y + h * 0.20), pos2(x + w * 0.44, c.y)],
                thin,
            );
            painter.line_segment(
                [pos2(x + w * 0.44, c.y), pos2(x + w * 0.12, y + h * 0.80)],
                thin,
            );
            painter.line_segment(
                [pos2(x + w * 0.88, y + h * 0.20), pos2(x + w * 0.56, c.y)],
                thin,
            );
            painter.line_segment(
                [pos2(x + w * 0.56, c.y), pos2(x + w * 0.88, y + h * 0.80)],
                thin,
            );
        }
        Codicon::ErrorCircle => {
            painter.circle_stroke(c, w * 0.40, thin);
            painter.line_segment(
                [
                    pos2(x + w * 0.34, y + h * 0.34),
                    pos2(x + w * 0.66, y + h * 0.66),
                ],
                thin,
            );
            painter.line_segment(
                [
                    pos2(x + w * 0.66, y + h * 0.34),
                    pos2(x + w * 0.34, y + h * 0.66),
                ],
                thin,
            );
        }
        Codicon::WarningTriangle => {
            let pts = vec![
                pos2(c.x, y + h * 0.12),
                pos2(x + w * 0.90, y + h * 0.86),
                pos2(x + w * 0.10, y + h * 0.86),
            ];
            painter.add(egui::Shape::closed_line(pts, thin));
            painter.line_segment([pos2(c.x, y + h * 0.38), pos2(c.x, y + h * 0.64)], thin);
            painter.circle_filled(pos2(c.x, y + h * 0.74), 0.9, color);
        }
        Codicon::Bell => {
            let pts = vec![
                pos2(x + w * 0.20, y + h * 0.74),
                pos2(x + w * 0.30, y + h * 0.34),
                pos2(c.x, y + h * 0.18),
                pos2(x + w * 0.70, y + h * 0.34),
                pos2(x + w * 0.80, y + h * 0.74),
            ];
            painter.add(egui::Shape::closed_line(pts, thin));
            painter.circle_filled(pos2(c.x, y + h * 0.84), 1.3, color);
        }
        Codicon::TerminalBox => {
            painter.rect_stroke(r, CornerRadius::same(1), thin, egui::StrokeKind::Inside);
            painter.line_segment(
                [pos2(x + w * 0.22, y + h * 0.32), pos2(x + w * 0.44, c.y)],
                thin,
            );
            painter.line_segment(
                [pos2(x + w * 0.44, c.y), pos2(x + w * 0.22, y + h * 0.68)],
                thin,
            );
            painter.line_segment(
                [
                    pos2(x + w * 0.52, y + h * 0.68),
                    pos2(x + w * 0.78, y + h * 0.68),
                ],
                thin,
            );
        }
        Codicon::Plus => {
            painter.line_segment([pos2(c.x, y + h * 0.18), pos2(c.x, y + h * 0.82)], thin);
            painter.line_segment([pos2(x + w * 0.18, c.y), pos2(x + w * 0.82, c.y)], thin);
        }
        Codicon::SplitRight => {
            painter.rect_stroke(r, CornerRadius::same(1), thin, egui::StrokeKind::Inside);
            painter.line_segment([pos2(c.x, y), pos2(c.x, y + h)], thin);
        }
        Codicon::MoreDots => {
            painter.circle_filled(pos2(x + w * 0.22, c.y), 1.2, color);
            painter.circle_filled(pos2(c.x, c.y), 1.2, color);
            painter.circle_filled(pos2(x + w * 0.78, c.y), 1.2, color);
        }
        Codicon::Star => {
            let mut pts = Vec::with_capacity(10);
            for i in 0..10 {
                let rad = if i % 2 == 0 { w * 0.44 } else { w * 0.20 };
                let ang = -std::f32::consts::FRAC_PI_2 + (i as f32) * std::f32::consts::PI / 5.0;
                pts.push(pos2(c.x + ang.cos() * rad, c.y + ang.sin() * rad));
            }
            painter.add(egui::Shape::convex_polygon(
                vec![pts[0], pts[2], pts[4], pts[6], pts[8]],
                color.gamma_multiply(0.25),
                Stroke::NONE,
            ));
            painter.add(egui::Shape::closed_line(pts, thin));
        }
        Codicon::Lightbulb => {
            painter.circle_stroke(pos2(c.x, y + h * 0.38), w * 0.26, thin);
            painter.line_segment(
                [
                    pos2(x + w * 0.38, y + h * 0.72),
                    pos2(x + w * 0.62, y + h * 0.72),
                ],
                thin,
            );
            painter.line_segment(
                [
                    pos2(x + w * 0.42, y + h * 0.84),
                    pos2(x + w * 0.58, y + h * 0.84),
                ],
                thin,
            );
        }
        Codicon::Sparkle => {
            let pts = vec![
                pos2(c.x, y + h * 0.08),
                pos2(x + w * 0.62, y + h * 0.38),
                pos2(x + w * 0.92, c.y),
                pos2(x + w * 0.62, y + h * 0.62),
                pos2(c.x, y + h * 0.92),
                pos2(x + w * 0.38, y + h * 0.62),
                pos2(x + w * 0.08, c.y),
                pos2(x + w * 0.38, y + h * 0.38),
            ];
            painter.add(egui::Shape::closed_line(pts, thin));
        }
        Codicon::SendArrow => {
            painter.line_segment([pos2(x + w * 0.16, c.y), pos2(x + w * 0.84, c.y)], stroke);
            painter.line_segment(
                [pos2(x + w * 0.56, y + h * 0.22), pos2(x + w * 0.84, c.y)],
                stroke,
            );
            painter.line_segment(
                [pos2(x + w * 0.56, y + h * 0.78), pos2(x + w * 0.84, c.y)],
                stroke,
            );
        }
        Codicon::Check => {
            painter.line_segment(
                [
                    pos2(x + w * 0.16, y + h * 0.54),
                    pos2(x + w * 0.40, y + h * 0.78),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(x + w * 0.40, y + h * 0.78),
                    pos2(x + w * 0.84, y + h * 0.24),
                ],
                stroke,
            );
        }
    }
}

/// Returns a compact colored ASCII language badge (`("RS", Color32)`) for Explorer rows & Editor tabs.
pub fn file_type_badge(filename: &str) -> (&'static str, Color32) {
    let lower = filename.to_ascii_lowercase();
    if lower == "cargo.toml" || lower == "cargo.lock" {
        return ("CG", Color32::from_rgb(0xDE, 0xA5, 0x84));
    }
    if lower == ".gitignore" {
        return ("GI", Color32::from_rgb(0xF1, 0x4E, 0x32));
    }
    let ext = lower.rsplit('.').next().unwrap_or("");
    match ext {
        "rs" => ("RS", Color32::from_rgb(0xDE, 0xA5, 0x84)),
        "ts" | "tsx" => ("TS", Color32::from_rgb(0x31, 0x78, 0xC6)),
        "js" | "jsx" | "mjs" | "cjs" => ("JS", Color32::from_rgb(0xF1, 0xE0, 0x5A)),
        "json" | "jsonc" => ("{}", Color32::from_rgb(0xCB, 0xCB, 0x41)),
        "toml" => ("TM", Color32::from_rgb(0x9C, 0x9C, 0x9C)),
        "md" | "markdown" => ("M", Color32::from_rgb(0x51, 0x9A, 0xBA)),
        "py" => ("PY", Color32::from_rgb(0x35, 0x72, 0xA5)),
        "go" => ("GO", Color32::from_rgb(0x00, 0xAD, 0xD8)),
        "ipynb" => ("NB", Color32::from_rgb(0xF3, 0x76, 0x26)),
        "html" | "htm" => ("<>", Color32::from_rgb(0xE3, 0x4C, 0x26)),
        "css" => ("#", Color32::from_rgb(0x56, 0x9C, 0xD6)),
        "yml" | "yaml" => ("YM", Color32::from_rgb(0xCB, 0x17, 0x1E)),
        "ps1" | "sh" | "bash" => (">_", Color32::from_rgb(0x89, 0xE0, 0x51)),
        "c" | "h" | "cpp" | "hpp" => ("C+", Color32::from_rgb(0x55, 0x99, 0xEE)),
        _ => ("--", Color32::from_rgb(0x8A, 0x8A, 0x8A)),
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
        assert_eq!(file_type_badge("Cargo.toml").0, "CG");
    }
}
