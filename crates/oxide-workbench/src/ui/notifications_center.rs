//! VS Code Notification Center Drawer + Toasts & Status Bar helpers modeled on
//! `microsoft/vscode/src/vs/workbench/browser/parts/notifications/notificationsCenter.ts`
//! and `src/vs/workbench/browser/parts/statusbar/statusbarPart.ts`.

use crate::ui::icons::{icon_button, inline_icon, Codicon};
use crate::ui::theme_bridge::ResolvedUiPalette;
use crate::{NotificationSeverity, OxideWorkbench};
use egui::{
    vec2, Align, Color32, CornerRadius, Layout, Margin, Order, RichText, ScrollArea, Stroke, Vec2,
};

/// State for the VS Code Notification Center Drawer and Do Not Disturb mode.
#[derive(Debug, Default)]
pub struct NotificationCenterState {
    pub drawer_open: bool,
    pub do_not_disturb: bool,
    pub opened_frame: u64,
}

impl NotificationCenterState {
    pub fn toggle_drawer(&mut self) {
        self.drawer_open = !self.drawer_open;
        if self.drawer_open {
            self.opened_frame = u64::MAX;
        }
    }

    /// Renders either the interactive Notification Center Drawer (when open) or floating toasts
    /// (when closed and Do Not Disturb is off), automatically offsetting away from open right-side
    /// sidebars and native OS WebView2 regions so toasts are never clipped or hidden behind HWNDs.
    pub fn render(
        &mut self,
        ctx: &egui::Context,
        workbench: &OxideWorkbench,
        palette: &ResolvedUiPalette,
        right_inset: f32,
        bottom_inset: f32,
    ) {
        let active = workbench
            .notifications
            .read()
            .map(|n| n.active().into_iter().cloned().collect::<Vec<_>>())
            .unwrap_or_default();

        let mut dismiss_id: Option<u64> = None;
        let mut clear_all = false;

        if self.drawer_open {
            let frame_nr = ctx.cumulative_pass_nr();
            if self.opened_frame == u64::MAX {
                self.opened_frame = frame_nr;
            }
            let can_dismiss_outside = frame_nr > self.opened_frame;

            let area_resp = egui::Area::new(egui::Id::new("oxide_notification_center"))
                .order(Order::Foreground)
                .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-8.0, -26.0))
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(palette.widget_bg)
                        .stroke(Stroke::new(1.0_f32, palette.input_border))
                        .corner_radius(CornerRadius::same(5))
                        .shadow(egui::Shadow {
                            offset: [0, 4],
                            blur: 14,
                            spread: 0,
                            color: Color32::from_black_alpha(130),
                        })
                        .inner_margin(Margin::same(0))
                        .show(ui, |ui| {
                            ui.set_width(390.0);

                            // Header (`NOTIFICATIONS` + Do Not Disturb + Clear All + Close)
                            egui::Frame::new()
                                .fill(palette.sidebar_bg)
                                .inner_margin(Margin::symmetric(12, 7))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let header = if active.is_empty() {
                                            "NO NEW NOTIFICATIONS".to_string()
                                        } else {
                                            format!("NOTIFICATIONS ({})", active.len())
                                        };
                                        ui.label(
                                            RichText::new(header)
                                                .size(11.0)
                                                .strong()
                                                .color(palette.editor_fg),
                                        );
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                                                if icon_button(
                                                    ui,
                                                    Codicon::CloseX,
                                                    20.0,
                                                    10.0,
                                                    "Hide Notifications",
                                                    palette.muted_fg,
                                                    palette.hover_bg,
                                                )
                                                .clicked()
                                                {
                                                    self.drawer_open = false;
                                                }
                                                if !active.is_empty()
                                                    && ui
                                                        .small_button("Clear All")
                                                        .on_hover_text("Clear All Notifications")
                                                        .clicked()
                                                {
                                                    clear_all = true;
                                                }
                                                let dnd_lbl = if self.do_not_disturb {
                                                    "DND: On"
                                                } else {
                                                    "DND: Off"
                                                };
                                                if ui
                                                    .small_button(dnd_lbl)
                                                    .on_hover_text("Toggle Do Not Disturb Mode")
                                                    .clicked()
                                                {
                                                    self.do_not_disturb = !self.do_not_disturb;
                                                }
                                            },
                                        );
                                    });
                                });

                            ui.separator();

                            if active.is_empty() {
                                egui::Frame::new()
                                    .inner_margin(Margin::symmetric(14, 16))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(
                                                "All caught up. Extension, LSP, DAP, and Git messages appear here.",
                                            )
                                            .size(11.5)
                                            .color(palette.muted_fg),
                                        );
                                    });
                            } else {
                                ScrollArea::vertical()
                                    .id_salt("oxide_notif_center_scroll")
                                    .max_height(260.0)
                                    .show(ui, |ui| {
                                        for notif in active.iter().rev() {
                                            let (icon, color) =
                                                severity_icon_and_color(notif.severity, palette);
                                            egui::Frame::new()
                                                .inner_margin(Margin::symmetric(12, 8))
                                                .show(ui, |ui| {
                                                    ui.horizontal(|ui| {
                                                        inline_icon(ui, icon, 13.0, color);
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(&notif.message)
                                                                    .size(12.0)
                                                                    .color(palette.editor_fg),
                                                            )
                                                            .wrap(),
                                                        );
                                                        ui.with_layout(
                                                            Layout::right_to_left(Align::Center),
                                                            |ui| {
                                                                if icon_button(
                                                                    ui,
                                                                    Codicon::CloseX,
                                                                    16.0,
                                                                    9.0,
                                                                    "Dismiss",
                                                                    palette.muted_fg,
                                                                    palette.hover_bg,
                                                                )
                                                                .clicked()
                                                                {
                                                                    dismiss_id = Some(notif.id);
                                                                }
                                                            },
                                                        );
                                                    });
                                                });
                                            ui.separator();
                                        }
                                    });
                            }
                        });
                });

            if can_dismiss_outside {
                let clicked_out = ctx.input(|i| {
                    i.pointer.any_pressed()
                        && i.pointer
                            .interact_pos()
                            .is_some_and(|p| !area_resp.response.rect.contains(p))
                });
                if clicked_out {
                    self.drawer_open = false;
                }
            }
        } else if !self.do_not_disturb && !active.is_empty() {
            let sr = ctx.screen_rect();
            let safe_right = right_inset.clamp(0.0, (sr.width() - 280.0).max(0.0));
            let safe_bottom = bottom_inset.clamp(0.0, (sr.height() - 140.0).max(0.0));
            let max_toast_w = (sr.width() - safe_right - 48.0).clamp(220.0, 440.0);
            egui::Area::new(egui::Id::new("oxide_notifications"))
                .order(Order::Foreground)
                .anchor(
                    egui::Align2::RIGHT_BOTTOM,
                    Vec2::new(-(12.0 + safe_right), -(30.0 + safe_bottom)),
                )
                .show(ctx, |ui| {
                    ui.set_max_width(max_toast_w);
                    for notif in active.iter().rev().take(3) {
                        let (icon, color) = severity_icon_and_color(notif.severity, palette);
                        egui::Frame::new()
                            .fill(palette.widget_bg)
                            .stroke(Stroke::new(1.0_f32, color))
                            .corner_radius(CornerRadius::same(4))
                            .shadow(egui::Shadow {
                                offset: [0, 3],
                                blur: 10,
                                spread: 0,
                                color: Color32::from_black_alpha(120),
                            })
                            .inner_margin(Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                ui.set_max_width((max_toast_w - 20.0).max(180.0));
                                ui.horizontal(|ui| {
                                    inline_icon(ui, icon, 13.0, color);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&notif.message)
                                                .size(12.0)
                                                .color(palette.editor_fg),
                                        )
                                        .wrap(),
                                    );
                                    if icon_button(
                                        ui,
                                        Codicon::CloseX,
                                        16.0,
                                        9.0,
                                        "Dismiss",
                                        palette.muted_fg,
                                        palette.hover_bg,
                                    )
                                    .clicked()
                                    {
                                        dismiss_id = Some(notif.id);
                                    }
                                });
                            });
                        ui.add_space(4.0);
                    }
                });
        }

        if clear_all {
            if let Ok(mut n) = workbench.notifications.write() {
                let ids: Vec<u64> = n.active().into_iter().map(|item| item.id).collect();
                for id in ids {
                    n.dismiss(id);
                }
            }
        } else if let Some(id) = dismiss_id {
            if let Ok(mut n) = workbench.notifications.write() {
                n.dismiss(id);
            }
        }
    }
}

