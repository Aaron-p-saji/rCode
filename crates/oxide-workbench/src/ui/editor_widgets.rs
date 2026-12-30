//! Code Editor UX & Intelligence Widgets modeled on
//! `microsoft/vscode/src/vs/editor/contrib/{comment,linesOperations,folding,suggest,hover}`:
//! - Line operations (`Ctrl+/`, `Alt+Up/Down`, `Shift+Alt+Down`, `Ctrl+Shift+K`, indent/outdent)
//! - Git Gutter diff bars (`#2EA043` added, `#0078D4` modified, `#F85149` deleted)
//! - Code Folding range indicators backed by `oxide-editor::compute_folding_ranges`
//! - Inline Autocomplete / Suggest Popup (`Ctrl+Space`) with keyboard insertion

use crate::ui::quick_access::extract_document_symbols;
use crate::ui::theme_bridge::ResolvedUiPalette;
use egui::{
    pos2, vec2, Color32, CornerRadius, FontId, Key, Margin, Order, Pos2, RichText, ScrollArea,
    Sense, Stroke,
};
use oxide_base::Uri;
use oxide_editor::{compute_folding_ranges, compute_line_diff, TextModel};
use std::collections::{BTreeSet, HashMap};

/// Line-level Git change indicator painted along the right edge of the editor gutter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GutterDiffKind {
    Added,
    Modified,
    Deleted,
}

/// Computes a 1-based line -> [`GutterDiffKind`] map from `HEAD` vs current working text.
pub fn compute_gutter_diff_map(
    head_text: &str,
    current_text: &str,
) -> HashMap<u32, GutterDiffKind> {
    let mut map = HashMap::new();
    let hunks = compute_line_diff(head_text, current_text);
    for hunk in hunks {
        if hunk.new_count == 0 && hunk.old_count > 0 {
            let line = (hunk.new_start + 1).max(1);
            map.insert(line, GutterDiffKind::Deleted);
        } else {
            let kind = if hunk.old_count == 0 {
                GutterDiffKind::Added
            } else {
                GutterDiffKind::Modified
            };
            for offset in 0..hunk.new_count {
                map.insert(hunk.new_start + offset + 1, kind);
            }
        }
    }
    map
}

/// Computes a 1-based start-line -> end-line folding map using `oxide-editor::compute_folding_ranges`.
pub fn compute_folding_starts(text: &str, tab_size: u32) -> HashMap<u32, u32> {
    let mut starts = HashMap::new();
    let uri = Uri::parse("untitled:fold").unwrap_or_else(|_| Uri::file("fold"));
    let model = TextModel::new(uri, "plaintext", text);
    for range in compute_folding_ranges(&model, tab_size.max(1)) {
        starts.insert(range.start_line + 1, range.end_line + 1);
    }
    starts
}

/// Returns the canonical line-comment prefix for a VS Code language ID.
pub fn line_comment_prefix(lang_id: &str) -> &'static str {
    match lang_id {
        "python" | "toml" | "yaml" | "shellscript" | "bash" | "dockerfile" => "# ",
        "sql" | "lua" | "haskell" => "-- ",
        "html" | "xml" => "<!-- ",
        _ => "// ",
    }
}

/// Toggles a line comment on 1-based `line_1based`, preserving leading whitespace (`Ctrl+/`).
pub fn toggle_line_comment(text: &str, line_1based: u32, lang_id: &str) -> String {
    let prefix = line_comment_prefix(lang_id);
    let prefix_trim = prefix.trim_end();
    let mut lines: Vec<String> = split_preserve(text);
    let idx = line_1based.saturating_sub(1) as usize;
    if let Some(line) = lines.get_mut(idx) {
        let indent_len = line.len() - line.trim_start().len();
        let (indent, rest) = line.split_at(indent_len);
        if let Some(stripped) = rest.strip_prefix(prefix) {
            *line = format!("{indent}{stripped}");
        } else if let Some(stripped) = rest.strip_prefix(prefix_trim) {
            *line = format!("{indent}{stripped}");
        } else {
            *line = format!("{indent}{prefix}{rest}");
        }
    }
    join_preserve(&lines, text)
}

