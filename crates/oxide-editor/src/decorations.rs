//! Edit-tracking `DecorationStore` mirroring Monaco `ModelDecoration` & `deltaDecorations` (T022).

use crate::{ModelContentChange, Position, Range};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// Controls how a decoration range reacts when text is inserted strictly at its start or end boundary.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrackedRangeStickiness {
    #[default]
    AlwaysGrowsWhenTypingAtEdges = 0,
    NeverGrowsWhenTypingAtEdges = 1,
    GrowsOnlyWhenTypingBefore = 2,
    GrowsOnlyWhenTypingAfter = 3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiagnosticSeverity {
    Error,
    Warning,
    Information,
    Hint,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DecorationKind {
    DiagnosticSquiggle(DiagnosticSeverity),
    InlineHint(String),
    GhostText(String),
    GutterMarker(String),
    Highlight {
        class_name: String,
        is_whole_line: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecorationOptions {
    pub stickiness: TrackedRangeStickiness,
    pub kind: DecorationKind,
    #[serde(default)]
    pub hover_message: Option<String>,
}

/// Input specification for adding a decoration via [`DecorationStore::delta_decorations`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelDeltaDecoration {
    pub range: Range,
    pub options: DecorationOptions,
}

/// A live tracked decoration attached to a [`crate::TextModel`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelDecoration {
    pub id: u64,
    pub owner_id: u32,
    pub range: Range,
    pub options: DecorationOptions,
}

/// Indexed store supporting O(1) ID removal, fast viewport line-range queries,
/// and stickiness-aware range tracking across document edits.
#[derive(Debug, Default)]
pub struct DecorationStore {
    next_id: u64,
    by_id: HashMap<u64, ModelDecoration>,
    /// Maps `start_line -> Vec<decoration_id>` plus max end_line tracking for fast range sweeps.
    by_start_line: BTreeMap<u32, Vec<u64>>,
    max_span_lines: u32,
}

impl DecorationStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    pub fn get(&self, id: u64) -> Option<&ModelDecoration> {
        self.by_id.get(&id)
    }

    /// Atomically removes `old_ids` (matching `owner_id`) and adds `new_decorations`,
    /// mirroring Monaco's `ITextModel.deltaDecorations`.
    pub fn delta_decorations(
        &mut self,
        owner_id: u32,
        old_ids: &[u64],
        new_decorations: Vec<ModelDeltaDecoration>,
    ) -> Vec<u64> {
        for &id in old_ids {
            if let Some(existing) = self.by_id.get(&id) {
                if existing.owner_id != owner_id && owner_id != 0 {
                    continue;
                }
            }
            if let Some(removed) = self.by_id.remove(&id) {
                if let Some(bucket) = self.by_start_line.get_mut(&removed.range.start.line) {
                    bucket.retain(|&x| x != id);
                    if bucket.is_empty() {
                        self.by_start_line.remove(&removed.range.start.line);
                    }
                }
            }
        }

        let mut added_ids = Vec::with_capacity(new_decorations.len());
        for decl in new_decorations {
            self.next_id += 1;
            let id = self.next_id;
            let span = decl.range.end.line.saturating_sub(decl.range.start.line);
            if span > self.max_span_lines {
                self.max_span_lines = span;
            }
            self.by_start_line
                .entry(decl.range.start.line)
                .or_default()
                .push(id);
            self.by_id.insert(
                id,
                ModelDecoration {
                    id,
                    owner_id,
                    range: decl.range,
                    options: decl.options,
                },
            );
            added_ids.push(id);
        }
        added_ids
    }

    /// Returns all decorations intersecting `[start_line..=end_line]`.
    pub fn query_lines(&self, start_line: u32, end_line: u32) -> Vec<&ModelDecoration> {
        let search_from = start_line.saturating_sub(self.max_span_lines);
        let mut results = Vec::new();
        for (_, ids) in self.by_start_line.range(search_from..=end_line) {
            for id in ids {
                if let Some(dec) = self.by_id.get(id) {
                    if dec.range.end.line >= start_line && dec.range.start.line <= end_line {
                        results.push(dec);
                    }
                }
            }
        }
        results.sort_by_key(|d| (d.range.start, d.id));
        results
    }

    /// Updates all tracked decoration ranges in response to [`ModelContentChange`] deltas.
    pub fn apply_content_changes(&mut self, changes: &[ModelContentChange]) {
        if changes.is_empty() || self.by_id.is_empty() {
            return;
        }
        for change in changes {
            let new_end = compute_inserted_end(change.range.start, &change.text);
            for dec in self.by_id.values_mut() {
                dec.range = adjust_range(
                    dec.range,
                    change.range,
                    new_end,
                    dec.options.stickiness,
                );
            }
        }
        self.rebuild_line_index();
    }

    fn rebuild_line_index(&mut self) {
        self.by_start_line.clear();
        self.max_span_lines = 0;
        for (&id, dec) in &self.by_id {
            let span = dec.range.end.line.saturating_sub(dec.range.start.line);
            if span > self.max_span_lines {
                self.max_span_lines = span;
            }
            self.by_start_line
                .entry(dec.range.start.line)
                .or_default()
                .push(id);
        }
    }
}

