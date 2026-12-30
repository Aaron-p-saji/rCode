//! Bridges OxideCode [`ColorTheme`] + [`ThemeScopeMatcher`] + [`TextMateTokenizer`] into
//! exact `microsoft/vscode` Dark Modern / Light Modern `egui` visuals and syntax-highlighted `LayoutJob`s.

use crate::ColorTheme;
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, CornerRadius, FontId, Stroke, Visuals};
use oxide_editor::{RuleStack, TextMateTokenizer, ThemeScopeMatcher};
use std::collections::HashMap;

/// Complete resolved VS Code Modern workbench palette extracted directly from any `.rvx` theme.
#[derive(Debug, Clone, Copy)]
pub struct ResolvedUiPalette {
    pub is_light: bool,
    pub title_bar_bg: Color32,
    pub editor_bg: Color32,
    pub editor_fg: Color32,
    pub gutter_bg: Color32,
    pub sidebar_bg: Color32,
    pub activity_bar_bg: Color32,
    pub activity_bar_fg: Color32,
    pub activity_bar_inactive_fg: Color32,
    pub status_bar_bg: Color32,
    pub status_bar_fg: Color32,
    pub remote_bg: Color32,
    pub remote_fg: Color32,
    pub panel_bg: Color32,
    pub tab_active_bg: Color32,
    pub tab_inactive_bg: Color32,
    pub tab_border: Color32,
    pub border: Color32,
    pub input_border: Color32,
    pub card_bg: Color32,
    pub widget_bg: Color32,
    pub quick_input_bg: Color32,
    pub accent: Color32,
    pub link_fg: Color32,
    pub button_bg: Color32,
    pub button_hover_bg: Color32,
    pub input_bg: Color32,
    pub input_option_active_bg: Color32,
    pub input_option_active_border: Color32,
    pub hover_bg: Color32,
    pub selection_bg: Color32,
    pub muted_fg: Color32,
    pub badge_bg: Color32,
    pub badge_fg: Color32,
    pub line_number_fg: Color32,
    pub line_number_active_fg: Color32,
    pub find_match_bg: Color32,
    pub gutter_added: Color32,
    pub gutter_modified: Color32,
    pub gutter_deleted: Color32,
    pub settings_modified_indicator: Color32,
    pub error_fg: Color32,
}

impl ResolvedUiPalette {
    /// Extracts VS Code theme color keys with exact `microsoft/vscode` Dark Modern & Light Modern defaults.
    pub fn from_theme(theme: &ColorTheme) -> Self {
        Self::from_theme_with_overrides(theme, &HashMap::new())
    }