fn severity_icon_and_color(
    severity: NotificationSeverity,
    palette: &ResolvedUiPalette,
) -> (Codicon, Color32) {
    match severity {
        NotificationSeverity::Info => (Codicon::Check, palette.link_fg),
        NotificationSeverity::Warning => (
            Codicon::WarningTriangle,
            Color32::from_rgb(0xCC, 0xA7, 0x00),
        ),
        NotificationSeverity::Error => (Codicon::ErrorCircle, palette.error_fg),
    }
}

/// Computes `(right_inset, bottom_inset)` so floating toasts never overlap an open right-side
/// sidebar or an embedded native OS WebView2 child window (whether docked right or in the panel).
pub fn compute_toast_safe_insets(
    screen: egui::Rect,
    right_sidebar_width: f32,
    active_webview_rect: Option<egui::Rect>,
) -> (f32, f32) {
    let mut right_inset = right_sidebar_width.max(0.0);
    let mut bottom_inset = 0.0_f32;
    if let Some(wv) = active_webview_rect {
        let on_right_edge = wv.max.x >= screen.max.x - 64.0 && wv.min.x > screen.center().x * 0.6;
        if on_right_edge {
            let needed = (screen.max.x - wv.min.x).max(0.0);
            right_inset = right_inset.max(needed);
        } else if wv.max.y >= screen.max.y - 60.0 && wv.min.y > screen.center().y * 0.5 {
            // Live WebView docked in Bottom Panel -> lift toasts cleanly above it!
            let needed = (screen.max.y - wv.min.y - 22.0).max(0.0);
            bottom_inset = bottom_inset.max(needed);
        }
    }
    (right_inset, bottom_inset)
}

