//! Dual Syntax Highlighting Engine: Tree-sitter capture-to-TextMate scope mapping,
//! incremental `.tmLanguage.json` TextMate tokenizer, and VS Code Theme Scope Matcher (ADR-0004, T023).

use crate::strip_jsonc;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Per-line tokenization time guard preventing catastrophic backtracking on minified lines (ADR-0004).
pub const DEFAULT_LINE_TOKENIZE_BUDGET: Duration = Duration::from_millis(5);

/// A single syntax-highlighted token span in 0-based UTF-16 line columns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenSpan {
    pub start_col_utf16: u32,
    pub end_col_utf16: u32,
    pub scopes: Vec<String>,
}

/// Tokenization output for a single line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineTokens {
    pub line: u32,
    pub spans: Vec<TokenSpan>,
}

/// Font styling flags parsed from VS Code theme `fontStyle`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FontStyle {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
}

impl FontStyle {
    pub fn parse(raw: &str) -> Self {
        let mut style = Self::default();
        for part in raw.split_whitespace() {
            match part.to_ascii_lowercase().as_str() {
                "bold" => style.bold = true,
                "italic" => style.italic = true,
                "underline" => style.underline = true,
                "strikethrough" => style.strikethrough = true,
                _ => {}
            }
        }
        style
    }
}

/// Resolved visual styling for a token span.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenStyle {
    pub foreground: Option<String>,
    pub background: Option<String>,
    pub font_style: FontStyle,
}

/// Single `tokenColors` rule parsed from a VS Code Color Theme JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeTokenRule {
    pub scopes: Vec<String>,
    pub style: TokenStyle,
}

/// Resolves the highest-specificity VS Code `tokenColors` style for any TextMate scope stack.
#[derive(Debug, Default, Clone)]
pub struct ThemeScopeMatcher {
    rules: Vec<ThemeTokenRule>,
}

impl ThemeScopeMatcher {
    pub fn new(rules: Vec<ThemeTokenRule>) -> Self {
        Self { rules }
    }

    /// Parses VS Code theme `tokenColors` JSON array directly into a [`ThemeScopeMatcher`].
    pub fn from_token_colors_json(token_colors: &[Value]) -> Self {
        let mut rules = Vec::new();
        for entry in token_colors {
            let Some(settings) = entry.get("settings").and_then(Value::as_object) else {
                continue;
            };
            let scopes = match entry.get("scope") {
                Some(Value::String(s)) => s
                    .split(',')
                    .map(|p| p.trim().to_string())
                    .filter(|p| !p.is_empty())
                    .collect::<Vec<_>>(),
                Some(Value::Array(arr)) => arr
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|p| p.trim().to_string())
                    .filter(|p| !p.is_empty())
                    .collect::<Vec<_>>(),
                _ => Vec::new(),
            };
            if scopes.is_empty() {
                continue;
            }
            let style = TokenStyle {
                foreground: settings
                    .get("foreground")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                background: settings
                    .get("background")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                font_style: settings
                    .get("fontStyle")
                    .and_then(Value::as_str)
                    .map(FontStyle::parse)
                    .unwrap_or_default(),
            };
            rules.push(ThemeTokenRule { scopes, style });
        }
        Self { rules }
    }

    /// Matches a TextMate scope stack (outermost -> innermost) against all rules and merges
    /// the highest-specificity match following VS Code's dot-prefix ranking.
    pub fn match_scopes(&self, scope_stack: &[String]) -> TokenStyle {
        let mut best_fg: Option<(usize, usize, String)> = None;
        let mut best_bg: Option<(usize, usize, String)> = None;
        let mut best_font: Option<(usize, usize, FontStyle)> = None;

        for (rule_idx, rule) in self.rules.iter().enumerate() {
            let mut max_rank: Option<(usize, usize)> = None;
            for selector in &rule.scopes {
                if let Some(rank) = selector_match_rank(selector, scope_stack) {
                    if max_rank.map(|cur| rank > cur).unwrap_or(true) {
                        max_rank = Some(rank);
                    }
                }
            }
            let Some((depth, prefix_len)) = max_rank else {
                continue;
            };
            let score = (depth * 1000 + prefix_len, rule_idx);

            if let Some(fg) = &rule.style.foreground {
                if best_fg
                    .as_ref()
                    .map(|(s, idx, _)| score >= (*s, *idx))
                    .unwrap_or(true)
                {
                    best_fg = Some((score.0, score.1, fg.clone()));
                }
            }
            if let Some(bg) = &rule.style.background {
                if best_bg
                    .as_ref()
                    .map(|(s, idx, _)| score >= (*s, *idx))
                    .unwrap_or(true)
                {
                    best_bg = Some((score.0, score.1, bg.clone()));
                }
            }
            if rule.style.font_style != FontStyle::default()
                && best_font
                    .as_ref()
                    .map(|(s, idx, _)| score >= (*s, *idx))
                    .unwrap_or(true)
            {
                best_font = Some((score.0, score.1, rule.style.font_style));
            }
        }

        TokenStyle {
            foreground: best_fg.map(|(_, _, c)| c),
            background: best_bg.map(|(_, _, c)| c),
            font_style: best_font.map(|(_, _, f)| f).unwrap_or_default(),
        }
    }
}