    /// Extracts VS Code theme color keys overlaid with `workbench.colorCustomizations` from `settings.json`.
    pub fn from_theme_with_overrides(
        theme: &ColorTheme,
        overrides: &HashMap<String, String>,
    ) -> Self {
        let is_light = theme.ui_theme == "vs";
        let get = |key: &str, fallback: Color32| {
            overrides
                .get(key)
                .and_then(|hex| parse_hex_color(hex))
                .or_else(|| theme.colors.get(key).and_then(|hex| parse_hex_color(hex)))
                .unwrap_or(fallback)
        };

        if is_light {
            let editor_bg = get("editor.background", Color32::from_rgb(0xFF, 0xFF, 0xFF));
            let sidebar_bg = get("sideBar.background", Color32::from_rgb(0xF8, 0xF8, 0xF8));
            let accent = get("focusBorder", Color32::from_rgb(0x00, 0x5F, 0xB8));
            let border = get("sideBar.border", Color32::from_rgb(0xE5, 0xE5, 0xE5));
            Self {
                is_light: true,
                title_bar_bg: get("titleBar.activeBackground", sidebar_bg),
                editor_bg,
                editor_fg: get("editor.foreground", Color32::from_rgb(0x3B, 0x3B, 0x3B)),
                gutter_bg: get("editorGutter.background", editor_bg),
                sidebar_bg,
                activity_bar_bg: get("activityBar.background", sidebar_bg),
                activity_bar_fg: get(
                    "activityBar.foreground",
                    Color32::from_rgb(0x1F, 0x1F, 0x1F),
                ),
                activity_bar_inactive_fg: get(
                    "activityBar.inactiveForeground",
                    Color32::from_rgb(0x61, 0x61, 0x61),
                ),
                status_bar_bg: get("statusBar.background", sidebar_bg),
                status_bar_fg: get("statusBar.foreground", Color32::from_rgb(0x3B, 0x3B, 0x3B)),
                remote_bg: get("statusBarItem.remoteBackground", accent),
                remote_fg: get("statusBarItem.remoteForeground", Color32::WHITE),
                panel_bg: get("panel.background", sidebar_bg),
                tab_active_bg: get("tab.activeBackground", editor_bg),
                tab_inactive_bg: get("tab.inactiveBackground", sidebar_bg),
                tab_border: get("tab.border", border),
                border,
                input_border: get("input.border", Color32::from_rgb(0xCE, 0xCE, 0xCE)),
                card_bg: get(
                    "welcomePage.tileBackground",
                    Color32::from_rgb(0xF3, 0xF3, 0xF3),
                ),
                widget_bg: get("editorWidget.background", sidebar_bg),
                quick_input_bg: get("quickInput.background", sidebar_bg),
                accent,
                link_fg: get("textLink.foreground", Color32::from_rgb(0x00, 0x5F, 0xB8)),
                button_bg: get("button.background", Color32::from_rgb(0x00, 0x5F, 0xB8)),
                button_hover_bg: get(
                    "button.hoverBackground",
                    Color32::from_rgb(0x02, 0x58, 0xA8),
                ),
                input_bg: get("input.background", Color32::WHITE),
                input_option_active_bg: get(
                    "inputOption.activeBackground",
                    Color32::from_rgb(0xBE, 0xD6, 0xED),
                ),
                input_option_active_border: get("inputOption.activeBorder", accent),
                hover_bg: get("list.hoverBackground", Color32::from_rgb(0xF2, 0xF2, 0xF2)),
                selection_bg: get(
                    "list.activeSelectionBackground",
                    Color32::from_rgb(0xE8, 0xE8, 0xE8),
                ),
                muted_fg: Color32::from_rgb(0x6E, 0x6E, 0x6E),
                badge_bg: get("activityBarBadge.background", accent),
                badge_fg: get("activityBarBadge.foreground", Color32::WHITE),
                line_number_fg: get(
                    "editorLineNumber.foreground",
                    Color32::from_rgb(0x6E, 0x76, 0x81),
                ),
                line_number_active_fg: get(
                    "editorLineNumber.activeForeground",
                    Color32::from_rgb(0x17, 0x11, 0x84),
                ),
                find_match_bg: get(
                    "editor.findMatchBackground",
                    Color32::from_rgba_unmultiplied(0xEA, 0x5C, 0x00, 0x55),
                ),
                gutter_added: get(
                    "editorGutter.addedBackground",
                    Color32::from_rgb(0x2E, 0xA0, 0x43),
                ),
                gutter_modified: get("editorGutter.modifiedBackground", accent),
                gutter_deleted: get(
                    "editorGutter.deletedBackground",
                    Color32::from_rgb(0xF8, 0x51, 0x49),
                ),
                settings_modified_indicator: get(
                    "settings.modifiedItemIndicator",
                    Color32::from_rgba_unmultiplied(0xBB, 0x80, 0x09, 0x88),
                ),
                error_fg: get("errorForeground", Color32::from_rgb(0xF8, 0x51, 0x49)),
            }
        } else {
            // Official `microsoft/vscode/extensions/theme-defaults/themes/dark_modern.json`
            // with harmonious chrome derivation for third-party `.rvx` themes that omit chrome keys.
            let editor_bg = get("editor.background", Color32::from_rgb(0x1F, 0x1F, 0x1F));
            let derived_sidebar = if editor_bg == Color32::from_rgb(0x1F, 0x1F, 0x1F) {
                Color32::from_rgb(0x18, 0x18, 0x18)
            } else {
                scale_rgb(editor_bg, 0.80)
            };
            let sidebar_bg = get("sideBar.background", derived_sidebar);
            let accent = get("focusBorder", Color32::from_rgb(0x00, 0x78, 0xD4));
            let border = get("sideBar.border", Color32::from_rgb(0x2B, 0x2B, 0x2B));
            let card_bg = if editor_bg == Color32::from_rgb(0x1F, 0x1F, 0x1F) {
                Color32::from_rgb(0x22, 0x22, 0x22)
            } else {
                scale_rgb(editor_bg, 0.92)
            };
            Self {
                is_light: false,
                title_bar_bg: get("titleBar.activeBackground", sidebar_bg),
                editor_bg,
                editor_fg: get("editor.foreground", Color32::from_rgb(0xCC, 0xCC, 0xCC)),
                gutter_bg: get("editorGutter.background", editor_bg),
                sidebar_bg,
                activity_bar_bg: get("activityBar.background", sidebar_bg),
                activity_bar_fg: get(
                    "activityBar.foreground",
                    Color32::from_rgb(0xD7, 0xD7, 0xD7),
                ),
                activity_bar_inactive_fg: get(
                    "activityBar.inactiveForeground",
                    Color32::from_rgb(0x86, 0x86, 0x86),
                ),
                status_bar_bg: get("statusBar.background", sidebar_bg),
                status_bar_fg: get("statusBar.foreground", Color32::from_rgb(0xCC, 0xCC, 0xCC)),
                remote_bg: get("statusBarItem.remoteBackground", accent),
                remote_fg: get("statusBarItem.remoteForeground", Color32::WHITE),
                panel_bg: get("panel.background", sidebar_bg),
                tab_active_bg: get("tab.activeBackground", editor_bg),
                tab_inactive_bg: get("tab.inactiveBackground", sidebar_bg),
                tab_border: get("tab.border", border),
                border,
                input_border: get("input.border", Color32::from_rgb(0x3C, 0x3C, 0x3C)),
                card_bg,
                widget_bg: get(
                    "editorWidget.background",
                    Color32::from_rgb(0x20, 0x20, 0x20),
                ),
                quick_input_bg: get("quickInput.background", card_bg),
                accent,
                link_fg: get("textLink.foreground", Color32::from_rgb(0x4D, 0xAA, 0xFC)),
                button_bg: get("button.background", Color32::from_rgb(0x00, 0x78, 0xD4)),
                button_hover_bg: get(
                    "button.hoverBackground",
                    Color32::from_rgb(0x02, 0x6E, 0xC1),
                ),
                input_bg: get("input.background", Color32::from_rgb(0x31, 0x31, 0x31)),
                input_option_active_bg: get(
                    "inputOption.activeBackground",
                    Color32::from_rgba_unmultiplied(0x24, 0x89, 0xDB, 0x82),
                ),
                input_option_active_border: get(
                    "inputOption.activeBorder",
                    Color32::from_rgb(0x24, 0x88, 0xDB),
                ),
                hover_bg: get("list.hoverBackground", Color32::from_rgb(0x2A, 0x2D, 0x2E)),
                selection_bg: get(
                    "list.activeSelectionBackground",
                    Color32::from_rgb(0x04, 0x39, 0x5E),
                ),
                muted_fg: Color32::from_rgb(0x9D, 0x9D, 0x9D),
                badge_bg: get("activityBarBadge.background", accent),
                badge_fg: get("activityBarBadge.foreground", Color32::WHITE),
                line_number_fg: get(
                    "editorLineNumber.foreground",
                    Color32::from_rgb(0x6E, 0x76, 0x81),
                ),
                line_number_active_fg: get(
                    "editorLineNumber.activeForeground",
                    Color32::from_rgb(0xCC, 0xCC, 0xCC),
                ),
                find_match_bg: get(
                    "editor.findMatchBackground",
                    Color32::from_rgb(0x9E, 0x6A, 0x03),
                ),
                gutter_added: get(
                    "editorGutter.addedBackground",
                    Color32::from_rgb(0x2E, 0xA0, 0x43),
                ),
                gutter_modified: get("editorGutter.modifiedBackground", accent),
                gutter_deleted: get(
                    "editorGutter.deletedBackground",
                    Color32::from_rgb(0xF8, 0x51, 0x49),
                ),
                settings_modified_indicator: get(
                    "settings.modifiedItemIndicator",
                    Color32::from_rgba_unmultiplied(0xBB, 0x80, 0x09, 0xAA),
                ),
                error_fg: get("errorForeground", Color32::from_rgb(0xF8, 0x51, 0x49)),
            }
        }
    }

