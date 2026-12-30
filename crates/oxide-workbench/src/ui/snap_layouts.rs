//! Windows 11 Snap Layouts Hover Flyout for Frameless Maximize / Restore Control (`T131`).
//!
//! Pure `#![forbid(unsafe_code)]` implementation anchored beneath the frameless Title Bar's
//! Maximize/Restore (`□`/`❐`) button. Hovering the Maximize/Restore button opens the 6 canonical
//! Snap Layout templates (50/50, 66/34, 33/33/33, 50|25/25, 2×2 Quad, 25/50/25); clicking any zone
//! smoothly unmaximizes and snaps the window into that exact work-area region.

use crate::ui::theme_bridge::ResolvedUiPalette;
use egui::{
    pos2, vec2, Color32, CornerRadius, Margin, Order, Pos2, Rect, Sense, Stroke, Vec2,
    ViewportCommand,
};
use std::time::{Duration, Instant};

const HOVER_OPEN_DELAY: Duration = Duration::from_millis(240);
const LEAVE_CLOSE_GRACE: Duration = Duration::from_millis(260);
const DEFAULT_TASKBAR_RESERVE_PX: f32 = 48.0;

/// Fractional screen rectangle `[x0, y0, x1, y1]` in `[0.0, 1.0]` work-area coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnapZoneSpec {
    pub label: &'static str,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

/// Group of snap zones rendered inside one miniature monitor template card.
#[derive(Debug, Clone, Copy)]
pub struct SnapLayoutTemplate {
    pub name: &'static str,
    pub zones: &'static [SnapZoneSpec],
}

/// Canonical Windows 11 Snap Layouts matching native desktop Snap Flyout geometry.
pub const SNAP_LAYOUT_TEMPLATES: &[SnapLayoutTemplate] = &[
    // 1. 50% | 50% Split
    SnapLayoutTemplate {
        name: "Half Split",
        zones: &[
            SnapZoneSpec {
                label: "Snap Left Half",
                x0: 0.0,
                y0: 0.0,
                x1: 0.5,
                y1: 1.0,
            },
            SnapZoneSpec {
                label: "Snap Right Half",
                x0: 0.5,
                y0: 0.0,
                x1: 1.0,
                y1: 1.0,
            },
        ],
    },
    // 2. 66% | 34% Wide Left
    SnapLayoutTemplate {
        name: "Two-Thirds / One-Third",
        zones: &[
            SnapZoneSpec {
                label: "Snap Left Two-Thirds",
                x0: 0.0,
                y0: 0.0,
                x1: 0.6667,
                y1: 1.0,
            },
            SnapZoneSpec {
                label: "Snap Right One-Third",
                x0: 0.6667,
                y0: 0.0,
                x1: 1.0,
                y1: 1.0,
            },
        ],
    },
    // 3. 33% | 33% | 33% Triple Columns
    SnapLayoutTemplate {
        name: "Three Columns",
        zones: &[
            SnapZoneSpec {
                label: "Snap Left Third",
                x0: 0.0,
                y0: 0.0,
                x1: 0.3333,
                y1: 1.0,
            },
            SnapZoneSpec {
                label: "Snap Center Third",
                x0: 0.3333,
                y0: 0.0,
                x1: 0.6667,
                y1: 1.0,
            },
            SnapZoneSpec {
                label: "Snap Right Third",
                x0: 0.6667,
                y0: 0.0,
                x1: 1.0,
                y1: 1.0,
            },
        ],
    },
    // 4. 50% Left | Top-Right & Bottom-Right
    SnapLayoutTemplate {
        name: "Left Half + Stacked Right",
        zones: &[
            SnapZoneSpec {
                label: "Snap Left Half",
                x0: 0.0,
                y0: 0.0,
                x1: 0.5,
                y1: 1.0,
            },
            SnapZoneSpec {
                label: "Snap Top-Right Quarter",
                x0: 0.5,
                y0: 0.0,
                x1: 1.0,
                y1: 0.5,
            },
            SnapZoneSpec {
                label: "Snap Bottom-Right Quarter",
                x0: 0.5,
                y0: 0.5,
                x1: 1.0,
                y1: 1.0,
            },
        ],
    },
    // 5. 2×2 Quad Grid
    SnapLayoutTemplate {
        name: "Four Quarters",
        zones: &[
            SnapZoneSpec {
                label: "Snap Top-Left Quarter",
                x0: 0.0,
                y0: 0.0,
                x1: 0.5,
                y1: 0.5,
            },
            SnapZoneSpec {
                label: "Snap Top-Right Quarter",
                x0: 0.5,
                y0: 0.0,
                x1: 1.0,
                y1: 0.5,
            },
            SnapZoneSpec {
                label: "Snap Bottom-Left Quarter",
                x0: 0.0,
                y0: 0.5,
                x1: 0.5,
                y1: 1.0,
            },
            SnapZoneSpec {
                label: "Snap Bottom-Right Quarter",
                x0: 0.5,
                y0: 0.5,
                x1: 1.0,
                y1: 1.0,
            },
        ],
    },
    // 6. 25% | 50% | 25% Center Focus
    SnapLayoutTemplate {
        name: "Center Focus",
        zones: &[
            SnapZoneSpec {
                label: "Snap Left Quarter",
                x0: 0.0,
                y0: 0.0,
                x1: 0.25,
                y1: 1.0,
            },
            SnapZoneSpec {
                label: "Snap Center Half",
                x0: 0.25,
                y0: 0.0,
                x1: 0.75,
                y1: 1.0,
            },
            SnapZoneSpec {
                label: "Snap Right Quarter",
                x0: 0.75,
                y0: 0.0,
                x1: 1.0,
                y1: 1.0,
            },
        ],
    },
];