/// Returns `(stack_depth_1based, matched_prefix_len)` if `selector` matches `scope_stack`.
fn selector_match_rank(selector: &str, scope_stack: &[String]) -> Option<(usize, usize)> {
    // Support simple descendant selectors like "source.rust entity.name.function"
    let parts: Vec<&str> = selector.split_whitespace().collect();
    if parts.is_empty() {
        return None;
    }
    let leaf_sel = *parts.last()?;
    let mut best: Option<(usize, usize)> = None;

    for (depth, scope) in scope_stack.iter().enumerate() {
        if scope_prefix_matches(leaf_sel, scope) {
            // Verify ancestor parts appear in order earlier in `scope_stack`.
            let mut ancestor_ok = true;
            if parts.len() > 1 {
                let mut search_from = 0usize;
                for anc in &parts[..parts.len() - 1] {
                    let found = scope_stack[search_from..depth]
                        .iter()
                        .position(|s| scope_prefix_matches(anc, s));
                    match found {
                        Some(rel) => search_from += rel + 1,
                        None => {
                            ancestor_ok = false;
                            break;
                        }
                    }
                }
            }
            if ancestor_ok {
                let rank = (depth + 1, leaf_sel.len());
                if best.map(|b| rank > b).unwrap_or(true) {
                    best = Some(rank);
                }
            }
        }
    }
    best
}

fn scope_prefix_matches(selector: &str, scope: &str) -> bool {
    if scope == selector {
        return true;
    }
    scope
        .strip_prefix(selector)
        .map(|rest| rest.starts_with('.'))
        .unwrap_or(false)
}

/// Maps canonical Tree-sitter highlight capture names (`@function`, `@keyword`, etc.)
/// to standard TextMate scopes so every VS Code Color Theme styles Tree-sitter tokens automatically (ADR-0004).
pub fn treesitter_capture_to_tm_scope(capture: &str) -> &'static str {
    let trimmed = capture.trim_start_matches('@');
    match trimmed {
        "comment" | "comment.line" => "comment.line",
        "comment.block" | "comment.documentation" => "comment.block.documentation",
        "string" | "string.quoted" => "string.quoted.double",
        "string.escape" => "constant.character.escape",
        "string.regex" => "string.regexp",
        "number" | "number.float" | "constant.numeric" => "constant.numeric",
        "boolean" | "constant.builtin" => "constant.language",
        "constant" => "variable.other.constant",
        "keyword" | "keyword.control" => "keyword.control",
        "keyword.function" | "keyword.storage" => "storage.type",
        "keyword.modifier" => "storage.modifier",
        "keyword.operator" | "operator" => "keyword.operator",
        "function" | "function.call" => "entity.name.function",
        "function.method" => "entity.name.function.method",
        "function.macro" | "macro" => "entity.name.function.macro",
        "type" | "type.definition" => "entity.name.type",
        "type.builtin" => "support.type.primitive",
        "constructor" => "entity.name.type.constructor",
        "variable" => "variable.other.readwrite",
        "variable.parameter" => "variable.parameter",
        "variable.builtin" => "variable.language",
        "property" | "field" => "variable.other.property",
        "attribute" => "entity.other.attribute-name",
        "label" => "entity.name.label",
        "namespace" | "module" => "entity.name.namespace",
        "tag" => "entity.name.tag",
        "punctuation.bracket" => "punctuation.section.brackets",
        "punctuation.delimiter" => "punctuation.separator",
        _ => "source",
    }
}

