//! Floating In-Editor Find & Replace Widget modeled on
//! `microsoft/vscode/src/vs/editor/contrib/find/browser/findWidget.ts`.

use crate::contrib::search::build_replace_string_with_case_preserved;
use crate::ui::icons::{icon_button, paint_codicon, Codicon};
use crate::ui::theme_bridge::ResolvedUiPalette;
use egui::{
    pos2, vec2, Align, Color32, CornerRadius, Key, Layout, Margin, Order, Pos2, RichText, Sense,
    Stroke,
};
use memchr::{memchr_iter, memmem};
use regex::RegexBuilder;

/// A single match range (byte offsets + 1-based line/column) in the active editor buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindMatch {
    pub start: usize,
    pub end: usize,
    pub line: u32,
    pub col: u32,
}

/// Outcome returned from rendering the Find & Replace overlay in a frame.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FindWidgetOutcome {
    /// True if the active document text was mutated by Replace / Replace All.
    pub text_modified: bool,
    /// Optional 1-based line number the editor should scroll/jump to.
    pub jump_to_line: Option<u32>,
}

/// Pure-Rust Find & Replace state machine + floating overlay renderer.
#[derive(Debug, Default)]
pub struct FindReplaceWidget {
    pub visible: bool,
    pub replace_expanded: bool,
    pub focus_find: bool,
    pub focus_replace: bool,
    pub query: String,
    pub replace_text: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub use_regex: bool,
    pub preserve_case: bool,
    pub regex_error: Option<String>,
    pub matches: Vec<FindMatch>,
    pub current_index: usize,
    last_signature: (String, bool, bool, bool, usize, u64),
}

impl FindReplaceWidget {
    pub fn open_find(&mut self) {
        self.visible = true;
        self.focus_find = true;
    }

    pub fn open_replace(&mut self) {
        self.visible = true;
        self.replace_expanded = true;
        self.focus_find = self.query.is_empty();
        self.focus_replace = !self.query.is_empty();
    }

    pub fn close(&mut self) {
        self.visible = false;
        self.focus_find = false;
        self.focus_replace = false;
    }

    fn build_regex(&self) -> Result<Option<regex::Regex>, String> {
        if self.query.is_empty() {
            return Ok(None);
        }
        let core = if self.use_regex {
            self.query.clone()
        } else {
            regex::escape(&self.query)
        };
        let pattern = if self.whole_word {
            format!(r"\b(?:{core})\b")
        } else {
            core
        };
        RegexBuilder::new(&pattern)
            .case_insensitive(!self.case_sensitive)
            .multi_line(true)
            .build()
            .map(Some)
            .map_err(|e| e.to_string())
    }

    /// Recomputes all matches if the query, flags, or text content hash changed (or when forced).
    pub fn sync_matches(&mut self, text: &str, force: bool) {
        let sig = (
            self.query.clone(),
            self.case_sensitive,
            self.whole_word,
            self.use_regex,
            text.len(),
            fast_content_fingerprint(text.as_bytes()),
        );
        if !force && self.last_signature == sig {
            return;
        }
        self.last_signature = sig;
        self.recompute(text);
    }

