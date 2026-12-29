//! Versioned `TextModel` with atomic edits, VS Code change deltas, and Undo/Redo stack.

use crate::{EndOfLine, PieceTreeTextBuffer, Position, Range};
use oxide_base::{Emitter, Event, Uri};
use serde::{Deserialize, Serialize};

/// Single text replacement edit in UTF-16 coordinates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextEdit {
    pub range: Range,
    pub text: String,
}

/// Content delta emitted per edit, matching VS Code `IModelContentChange`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelContentChange {
    pub range: Range,
    pub range_offset_utf16: usize,
    pub range_length_utf16: usize,
    pub text: String,
}

/// Event fired after every mutation of a [`TextModel`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextModelContentChangedEvent {
    pub uri: Uri,
    pub version_id: u64,
    pub changes: Vec<ModelContentChange>,
    pub is_undo: bool,
    pub is_redo: bool,
}

#[derive(Debug, Clone)]
struct EditTransaction {
    /// Inverse edits needed to undo this transaction.
    undo_edits: Vec<TextEdit>,
    /// Original forward edits needed to redo this transaction.
    redo_edits: Vec<TextEdit>,
}

/// Versioned document model mirroring `vs/editor/common/model/textModel.ts`.
pub struct TextModel {
    uri: Uri,
    language_id: String,
    buffer: PieceTreeTextBuffer,
    version_id: u64,
    is_dirty: bool,
    undo_stack: Vec<EditTransaction>,
    redo_stack: Vec<EditTransaction>,
    on_did_change: Emitter<TextModelContentChangedEvent>,
}

impl TextModel {
    pub fn new(uri: Uri, language_id: impl Into<String>, initial_text: &str) -> Self {
        Self {
            uri,
            language_id: language_id.into(),
            buffer: PieceTreeTextBuffer::from_str(initial_text),
            version_id: 1,
            is_dirty: false,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            on_did_change: Emitter::new(),
        }
    }

    pub fn uri(&self) -> &Uri {
        &self.uri
    }

    pub fn language_id(&self) -> &str {
        &self.language_id
    }

    pub fn set_language_id(&mut self, language_id: impl Into<String>) {
        self.language_id = language_id.into();
    }

    pub fn version_id(&self) -> u64 {
        self.version_id
    }

    pub fn is_dirty(&self) -> bool {
        self.is_dirty
    }

    pub fn mark_saved(&mut self) {
        self.is_dirty = false;
    }

    pub fn eol(&self) -> EndOfLine {
        self.buffer.eol()
    }

    pub fn line_count(&self) -> u32 {
        self.buffer.line_count()
    }

    pub fn line_content(&self, line: u32) -> Option<String> {
        self.buffer.line_content(line)
    }

    pub fn text(&self) -> String {
        self.buffer.text()
    }

    pub fn on_did_change_content(&self) -> Event<TextModelContentChangedEvent> {
        self.on_did_change.event()
    }

    /// Applies one or more edits atomically (sorted reverse-order so offsets remain stable)
    /// and pushes a reversible transaction onto the Undo stack.
    pub fn apply_edits(&mut self, mut edits: Vec<TextEdit>) -> TextModelContentChangedEvent {
        // Apply bottom-to-top so earlier ranges are never invalidated by later ones.
        edits.sort_by_key(|a| std::cmp::Reverse(a.range.start));

        let (changes, inverse_edits) = self.apply_edits_internal(&edits);
        self.undo_stack.push(EditTransaction {
            undo_edits: inverse_edits,
            redo_edits: edits,
        });
        self.redo_stack.clear();

        self.version_id += 1;
        self.is_dirty = true;

        let event = TextModelContentChangedEvent {
            uri: self.uri.clone(),
            version_id: self.version_id,
            changes,
            is_undo: false,
            is_redo: false,
        };
        self.on_did_change.fire(&event);
        event
    }

    /// Undoes the most recent edit transaction, if any.
    pub fn undo(&mut self) -> Option<TextModelContentChangedEvent> {
        let tx = self.undo_stack.pop()?;
        let (changes, _) = self.apply_edits_internal(&tx.undo_edits);
        self.redo_stack.push(tx);
        self.version_id += 1;
        self.is_dirty = true;

        let event = TextModelContentChangedEvent {
            uri: self.uri.clone(),
            version_id: self.version_id,
            changes,
            is_undo: true,
            is_redo: false,
        };
        self.on_did_change.fire(&event);
        Some(event)
    }

    /// Redoes the most recently undone edit transaction, if any.
    pub fn redo(&mut self) -> Option<TextModelContentChangedEvent> {
        let tx = self.redo_stack.pop()?;
        let (changes, _) = self.apply_edits_internal(&tx.redo_edits);
        self.undo_stack.push(tx);
        self.version_id += 1;
        self.is_dirty = true;

        let event = TextModelContentChangedEvent {
            uri: self.uri.clone(),
            version_id: self.version_id,
            changes,
            is_undo: false,
            is_redo: true,
        };
        self.on_did_change.fire(&event);
        Some(event)
    }

    fn apply_edits_internal(
        &mut self,
        edits: &[TextEdit],
    ) -> (Vec<ModelContentChange>, Vec<TextEdit>) {
        let mut changes = Vec::with_capacity(edits.len());
        let mut inverse = Vec::with_capacity(edits.len());

        for edit in edits {
            let start_byte = self.buffer.position_to_byte_offset(edit.range.start);
            let end_byte = self.buffer.position_to_byte_offset(edit.range.end);
            let range_offset_utf16 = self.buffer.byte_offset_to_utf16_offset(start_byte);
            let old_text = self.buffer.slice_bytes(start_byte, end_byte);
            let range_length_utf16 = old_text.encode_utf16().count();

            self.buffer.delete_bytes(start_byte, end_byte - start_byte);
            self.buffer.insert_bytes(start_byte, &edit.text);

            let new_end_pos = self
                .buffer
                .byte_offset_to_position(start_byte + edit.text.len());

            inverse.push(TextEdit {
                range: Range::new(edit.range.start, new_end_pos),
                text: old_text,
            });

            changes.push(ModelContentChange {
                range: edit.range,
                range_offset_utf16,
                range_length_utf16,
                text: edit.text.clone(),
            });
        }

        // Inverse edits applied in reverse order restore original positions accurately.
        inverse.reverse();
        (changes, inverse)
    }

    pub fn position_at_end(&self) -> Position {
        self.buffer.byte_offset_to_position(self.buffer.byte_len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_undo_and_redo_preserve_exact_document_state() {
        let mut model = TextModel::new(Uri::untitled("Untitled-1"), "rust", "fn main() {}\n");
        let original = model.text();

        model.apply_edits(vec![TextEdit {
            range: Range::new(Position::new(0, 11), Position::new(0, 11)),
            text: "\n    println!(\"OxideCode\");\n".into(),
        }]);
        assert!(model.text().contains("println!"));
        assert_eq!(model.version_id(), 2);

        let undone = model.undo().expect("undo applied");
        assert!(undone.is_undo);
        assert_eq!(model.text(), original);

        let redone = model.redo().expect("redo applied");
        assert!(redone.is_redo);
        assert!(model.text().contains("println!"));
    }
}