    /// Configures `egui` with crisp flat VS Code Dark Modern styling (`Segoe UI` 13px metrics,
    /// flat `#1F1F1F` popups, floating thin scrollbars, `#0078D4` focus outlines).
    pub fn apply_to_egui(&self, ctx: &egui::Context) {
        let mut visuals = if self.is_light {
            Visuals::light()
        } else {
            Visuals::dark()
        };
        visuals.panel_fill = self.editor_bg;
        visuals.window_fill = self.widget_bg;
        visuals.window_stroke = Stroke::new(1.0_f32, self.input_border);
        visuals.window_corner_radius = CornerRadius::same(5);
        visuals.menu_corner_radius = CornerRadius::same(5);
        visuals.popup_shadow = egui::Shadow {
            offset: [0, 4],
            blur: 14,
            spread: 0,
            color: Color32::from_black_alpha(120),
        };
        visuals.extreme_bg_color = self.input_bg;
        visuals.faint_bg_color = self.sidebar_bg;
        visuals.override_text_color = Some(self.editor_fg);
        visuals.selection.bg_fill = self.accent.gamma_multiply(0.38);
        visuals.selection.stroke = Stroke::new(1.0_f32, self.accent);

        visuals.widgets.noninteractive.bg_fill = Color32::TRANSPARENT;
        visuals.widgets.noninteractive.weak_bg_fill = Color32::TRANSPARENT;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.border);
        visuals.widgets.noninteractive.corner_radius = CornerRadius::same(2);

        visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
        visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        visuals.widgets.inactive.bg_stroke = Stroke::NONE;
        visuals.widgets.inactive.corner_radius = CornerRadius::same(3);

        visuals.widgets.hovered.bg_fill = self.hover_bg;
        visuals.widgets.hovered.weak_bg_fill = self.hover_bg;
        visuals.widgets.hovered.bg_stroke = Stroke::NONE;
        visuals.widgets.hovered.corner_radius = CornerRadius::same(3);

        visuals.widgets.active.bg_fill = self.selection_bg;
        visuals.widgets.active.weak_bg_fill = self.selection_bg;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, self.accent);
        visuals.widgets.active.corner_radius = CornerRadius::same(3);

        visuals.widgets.open.bg_fill = self.hover_bg;
        visuals.widgets.open.weak_bg_fill = self.hover_bg;
        visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, self.accent);
        visuals.widgets.open.corner_radius = CornerRadius::same(3);

        ctx.set_visuals(visuals);

        let mut style = (*ctx.style()).clone();
        style
            .text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(13.0));
        style
            .text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(12.5));
        style
            .text_styles
            .insert(egui::TextStyle::Small, FontId::proportional(11.0));
        style
            .text_styles
            .insert(egui::TextStyle::Monospace, FontId::monospace(13.0));
        style.spacing.item_spacing = egui::vec2(5.0, 2.0);
        style.spacing.button_padding = egui::vec2(6.0, 2.5);
        style.spacing.menu_margin = egui::Margin::symmetric(5, 5);
        style.spacing.scroll = egui::style::ScrollStyle {
            floating: true,
            bar_width: 8.0,
            handle_min_length: 24.0,
            bar_inner_margin: 2.0,
            bar_outer_margin: 2.0,
            floating_width: 5.0,
            floating_allocated_width: 0.0,
            ..style.spacing.scroll
        };
        ctx.set_style(style);
    }
}

fn scale_rgb(c: Color32, factor: f32) -> Color32 {
    Color32::from_rgb(
        ((c.r() as f32) * factor).clamp(0.0, 255.0) as u8,
        ((c.g() as f32) * factor).clamp(0.0, 255.0) as u8,
        ((c.b() as f32) * factor).clamp(0.0, 255.0) as u8,
    )
}

/// Parses `#RGB`, `#RRGGBB`, or `#RRGGBBAA` hex color strings from VS Code themes.
pub fn parse_hex_color(raw: &str) -> Option<Color32> {
    let hex = raw.trim().trim_start_matches('#');
    match hex.len() {
        3 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            Some(Color32::from_rgb(r, g, b))
        }
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some(Color32::from_rgb(r, g, b))
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some(Color32::from_rgba_unmultiplied(r, g, b, a))
        }
        _ => None,
    }
}

/// Builds a syntax-highlighted [`LayoutJob`] using `oxide-editor`'s [`TextMateTokenizer`]
/// and [`ThemeScopeMatcher`] at configurable `font_size`.
pub fn build_highlighted_layout_job(
    text: &str,
    wrap_width: f32,
    font_size: f32,
    palette: &ResolvedUiPalette,
    tokenizer: Option<&TextMateTokenizer>,
    matcher: &ThemeScopeMatcher,
) -> LayoutJob {
    build_highlighted_layout_job_with_find(
        text,
        wrap_width,
        font_size,
        palette,
        tokenizer,
        matcher,
        &[],
        None,
    )
}