    /// Unconditionally recomputes every match range and 1-based line/col coordinate using
    /// SIMD `memchr`/`memmem` fast-paths for literal searches and DFA `regex` for patterns.
    pub fn recompute(&mut self, text: &str) {
        self.matches.clear();
        self.regex_error = None;
        if self.query.is_empty() {
            self.current_index = 0;
            return;
        }

        // SIMD-vectorized newline byte indexing for O(log L) line lookup
        let mut line_starts = vec![0usize];
        for pos in memchr_iter(b'\n', text.as_bytes()) {
            line_starts.push(pos + 1);
        }

        let push_match = |matches: &mut Vec<FindMatch>, start: usize, end: usize| {
            let line_idx = match line_starts.binary_search(&start) {
                Ok(idx) => idx,
                Err(idx) => idx.saturating_sub(1),
            };
            let line_start = line_starts.get(line_idx).copied().unwrap_or(0);
            let col = text[line_start..start].chars().count() as u32 + 1;
            matches.push(FindMatch {
                start,
                end,
                line: line_idx as u32 + 1,
                col,
            });
        };

        // Fast SIMD `memmem` literal path when case-sensitive and not regex (scans GB/s!)
        if !self.use_regex && self.case_sensitive {
            let needle = self.query.as_bytes();
            let bytes = text.as_bytes();
            for start in memmem::find_iter(bytes, needle) {
                let end = start + needle.len();
                if self.whole_word && !is_word_boundary_span(text, start, end) {
                    continue;
                }
                push_match(&mut self.matches, start, end);
                if self.matches.len() >= 19_999 {
                    break;
                }
            }
        } else {
            let re = match self.build_regex() {
                Ok(Some(r)) => r,
                Ok(None) => {
                    self.current_index = 0;
                    return;
                }
                Err(err) => {
                    self.regex_error = Some(err);
                    self.current_index = 0;
                    return;
                }
            };

            for m in re.find_iter(text) {
                if m.start() == m.end() {
                    continue;
                }
                push_match(&mut self.matches, m.start(), m.end());
                if self.matches.len() >= 19_999 {
                    break;
                }
            }
        }

        if self.matches.is_empty() || self.current_index >= self.matches.len() {
            self.current_index = 0;
        }
    }

    pub fn next_match(&mut self) -> Option<u32> {
        if self.matches.is_empty() {
            return None;
        }
        self.current_index = (self.current_index + 1) % self.matches.len();
        self.matches.get(self.current_index).map(|m| m.line)
    }

    pub fn prev_match(&mut self) -> Option<u32> {
        if self.matches.is_empty() {
            return None;
        }
        self.current_index = if self.current_index == 0 {
            self.matches.len() - 1
        } else {
            self.current_index - 1
        };
        self.matches.get(self.current_index).map(|m| m.line)
    }

    /// Replaces the currently selected match in `text`, recomputes matches, and returns true if mutated.
    pub fn replace_current(&mut self, text: &mut String) -> bool {
        let Some(m) = self.matches.get(self.current_index).cloned() else {
            return false;
        };
        if m.end > text.len() || !text.is_char_boundary(m.start) || !text.is_char_boundary(m.end) {
            return false;
        }
        let matched_slice = &text[m.start..m.end];
        let mut replacement = if self.use_regex {
            let norm = normalize_vscode_regex_replacement(&self.replace_text);
            match self.build_regex() {
                Ok(Some(re)) => re.replace(matched_slice, norm.as_str()).into_owned(),
                _ => self.replace_text.clone(),
            }
        } else {
            self.replace_text.clone()
        };
        if self.preserve_case {
            replacement = build_replace_string_with_case_preserved(matched_slice, &replacement);
        }
        text.replace_range(m.start..m.end, &replacement);
        self.recompute(text);
        self.last_signature.4 = text.len();
        self.last_signature.5 = fast_content_fingerprint(text.as_bytes());
        true
    }

    /// Replaces every match in `text` atomically and returns the number of replacements performed.
    pub fn replace_all(&mut self, text: &mut String) -> usize {
        if self.matches.is_empty() {
            return 0;
        }
        let count = self.matches.len();
        let Ok(Some(re)) = self.build_regex() else {
            return 0;
        };
        let norm_regex = self
            .use_regex
            .then(|| normalize_vscode_regex_replacement(&self.replace_text));
        let replaced = if self.preserve_case {
            re.replace_all(text, |caps: &regex::Captures| {
                let matched = caps.get(0).map(|m| m.as_str()).unwrap_or("");
                let expanded = if let Some(nr) = &norm_regex {
                    let mut buf = String::new();
                    caps.expand(nr, &mut buf);
                    buf
                } else {
                    self.replace_text.clone()
                };
                build_replace_string_with_case_preserved(matched, &expanded)
            })
            .into_owned()
        } else if let Some(nr) = &norm_regex {
            re.replace_all(text, nr.as_str()).into_owned()
        } else {
            re.replace_all(text, regex::NoExpand(self.replace_text.as_str()))
                .into_owned()
        };
        *text = replaced;
        self.recompute(text);
        self.last_signature.4 = text.len();
        self.last_signature.5 = fast_content_fingerprint(text.as_bytes());
        count
    }