fn compute_inserted_end(start: Position, inserted: &str) -> Position {
    let lf_count = inserted.bytes().filter(|&b| b == b'\n').count() as u32;
    if lf_count == 0 {
        Position::new(start.line, start.character + inserted.encode_utf16().count() as u32)
    } else {
        let tail = inserted.rsplit('\n').next().unwrap_or("");
        Position::new(start.line + lf_count, tail.encode_utf16().count() as u32)
    }
}

fn adjust_range(
    dec: Range,
    edit_range: Range,
    new_end: Position,
    stickiness: TrackedRangeStickiness,
) -> Range {
    let grow_before = matches!(
        stickiness,
        TrackedRangeStickiness::AlwaysGrowsWhenTypingAtEdges
            | TrackedRangeStickiness::GrowsOnlyWhenTypingBefore
    );
    let grow_after = matches!(
        stickiness,
        TrackedRangeStickiness::AlwaysGrowsWhenTypingAtEdges
            | TrackedRangeStickiness::GrowsOnlyWhenTypingAfter
    );

    let start = adjust_pos(dec.start, edit_range, new_end, !grow_before);
    let end = adjust_pos(dec.end, edit_range, new_end, grow_after);
    Range::new(start, end)
}

fn adjust_pos(pos: Position, edit: Range, new_end: Position, shift_on_equal_start: bool) -> Position {
    if pos < edit.start || (pos == edit.start && !shift_on_equal_start) {
        return pos;
    }
    if pos < edit.end || (pos == edit.end && edit.is_empty() && !shift_on_equal_start) {
        return new_end;
    }
    // `pos` lies strictly after (or at end of) `edit`.
    if pos.line == edit.end.line {
        let col_after = pos.character.saturating_sub(edit.end.character);
        Position::new(new_end.line, new_end.character + col_after)
    } else {
        let line_delta = new_end.line as i64 - edit.end.line as i64;
        Position::new((pos.line as i64 + line_delta).max(0) as u32, pos.character)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decorations_track_multiline_insertions_and_query_viewport() {
        let mut store = DecorationStore::new();
        let ids = store.delta_decorations(
            1,
            &[],
            vec![ModelDeltaDecoration {
                range: Range::new(Position::new(2, 4), Position::new(2, 10)),
                options: DecorationOptions {
                    stickiness: TrackedRangeStickiness::NeverGrowsWhenTypingAtEdges,
                    kind: DecorationKind::DiagnosticSquiggle(DiagnosticSeverity::Error),
                    hover_message: Some("undefined variable".into()),
                },
            }],
        );
        assert_eq!(store.query_lines(0, 5).len(), 1);

        // Insert 2 new lines before line 2 -> decoration should shift to line 4.
        store.apply_content_changes(&[ModelContentChange {
            range: Range::new(Position::new(0, 0), Position::new(0, 0)),
            range_offset_utf16: 0,
            range_length_utf16: 0,
            text: "// header\n// line 2\n".into(),
        }]);

        let moved = store.get(ids[0]).expect("still tracked");
        assert_eq!(moved.range, Range::new(Position::new(4, 4), Position::new(4, 10)));
        assert!(store.query_lines(0, 3).is_empty());
        assert_eq!(store.query_lines(4, 5).len(), 1);
    }
}
