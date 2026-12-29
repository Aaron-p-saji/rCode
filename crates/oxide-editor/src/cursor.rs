//! Multi-cursor state, word-boundary motion, `Ctrl+D` occurrence selection, and
//! bracket/quote auto-closing & surrounding edits (`vs/editor/common/cursor/`, T021).

use crate::{
    LanguageConfiguration, Position, Range, Selection, TextEdit, TextModel,
    TextModelContentChangedEvent, USUAL_WORD_SEPARATORS,
};

/// Directional cursor movements mirroring VS Code core editor actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorMotion {
    Left,
    Right,
    Up,
    Down,
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    DocumentStart,
    DocumentEnd,
}

/// Manages one or more simultaneous cursors/selections with deduplication and sticky columns.
#[derive(Debug, Clone)]
pub struct MultiCursorState {
    selections: Vec<Selection>,
    sticky_columns: Vec<u32>,
}

impl Default for MultiCursorState {
    fn default() -> Self {
        Self::single(Position::new(0, 0))
    }
}

impl MultiCursorState {
    pub fn single(position: Position) -> Self {
        Self {
            selections: vec![Selection::caret(position)],
            sticky_columns: vec![position.character],
        }
    }

    pub fn from_selections(selections: Vec<Selection>) -> Self {
        let mut state = if selections.is_empty() {
            Self::default()
        } else {
            let sticky_columns = selections.iter().map(|s| s.active.character).collect();
            Self {
                selections,
                sticky_columns,
            }
        };
        state.normalize_and_merge();
        state
    }

    pub fn selections(&self) -> &[Selection] {
        &self.selections
    }

    pub fn primary(&self) -> Selection {
        self.selections
            .first()
            .copied()
            .unwrap_or_else(|| Selection::caret(Position::new(0, 0)))
    }

    /// Adds a selection and merges any overlapping or duplicate selections in document order.
    pub fn add_selection(&mut self, selection: Selection) {
        self.selections.push(selection);
        self.sticky_columns.push(selection.active.character);
        self.normalize_and_merge();
    }

    /// Adds a cursor on the line immediately above the topmost cursor (`Ctrl+Alt+Up`).
    pub fn add_cursor_above(&mut self, model: &TextModel) {
        let Some(top) = self.selections.first().copied() else {
            return;
        };
        if top.active.line == 0 {
            return;
        }
        let target_line = top.active.line - 1;
        let max_col = line_utf16_len(model, target_line);
        let col = top.active.character.min(max_col);
        self.add_selection(Selection::caret(Position::new(target_line, col)));
    }

    /// Adds a cursor on the line immediately below the bottommost cursor (`Ctrl+Alt+Down`).
    pub fn add_cursor_below(&mut self, model: &TextModel) {
        let Some(bottom) = self.selections.last().copied() else {
            return;
        };
        let target_line = bottom.active.line + 1;
        if target_line >= model.line_count() {
            return;
        }
        let max_col = line_utf16_len(model, target_line);
        let col = bottom.active.character.min(max_col);
        self.add_selection(Selection::caret(Position::new(target_line, col)));
    }

    /// Selects the next occurrence of the primary selection (or word under cursor), mirroring `Ctrl+D`.
    pub fn select_next_occurrence(&mut self, model: &TextModel) -> bool {
        let primary = self.primary();
        if primary.range().is_empty() {
            if let Some(word_range) = word_range_at(model, primary.active) {
                self.selections[0] = Selection::new(word_range.start, word_range.end);
                self.sticky_columns[0] = word_range.end.character;
                return true;
            }
            return false;
        }

        let needle = slice_range(model, primary.range());
        if needle.is_empty() {
            return false;
        }

        let full_text = model.text();
        let last_end_pos = self
            .selections
            .last()
            .map(|s| s.range().end)
            .unwrap_or(primary.range().end);
        let search_from_byte = pos_to_byte(model, last_end_pos);

        let found_byte = full_text[search_from_byte..]
            .find(&needle)
            .map(|rel| search_from_byte + rel)
            .or_else(|| full_text[..search_from_byte].find(&needle));

        let Some(start_byte) = found_byte else {
            return false;
        };
        let start_pos = byte_to_pos(model, start_byte);
        let end_pos = byte_to_pos(model, start_byte + needle.len());
        let candidate = Selection::new(start_pos, end_pos);

        if self
            .selections
            .iter()
            .any(|s| s.range() == candidate.range())
        {
            return false;
        }
        self.add_selection(candidate);
        true
    }