    /// Active match byte ranges formatted for the editor syntax layouter.
    pub fn active_highlight_ranges(&self) -> (&[FindMatch], Option<usize>) {
        if !self.visible || self.matches.is_empty() {
            (&[], None)
        } else {
            (&self.matches, Some(self.current_index))
        }
    }

    /// Renders the VS Code floating Find & Replace widget anchored to `top_right` inside the editor.
    pub fn render_overlay(
        &mut self,
        ctx: &egui::Context,
        top_right: Pos2,
        palette: &ResolvedUiPalette,
        text: &mut String,
    ) -> FindWidgetOutcome {
        let mut outcome = FindWidgetOutcome::default();
        if !self.visible {
            return outcome;
        }

        self.sync_matches(text, false);

        let widget_w = 436.0_f32;
        let anchor = pos2((top_right.x - widget_w - 14.0).max(60.0), top_right.y + 4.0);

        egui::Area::new(egui::Id::new("oxide_editor_find_widget"))
            .order(Order::Foreground)
            .fixed_pos(anchor)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(palette.widget_bg)
                    .stroke(Stroke::new(1.0_f32, palette.input_border))
                    .corner_radius(CornerRadius::same(4))
                    .shadow(egui::Shadow {
                        offset: [0, 3],
                        blur: 10,
                        spread: 0,
                        color: Color32::from_black_alpha(110),
                    })
                    .inner_margin(Margin::symmetric(6, 5))
                    .show(ui, |ui| {
                        ui.set_width(widget_w - 12.0);
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);

                            // Left expand/collapse chevron toggling the Replace row
                            let chev = if self.replace_expanded {
                                Codicon::ChevronDown
                            } else {
                                Codicon::ChevronRight
                            };
                            if icon_button(
                                ui,
                                chev,
                                18.0,
                                11.0,
                                "Toggle Replace (Ctrl+H)",
                                palette.muted_fg,
                                palette.hover_bg,
                            )
                            .clicked()
                            {
                                self.replace_expanded = !self.replace_expanded;
                            }

                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);

                                // --- ROW 1: Find Input + Option Toggles + Match Counter + Actions ---
                                ui.horizontal(|ui| {
                                    let border_col = if self.regex_error.is_some() {
                                        palette.error_fg
                                    } else {
                                        palette.input_border
                                    };
                                    let mut changed = false;
                                    let mut enter_pressed = false;
                                    let mut shift_enter = false;

                                    egui::Frame::new()
                                        .fill(palette.input_bg)
                                        .stroke(Stroke::new(1.0_f32, border_col))
                                        .corner_radius(CornerRadius::same(2))
                                        .inner_margin(Margin::symmetric(4, 2))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                                                let resp = ui.add(
                                                    egui::TextEdit::singleline(&mut self.query)
                                                        .frame(false)
                                                        .desired_width(142.0)
                                                        .hint_text("Find"),
                                                );
                                                if self.focus_find {
                                                    resp.request_focus();
                                                    self.focus_find = false;
                                                }
                                                if resp.changed() {
                                                    changed = true;
                                                }
                                                if resp.has_focus()
                                                    && ui.input(|i| i.key_pressed(Key::Enter))
                                                {
                                                    if ui.input(|i| i.modifiers.shift) {
                                                        shift_enter = true;
                                                    } else {
                                                        enter_pressed = true;
                                                    }
                                                }

                                                if option_toggle_icon(
                                                    ui,
                                                    Codicon::CaseSensitive,
                                                    "Match Case (Alt+C)",
                                                    self.case_sensitive,
                                                    palette,
                                                ) {
                                                    self.case_sensitive = !self.case_sensitive;
                                                    changed = true;
                                                }
                                                if option_toggle_icon(
                                                    ui,
                                                    Codicon::WholeWord,
                                                    "Match Whole Word (Alt+W)",
                                                    self.whole_word,
                                                    palette,
                                                ) {
                                                    self.whole_word = !self.whole_word;
                                                    changed = true;
                                                }
                                                if option_toggle_icon(
                                                    ui,
                                                    Codicon::Regex,
                                                    "Use Regular Expression (Alt+R)",
                                                    self.use_regex,
                                                    palette,
                                                ) {
                                                    self.use_regex = !self.use_regex;
                                                    changed = true;
                                                }
                                            });
                                        });

                                    if changed {
                                        self.recompute(text);
                                        self.last_signature.4 = text.len();
                                        self.last_signature.5 =
                                            fast_content_fingerprint(text.as_bytes());
                                        outcome.jump_to_line =
                                            self.matches.get(self.current_index).map(|m| m.line);
                                    }
                                    if enter_pressed {
                                        outcome.jump_to_line = self.next_match();
                                    } else if shift_enter {
                                        outcome.jump_to_line = self.prev_match();
                                    }

                                    // Match status label (`"1 of 12"` / `"No results"`)
                                    let (status_txt, status_col) = if self.query.is_empty() {
                                        ("No results".to_string(), palette.muted_fg)
                                    } else if self.matches.is_empty() {
                                        ("No results".to_string(), palette.error_fg)
                                    } else {
                                        (
                                            format!(
                                                "{} of {}",
                                                self.current_index + 1,
                                                self.matches.len()
                                            ),
                                            palette.muted_fg,
                                        )
                                    };
                                    ui.add_sized(
                                        vec2(64.0, 20.0),
                                        egui::Label::new(
                                            RichText::new(status_txt).size(11.0).color(status_col),
                                        ),
                                    );

                                    // Prev / Next / Close controls using official VS Code Codicons
                                    if icon_button(
                                        ui,
                                        Codicon::ArrowUp,
                                        20.0,
                                        14.0,
                                        "Previous Match (Shift+Enter / Shift+F3)",
                                        palette.editor_fg,
                                        palette.hover_bg,
                                    )
                                    .clicked()
                                    {
                                        outcome.jump_to_line = self.prev_match();
                                    }
                                    if icon_button(
                                        ui,
                                        Codicon::ArrowDown,
                                        20.0,
                                        14.0,
                                        "Next Match (Enter / F3)",
                                        palette.editor_fg,
                                        palette.hover_bg,
                                    )
                                    .clicked()
                                    {
                                        outcome.jump_to_line = self.next_match();
                                    }
                                    if icon_button(
                                        ui,
                                        Codicon::CloseX,
                                        20.0,
                                        14.0,
                                        "Close (Escape)",
                                        palette.muted_fg,
                                        palette.hover_bg,
                                    )
                                    .clicked()
                                    {
                                        self.close();
                                    }
                                });

                                // Regex syntax error banner (matching VS Code red validation box)
                                if let Some(err) = &self.regex_error {
                                    let short = err.lines().next().unwrap_or(err);
                                    ui.label(
                                        RichText::new(short).size(10.5).color(palette.error_fg),
                                    );
                                }

                                // --- ROW 2: Replace Input + Replace / Replace All buttons ---
                                if self.replace_expanded {
                                    ui.horizontal(|ui| {
                                        let mut enter_replace = false;
                                        egui::Frame::new()
                                            .fill(palette.input_bg)
                                            .stroke(Stroke::new(1.0_f32, palette.input_border))
                                            .corner_radius(CornerRadius::same(2))
                                            .inner_margin(Margin::symmetric(4, 2))
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                                                    let resp = ui.add(
                                                        egui::TextEdit::singleline(
                                                            &mut self.replace_text,
                                                        )
                                                        .frame(false)
                                                        .desired_width(182.0)
                                                        .hint_text("Replace"),
                                                    );
                                                    if self.focus_replace {
                                                        resp.request_focus();
                                                        self.focus_replace = false;
                                                    }
                                                    if resp.has_focus()
                                                        && ui.input(|i| i.key_pressed(Key::Enter))
                                                    {
                                                        enter_replace = true;
                                                    }
                                                    if option_toggle_icon(
                                                        ui,
                                                        Codicon::PreserveCase,
                                                        "Preserve Case (Alt+P)",
                                                        self.preserve_case,
                                                        palette,
                                                    ) {
                                                        self.preserve_case = !self.preserve_case;
                                                    }
                                                });
                                            });

                                        if (icon_button(
                                            ui,
                                            Codicon::Replace,
                                            22.0,
                                            15.0,
                                            "Replace (Enter)",
                                            palette.editor_fg,
                                            palette.hover_bg,
                                        )
                                        .clicked()
                                            || enter_replace)
                                            && self.replace_current(text)
                                        {
                                            outcome.text_modified = true;
                                            outcome.jump_to_line = self
                                                .matches
                                                .get(self.current_index)
                                                .map(|m| m.line);
                                        }
                                        if icon_button(
                                            ui,
                                            Codicon::ReplaceAll,
                                            22.0,
                                            15.0,
                                            "Replace All (Ctrl+Alt+Enter)",
                                            palette.editor_fg,
                                            palette.hover_bg,
                                        )
                                        .clicked()
                                            && self.replace_all(text) > 0
                                        {
                                            outcome.text_modified = true;
                                        }
                                    });
                                }
                            });
                        });
                    });
            });

        outcome
    }
}