/// Declarative TextMate rule parsed from `.tmLanguage.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextMateRule {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub content_name: Option<String>,
    #[serde(rename = "match", default)]
    pub match_pattern: Option<String>,
    #[serde(default)]
    pub begin: Option<String>,
    #[serde(default)]
    pub end: Option<String>,
    #[serde(default)]
    pub include: Option<String>,
    #[serde(default)]
    pub patterns: Vec<TextMateRule>,
}

/// Parsed `.tmLanguage.json` grammar definition.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextMateGrammar {
    #[serde(default)]
    pub name: String,
    pub scope_name: String,
    #[serde(default)]
    pub patterns: Vec<TextMateRule>,
    #[serde(default)]
    pub repository: HashMap<String, TextMateRule>,
}

impl TextMateGrammar {
    /// Parses a `.tmLanguage.json` document (tolerating JSONC comments & trailing commas).
    pub fn from_json(raw: &str) -> Result<Self, serde_json::Error> {
        let clean = strip_jsonc(raw);
        serde_json::from_str(&clean)
    }

    /// Built-in zero-dependency Rust grammar for out-of-the-box highlighting.
    pub fn builtin_rust() -> Self {
        let mut repository = HashMap::new();
        repository.insert(
            "comments".into(),
            TextMateRule {
                patterns: vec![
                    TextMateRule {
                        name: Some("comment.line.double-slash.rust".into()),
                        match_pattern: Some(r"//.*$".into()),
                        ..TextMateRule::default()
                    },
                    TextMateRule {
                        name: Some("comment.block.rust".into()),
                        begin: Some(r"/\*".into()),
                        end: Some(r"\*/".into()),
                        ..TextMateRule::default()
                    },
                ],
                ..TextMateRule::default()
            },
        );
        repository.insert(
            "strings".into(),
            TextMateRule {
                patterns: vec![TextMateRule {
                    name: Some("string.quoted.double.rust".into()),
                    begin: Some("\"".into()),
                    end: Some("\"".into()),
                    patterns: vec![TextMateRule {
                        name: Some("constant.character.escape.rust".into()),
                        match_pattern: Some(r"\\.".into()),
                        ..TextMateRule::default()
                    }],
                    ..TextMateRule::default()
                }],
                ..TextMateRule::default()
            },
        );
        repository.insert(
            "keywords".into(),
            TextMateRule {
                patterns: vec![
                    TextMateRule {
                        name: Some("keyword.control.rust".into()),
                        match_pattern: Some(
                            r"\b(if|else|match|loop|while|for|in|break|continue|return|async|await)\b"
                                .into(),
                        ),
                        ..TextMateRule::default()
                    },
                    TextMateRule {
                        name: Some("storage.type.rust".into()),
                        match_pattern: Some(
                            r"\b(fn|let|struct|enum|trait|impl|type|mod|use|pub|const|static|mut|unsafe|where)\b"
                                .into(),
                        ),
                        ..TextMateRule::default()
                    },
                    TextMateRule {
                        name: Some("constant.numeric.rust".into()),
                        match_pattern: Some(r"\b0x[0-9a-fA-F_]+|\b[0-9][0-9_]*(\.[0-9_]+)?\b".into()),
                        ..TextMateRule::default()
                    },
                ],
                ..TextMateRule::default()
            },
        );

        Self {
            name: "Rust".into(),
            scope_name: "source.rust".into(),
            patterns: vec![
                TextMateRule {
                    include: Some("#comments".into()),
                    ..TextMateRule::default()
                },
                TextMateRule {
                    include: Some("#strings".into()),
                    ..TextMateRule::default()
                },
                TextMateRule {
                    include: Some("#keywords".into()),
                    ..TextMateRule::default()
                },
            ],
            repository,
        }
    }
}

/// Active multi-line begin/end region frame carried across line boundaries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleStackFrame {
    pub scope: String,
    pub end_pattern: String,
    pub rule_key: Option<String>,
}

