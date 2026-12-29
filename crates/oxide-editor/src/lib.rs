#![forbid(unsafe_code)]
//! `oxide-editor`: Standalone Monaco-parity core editor engine (`src/vs/editor/`).
//!
//! Allowed internal dependencies: `oxide-base`, `oxide-platform` ONLY (ADR-0001 / Rule 02).

pub mod model;
pub mod piece_tree;
pub mod position;

pub use model::{ModelContentChange, TextEdit, TextModel, TextModelContentChangedEvent};
pub use piece_tree::{PieceTreeBuilder, PieceTreeTextBuffer};
pub use position::{EndOfLine, Position, Range, Selection};