/// Moves 1-based `line_1based` one line upward (`Alt+Up`), returning `(updated_text, new_line)`.
pub fn move_line_up(text: &str, line_1based: u32) -> (String, u32) {
    let mut lines = split_preserve(text);
    let idx = line_1based.saturating_sub(1) as usize;
    if idx == 0 || idx >= lines.len() {
        return (text.to_string(), line_1based.max(1));
    }
    lines.swap(idx - 1, idx);
    (join_preserve(&lines, text), line_1based - 1)
}

/// Moves 1-based `line_1based` one line downward (`Alt+Down`), returning `(updated_text, new_line)`.
pub fn move_line_down(text: &str, line_1based: u32) -> (String, u32) {
    let mut lines = split_preserve(text);
    let idx = line_1based.saturating_sub(1) as usize;
    if idx + 1 >= lines.len() {
        return (text.to_string(), line_1based.max(1));
    }
    lines.swap(idx, idx + 1);
    (join_preserve(&lines, text), line_1based + 1)
}

/// Duplicates 1-based `line_1based` directly beneath it (`Shift+Alt+Down`).
pub fn duplicate_line_down(text: &str, line_1based: u32) -> (String, u32) {
    let mut lines = split_preserve(text);
    let idx = line_1based.saturating_sub(1) as usize;
    if let Some(copy) = lines.get(idx).cloned() {
        lines.insert(idx + 1, copy);
        return (join_preserve(&lines, text), line_1based + 1);
    }
    (text.to_string(), line_1based.max(1))
}

/// Deletes 1-based `line_1based` cleanly (`Ctrl+Shift+K`).
pub fn delete_line(text: &str, line_1based: u32) -> (String, u32) {
    let mut lines = split_preserve(text);
    if lines.is_empty() {
        return (String::new(), 1);
    }
    let idx = line_1based.saturating_sub(1) as usize;
    if idx < lines.len() {
        lines.remove(idx);
    }
    let new_line = (idx.min(lines.len().saturating_sub(1)) as u32) + 1;
    (join_preserve(&lines, text), new_line)
}

/// Duplicates 1-based `line_1based` directly above it (`Shift+Alt+Up`).
pub fn duplicate_line_up(text: &str, line_1based: u32) -> (String, u32) {
    let mut lines = split_preserve(text);
    let idx = line_1based.saturating_sub(1) as usize;
    if let Some(copy) = lines.get(idx).cloned() {
        lines.insert(idx, copy);
        return (join_preserve(&lines, text), line_1based.max(1));
    }
    (text.to_string(), line_1based.max(1))
}

/// Inserts a blank line directly beneath `line_1based` (`Ctrl+Enter`), preserving indentation.
pub fn insert_line_below(text: &str, line_1based: u32) -> (String, u32) {
    let mut lines = split_preserve(text);
    let idx = line_1based
        .saturating_sub(1)
        .min(lines.len().saturating_sub(1) as u32) as usize;
    let indent: String = lines
        .get(idx)
        .map(|l| l.chars().take_while(|c| *c == ' ' || *c == '\t').collect())
        .unwrap_or_default();
    let insert_at = (idx + 1).min(lines.len());
    lines.insert(insert_at, indent);
    (join_preserve(&lines, text), (insert_at + 1) as u32)
}

/// Inserts a blank line directly above `line_1based` (`Ctrl+Shift+Enter`), preserving indentation.
pub fn insert_line_above(text: &str, line_1based: u32) -> (String, u32) {
    let mut lines = split_preserve(text);
    let idx = line_1based
        .saturating_sub(1)
        .min(lines.len().saturating_sub(1) as u32) as usize;
    let indent: String = lines
        .get(idx)
        .map(|l| l.chars().take_while(|c| *c == ' ' || *c == '\t').collect())
        .unwrap_or_default();
    lines.insert(idx, indent);
    (join_preserve(&lines, text), (idx + 1) as u32)
}

