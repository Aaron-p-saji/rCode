#![forbid(unsafe_code)]
//! `oxide-editor`: Standalone Monaco-parity core editor engine (`src/vs/editor/`).
//!
//! Allowed internal dependencies: `oxide-base`, `oxide-platform` ONLY (ADR-0001 / Rule 02).

pub mod cursor;
pub mod decorations;
pub mod diff;
pub mod folding;
pub mod highlight;
pub mod lang_config;
pub mod model;
pub mod piece_tree;
pub mod position;
pub mod view_model;

pub use cursor::{word_range_at, CursorMotion, MultiCursorState};
pub use decorations::{
    DecorationKind, DecorationOptions, DecorationStore, DiagnosticSeverity, ModelDecoration,
    ModelDeltaDecoration, TrackedRangeStickiness,
};
pub use diff::{compute_inline_char_diff, compute_line_diff, DiffOp, LineDiffHunk};
pub use folding::{compute_folding_ranges, FoldingModel, FoldingRange, FoldingRangeKind};
pub use highlight::{
    treesitter_capture_to_tm_scope, FontStyle, HighlighterRegistry, LineTokens, RuleStack,
    TextMateGrammar, TextMateRule, TextMateTokenizer, ThemeScopeMatcher, ThemeTokenRule,
    TokenSpan, TokenStyle, DEFAULT_LINE_TOKENIZE_BUDGET,
};
pub use lang_config::{
    strip_jsonc, AutoClosingPair, CommentRule, IndentationRule, LanguageConfiguration,
    USUAL_WORD_SEPARATORS,
};
pub use model::{ModelContentChange, TextEdit, TextModel, TextModelContentChangedEvent};
pub use piece_tree::{PieceTreeBuilder, PieceTreeTextBuffer};
pub use position::{EndOfLine, Position, Range, Selection};
pub use view_model::{ViewLine, ViewModel, WrapConfig};