    /// Moves all cursors by `motion`. When `extend_selection` is `true`, anchors stay fixed.
    pub fn move_all(&mut self, model: &TextModel, motion: CursorMotion, extend_selection: bool) {
        let is_vertical = matches!(motion, CursorMotion::Up | CursorMotion::Down);
        for (sel, sticky) in self
            .selections
            .iter_mut()
            .zip(self.sticky_columns.iter_mut())
        {
            let next_active = compute_motion(model, sel.active, *sticky, motion);
            if extend_selection {
                sel.active = next_active;
            } else {
                sel.anchor = next_active;
                sel.active = next_active;
            }
            if !is_vertical {
                *sticky = next_active.character;
            }
        }
        self.normalize_and_merge();
    }

    /// Types `text` across every cursor atomically (supporting surrounding pairs, auto-closing pairs,
    /// and closing-delimiter skip-over), returning the single atomic [`TextModelContentChangedEvent`].
    pub fn type_text(
        &mut self,
        model: &mut TextModel,
        text: &str,
        lang_config: Option<&LanguageConfiguration>,
    ) -> Option<TextModelContentChangedEvent> {
        if text.is_empty() {
            return None;
        }

        // Check skip-over closing delimiter when all selections are empty carets.
        if let Some(cfg) = lang_config {
            if text.chars().count() == 1
                && cfg.is_auto_closing_closer(text)
                && self.selections.iter().all(|s| {
                    s.range().is_empty()
                        && next_char_after(model, s.active).as_deref() == Some(text)
                })
            {
                self.move_all(model, CursorMotion::Right, false);
                return None;
            }
        }

        let mut edits = Vec::with_capacity(self.selections.len());
        let mut cursor_insert_deltas: Vec<(usize, usize)> =
            Vec::with_capacity(self.selections.len());

        // Build edits top-to-bottom while remembering how to reposition each caret inside pairs.
        for sel in &self.selections {
            let range = sel.range();
            if !range.is_empty() {
                if let Some(close) = lang_config.and_then(|c| c.surrounding_close_for(text)) {
                    let selected_text = slice_range(model, range);
                    let wrapped = format!("{text}{selected_text}{close}");
                    let open_u16 = text.encode_utf16().count();
                    let inner_u16 = selected_text.encode_utf16().count();
                    edits.push(TextEdit {
                        range,
                        text: wrapped,
                    });
                    cursor_insert_deltas.push((open_u16, open_u16 + inner_u16));
                    continue;
                }
            } else if let Some(close) = lang_config.and_then(|c| c.auto_close_for(text)) {
                let pair = format!("{text}{close}");
                let open_u16 = text.encode_utf16().count();
                edits.push(TextEdit { range, text: pair });
                cursor_insert_deltas.push((open_u16, open_u16));
                continue;
            }

            let text_u16 = text.encode_utf16().count();
            edits.push(TextEdit {
                range,
                text: text.to_string(),
            });
            cursor_insert_deltas.push((text_u16, text_u16));
        }

        // Compute new selection positions cleanly by tracking cumulative UTF-16 offset shifts.
        let mut start_offsets_u16 = Vec::with_capacity(self.selections.len());
        let mut removed_lens_u16 = Vec::with_capacity(self.selections.len());
        let mut inserted_lens_u16 = Vec::with_capacity(self.selections.len());

        for (idx, edit) in edits.iter().enumerate() {
            let s_byte = pos_to_byte(model, edit.range.start);
            let e_byte = pos_to_byte(model, edit.range.end);
            let full = model.text();
            let s_u16 = full[..s_byte].encode_utf16().count();
            let old_u16 = full[s_byte..e_byte].encode_utf16().count();
            start_offsets_u16.push(s_u16);
            removed_lens_u16.push(old_u16);
            inserted_lens_u16.push(edits[idx].text.encode_utf16().count());
        }

        let event = model.apply_edits(edits);

        let updated_full = model.text();
        let mut cumulative_delta: isize = 0;
        let mut next_selections = Vec::with_capacity(self.selections.len());

        for i in 0..self.selections.len() {
            let base_u16 = (start_offsets_u16[i] as isize + cumulative_delta) as usize;
            let (anchor_rel, active_rel) = cursor_insert_deltas[i];
            let anchor = utf16_offset_to_pos(&updated_full, base_u16 + anchor_rel);
            let active = utf16_offset_to_pos(&updated_full, base_u16 + active_rel);
            next_selections.push(Selection::new(anchor, active));
            cumulative_delta += inserted_lens_u16[i] as isize - removed_lens_u16[i] as isize;
        }

        self.selections = next_selections;
        self.sticky_columns = self.selections.iter().map(|s| s.active.character).collect();
        self.normalize_and_merge();
        Some(event)
    }