/// Indents 1-based `line_1based` by `tab_size` spaces or a tab (`Ctrl+]`).
pub fn indent_line(text: &str, line_1based: u32, tab_size: u8, insert_spaces: bool) -> String {
    let mut lines = split_preserve(text);
    let idx = line_1based.saturating_sub(1) as usize;
    if let Some(line) = lines.get_mut(idx) {
        let pad = if insert_spaces {
            " ".repeat(tab_size.max(1) as usize)
        } else {
            "\t".to_string()
        };
        line.insert_str(0, &pad);
    }
    join_preserve(&lines, text)
}

/// Outdents 1-based `line_1based` by up to `tab_size` leading spaces or one tab (`Ctrl+[`).
pub fn outdent_line(text: &str, line_1based: u32, tab_size: u8) -> String {
    let mut lines = split_preserve(text);
    let idx = line_1based.saturating_sub(1) as usize;
    if let Some(line) = lines.get_mut(idx) {
        if line.starts_with('\t') {
            line.remove(0);
        } else {
            let remove_n = line
                .chars()
                .take(tab_size.max(1) as usize)
                .take_while(|c| *c == ' ')
                .count();
            if remove_n > 0 {
                line.drain(..remove_n);
            }
        }
    }
    join_preserve(&lines, text)
}

/// Adds a line comment prefix unconditionally on `line_1based` (`Ctrl+K Ctrl+C`).
pub fn add_line_comment(text: &str, line_1based: u32, lang_id: &str) -> String {
    let prefix = line_comment_prefix(lang_id);
    let mut lines = split_preserve(text);
    let idx = line_1based.saturating_sub(1) as usize;
    if let Some(line) = lines.get_mut(idx) {
        let indent_len = line.len() - line.trim_start().len();
        let (indent, rest) = line.split_at(indent_len);
        *line = format!("{indent}{prefix}{rest}");
    }
    join_preserve(&lines, text)
}

/// Removes a line comment prefix if present on `line_1based` (`Ctrl+K Ctrl+U`).
pub fn remove_line_comment(text: &str, line_1based: u32, lang_id: &str) -> String {
    let prefix = line_comment_prefix(lang_id);
    let prefix_trim = prefix.trim_end();
    let mut lines = split_preserve(text);
    let idx = line_1based.saturating_sub(1) as usize;
    if let Some(line) = lines.get_mut(idx) {
        let indent_len = line.len() - line.trim_start().len();
        let (indent, rest) = line.split_at(indent_len);
        if let Some(stripped) = rest.strip_prefix(prefix) {
            *line = format!("{indent}{stripped}");
        } else if let Some(stripped) = rest.strip_prefix(prefix_trim) {
            *line = format!("{indent}{stripped}");
        }
    }
    join_preserve(&lines, text)
}

/// Toggles a block comment `/* ... */` around `line_1based` (`Shift+Alt+A`).
pub fn toggle_block_comment(text: &str, line_1based: u32) -> String {
    let mut lines = split_preserve(text);
    let idx = line_1based.saturating_sub(1) as usize;
    if let Some(line) = lines.get_mut(idx) {
        let indent_len = line.len() - line.trim_start().len();
        let (indent, rest) = line.split_at(indent_len);
        let trimmed = rest.trim_end();
        if let Some(inner) = trimmed
            .strip_prefix("/*")
            .and_then(|s| s.strip_suffix("*/"))
        {
            *line = format!("{indent}{}", inner.trim());
        } else if !trimmed.is_empty() {
            *line = format!("{indent}/* {trimmed} */");
        }
    }
    join_preserve(&lines, text)
}

/// Trims trailing whitespace from every line (`Ctrl+K Ctrl+X`).
pub fn trim_trailing_whitespace_all(text: &str) -> String {
    let lines: Vec<String> = split_preserve(text)
        .into_iter()
        .map(|l| l.trim_end().to_string())
        .collect();
    join_preserve(&lines, text)
}

