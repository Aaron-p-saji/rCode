#![forbid(unsafe_code)]
//! `oxide-editor`: Standalone Monaco-parity core editor engine (`src/vs/editor/`).
//!
//! Allowed internal dependencies: `oxide-base`, `oxide-platform` ONLY (ADR-0001 / Rule 02).

pub mod cursor;
pub mod lang_config;
pub mod model;
pub mod piece_tree;
pub mod position;

pub use cursor::{word_range_at, CursorMotion, MultiCursorState};
pub use lang_config::{
    strip_jsonc, AutoClosingPair, CommentRule, IndentationRule, LanguageConfiguration,
    USUAL_WORD_SEPARATORS,
};
pub use model::{ModelContentChange, TextEdit, TextModel, TextModelContentChangedEvent};
pub use piece_tree::{PieceTreeBuilder, PieceTreeTextBuffer};
pub use position::{EndOfLine, Position, Range, Selection};