fn option_toggle_icon(
    ui: &mut egui::Ui,
    icon: Codicon,
    tooltip: &str,
    active: bool,
    palette: &ResolvedUiPalette,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
    if active {
        ui.painter().rect(
            rect,
            CornerRadius::same(3),
            palette.input_option_active_bg,
            Stroke::new(1.0_f32, palette.input_option_active_border),
            egui::StrokeKind::Inside,
        );
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(3), palette.hover_bg);
    }
    paint_codicon(
        ui.painter(),
        egui::Rect::from_center_size(rect.center(), vec2(15.0, 15.0)),
        icon,
        if active {
            Color32::WHITE
        } else {
            palette.muted_fg
        },
    );
    resp.on_hover_text(tooltip).clicked()
}

/// Helper to check whether a byte offset falls inside any active find match (and if active).
pub fn find_match_highlight_at(
    byte_offset: usize,
    matches: &[FindMatch],
    active_index: Option<usize>,
) -> Option<bool> {
    if matches.is_empty() {
        return None;
    }
    let idx = matches.partition_point(|m| m.end <= byte_offset);
    if let Some(m) = matches.get(idx) {
        if byte_offset >= m.start && byte_offset < m.end {
            return Some(active_index == Some(idx));
        }
    }
    None
}

/// Converts VS Code / JS-style `$1_` numbered capture references into Rust `regex` `${1}_`
/// syntax so `$2_$1` expands group 2 followed by `_` and group 1 just like VS Code.
fn normalize_vscode_regex_replacement(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    let chars: Vec<char> = raw.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '$' {
            if i + 1 < chars.len() && chars[i + 1] == '$' {
                out.push_str("$$");
                i += 2;
                continue;
            }
            if i + 1 < chars.len() && chars[i + 1].is_ascii_digit() {
                let mut j = i + 1;
                while j < chars.len() && chars[j].is_ascii_digit() {
                    j += 1;
                }
                out.push_str("${");
                for &d in &chars[i + 1..j] {
                    out.push(d);
                }
                out.push('}');
                i = j;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn is_word_boundary_span(text: &str, start: usize, end: usize) -> bool {
    let left_ok = text[..start]
        .chars()
        .next_back()
        .map(|c| !is_word_char(c))
        .unwrap_or(true);
    let right_ok = text[end..]
        .chars()
        .next()
        .map(|c| !is_word_char(c))
        .unwrap_or(true);
    left_ok && right_ok
}

fn fast_content_fingerprint(bytes: &[u8]) -> u64 {
    const FNV_OFFSET: u64 = 0xcbf29ce484222325;
    const FNV_PRIME: u64 = 0x100000001b3;
    let mut h = FNV_OFFSET ^ (bytes.len() as u64);
    let step = (bytes.len() / 512).max(1);
    let mut i = 0;
    while i < bytes.len() {
        h ^= bytes[i] as u64;
        h = h.wrapping_mul(FNV_PRIME);
        i += step;
    }
    if let Some(&last) = bytes.last() {
        h ^= last as u64;
        h = h.wrapping_mul(FNV_PRIME);
    }
    h
}

/// Ensures layout direction import stays utilized cleanly.
#[allow(dead_code)]
fn _keep_layout_alignment() -> (Align, Layout) {
    (Align::Center, Layout::left_to_right(Align::Center))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_widget_handles_case_whole_word_regex_and_navigation() {
        let mut fw = FindReplaceWidget::default();
        let src = "fn foo() {}\nfn FooBar() {}\nlet x = foo + FOO;\n";

        // Case-insensitive literal
        fw.query = "foo".into();
        fw.recompute(src);
        assert_eq!(fw.matches.len(), 4);
        assert_eq!(fw.matches[0].line, 1);
        assert_eq!(fw.matches[1].line, 2);
        assert_eq!(fw.matches[2].line, 3);

        // Whole-word skips `FooBar`
        fw.whole_word = true;
        fw.recompute(src);
        assert_eq!(fw.matches.len(), 3);

        // Case-sensitive + whole-word matches only lowercase `foo`
        fw.case_sensitive = true;
        fw.recompute(src);
        assert_eq!(fw.matches.len(), 2);

        // Wrap-around next/prev navigation
        assert_eq!(fw.next_match(), Some(3));
        assert_eq!(fw.next_match(), Some(1));
        assert_eq!(fw.prev_match(), Some(3));

        // Invalid regex records error without panicking
        fw.whole_word = false;
        fw.use_regex = true;
        fw.query = "(unclosed".into();
        fw.recompute(src);
        assert!(fw.regex_error.is_some());
        assert!(fw.matches.is_empty());
    }

    #[test]
    fn find_widget_replace_current_and_replace_all_work_accurately() {
        let mut fw = FindReplaceWidget::default();
        let mut text = "alpha beta alpha gamma alpha".to_string();
        fw.query = "alpha".into();
        fw.replace_text = "omega".into();
        fw.recompute(&text);
        assert_eq!(fw.matches.len(), 3);

        assert!(fw.replace_current(&mut text));
        assert_eq!(text, "omega beta alpha gamma alpha");
        assert_eq!(fw.matches.len(), 2);

        assert_eq!(fw.replace_all(&mut text), 2);
        assert_eq!(text, "omega beta omega gamma omega");
        assert!(fw.matches.is_empty());
    }

    #[test]
    fn find_widget_regex_capture_group_replace_works() {
        let mut fw = FindReplaceWidget::default();
        let mut text = "fn a1() {}\nfn b2() {}".to_string();
        fw.use_regex = true;
        fw.query = r"fn ([a-z])(\d)".into();
        fw.replace_text = "fn $2_$1".into();
        fw.recompute(&text);
        assert_eq!(fw.matches.len(), 2);

        assert_eq!(fw.replace_all(&mut text), 2);
        assert_eq!(text, "fn 1_a() {}\nfn 2_b() {}");
    }

    #[test]
    fn find_match_lookup_finds_active_offset() {
        let m = vec![FindMatch {
            start: 3,
            end: 6,
            line: 1,
            col: 4,
        }];
        assert_eq!(find_match_highlight_at(4, &m, Some(0)), Some(true));
        assert_eq!(find_match_highlight_at(1, &m, Some(0)), None);
    }

    #[test]
    fn find_widget_preserve_case_and_same_length_sync_work() {
        let mut fw = FindReplaceWidget::default();
        let mut text = "FOO Foo foo foo-bar".to_string();
        fw.query = "foo".into();
        fw.replace_text = "baz".into();
        fw.preserve_case = true;
        fw.sync_matches(&text, false);
        assert_eq!(fw.matches.len(), 4);
        assert_eq!(fw.replace_all(&mut text), 4);
        assert_eq!(text, "BAZ Baz baz baz-bar");

        // Same-length text edit triggers refresh cleanly via content fingerprint
        fw.preserve_case = false;
        fw.query = "abc".into();
        let s1 = "xxx abc xxx";
        fw.sync_matches(s1, false);
        assert_eq!(fw.matches.len(), 1);
        let s2 = "abc xxx abc"; // exact same byte length (11)
        fw.sync_matches(s2, false);
        assert_eq!(fw.matches.len(), 2);
    }
}
