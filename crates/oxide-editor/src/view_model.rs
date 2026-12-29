//! Soft-wrap & fold-aware `ViewModel` projecting model lines to visual viewport lines (T022).

use crate::{FoldingModel, Position, TextModel};
use serde::{Deserialize, Serialize};

/// Soft-wrap configuration for an editor viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WrapConfig {
    /// `None` disables word wrapping; `Some(cols)` wraps lines exceeding `cols` UTF-16 columns.
    pub word_wrap_column: Option<u32>,
    pub tab_size: u32,
}

impl Default for WrapConfig {
    fn default() -> Self {
        Self {
            word_wrap_column: None,
            tab_size: 4,
        }
    }
}

/// A single rendered visual line slice mapped back to its underlying `TextModel` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewLine {
    pub view_line_index: u32,
    pub model_line: u32,
    pub start_col_utf16: u32,
    pub end_col_utf16: u32,
    pub text: String,
}

/// Projects folded and soft-wrapped document coordinates for the GPU renderer.
#[derive(Debug, Clone)]
pub struct ViewModel {
    wrap: WrapConfig,
    lines: Vec<ViewLine>,
}

impl ViewModel {
    /// Builds a fresh visual line projection from `model`, `folding`, and `wrap`.
    pub fn build(model: &TextModel, folding: &FoldingModel, wrap: WrapConfig) -> Self {
        let mut lines = Vec::new();
        for model_line in 0..model.line_count() {
            if folding.is_line_hidden(model_line) {
                continue;
            }
            let content = model.line_content(model_line).unwrap_or_default();
            match wrap.word_wrap_column {
                None => {
                    let end_col = content.encode_utf16().count() as u32;
                    lines.push(ViewLine {
                        view_line_index: lines.len() as u32,
                        model_line,
                        start_col_utf16: 0,
                        end_col_utf16: end_col,
                        text: content,
                    });
                }
                Some(limit) => {
                    let max_cols = limit.max(1);
                    if content.is_empty() {
                        lines.push(ViewLine {
                            view_line_index: lines.len() as u32,
                            model_line,
                            start_col_utf16: 0,
                            end_col_utf16: 0,
                            text: String::new(),
                        });
                    } else {
                        for (start_col, end_col, seg) in wrap_line_segments(&content, max_cols) {
                            lines.push(ViewLine {
                                view_line_index: lines.len() as u32,
                                model_line,
                                start_col_utf16: start_col,
                                end_col_utf16: end_col,
                                text: seg,
                            });
                        }
                    }
                }
            }
        }
        Self { wrap, lines }
    }

    pub fn wrap_config(&self) -> WrapConfig {
        self.wrap
    }

    pub fn view_lines(&self) -> &[ViewLine] {
        &self.lines
    }

    /// Maps a `TextModel` UTF-16 [`Position`] into `(view_line_index, view_column)`.
    pub fn model_to_view_position(&self, pos: Position) -> Option<(u32, u32)> {
        let mut fallback = None;
        for vl in &self.lines {
            if vl.model_line == pos.line {
                if pos.character >= vl.start_col_utf16 && pos.character <= vl.end_col_utf16 {
                    return Some((vl.view_line_index, pos.character - vl.start_col_utf16));
                }
                fallback = Some((vl.view_line_index, vl.end_col_utf16 - vl.start_col_utf16));
            }
        }
        fallback
    }

    /// Maps `(view_line_index, view_column)` back into a `TextModel` UTF-16 [`Position`].
    pub fn view_to_model_position(&self, view_line: u32, view_col: u32) -> Option<Position> {
        let vl = self.lines.get(view_line as usize)?;
        let col = (vl.start_col_utf16 + view_col).min(vl.end_col_utf16);
        Some(Position::new(vl.model_line, col))
    }
}

fn wrap_line_segments(content: &str, max_cols: u32) -> Vec<(u32, u32, String)> {
    let mut segments = Vec::new();
    let chars: Vec<(usize, u32, char)> = {
        let mut v = Vec::new();
        let mut u16_col = 0u32;
        for (b_idx, ch) in content.char_indices() {
            v.push((b_idx, u16_col, ch));
            u16_col += ch.len_utf16() as u32;
        }
        v
    };
    let total_u16 = content.encode_utf16().count() as u32;

    let mut i = 0usize;
    while i < chars.len() {
        let seg_start_byte = chars[i].0;
        let seg_start_u16 = chars[i].1;
        let mut j = i;
        let mut last_space_after: Option<usize> = None;

        while j < chars.len() {
            let char_end_u16 = chars[j].1 + chars[j].2.len_utf16() as u32;
            if char_end_u16 - seg_start_u16 > max_cols && j > i {
                break;
            }
            if chars[j].2.is_whitespace() {
                last_space_after = Some(j + 1);
            }
            j += 1;
        }

        // Prefer breaking after whitespace when not at end of line.
        let split_idx = if j < chars.len() {
            last_space_after.filter(|&sp| sp > i).unwrap_or(j)
        } else {
            j
        };

        let seg_end_byte = if split_idx < chars.len() {
            chars[split_idx].0
        } else {
            content.len()
        };
        let seg_end_u16 = if split_idx < chars.len() {
            chars[split_idx].1
        } else {
            total_u16
        };

        segments.push((
            seg_start_u16,
            seg_end_u16,
            content[seg_start_byte..seg_end_byte].to_string(),
        ));
        i = split_idx;
    }

    segments
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxide_base::Uri;

    #[test]
    fn wraps_long_lines_and_roundtrips_coordinates() {
        let model = TextModel::new(
            Uri::untitled("wrap.txt"),
            "plaintext",
            "hello world from oxide",
        );
        let folding = FoldingModel::default();
        let vm = ViewModel::build(
            &model,
            &folding,
            WrapConfig {
                word_wrap_column: Some(12),
                tab_size: 4,
            },
        );
        assert!(vm.view_lines().len() >= 2);
        let mapped = vm
            .model_to_view_position(Position::new(0, 17))
            .expect("mapped");
        let back = vm.view_to_model_position(mapped.0, mapped.1).expect("back");
        assert_eq!(back, Position::new(0, 17));
    }
}