    /// Performs multi-cursor backspace (deleting matching empty auto-closed pair `(|)` if present).
    pub fn backspace(
        &mut self,
        model: &mut TextModel,
        lang_config: Option<&LanguageConfiguration>,
    ) -> Option<TextModelContentChangedEvent> {
        let mut edits = Vec::new();
        let mut any_non_empty = false;
        for sel in &self.selections {
            let range = sel.range();
            if !range.is_empty() {
                any_non_empty = true;
                edits.push(TextEdit {
                    range,
                    text: String::new(),
                });
            } else {
                let left =
                    compute_motion(model, sel.active, sel.active.character, CursorMotion::Left);
                if left == sel.active {
                    edits.push(TextEdit {
                        range: Range::new(sel.active, sel.active),
                        text: String::new(),
                    });
                    continue;
                }
                any_non_empty = true;
                let mut end = sel.active;
                if let Some(cfg) = lang_config {
                    let prev_ch = slice_range(model, Range::new(left, sel.active));
                    if let Some(close) = cfg.auto_close_for(&prev_ch) {
                        if next_char_after(model, sel.active).as_deref() == Some(close) {
                            end = compute_motion(
                                model,
                                sel.active,
                                sel.active.character,
                                CursorMotion::Right,
                            );
                        }
                    }
                }
                edits.push(TextEdit {
                    range: Range::new(left, end),
                    text: String::new(),
                });
            }
        }

        if !any_non_empty {
            return None;
        }

        let full = model.text();
        let mut start_offsets_u16 = Vec::with_capacity(edits.len());
        let mut removed_lens_u16 = Vec::with_capacity(edits.len());
        for edit in &edits {
            let s_byte = pos_to_byte(model, edit.range.start);
            let e_byte = pos_to_byte(model, edit.range.end);
            start_offsets_u16.push(full[..s_byte].encode_utf16().count());
            removed_lens_u16.push(full[s_byte..e_byte].encode_utf16().count());
        }

        let event = model.apply_edits(edits);
        let updated_full = model.text();
        let mut cumulative_removed = 0usize;
        let mut next_selections = Vec::with_capacity(start_offsets_u16.len());

        for i in 0..start_offsets_u16.len() {
            let pos_u16 = start_offsets_u16[i].saturating_sub(cumulative_removed);
            let pos = utf16_offset_to_pos(&updated_full, pos_u16);
            next_selections.push(Selection::caret(pos));
            cumulative_removed += removed_lens_u16[i];
        }

        self.selections = next_selections;
        self.sticky_columns = self.selections.iter().map(|s| s.active.character).collect();
        self.normalize_and_merge();
        Some(event)
    }