/// Carry-over tokenizer state between consecutive lines (enabling incremental invalidation).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuleStack {
    pub frames: Vec<RuleStackFrame>,
}

#[derive(Debug)]
struct CompiledRule {
    name: Option<String>,
    match_re: Option<Regex>,
    begin_re: Option<Regex>,
    end_pattern: Option<String>,
    include: Option<String>,
    children: Vec<CompiledRule>,
}

/// Compiled pure-Rust TextMate tokenizer supporting `match`, multi-line `begin`/`end`,
/// `#repository` includes, and per-line time budgets.
pub struct TextMateTokenizer {
    scope_name: String,
    root_rules: Vec<CompiledRule>,
    repo: HashMap<String, CompiledRule>,
    skipped_patterns: usize,
    line_budget: Duration,
}

impl TextMateTokenizer {
    pub fn compile(grammar: &TextMateGrammar) -> Self {
        let mut skipped = 0usize;
        let root_rules = grammar
            .patterns
            .iter()
            .map(|r| compile_rule(r, &mut skipped))
            .collect();
        let repo = grammar
            .repository
            .iter()
            .map(|(k, r)| (k.clone(), compile_rule(r, &mut skipped)))
            .collect();

        Self {
            scope_name: grammar.scope_name.clone(),
            root_rules,
            repo,
            skipped_patterns: skipped,
            line_budget: DEFAULT_LINE_TOKENIZE_BUDGET,
        }
    }

    pub fn scope_name(&self) -> &str {
        &self.scope_name
    }

    /// Count of exotic Oniguruma-only regex patterns gracefully skipped by pure-Rust `regex`.
    pub fn skipped_patterns(&self) -> usize {
        self.skipped_patterns
    }

    /// Tokenizes a single line starting from `state`, returning `(LineTokens, next_state)`.
    pub fn tokenize_line(
        &self,
        line_num: u32,
        line: &str,
        state: &RuleStack,
    ) -> (LineTokens, RuleStack) {
        let deadline = Instant::now() + self.line_budget;
        let mut next_state = state.clone();
        let mut spans: Vec<TokenSpan> = Vec::new();
        let mut pos_byte = 0usize;

        while pos_byte < line.len() {
            if Instant::now() > deadline {
                // Gracefully emit remainder with current scope stack so UI stays at 120 FPS.
                push_span(
                    &mut spans,
                    line,
                    pos_byte,
                    line.len(),
                    self.current_scopes(&next_state, None),
                );
                break;
            }

            // If inside an active multi-line begin/end frame, look for its closing `end` regex
            // (respecting backslash escapes inside quoted string scopes).
            if let Some(frame) = next_state.frames.last().cloned() {
                let end_hit = Regex::new(&frame.end_pattern).ok().and_then(|re| {
                    let mut search_pos = pos_byte;
                    while let Some(m) = re.find_at(line, search_pos) {
                        if frame.scope.starts_with("string.")
                            && is_backslash_escaped(line, m.start())
                        {
                            search_pos = m.end().max(next_char_boundary(line, m.start()));
                            continue;
                        }
                        return Some(m);
                    }
                    None
                });

                if let Some(end_m) = end_hit {
                    let scopes = self.current_scopes(&next_state, None);
                    push_span(&mut spans, line, pos_byte, end_m.end(), scopes);
                    next_state.frames.pop();
                    pos_byte = end_m.end().max(next_char_boundary(line, pos_byte));
                } else {
                    push_span(
                        &mut spans,
                        line,
                        pos_byte,
                        line.len(),
                        self.current_scopes(&next_state, None),
                    );
                    break;
                }
                continue;
            }

            if let Some(rule_m) = self.find_earliest_rule_match(line, pos_byte) {
                if rule_m.start > pos_byte {
                    push_span(
                        &mut spans,
                        line,
                        pos_byte,
                        rule_m.start,
                        self.current_scopes(&next_state, None),
                    );
                }
                if rule_m.is_begin {
                    if let Some(end_pat) = rule_m.end_pattern {
                        let frame_scope = rule_m
                            .scope
                            .clone()
                            .unwrap_or_else(|| self.scope_name.clone());
                        next_state.frames.push(RuleStackFrame {
                            scope: frame_scope,
                            end_pattern: end_pat,
                            rule_key: None,
                        });
                    }
                    push_span(
                        &mut spans,
                        line,
                        rule_m.start,
                        rule_m.end,
                        self.current_scopes(&next_state, None),
                    );
                } else {
                    push_span(
                        &mut spans,
                        line,
                        rule_m.start,
                        rule_m.end,
                        self.current_scopes(&next_state, rule_m.scope.as_deref()),
                    );
                }
                pos_byte = rule_m.end.max(next_char_boundary(line, pos_byte));
            } else {
                push_span(
                    &mut spans,
                    line,
                    pos_byte,
                    line.len(),
                    self.current_scopes(&next_state, None),
                );
                break;
            }
        }

        (
            LineTokens {
                line: line_num,
                spans,
            },
            next_state,
        )
    }