/// Computes exact logical `(outer_position, inner_size)` for a snap zone on `monitor_size`.
pub fn compute_snap_rect(zone: SnapZoneSpec, monitor_size: Vec2) -> (Pos2, Vec2) {
    let work_w = monitor_size.x.max(800.0);
    let work_h = (monitor_size.y - DEFAULT_TASKBAR_RESERVE_PX).max(480.0);
    let x = (zone.x0 * work_w).round();
    let y = (zone.y0 * work_h).round();
    let w = ((zone.x1 - zone.x0) * work_w).round().max(320.0);
    let h = ((zone.y1 - zone.y0) * work_h).round().max(240.0);
    (pos2(x, y), vec2(w, h))
}

/// Interactive hover/open state for the Windows 11 Snap Layouts flyout.
#[derive(Debug, Default)]
pub struct SnapLayoutsState {
    pub open: bool,
    button_rect: Option<Rect>,
    hover_started: Option<Instant>,
    left_since: Option<Instant>,
}

impl SnapLayoutsState {
    pub fn close(&mut self) {
        self.open = false;
        self.hover_started = None;
        self.left_since = None;
    }

    pub fn is_animating_or_open(&self) -> bool {
        self.open || self.hover_started.is_some()
    }

    /// Updates hover timer state directly from the Maximize/Restore button's response rect.
    pub fn update_button_hover(&mut self, ctx: &egui::Context, btn_rect: Rect, hovered: bool) {
        self.button_rect = Some(btn_rect);
        if hovered {
            self.left_since = None;
            if !self.open {
                let started = *self.hover_started.get_or_insert_with(Instant::now);
                if started.elapsed() >= HOVER_OPEN_DELAY {
                    self.open = true;
                } else {
                    ctx.request_repaint_after(Duration::from_millis(45));
                }
            }
        } else if !self.open {
            self.hover_started = None;
        }
    }