/// Detects whether a text buffer primarily uses `CRLF` or `LF` line endings.
pub fn detect_eol_label(text: &str) -> &'static str {
    if text.contains("\r\n") {
        "CRLF"
    } else {
        "LF"
    }
}

/// Converts line endings cleanly between `LF` (`\n`) and `CRLF` (`\r\n`).
pub fn convert_eol(text: &str, to_crlf: bool) -> String {
    let normalized = text.replace("\r\n", "\n");
    if to_crlf {
        normalized.replace('\n', "\r\n")
    } else {
        normalized
    }
}

/// Common VS Code language modes offered in the Status Bar Language Picker.
pub const SUPPORTED_LANGUAGE_MODES: &[&str] = &[
    "rust",
    "typescript",
    "javascript",
    "python",
    "json",
    "toml",
    "markdown",
    "mdx",
    "html",
    "css",
    "shellscript",
    "plaintext",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eol_detection_and_conversion_roundtrip_cleanly() {
        let lf = "alpha\nbeta\ngamma";
        assert_eq!(detect_eol_label(lf), "LF");

        let crlf = convert_eol(lf, true);
        assert_eq!(crlf, "alpha\r\nbeta\r\ngamma");
        assert_eq!(detect_eol_label(&crlf), "CRLF");

        let back = convert_eol(&crlf, false);
        assert_eq!(back, lf);
    }

    #[test]
    fn notification_center_toggles_drawer() {
        let mut nc = NotificationCenterState::default();
        assert!(!nc.drawer_open);
        nc.toggle_drawer();
        assert!(nc.drawer_open);
        nc.toggle_drawer();
        assert!(!nc.drawer_open);
    }

    #[test]
    fn toast_insets_clear_right_sidebar_and_bottom_webview() {
        let screen = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1920.0, 1080.0));
        // Secondary Side Bar open with Antigravity WebView2 on the right (x=1580..1920)
        let right_wv =
            egui::Rect::from_min_max(egui::pos2(1580.0, 70.0), egui::pos2(1920.0, 1058.0));
        let (r, b) = compute_toast_safe_insets(screen, 340.0, Some(right_wv));
        assert!((r - 340.0).abs() < 0.5);
        assert!((b - 0.0).abs() < 0.5);

        // WebView2 docked inside the Bottom Panel (y=780..1058)
        let bottom_wv =
            egui::Rect::from_min_max(egui::pos2(300.0, 780.0), egui::pos2(1500.0, 1058.0));
        let (r2, b2) = compute_toast_safe_insets(screen, 0.0, Some(bottom_wv));
        assert!((r2 - 0.0).abs() < 0.5);
        assert!(b2 >= 270.0);
    }
}