/// Builds a syntax-highlighted [`LayoutJob`] that also overlays VS Code `editor.findMatchBackground`
/// highlights onto every active Find & Replace match span.
#[allow(clippy::too_many_arguments)]
pub fn build_highlighted_layout_job_with_find(
    text: &str,
    wrap_width: f32,
    font_size: f32,
    palette: &ResolvedUiPalette,
    tokenizer: Option<&TextMateTokenizer>,
    matcher: &ThemeScopeMatcher,
    find_matches: &[crate::ui::find_widget::FindMatch],
    active_find_index: Option<usize>,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    let font_id = FontId::monospace(font_size);

    let append_with_find =
        |job: &mut LayoutJob, slice: &str, slice_doc_start: usize, base_fmt: TextFormat| {
            if find_matches.is_empty() || slice.is_empty() {
                job.append(slice, 0.0, base_fmt);
                return;
            }
            let slice_doc_end = slice_doc_start + slice.len();
            let mut cursor = slice_doc_start;
            let start_idx = find_matches.partition_point(|m| m.end <= slice_doc_start);
            for (offset, m) in find_matches[start_idx..].iter().enumerate() {
                if m.start >= slice_doc_end {
                    break;
                }
                let match_idx = start_idx + offset;
                let ov_start = m.start.max(cursor);
                let ov_end = m.end.min(slice_doc_end);
                if ov_start > cursor {
                    let rel_s = cursor - slice_doc_start;
                    let rel_e = ov_start - slice_doc_start;
                    if slice.is_char_boundary(rel_s) && slice.is_char_boundary(rel_e) {
                        job.append(&slice[rel_s..rel_e], 0.0, base_fmt.clone());
                    }
                }
                if ov_end > ov_start {
                    let rel_s = ov_start - slice_doc_start;
                    let rel_e = ov_end - slice_doc_start;
                    if slice.is_char_boundary(rel_s) && slice.is_char_boundary(rel_e) {
                        let mut hi_fmt = base_fmt.clone();
                        let is_current = active_find_index == Some(match_idx);
                        hi_fmt.background = if is_current {
                            palette.find_match_bg
                        } else {
                            palette.find_match_bg.gamma_multiply(0.55)
                        };
                        job.append(&slice[rel_s..rel_e], 0.0, hi_fmt);
                    }
                }
                cursor = ov_end;
            }
            if cursor < slice_doc_end {
                let rel_s = cursor - slice_doc_start;
                if slice.is_char_boundary(rel_s) {
                    job.append(&slice[rel_s..], 0.0, base_fmt);
                }
            }
        };

    let Some(tok) = tokenizer else {
        append_with_find(
            &mut job,
            text,
            0,
            TextFormat {
                font_id,
                color: palette.editor_fg,
                ..Default::default()
            },
        );
        return job;
    };

    let mut state = RuleStack::default();
    let lines: Vec<&str> = text.split('\n').collect();
    let mut doc_offset = 0usize;
    for (idx, raw_line) in lines.iter().enumerate() {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let (tokens, next_state) = tok.tokenize_line(idx as u32, line, &state);
        state = next_state;

        if tokens.spans.is_empty() {
            append_with_find(
                &mut job,
                line,
                doc_offset,
                TextFormat {
                    font_id: font_id.clone(),
                    color: palette.editor_fg,
                    ..Default::default()
                },
            );
        } else {
            let mut cursor_u16 = 0u32;
            for span in &tokens.spans {
                let start_b = utf16_col_to_byte(line, span.start_col_utf16);
                let end_b = utf16_col_to_byte(line, span.end_col_utf16);
                if span.start_col_utf16 > cursor_u16 {
                    let gap_s = utf16_col_to_byte(line, cursor_u16);
                    append_with_find(
                        &mut job,
                        &line[gap_s..start_b],
                        doc_offset + gap_s,
                        TextFormat {
                            font_id: font_id.clone(),
                            color: palette.editor_fg,
                            ..Default::default()
                        },
                    );
                }
                let style = matcher.match_scopes(&span.scopes);
                let color = style
                    .foreground
                    .as_deref()
                    .and_then(parse_hex_color)
                    .unwrap_or_else(|| default_scope_color(&span.scopes, palette));

                append_with_find(
                    &mut job,
                    &line[start_b..end_b],
                    doc_offset + start_b,
                    TextFormat {
                        font_id: font_id.clone(),
                        color,
                        italics: style.font_style.italic,
                        underline: if style.font_style.underline {
                            Stroke::new(1.0_f32, color)
                        } else {
                            Stroke::NONE
                        },
                        ..Default::default()
                    },
                );
                cursor_u16 = span.end_col_utf16;
            }
            let tail_b = utf16_col_to_byte(line, cursor_u16);
            if tail_b < line.len() {
                append_with_find(
                    &mut job,
                    &line[tail_b..],
                    doc_offset + tail_b,
                    TextFormat {
                        font_id: font_id.clone(),
                        color: palette.editor_fg,
                        ..Default::default()
                    },
                );
            }
        }

        doc_offset += raw_line.len();
        if idx + 1 < lines.len() {
            job.append(
                "\n",
                0.0,
                TextFormat {
                    font_id: font_id.clone(),
                    color: palette.editor_fg,
                    ..Default::default()
                },
            );
            doc_offset += 1;
        }
    }

    job
}

