//! Code folding computation (indentation + `#region`/`// region` markers) and fold state (T022).

use crate::TextModel;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FoldingRangeKind {
    Comment,
    Imports,
    Region,
    Indent,
}

/// Foldable line span `[start_line ..= end_line]` (0-based inclusive).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoldingRange {
    pub start_line: u32,
    pub end_line: u32,
    pub kind: FoldingRangeKind,
}

/// Computes region-marker and indentation-based folding ranges matching VS Code's default strategy.
pub fn compute_folding_ranges(model: &TextModel, tab_size: u32) -> Vec<FoldingRange> {
    let line_count = model.line_count();
    let mut ranges = Vec::new();
    let mut region_stack: Vec<u32> = Vec::new();
    let mut indent_stack: Vec<(u32, u32)> = Vec::new(); // (line, indent_cols)
    let mut last_non_empty_line: u32 = 0;

    for line_idx in 0..line_count {
        let Some(text) = model.line_content(line_idx) else {
            continue;
        };
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }

        // 1. Explicit region markers (`// #region`, `// region`, `#region`, `/* #region */`)
        let lower = trimmed.to_ascii_lowercase();
        if is_region_start(&lower) {
            region_stack.push(line_idx);
        } else if is_region_end(&lower) {
            if let Some(start) = region_stack.pop() {
                if line_idx > start {
                    ranges.push(FoldingRange {
                        start_line: start,
                        end_line: line_idx,
                        kind: FoldingRangeKind::Region,
                    });
                }
            }
        }

        // 2. Indentation-based blocks
        let indent = leading_indent_cols(&text, tab_size);
        while let Some(&(prev_line, prev_indent)) = indent_stack.last() {
            if indent <= prev_indent {
                indent_stack.pop();
                if last_non_empty_line > prev_line {
                    ranges.push(FoldingRange {
                        start_line: prev_line,
                        end_line: last_non_empty_line,
                        kind: FoldingRangeKind::Indent,
                    });
                }
            } else {
                break;
            }
        }
        indent_stack.push((line_idx, indent));
        last_non_empty_line = line_idx;
    }

    // Close remaining open indent levels at the final non-empty line.
    while let Some((prev_line, _)) = indent_stack.pop() {
        if last_non_empty_line > prev_line {
            ranges.push(FoldingRange {
                start_line: prev_line,
                end_line: last_non_empty_line,
                kind: FoldingRangeKind::Indent,
            });
        }
    }

    ranges.sort_by_key(|r| (r.start_line, std::cmp::Reverse(r.end_line)));
    ranges.dedup_by_key(|r| r.start_line);
    ranges
}

/// Tracks collapsed fold regions and answers viewport visibility queries.
#[derive(Debug, Default, Clone)]
pub struct FoldingModel {
    ranges: Vec<FoldingRange>,
    collapsed_starts: BTreeSet<u32>,
}

impl FoldingModel {
    pub fn from_ranges(ranges: Vec<FoldingRange>) -> Self {
        Self {
            ranges,
            collapsed_starts: BTreeSet::new(),
        }
    }

    pub fn ranges(&self) -> &[FoldingRange] {
        &self.ranges
    }

    pub fn is_collapsed(&self, start_line: u32) -> bool {
        self.collapsed_starts.contains(&start_line)
    }

    pub fn toggle_fold(&mut self, start_line: u32) -> bool {
        if !self.ranges.iter().any(|r| r.start_line == start_line) {
            return false;
        }
        if !self.collapsed_starts.remove(&start_line) {
            self.collapsed_starts.insert(start_line);
        }
        true
    }

    pub fn fold_all(&mut self) {
        for r in &self.ranges {
            self.collapsed_starts.insert(r.start_line);
        }
    }

    pub fn unfold_all(&mut self) {
        self.collapsed_starts.clear();
    }

    /// Returns `true` if `line` is hidden inside any collapsed fold region (note: the header `start_line` remains visible).
    pub fn is_line_hidden(&self, line: u32) -> bool {
        self.ranges.iter().any(|r| {
            self.collapsed_starts.contains(&r.start_line)
                && line > r.start_line
                && line <= r.end_line
        })
    }
}

fn leading_indent_cols(line: &str, tab_size: u32) -> u32 {
    let mut cols = 0u32;
    for ch in line.chars() {
        match ch {
            ' ' => cols += 1,
            '\t' => cols += tab_size.max(1),
            _ => break,
        }
    }
    cols
}

fn is_region_start(lower_trimmed: &str) -> bool {
    lower_trimmed.starts_with("#region")
        || lower_trimmed.starts_with("// #region")
        || lower_trimmed.starts_with("//#region")
        || lower_trimmed.starts_with("// region")
}

fn is_region_end(lower_trimmed: &str) -> bool {
    lower_trimmed.starts_with("#endregion")
        || lower_trimmed.starts_with("// #endregion")
        || lower_trimmed.starts_with("//#endregion")
        || lower_trimmed.starts_with("// endregion")
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxide_base::Uri;

    #[test]
    fn computes_indent_and_region_folds_and_hides_collapsed_lines() {
        let src = "fn main() {\n    let x = 1;\n    let y = 2;\n}\n// #region helpers\nfn a() {}\n// #endregion\n";
        let model = TextModel::new(Uri::untitled("fold.rs"), "rust", src);
        let ranges = compute_folding_ranges(&model, 4);
        assert!(ranges.iter().any(|r| r.start_line == 0 && r.end_line == 2));
        assert!(ranges
            .iter()
            .any(|r| r.start_line == 4 && r.end_line == 6 && r.kind == FoldingRangeKind::Region));

        let mut folding = FoldingModel::from_ranges(ranges);
        assert!(folding.toggle_fold(4));
        assert!(!folding.is_line_hidden(4));
        assert!(folding.is_line_hidden(5));
        assert!(folding.is_line_hidden(6));
    }
}