fn split_preserve(text: &str) -> Vec<String> {
    if text.is_empty() {
        return vec![String::new()];
    }
    text.split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
        .collect()
}

fn join_preserve(lines: &[String], original: &str) -> String {
    let eol = if original.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    lines.join(eol)
}

/// Single completion item displayed in the VS Code Suggest Popup (`Ctrl+Space`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuggestItem {
    pub label: String,
    pub kind_tag: &'static str,
    pub detail: String,
}

/// Extracts the active identifier prefix right before `(line_1based, col_1based)`.
pub fn identifier_prefix_at(text: &str, line_1based: u32, col_1based: u32) -> String {
    let Some(line) = text.lines().nth(line_1based.saturating_sub(1) as usize) else {
        return String::new();
    };
    let before: String = line
        .chars()
        .take(col_1based.saturating_sub(1) as usize)
        .collect();
    let rev: String = before
        .chars()
        .rev()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    rev.chars().rev().collect()
}

/// Generates ranked completion candidates combining document symbols, language keywords, and local identifiers.
pub fn build_suggest_items(text: &str, lang_id: &str, prefix: &str) -> Vec<SuggestItem> {
    let pref_lower = prefix.to_lowercase();
    let mut seen = BTreeSet::new();
    let mut items = Vec::new();

    // 1. Document symbols (functions, structs, traits, classes)
    for sym in extract_document_symbols(text) {
        if (pref_lower.is_empty() || sym.name.to_lowercase().starts_with(&pref_lower))
            && sym.name != prefix
            && seen.insert(sym.name.clone())
        {
            items.push(SuggestItem {
                label: sym.name,
                kind_tag: sym.kind_tag,
                detail: format!("{} (Ln {})", sym.detail, sym.line),
            });
        }
    }

    // 2. Language keywords
    let keywords: &[&str] = match lang_id {
        "rust" => &[
            "async", "await", "const", "derive", "enum", "fn", "impl", "let", "match", "mod",
            "mut", "pub", "return", "Self", "self", "struct", "trait", "type", "use", "where",
            "Option", "Result", "String", "Vec", "Arc", "HashMap",
        ],
        "typescript" | "javascript" => &[
            "async",
            "await",
            "class",
            "const",
            "export",
            "function",
            "import",
            "interface",
            "let",
            "return",
            "type",
            "Promise",
            "console",
        ],
        "python" => &[
            "async", "await", "class", "def", "elif", "except", "from", "import", "lambda",
            "return", "with", "yield",
        ],
        _ => &["true", "false", "null", "return", "function"],
    };
    for &kw in keywords {
        if (pref_lower.is_empty() || kw.to_lowercase().starts_with(&pref_lower))
            && kw != prefix
            && seen.insert(kw.to_string())
        {
            items.push(SuggestItem {
                label: kw.to_string(),
                kind_tag: "kw",
                detail: format!("{lang_id} keyword"),
            });
        }
    }

    // 3. Local document identifiers
    for word in text.split(|c: char| !c.is_alphanumeric() && c != '_') {
        if word.len() >= 3
            && word
                .chars()
                .next()
                .is_some_and(|c| c.is_alphabetic() || c == '_')
            && (pref_lower.is_empty() || word.to_lowercase().starts_with(&pref_lower))
            && word != prefix
            && seen.insert(word.to_string())
        {
            items.push(SuggestItem {
                label: word.to_string(),
                kind_tag: "id",
                detail: "identifier".into(),
            });
            if items.len() >= 24 {
                break;
            }
        }
    }

    items.truncate(24);
    items
}