    fn current_scopes(&self, state: &RuleStack, leaf: Option<&str>) -> Vec<String> {
        let mut scopes = Vec::with_capacity(state.frames.len() + 2);
        scopes.push(self.scope_name.clone());
        for frame in &state.frames {
            scopes.push(frame.scope.clone());
        }
        if let Some(extra) = leaf {
            scopes.push(extra.to_string());
        }
        scopes
    }

    fn find_earliest_rule_match(&self, line: &str, from_byte: usize) -> Option<RuleHit> {
        let mut best: Option<RuleHit> = None;
        self.scan_rule_list(&self.root_rules, line, from_byte, 0, &mut best);
        best
    }

    fn scan_rule_list(
        &self,
        rules: &[CompiledRule],
        line: &str,
        from_byte: usize,
        depth: usize,
        best: &mut Option<RuleHit>,
    ) {
        if depth > 16 {
            return;
        }
        for rule in rules {
            if let Some(inc) = &rule.include {
                if let Some(key) = inc.strip_prefix('#') {
                    if let Some(target) = self.repo.get(key) {
                        self.scan_single_rule(target, line, from_byte, depth + 1, best);
                    }
                }
                continue;
            }
            self.scan_single_rule(rule, line, from_byte, depth + 1, best);
        }
    }

    fn scan_single_rule(
        &self,
        rule: &CompiledRule,
        line: &str,
        from_byte: usize,
        depth: usize,
        best: &mut Option<RuleHit>,
    ) {
        if let Some(re) = &rule.match_re {
            if let Some(m) = re.find_at(line, from_byte) {
                if m.end() > m.start() && is_earlier(m.start(), best) {
                    *best = Some(RuleHit {
                        start: m.start(),
                        end: m.end(),
                        scope: rule.name.clone(),
                        is_begin: false,
                        end_pattern: None,
                    });
                }
            }
        }
        if let Some(re) = &rule.begin_re {
            if let Some(m) = re.find_at(line, from_byte) {
                if m.end() > m.start() && is_earlier(m.start(), best) {
                    *best = Some(RuleHit {
                        start: m.start(),
                        end: m.end(),
                        scope: rule.name.clone(),
                        is_begin: true,
                        end_pattern: rule.end_pattern.clone(),
                    });
                }
            }
        }
        if !rule.children.is_empty() && rule.begin_re.is_none() {
            self.scan_rule_list(&rule.children, line, from_byte, depth + 1, best);
        }
    }
}

struct RuleHit {
    start: usize,
    end: usize,
    scope: Option<String>,
    is_begin: bool,
    end_pattern: Option<String>,
}

fn is_earlier(start: usize, best: &Option<RuleHit>) -> bool {
    best.as_ref().map(|b| start < b.start).unwrap_or(true)
}

fn compile_rule(rule: &TextMateRule, skipped: &mut usize) -> CompiledRule {
    let match_re = rule
        .match_pattern
        .as_deref()
        .and_then(|p| match Regex::new(p) {
            Ok(re) => Some(re),
            Err(_) => {
                *skipped += 1;
                None
            }
        });
    let begin_re = rule.begin.as_deref().and_then(|p| match Regex::new(p) {
        Ok(re) => Some(re),
        Err(_) => {
            *skipped += 1;
            None
        }
    });
    let children = rule
        .patterns
        .iter()
        .map(|c| compile_rule(c, skipped))
        .collect();

    CompiledRule {
        name: rule.name.clone(),
        match_re,
        begin_re,
        end_pattern: rule.end.clone(),
        include: rule.include.clone(),
        children,
    }
}

