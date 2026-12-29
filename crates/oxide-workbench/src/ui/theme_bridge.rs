//! Bridges OxideCode [`ColorTheme`] + [`ThemeScopeMatcher`] + [`TextMateTokenizer`] into
//! authentic VS Code Modern Dark/Light `egui` visuals and syntax-highlighted `LayoutJob`s (T080 / ADR-0018).

use crate::ColorTheme;
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, CornerRadius, FontId, Stroke, Visuals};
use oxide_editor::{RuleStack, TextMateTokenizer, ThemeScopeMatcher};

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
    pub panel_bg: Color32,
    pub tab_active_bg: Color32,
    pub tab_inactive_bg: Color32,
    pub tab_border: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub button_bg: Color32,
    pub button_hover_bg: Color32,
    pub input_bg: Color32,
    pub hover_bg: Color32,
    pub selection_bg: Color32,
    pub muted_fg: Color32,
    pub badge_bg: Color32,
    pub badge_fg: Color32,
}

impl ResolvedUiPalette {
    /// Extracts VS Code theme color keys with exact VS Code Modern Dark / Modern Light defaults.
    pub fn from_theme(theme: &ColorTheme) -> Self {
        let is_light = theme.ui_theme == "vs";
        let get = |key: &str, fallback: Color32| {
            theme
                .colors
                .get(key)
                .and_then(|hex| parse_hex_color(hex))
                .unwrap_or(fallback)
        };

        if is_light {
            let editor_bg = get("editor.background", Color32::from_rgb(0xFF, 0xFF, 0xFF));
            let sidebar_bg = get("sideBar.background", Color32::from_rgb(0xF8, 0xF8, 0xF8));
            let accent = get("focusBorder", Color32::from_rgb(0x00, 0x5F, 0xB8));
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
                status_bar_bg: get("statusBar.background", Color32::from_rgb(0x00, 0x7A, 0xCC)),
                status_bar_fg: get("statusBar.foreground", Color32::WHITE),
                panel_bg: get("panel.background", sidebar_bg),
                tab_active_bg: get("tab.activeBackground", editor_bg),
                tab_inactive_bg: get("tab.inactiveBackground", sidebar_bg),
                tab_border: get("tab.border", Color32::from_rgb(0xE5, 0xE5, 0xE5)),
                border: get("sideBar.border", Color32::from_rgb(0xE5, 0xE5, 0xE5)),
                accent,
                button_bg: get("button.background", Color32::from_rgb(0x00, 0x5F, 0xB8)),
                button_hover_bg: get(
                    "button.hoverBackground",
                    Color32::from_rgb(0x02, 0x58, 0xA8),
                ),
                input_bg: get("input.background", Color32::WHITE),
                hover_bg: get("list.hoverBackground", Color32::from_rgb(0xE8, 0xE8, 0xE8)),
                selection_bg: get(
                    "list.activeSelectionBackground",
                    Color32::from_rgb(0xE4, 0xF0, 0xFA),
                ),
                muted_fg: Color32::from_rgb(0x71, 0x71, 0x71),
                badge_bg: get("activityBarBadge.background", accent),
                badge_fg: get("activityBarBadge.foreground", Color32::WHITE),
            }
        } else {
            // Exact VS Code Modern Dark (#181818 chrome, #1F1F1F editor, #2B2B2B 1px hairlines, #0078D4 accent)
            let editor_bg = get("editor.background", Color32::from_rgb(0x1F, 0x1F, 0x1F));
            let sidebar_bg = get("sideBar.background", Color32::from_rgb(0x18, 0x18, 0x18));
            let accent = get("focusBorder", Color32::from_rgb(0x00, 0x78, 0xD4));
            let border = get("sideBar.border", Color32::from_rgb(0x2B, 0x2B, 0x2B));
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
                status_bar_bg: get("statusBar.background", Color32::from_rgb(0x00, 0x7A, 0xCC)),
                status_bar_fg: get("statusBar.foreground", Color32::WHITE),
                panel_bg: get("panel.background", sidebar_bg),
                tab_active_bg: get("tab.activeBackground", editor_bg),
                tab_inactive_bg: get("tab.inactiveBackground", sidebar_bg),
                tab_border: get("tab.border", border),
                border,
                accent,
                button_bg: get("button.background", Color32::from_rgb(0x00, 0x78, 0xD4)),
                button_hover_bg: get(
                    "button.hoverBackground",
                    Color32::from_rgb(0x02, 0x6E, 0xC1),
                ),
                input_bg: get("input.background", Color32::from_rgb(0x31, 0x31, 0x31)),
                hover_bg: get("list.hoverBackground", Color32::from_rgb(0x2A, 0x2D, 0x2E)),
                selection_bg: get(
                    "list.activeSelectionBackground",
                    Color32::from_rgb(0x04, 0x39, 0x5E),
                ),
                muted_fg: Color32::from_rgb(0x8B, 0x94, 0x9E),
                badge_bg: get("activityBarBadge.background", accent),
                badge_fg: get("activityBarBadge.foreground", Color32::WHITE),
            }
        }
    }

    /// Configures `egui` with crisp flat VS Code styling (eliminating default bulky widget borders).
    pub fn apply_to_egui(&self, ctx: &egui::Context) {
        let mut visuals = if self.is_light {
            Visuals::light()
        } else {
            Visuals::dark()
        };
        visuals.panel_fill = self.editor_bg;
        visuals.window_fill = self.sidebar_bg;
        visuals.window_stroke = Stroke::new(1.0_f32, self.border);
        visuals.window_corner_radius = CornerRadius::same(6);
        visuals.extreme_bg_color = self.input_bg;
        visuals.faint_bg_color = self.sidebar_bg;
        visuals.override_text_color = Some(self.editor_fg);
        visuals.selection.bg_fill = self.accent.gamma_multiply(0.35);
        visuals.selection.stroke = Stroke::new(1.0_f32, self.accent);

        visuals.widgets.noninteractive.bg_fill = Color32::TRANSPARENT;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.border);
        visuals.widgets.noninteractive.corner_radius = CornerRadius::same(2);

        visuals.widgets.inactive.bg_fill = self.input_bg;
        visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, self.border);
        visuals.widgets.inactive.corner_radius = CornerRadius::same(2);

        visuals.widgets.hovered.bg_fill = self.hover_bg;
        visuals.widgets.hovered.weak_bg_fill = self.hover_bg;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, self.accent.gamma_multiply(0.7));
        visuals.widgets.hovered.corner_radius = CornerRadius::same(2);

        visuals.widgets.active.bg_fill = self.selection_bg;
        visuals.widgets.active.weak_bg_fill = self.selection_bg;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, self.accent);
        visuals.widgets.active.corner_radius = CornerRadius::same(2);

        ctx.set_visuals(visuals);

        let mut style = (*ctx.style()).clone();
        style.spacing.item_spacing = egui::vec2(6.0, 4.0);
        style.spacing.button_padding = egui::vec2(8.0, 3.0);
        style.spacing.scroll.bar_width = 8.0;
        ctx.set_style(style);
    }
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
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    let font_id = FontId::monospace(font_size);

    let Some(tok) = tokenizer else {
        job.append(
            text,
            0.0,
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
    for (idx, raw_line) in lines.iter().enumerate() {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let (tokens, next_state) = tok.tokenize_line(idx as u32, line, &state);
        state = next_state;

        if tokens.spans.is_empty() {
            job.append(
                line,
                0.0,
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
                    job.append(
                        &line[gap_s..start_b],
                        0.0,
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

                job.append(
                    &line[start_b..end_b],
                    0.0,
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
                job.append(
                    &line[tail_b..],
                    0.0,
                    TextFormat {
                        font_id: font_id.clone(),
                        color: palette.editor_fg,
                        ..Default::default()
                    },
                );
            }
        }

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