    fn normalize_and_merge(&mut self) {
        if self.selections.len() <= 1 {
            return;
        }
        let mut pairs: Vec<(Selection, u32)> = self
            .selections
            .iter()
            .copied()
            .zip(self.sticky_columns.iter().copied())
            .collect();
        pairs.sort_by_key(|(a, _)| a.range().start);

        let mut merged_sel: Vec<Selection> = Vec::with_capacity(pairs.len());
        let mut merged_sticky: Vec<u32> = Vec::with_capacity(pairs.len());

        for (sel, sticky) in pairs {
            if let Some(last) = merged_sel.last_mut() {
                let last_r = last.range();
                let curr_r = sel.range();
                if curr_r.start < last_r.end
                    || (curr_r.start == last_r.end && (last_r.is_empty() || curr_r.is_empty()))
                {
                    let new_start = last_r.start.min(curr_r.start);
                    let new_end = last_r.end.max(curr_r.end);
                    *last = if sel.is_reversed() {
                        Selection::new(new_end, new_start)
                    } else {
                        Selection::new(new_start, new_end)
                    };
                    if let Some(st) = merged_sticky.last_mut() {
                        *st = last.active.character;
                    }
                    continue;
                }
            }
            merged_sel.push(sel);
            merged_sticky.push(sticky);
        }

        self.selections = merged_sel;
        self.sticky_columns = merged_sticky;
    }
}

/// Computes the word range under `pos` using Code-OSS `USUAL_WORD_SEPARATORS`.
pub fn word_range_at(model: &TextModel, pos: Position) -> Option<Range> {
    let line = model.line_content(pos.line)?;
    let chars: Vec<(u32, char)> = {
        let mut out = Vec::new();
        let mut col = 0u32;
        for ch in line.chars() {
            out.push((col, ch));
            col += ch.len_utf16() as u32;
        }
        out
    };
    if chars.is_empty() {
        return None;
    }

    let mut idx = chars
        .iter()
        .position(|(col, _)| *col >= pos.character)
        .unwrap_or(chars.len());
    if idx == chars.len() || !is_word_char(chars[idx].1) {
        if idx > 0 && is_word_char(chars[idx - 1].1) {
            idx -= 1;
        } else {
            return None;
        }
    }

    let mut start = idx;
    while start > 0 && is_word_char(chars[start - 1].1) {
        start -= 1;
    }
    let mut end = idx;
    while end + 1 < chars.len() && is_word_char(chars[end + 1].1) {
        end += 1;
    }

    let start_col = chars[start].0;
    let end_col = chars[end].0 + chars[end].1.len_utf16() as u32;
    Some(Range::new(
        Position::new(pos.line, start_col),
        Position::new(pos.line, end_col),
    ))
}

fn is_word_char(ch: char) -> bool {
    !ch.is_whitespace() && !USUAL_WORD_SEPARATORS.contains(ch)
}

fn line_utf16_len(model: &TextModel, line: u32) -> u32 {
    model
        .line_content(line)
        .map(|s| s.encode_utf16().count() as u32)
        .unwrap_or(0)
}