/// Inserts a chosen completion item at `(line_1based, col_1based)`, replacing the typed `prefix`.
pub fn apply_completion_at(
    text: &str,
    line_1based: u32,
    col_1based: u32,
    prefix: &str,
    completion: &str,
) -> String {
    let mut lines = split_preserve(text);
    let idx = line_1based.saturating_sub(1) as usize;
    if let Some(line) = lines.get_mut(idx) {
        let chars: Vec<char> = line.chars().collect();
        let col_idx = col_1based.saturating_sub(1).min(chars.len() as u32) as usize;
        let pref_len = prefix.chars().count().min(col_idx);
        let before: String = chars[..col_idx - pref_len].iter().collect();
        let after: String = chars[col_idx..].iter().collect();
        *line = format!("{before}{completion}{after}");
    }
    join_preserve(&lines, text)
}

/// Interactive state for the inline VS Code Autocomplete / Suggest Popup (`Ctrl+Space`).
#[derive(Debug, Default)]
pub struct SuggestWidgetState {
    pub open: bool,
    pub prefix: String,
    pub items: Vec<SuggestItem>,
    pub selected: usize,
}

impl SuggestWidgetState {
    pub fn trigger(&mut self, text: &str, lang_id: &str, line: u32, col: u32) {
        self.prefix = identifier_prefix_at(text, line, col);
        self.items = build_suggest_items(text, lang_id, &self.prefix);
        self.selected = 0;
        self.open = !self.items.is_empty();
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// Renders the floating VS Code Suggest Popup and returns `Some(chosen_label)` on Enter/Tab/click.
    pub fn render_popup(
        &mut self,
        ctx: &egui::Context,
        anchor: Pos2,
        palette: &ResolvedUiPalette,
    ) -> Option<String> {
        if !self.open || self.items.is_empty() {
            return None;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.close();
            return None;
        }
        if ctx.input(|i| i.key_pressed(Key::ArrowDown)) {
            self.selected = (self.selected + 1) % self.items.len();
        }
        if ctx.input(|i| i.key_pressed(Key::ArrowUp)) {
            self.selected = if self.selected == 0 {
                self.items.len() - 1
            } else {
                self.selected - 1
            };
        }

        let mut accepted: Option<String> = None;
        if ctx.input(|i| i.key_pressed(Key::Tab) || i.key_pressed(Key::Enter)) {
            accepted = self.items.get(self.selected).map(|it| it.label.clone());
            self.close();
            return accepted;
        }

        egui::Area::new(egui::Id::new("oxide_suggest_widget"))
            .order(Order::Foreground)
            .fixed_pos(anchor)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(palette.widget_bg)
                    .stroke(Stroke::new(1.0_f32, palette.input_border))
                    .corner_radius(CornerRadius::same(4))
                    .shadow(egui::Shadow {
                        offset: [0, 4],
                        blur: 12,
                        spread: 0,
                        color: Color32::from_black_alpha(130),
                    })
                    .inner_margin(Margin::symmetric(4, 4))
                    .show(ui, |ui| {
                        ui.set_width(310.0);
                        ScrollArea::vertical()
                            .id_salt("oxide_suggest_scroll")
                            .max_height(200.0)
                            .show(ui, |ui| {
                                for (idx, item) in self.items.iter().enumerate() {
                                    let sel = idx == self.selected;
                                    let (rect, resp) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), 22.0),
                                        Sense::click(),
                                    );
                                    if sel {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(2),
                                            palette.selection_bg,
                                        );
                                    } else if resp.hovered() {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(2),
                                            palette.hover_bg,
                                        );
                                    }
                                    ui.painter().text(
                                        pos2(rect.min.x + 6.0, rect.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        item.kind_tag,
                                        FontId::monospace(9.5),
                                        palette.link_fg,
                                    );
                                    ui.painter().text(
                                        pos2(rect.min.x + 30.0, rect.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        &item.label,
                                        FontId::monospace(12.0),
                                        if sel {
                                            Color32::WHITE
                                        } else {
                                            palette.editor_fg
                                        },
                                    );
                                    ui.painter().text(
                                        pos2(rect.max.x - 6.0, rect.center().y),
                                        egui::Align2::RIGHT_CENTER,
                                        &item.detail,
                                        FontId::proportional(10.5),
                                        palette.muted_fg,
                                    );
                                    if resp.clicked() {
                                        accepted = Some(item.label.clone());
                                    }
                                }
                            });
                        ui.label(
                            RichText::new("Tab / Enter to accept  |  Esc to close")
                                .size(9.5)
                                .color(palette.muted_fg),
                        );
                    });
            });

        if accepted.is_some() {
            self.close();
        }
        accepted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_comment_move_duplicate_and_delete_work_accurately() {
        let src = "fn main() {\n    let x = 1;\n}\n";

        let commented = toggle_line_comment(src, 2, "rust");
        assert_eq!(commented, "fn main() {\n    // let x = 1;\n}\n");
        let uncommented = toggle_line_comment(&commented, 2, "rust");
        assert_eq!(uncommented, src);

        let (dup, new_ln) = duplicate_line_down(src, 2);
        assert_eq!(new_ln, 3);
        assert_eq!(dup, "fn main() {\n    let x = 1;\n    let x = 1;\n}\n");

        let (moved, up_ln) = move_line_up("a\nb\nc", 2);
        assert_eq!(up_ln, 1);
        assert_eq!(moved, "b\na\nc");

        let (moved_dn, dn_ln) = move_line_down(&moved, 1);
        assert_eq!(dn_ln, 2);
        assert_eq!(moved_dn, "a\nb\nc");

        let (deleted, d_ln) = delete_line("a\nb\nc", 2);
        assert_eq!(d_ln, 2);
        assert_eq!(deleted, "a\nc");
    }

    #[test]
    fn gutter_diff_and_autocomplete_identify_changes_and_symbols() {
        let head = "line1\nline2\nline3\n";
        let work = "line1\nline2_mod\nline3\nline4_add\n";
        let gmap = compute_gutter_diff_map(head, work);
        assert_eq!(gmap.get(&2), Some(&GutterDiffKind::Modified));
        assert_eq!(gmap.get(&4), Some(&GutterDiffKind::Added));

        let code = "fn render_editor() {}\nfn main() { ren }";
        let pref = identifier_prefix_at(code, 2, 16);
        assert_eq!(pref, "ren");
        let items = build_suggest_items(code, "rust", &pref);
        assert!(items.iter().any(|i| i.label == "render_editor"));

        let applied = apply_completion_at(code, 2, 16, &pref, "render_editor");
        assert!(applied.contains("fn main() { render_editor }"));
    }

    #[test]
    fn expanded_keybinding_editor_actions_indent_insert_comment_and_trim() {
        let src = "fn main() {\n    let x = 1;   \n}\n";

        let (dup_up, ln) = duplicate_line_up(src, 2);
        assert_eq!(ln, 2);
        assert_eq!(
            dup_up,
            "fn main() {\n    let x = 1;   \n    let x = 1;   \n}\n"
        );

        let (ins_below, ln) = insert_line_below("a\nb", 1);
        assert_eq!(ln, 2);
        assert_eq!(ins_below, "a\n\nb");

        let (ins_above, ln) = insert_line_above("a\nb", 2);
        assert_eq!(ln, 2);
        assert_eq!(ins_above, "a\n\nb");

        let indented = indent_line("let a = 1;\nlet b = 2;", 1, 4, true);
        assert_eq!(indented, "    let a = 1;\nlet b = 2;");
        let outdented = outdent_line(&indented, 1, 4);
        assert_eq!(outdented, "let a = 1;\nlet b = 2;");

        let added = add_line_comment("    let x = 1;", 1, "rust");
        assert_eq!(added, "    // let x = 1;");
        let removed = remove_line_comment(&added, 1, "rust");
        assert_eq!(removed, "    let x = 1;");

        let blocked = toggle_block_comment("    let x = 1;", 1);
        assert_eq!(blocked, "    /* let x = 1; */");
        let unblocked = toggle_block_comment(&blocked, 1);
        assert_eq!(unblocked, "    let x = 1;");

        let trimmed = trim_trailing_whitespace_all(src);
        assert_eq!(trimmed, "fn main() {\n    let x = 1;\n}\n");
    }
}
