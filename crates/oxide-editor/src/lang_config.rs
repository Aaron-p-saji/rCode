//! VS Code `language-configuration.json` parser & editing rules engine (T021).
//!
//! Supports comments, bracket pairs, autoClosingPairs, surroundingPairs, indentationRules,
//! wordPattern, and JSONC (line/block comments + trailing commas).

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Exact Code-OSS default word separators (`vs/editor/common/config/editorOptions.ts`).
pub const USUAL_WORD_SEPARATORS: &str = "`~!@#$%^&*()-=+[{]}\\|;:'\",.<>/?";

/// Line and block comment delimiters declared in `language-configuration.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommentRule {
    #[serde(default)]
    pub line_comment: Option<String>,
    #[serde(default)]
    pub block_comment: Option<(String, String)>,
}

/// Auto-closing / surrounding bracket or quote pair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoClosingPair {
    pub open: String,
    pub close: String,
    #[serde(default)]
    pub not_in: Vec<String>,
}

/// Regex patterns governing automatic indent increase/decrease on Enter.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndentationRule {
    #[serde(default)]
    pub increase_indent_pattern: Option<String>,
    #[serde(default)]
    pub decrease_indent_pattern: Option<String>,
}

/// Parsed VS Code `language-configuration.json` model.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanguageConfiguration {
    #[serde(default)]
    pub comments: CommentRule,
    #[serde(default)]
    pub brackets: Vec<(String, String)>,
    #[serde(default)]
    pub auto_closing_pairs: Vec<AutoClosingPair>,
    #[serde(default)]
    pub surrounding_pairs: Vec<(String, String)>,
    #[serde(default)]
    pub indentation_rules: IndentationRule,
    #[serde(default)]
    pub word_pattern: Option<String>,
}

impl LanguageConfiguration {
    /// Parses a VS Code `language-configuration.json` file (tolerating JSONC comments & trailing commas).
    pub fn from_jsonc(raw: &str) -> Result<Self, serde_json::Error> {
        let clean = strip_jsonc(raw);
        let value: Value = serde_json::from_str(&clean)?;

        let comments = value
            .get("comments")
            .and_then(|v| serde_json::from_value::<CommentRule>(v.clone()).ok())
            .unwrap_or_default();

        let brackets = parse_string_pairs(value.get("brackets"));
        let auto_closing_pairs = parse_auto_closing_pairs(value.get("autoClosingPairs"));
        let surrounding_pairs = parse_string_pairs(value.get("surroundingPairs"));

        let indentation_rules = value
            .get("indentationRules")
            .and_then(|v| serde_json::from_value::<IndentationRule>(v.clone()).ok())
            .unwrap_or_default();

        let word_pattern = value.get("wordPattern").and_then(|v| match v {
            Value::String(s) => Some(s.clone()),
            Value::Object(obj) => obj
                .get("pattern")
                .and_then(Value::as_str)
                .map(str::to_string),
            _ => None,
        });

        Ok(Self {
            comments,
            brackets,
            auto_closing_pairs,
            surrounding_pairs,
            indentation_rules,
            word_pattern,
        })
    }

    /// Standard sensible defaults for C-like / Rust / TypeScript source files.
    pub fn code_default() -> Self {
        Self {
            comments: CommentRule {
                line_comment: Some("//".into()),
                block_comment: Some(("/*".into(), "*/".into())),
            },
            brackets: vec![
                ("{".into(), "}".into()),
                ("[".into(), "]".into()),
                ("(".into(), ")".into()),
            ],
            auto_closing_pairs: vec![
                AutoClosingPair {
                    open: "{".into(),
                    close: "}".into(),
                    not_in: vec![],
                },
                AutoClosingPair {
                    open: "[".into(),
                    close: "]".into(),
                    not_in: vec![],
                },
                AutoClosingPair {
                    open: "(".into(),
                    close: ")".into(),
                    not_in: vec![],
                },
                AutoClosingPair {
                    open: "\"".into(),
                    close: "\"".into(),
                    not_in: vec!["string".into()],
                },
                AutoClosingPair {
                    open: "'".into(),
                    close: "'".into(),
                    not_in: vec!["string".into(), "comment".into()],
                },
                AutoClosingPair {
                    open: "`".into(),
                    close: "`".into(),
                    not_in: vec!["string".into()],
                },
            ],
            surrounding_pairs: vec![
                ("{".into(), "}".into()),
                ("[".into(), "]".into()),
                ("(".into(), ")".into()),
                ("\"".into(), "\"".into()),
                ("'".into(), "'".into()),
                ("`".into(), "`".into()),
            ],
            indentation_rules: IndentationRule {
                increase_indent_pattern: Some(r"\{\s*$".into()),
                decrease_indent_pattern: Some(r"^\s*\}".into()),
            },
            word_pattern: None,
        }
    }

    /// Returns the matching closing token if `open` is an auto-closing trigger.
    pub fn auto_close_for(&self, open: &str) -> Option<&str> {
        self.auto_closing_pairs
            .iter()
            .find(|p| p.open == open)
            .map(|p| p.close.as_str())
    }