fn push_span(
    spans: &mut Vec<TokenSpan>,
    line: &str,
    start_b: usize,
    end_b: usize,
    scopes: Vec<String>,
) {
    if start_b >= end_b {
        return;
    }
    let start_u16 = line[..start_b].encode_utf16().count() as u32;
    let end_u16 = start_u16 + line[start_b..end_b].encode_utf16().count() as u32;
    spans.push(TokenSpan {
        start_col_utf16: start_u16,
        end_col_utf16: end_u16,
        scopes,
    });
}

fn is_backslash_escaped(line: &str, byte_idx: usize) -> bool {
    let mut backslashes = 0usize;
    let bytes = line.as_bytes();
    let mut i = byte_idx;
    while i > 0 && bytes[i - 1] == b'\\' {
        backslashes += 1;
        i -= 1;
    }
    backslashes % 2 == 1
}

fn next_char_boundary(s: &str, byte_idx: usize) -> usize {
    let mut next = byte_idx + 1;
    while next < s.len() && !s.is_char_boundary(next) {
        next += 1;
    }
    next
}

/// Registry holding compiled TextMate grammars (built-in + Tier 0 `.rvx` extension grammars)
/// and optional structural/Tree-sitter highlighters (ADR-0004).
#[derive(Default)]
pub struct HighlighterRegistry {
    by_language: HashMap<String, Arc<TextMateTokenizer>>,
    by_scope: HashMap<String, Arc<TextMateTokenizer>>,
}

impl HighlighterRegistry {
    pub fn with_builtins() -> Self {
        let mut reg = Self::default();
        reg.register_textmate(Some("rust"), &TextMateGrammar::builtin_rust());
        reg
    }

    pub fn register_textmate(&mut self, language_id: Option<&str>, grammar: &TextMateGrammar) {
        let tok = Arc::new(TextMateTokenizer::compile(grammar));
        self.by_scope
            .insert(grammar.scope_name.clone(), Arc::clone(&tok));
        if let Some(lang) = language_id {
            self.by_language.insert(lang.to_string(), tok);
        }
    }

    pub fn for_language(&self, language_id: &str) -> Option<Arc<TextMateTokenizer>> {
        self.by_language.get(language_id).cloned()
    }

    pub fn for_scope(&self, scope_name: &str) -> Option<Arc<TextMateTokenizer>> {
        self.by_scope.get(scope_name).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn builtin_rust_grammar_tokenizes_multiline_comments_and_keywords() {
        let reg = HighlighterRegistry::with_builtins();
        let tok = reg.for_language("rust").expect("rust tokenizer");

        let (l0, st1) = tok.tokenize_line(0, "fn main() { /* start", &RuleStack::default());
        assert!(l0
            .spans
            .iter()
            .any(|s| s.scopes.iter().any(|sc| sc == "storage.type.rust")));
        assert_eq!(st1.frames.len(), 1);

        let (l1, st2) = tok.tokenize_line(1, "still comment */ let x = 42;", &st1);
        assert!(st2.frames.is_empty());
        assert!(l1
            .spans
            .iter()
            .any(|s| s.scopes.iter().any(|sc| sc == "constant.numeric.rust")));
    }

    #[test]
    fn theme_scope_matcher_prefers_more_specific_scope() {
        let token_colors = vec![
            json!({ "scope": "keyword", "settings": { "foreground": "#AAAAAA" } }),
            json!({ "scope": "keyword.control", "settings": { "foreground": "#FF79C6", "fontStyle": "bold italic" } }),
        ];
        let matcher = ThemeScopeMatcher::from_token_colors_json(&token_colors);
        let style = matcher.match_scopes(&[
            "source.rust".into(),
            treesitter_capture_to_tm_scope("@keyword.control").into(),
        ]);
        assert_eq!(style.foreground.as_deref(), Some("#FF79C6"));
        assert!(style.font_style.bold && style.font_style.italic);
    }
}