fn compute_motion(
    model: &TextModel,
    pos: Position,
    sticky_col: u32,
    motion: CursorMotion,
) -> Position {
    let last_line = model.line_count().saturating_sub(1);
    match motion {
        CursorMotion::Left => {
            if pos.character > 0 {
                let line = model.line_content(pos.line).unwrap_or_default();
                let mut prev_col = 0u32;
                let mut col = 0u32;
                for ch in line.chars() {
                    let next = col + ch.len_utf16() as u32;
                    if next >= pos.character {
                        prev_col = col;
                        break;
                    }
                    col = next;
                    prev_col = col;
                }
                Position::new(pos.line, prev_col)
            } else if pos.line > 0 {
                let prev_line = pos.line - 1;
                Position::new(prev_line, line_utf16_len(model, prev_line))
            } else {
                pos
            }
        }
        CursorMotion::Right => {
            let line = model.line_content(pos.line).unwrap_or_default();
            let max_col = line.encode_utf16().count() as u32;
            if pos.character < max_col {
                let mut col = 0u32;
                for ch in line.chars() {
                    let next = col + ch.len_utf16() as u32;
                    if col >= pos.character {
                        return Position::new(pos.line, next);
                    }
                    col = next;
                }
                Position::new(pos.line, max_col)
            } else if pos.line < last_line {
                Position::new(pos.line + 1, 0)
            } else {
                pos
            }
        }
        CursorMotion::Up => {
            if pos.line == 0 {
                Position::new(0, 0)
            } else {
                let nl = pos.line - 1;
                Position::new(nl, sticky_col.min(line_utf16_len(model, nl)))
            }
        }
        CursorMotion::Down => {
            if pos.line >= last_line {
                Position::new(last_line, line_utf16_len(model, last_line))
            } else {
                let nl = pos.line + 1;
                Position::new(nl, sticky_col.min(line_utf16_len(model, nl)))
            }
        }
        CursorMotion::WordLeft => {
            let line = model.line_content(pos.line).unwrap_or_default();
            if pos.character == 0 {
                return compute_motion(model, pos, sticky_col, CursorMotion::Left);
            }
            let chars: Vec<(u32, char)> = {
                let mut out = Vec::new();
                let mut col = 0u32;
                for ch in line.chars() {
                    out.push((col, ch));
                    col += ch.len_utf16() as u32;
                }
                out
            };
            let mut idx = chars
                .iter()
                .position(|(c, _)| *c >= pos.character)
                .unwrap_or(chars.len());
            while idx > 0 && chars[idx - 1].1.is_whitespace() {
                idx -= 1;
            }
            if idx == 0 {
                return Position::new(pos.line, 0);
            }
            let word = is_word_char(chars[idx - 1].1);
            while idx > 0
                && !chars[idx - 1].1.is_whitespace()
                && is_word_char(chars[idx - 1].1) == word
            {
                idx -= 1;
            }
            Position::new(pos.line, chars[idx].0)
        }
        CursorMotion::WordRight => {
            let line = model.line_content(pos.line).unwrap_or_default();
            let max_col = line.encode_utf16().count() as u32;
            if pos.character >= max_col {
                return compute_motion(model, pos, sticky_col, CursorMotion::Right);
            }
            let chars: Vec<(u32, char)> = {
                let mut out = Vec::new();
                let mut col = 0u32;
                for ch in line.chars() {
                    out.push((col, ch));
                    col += ch.len_utf16() as u32;
                }
                out
            };
            let mut idx = chars
                .iter()
                .position(|(c, _)| *c >= pos.character)
                .unwrap_or(chars.len());
            while idx < chars.len() && chars[idx].1.is_whitespace() {
                idx += 1;
            }
            if idx >= chars.len() {
                return Position::new(pos.line, max_col);
            }
            let word = is_word_char(chars[idx].1);
            while idx < chars.len()
                && !chars[idx].1.is_whitespace()
                && is_word_char(chars[idx].1) == word
            {
                idx += 1;
            }
            if idx < chars.len() {
                Position::new(pos.line, chars[idx].0)
            } else {
                Position::new(pos.line, max_col)
            }
        }
        CursorMotion::LineStart => Position::new(pos.line, 0),
        CursorMotion::LineEnd => Position::new(pos.line, line_utf16_len(model, pos.line)),
        CursorMotion::DocumentStart => Position::new(0, 0),
        CursorMotion::DocumentEnd => model.position_at_end(),
    }
}