    /// Returns the matching closing token if `open` is a surrounding pair trigger.
    pub fn surrounding_close_for(&self, open: &str) -> Option<&str> {
        self.surrounding_pairs
            .iter()
            .find(|(o, _)| o == open)
            .map(|(_, c)| c.as_str())
    }

    /// Returns `true` if `token` is any configured auto-closing closer.
    pub fn is_auto_closing_closer(&self, token: &str) -> bool {
        self.auto_closing_pairs.iter().any(|p| p.close == token)
    }

    /// Evaluates whether pressing Enter after `line` should increase indentation.
    pub fn should_increase_indent(&self, line: &str) -> bool {
        self.indentation_rules
            .increase_indent_pattern
            .as_deref()
            .and_then(|pat| Regex::new(pat).ok())
            .map(|re| re.is_match(line))
            .unwrap_or(false)
    }

    /// Evaluates whether `line` should decrease indentation.
    pub fn should_decrease_indent(&self, line: &str) -> bool {
        self.indentation_rules
            .decrease_indent_pattern
            .as_deref()
            .and_then(|pat| Regex::new(pat).ok())
            .map(|re| re.is_match(line))
            .unwrap_or(false)
    }
}

/// Strips JSONC `//` line comments, `/* ... */` block comments, and trailing commas
/// while preserving string literals untouched.
pub fn strip_jsonc(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut no_comments = String::with_capacity(input.len());
    let mut i = 0usize;
    let mut in_string = false;

    while i < chars.len() {
        let ch = chars[i];
        if in_string {
            no_comments.push(ch);
            if ch == '\\' && i + 1 < chars.len() {
                i += 1;
                no_comments.push(chars[i]);
            } else if ch == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }

        if ch == '"' {
            in_string = true;
            no_comments.push(ch);
            i += 1;
            continue;
        }

        // Line comment `// ...`
        if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            i += 2;
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }

        // Block comment `/* ... */`
        if ch == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                if chars[i] == '\n' {
                    no_comments.push('\n');
                }
                i += 1;
            }
            i = (i + 2).min(chars.len());
            continue;
        }

        no_comments.push(ch);
        i += 1;
    }

    // Second pass: remove trailing commas before `]` or `}` outside strings.
    let c2: Vec<char> = no_comments.chars().collect();
    let mut out = String::with_capacity(no_comments.len());
    let mut j = 0usize;
    in_string = false;

    while j < c2.len() {
        let ch = c2[j];
        if in_string {
            out.push(ch);
            if ch == '\\' && j + 1 < c2.len() {
                j += 1;
                out.push(c2[j]);
            } else if ch == '"' {
                in_string = false;
            }
            j += 1;
            continue;
        }

        if ch == '"' {
            in_string = true;
            out.push(ch);
            j += 1;
            continue;
        }

        if ch == ',' {
            let mut look = j + 1;
            while look < c2.len() && c2[look].is_whitespace() {
                look += 1;
            }
            if look < c2.len() && (c2[look] == '}' || c2[look] == ']') {
                j += 1;
                continue;
            }
        }

        out.push(ch);
        j += 1;
    }

    out
}

fn parse_string_pairs(val: Option<&Value>) -> Vec<(String, String)> {
    let Some(Value::Array(arr)) = val else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| match item {
            Value::Array(pair) if pair.len() == 2 => {
                Some((pair[0].as_str()?.to_string(), pair[1].as_str()?.to_string()))
            }
            Value::Object(obj) => Some((
                obj.get("open")?.as_str()?.to_string(),
                obj.get("close")?.as_str()?.to_string(),
            )),
            _ => None,
        })
        .collect()
}

fn parse_auto_closing_pairs(val: Option<&Value>) -> Vec<AutoClosingPair> {
    let Some(Value::Array(arr)) = val else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| match item {
            Value::Array(pair) if pair.len() == 2 => Some(AutoClosingPair {
                open: pair[0].as_str()?.to_string(),
                close: pair[1].as_str()?.to_string(),
                not_in: Vec::new(),
            }),
            Value::Object(obj) => {
                let open = obj.get("open")?.as_str()?.to_string();
                let close = obj.get("close")?.as_str()?.to_string();
                let not_in = obj
                    .get("notIn")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                Some(AutoClosingPair {
                    open,
                    close,
                    not_in,
                })
            }
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_jsonc_language_configuration_with_comments_and_trailing_commas() {
        let raw = r#"{
            // Rust language configuration
            "comments": {
                "lineComment": "//",
                "blockComment": ["/*", "*/"],
            },
            "brackets": [
                ["{", "}"],
                ["(", ")"],
            ],
            "autoClosingPairs": [
                { "open": "{", "close": "}" },
                { "open": "\"", "close": "\"", "notIn": ["string"] },
            ],
            "indentationRules": {
                "increaseIndentPattern": "\\{\\s*$",
                "decreaseIndentPattern": "^\\s*\\}",
            },
        }"#;

        let cfg = LanguageConfiguration::from_jsonc(raw).expect("parse jsonc");
        assert_eq!(cfg.comments.line_comment.as_deref(), Some("//"));
        assert_eq!(cfg.auto_close_for("{"), Some("}"));
        assert!(cfg.should_increase_indent("fn main() {"));
        assert!(cfg.should_decrease_indent("    }"));
    }
}