fn default_scope_color(scopes: &[String], palette: &ResolvedUiPalette) -> Color32 {
    for scope in scopes.iter().rev() {
        if scope.starts_with("comment") {
            return Color32::from_rgb(0x6A, 0x99, 0x55);
        }
        if scope.starts_with("string") {
            return Color32::from_rgb(0xCE, 0x91, 0x78);
        }
        if scope.starts_with("keyword") {
            return Color32::from_rgb(0xC5, 0x86, 0xC0);
        }
        if scope.starts_with("storage") {
            return Color32::from_rgb(0x56, 0x9C, 0xD6);
        }
        if scope.starts_with("constant.numeric") {
            return Color32::from_rgb(0xB5, 0xCE, 0xA8);
        }
        if scope.starts_with("entity.name.function") {
            return Color32::from_rgb(0xDC, 0xDC, 0xAA);
        }
    }
    palette.editor_fg
}

fn utf16_col_to_byte(line: &str, col_u16: u32) -> usize {
    let mut seen = 0u32;
    for (byte_idx, ch) in line.char_indices() {
        if seen >= col_u16 {
            return byte_idx;
        }
        seen += ch.len_utf16() as u32;
    }
    line.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn dark_modern_exact_chrome_and_third_party_harmony() {
        let reg = crate::ThemeRegistry::default();
        let dark_modern = reg.active().expect("dark modern");
        let p = ResolvedUiPalette::from_theme(dark_modern);
        assert_eq!(p.title_bar_bg, Color32::from_rgb(0x18, 0x18, 0x18));
        assert_eq!(p.sidebar_bg, Color32::from_rgb(0x18, 0x18, 0x18));
        assert_eq!(p.status_bar_bg, Color32::from_rgb(0x18, 0x18, 0x18));
        assert_eq!(p.editor_bg, Color32::from_rgb(0x1F, 0x1F, 0x1F));
        assert_eq!(p.border, Color32::from_rgb(0x2B, 0x2B, 0x2B));
        assert_eq!(p.remote_bg, Color32::from_rgb(0x00, 0x78, 0xD4));
        assert_eq!(p.gutter_added, Color32::from_rgb(0x2E, 0xA0, 0x43));
        assert_eq!(p.find_match_bg, Color32::from_rgb(0x9E, 0x6A, 0x03));

        // Third-party theme that only sets editor.background derives harmonious darker chrome
        let custom = ColorTheme {
            id: "test.dracula-minimal".into(),
            label: "Dracula Minimal".into(),
            ui_theme: "vs-dark".into(),
            colors: HashMap::from([("editor.background".into(), "#282A36".into())]),
            token_colors: Vec::new(),
        };
        let cp = ResolvedUiPalette::from_theme(&custom);
        assert_eq!(cp.editor_bg, Color32::from_rgb(0x28, 0x2A, 0x36));
        assert_ne!(cp.sidebar_bg, Color32::from_rgb(0x18, 0x18, 0x18));
        assert_eq!(cp.title_bar_bg, cp.sidebar_bg);
        assert_eq!(cp.status_bar_bg, cp.sidebar_bg);
    }
}