fn next_char_after(model: &TextModel, pos: Position) -> Option<String> {
    let line = model.line_content(pos.line)?;
    let mut col = 0u32;
    for ch in line.chars() {
        if col == pos.character {
            return Some(ch.to_string());
        }
        col += ch.len_utf16() as u32;
    }
    None
}

fn slice_range(model: &TextModel, range: Range) -> String {
    let text = model.text();
    let s = pos_to_byte(model, range.start);
    let e = pos_to_byte(model, range.end);
    text[s..e].to_string()
}

fn pos_to_byte(model: &TextModel, pos: Position) -> usize {
    let full = model.text();
    let mut byte_idx = 0usize;
    for (cur_line, segment) in full.split_inclusive('\n').enumerate() {
        if cur_line as u32 == pos.line {
            let trimmed = segment.trim_end_matches(['\r', '\n']);
            let mut u16_seen = 0u32;
            let mut rel = 0usize;
            for ch in trimmed.chars() {
                if u16_seen >= pos.character {
                    break;
                }
                u16_seen += ch.len_utf16() as u32;
                rel += ch.len_utf8();
            }
            return byte_idx + rel;
        }
        byte_idx += segment.len();
    }
    full.len()
}

fn byte_to_pos(model: &TextModel, byte_offset: usize) -> Position {
    let full = model.text();
    let target = byte_offset.min(full.len());
    let prefix = &full[..target];
    let line = prefix.bytes().filter(|&b| b == b'\n').count() as u32;
    let line_start = prefix.rfind('\n').map(|i| i + 1).unwrap_or(0);
    let character = prefix[line_start..].encode_utf16().count() as u32;
    Position::new(line, character)
}

fn utf16_offset_to_pos(full: &str, target_u16: usize) -> Position {
    let mut u16_seen = 0usize;
    let mut line = 0u32;
    let mut col = 0u32;
    for ch in full.chars() {
        if u16_seen >= target_u16 {
            break;
        }
        let len = ch.len_utf16();
        u16_seen += len;
        if ch == '\n' {
            line += 1;
            col = 0;
        } else {
            col += len as u32;
        }
    }
    Position::new(line, col)
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxide_base::Uri;

    #[test]
    fn multi_cursor_ctrl_d_and_surrounding_pairs_work_atomically() {
        let mut model = TextModel::new(Uri::untitled("test.rs"), "rust", "foo + foo + bar");
        let cfg = LanguageConfiguration::code_default();
        let mut cursors = MultiCursorState::single(Position::new(0, 1));

        // First Ctrl+D selects `foo` under caret; second selects the next `foo`.
        assert!(cursors.select_next_occurrence(&model));
        assert!(cursors.select_next_occurrence(&model));
        assert_eq!(cursors.selections().len(), 2);

        // Surround both selections with parentheses in one atomic undoable edit.
        cursors.type_text(&mut model, "(", Some(&cfg));
        assert_eq!(model.text(), "(foo) + (foo) + bar");

        // Single undo restores both sites simultaneously.
        model.undo();
        assert_eq!(model.text(), "foo + foo + bar");
    }

    #[test]
    fn auto_close_and_skip_over_closing_bracket() {
        let mut model = TextModel::new(Uri::untitled("test.rs"), "rust", "call");
        let cfg = LanguageConfiguration::code_default();
        let mut cursors = MultiCursorState::single(Position::new(0, 4));

        cursors.type_text(&mut model, "(", Some(&cfg));
        assert_eq!(model.text(), "call()");
        assert_eq!(cursors.primary().active, Position::new(0, 5));

        // Typing `)` skips over existing closing paren instead of inserting `))`.
        let ev = cursors.type_text(&mut model, ")", Some(&cfg));
        assert!(ev.is_none());
        assert_eq!(model.text(), "call()");
        assert_eq!(cursors.primary().active, Position::new(0, 6));
    }
}