    /// Renders the Snap Layouts popup beneath the Maximize/Restore button and applies any clicked
    /// snap zone directly to the OS viewport. Returns `true` if a snap zone was applied.
    pub fn render_flyout(
        &mut self,
        ctx: &egui::Context,
        palette: &ResolvedUiPalette,
        is_maximized: &mut bool,
    ) -> bool {
        if !self.open {
            return false;
        }
        let Some(btn_rect) = self.button_rect else {
            self.close();
            return false;
        };

        let popup_w = 344.0_f32;
        let popup_h = 152.0_f32;
        let screen = ctx.screen_rect();
        let x =
            (btn_rect.max.x - popup_w + 18.0).clamp(8.0, (screen.max.x - popup_w - 8.0).max(8.0));
        let y = btn_rect.max.y + 4.0;

        let mut chosen_zone: Option<SnapZoneSpec> = None;

        let area_resp = egui::Area::new(egui::Id::new("oxide_win11_snap_layouts_flyout"))
            .order(Order::Foreground)
            .fixed_pos(pos2(x, y))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(palette.quick_input_bg)
                    .stroke(Stroke::new(1.0_f32, palette.input_border))
                    .corner_radius(CornerRadius::same(8))
                    .shadow(egui::Shadow {
                        offset: [0, 6],
                        blur: 18,
                        spread: 0,
                        color: Color32::from_black_alpha(150),
                    })
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_min_size(vec2(popup_w - 24.0, popup_h - 24.0));
                        let card_w = 96.0_f32;
                        let card_h = 56.0_f32;
                        let gap_x = 12.0_f32;
                        let gap_y = 12.0_f32;

                        for row in 0..2 {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = vec2(gap_x, 0.0);
                                for col in 0..3 {
                                    let idx = row * 3 + col;
                                    let tmpl = SNAP_LAYOUT_TEMPLATES[idx];
                                    let (card_rect, _) = ui
                                        .allocate_exact_size(vec2(card_w, card_h), Sense::hover());
                                    for (zi, zone) in tmpl.zones.iter().enumerate() {
                                        let pad = 2.0_f32;
                                        let zr = Rect::from_min_max(
                                            pos2(
                                                card_rect.min.x + zone.x0 * card_w + pad,
                                                card_rect.min.y + zone.y0 * card_h + pad,
                                            ),
                                            pos2(
                                                card_rect.min.x + zone.x1 * card_w - pad,
                                                card_rect.min.y + zone.y1 * card_h - pad,
                                            ),
                                        );
                                        let resp = ui
                                            .interact(
                                                zr,
                                                egui::Id::new(("oxide_snap_zone", idx, zi)),
                                                Sense::click(),
                                            )
                                            .on_hover_text(zone.label);
                                        let fill = if resp.hovered() {
                                            palette.accent
                                        } else {
                                            palette.card_bg
                                        };
                                        let border = if resp.hovered() {
                                            Color32::from_rgb(0x4F, 0xC1, 0xFF)
                                        } else {
                                            palette.input_border
                                        };
                                        ui.painter().rect(
                                            zr,
                                            CornerRadius::same(4),
                                            fill,
                                            Stroke::new(1.0_f32, border),
                                            egui::StrokeKind::Inside,
                                        );
                                        if resp.clicked() {
                                            chosen_zone = Some(*zone);
                                        }
                                    }
                                }
                            });
                            if row == 0 {
                                ui.add_space(gap_y);
                            }
                        }
                    });
            });

        let popup_rect = area_resp.response.rect;
        let bridge_rect = Rect::from_min_max(
            pos2(btn_rect.min.x.min(popup_rect.min.x), btn_rect.min.y),
            pos2(btn_rect.max.x.max(popup_rect.max.x), popup_rect.max.y),
        );
        let pointer_pos = ctx.input(|i| i.pointer.hover_pos());
        let inside_hot_zone = pointer_pos.is_some_and(|p| {
            btn_rect.expand(4.0).contains(p)
                || popup_rect.expand(6.0).contains(p)
                || bridge_rect.contains(p)
        });
        let clicked_outside = ctx.input(|i| {
            i.pointer.primary_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| !popup_rect.contains(p) && !btn_rect.contains(p))
        });

        if let Some(zone) = chosen_zone {
            let monitor = ctx
                .input(|i| i.viewport().monitor_size)
                .unwrap_or_else(|| vec2(1920.0, 1080.0));
            let (outer_pos, inner_size) = compute_snap_rect(zone, monitor);
            *is_maximized = false;
            ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(outer_pos));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(inner_size));
            self.close();
            return true;
        }

        if clicked_outside {
            self.close();
        } else if inside_hot_zone {
            self.left_since = None;
        } else {
            let left = *self.left_since.get_or_insert_with(Instant::now);
            if left.elapsed() >= LEAVE_CLOSE_GRACE {
                self.close();
            } else {
                ctx.request_repaint_after(Duration::from_millis(50));
            }
        }

        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snap_zone_geometries_cover_monitor_work_area_accurately() {
        assert_eq!(SNAP_LAYOUT_TEMPLATES.len(), 6);
        let monitor = vec2(1920.0, 1080.0);
        // Left half of 1920x1080 (minus 48px taskbar = 1032px height)
        let (pos, sz) = compute_snap_rect(SNAP_LAYOUT_TEMPLATES[0].zones[0], monitor);
        assert_eq!(pos, pos2(0.0, 0.0));
        assert_eq!(sz, vec2(960.0, 1032.0));

        // Bottom-right quarter of 2x2 quad
        let (pos_br, sz_br) = compute_snap_rect(SNAP_LAYOUT_TEMPLATES[4].zones[3], monitor);
        assert_eq!(pos_br, pos2(960.0, 516.0));
        assert_eq!(sz_br, vec2(960.0, 516.0));

        // Center 50% of 25/50/25 layout
        let (pos_c, sz_c) = compute_snap_rect(SNAP_LAYOUT_TEMPLATES[5].zones[1], monitor);
        assert_eq!(pos_c, pos2(480.0, 0.0));
        assert_eq!(sz_c, vec2(960.0, 1032.0));
    }
}
