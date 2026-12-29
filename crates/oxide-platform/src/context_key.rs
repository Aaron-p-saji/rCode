//! Context keys & VS Code `when`-clause expression evaluator (`vs/platform/contextkey`).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::RwLock;

/// Value stored in the context key store.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ContextValue {
    Bool(bool),
    Number(f64),
    Text(String),
}

impl ContextValue {
    pub fn is_truthy(&self) -> bool {
        match self {
            ContextValue::Bool(b) => *b,
            ContextValue::Number(n) => *n != 0.0 && !n.is_nan(),
            ContextValue::Text(s) => !s.is_empty(),
        }
    }

    pub fn as_comparable_string(&self) -> String {
        match self {
            ContextValue::Bool(b) => b.to_string(),
            ContextValue::Number(n) => n.to_string(),
            ContextValue::Text(s) => s.clone(),
        }
    }
}

/// Parsed AST for VS Code `when` clauses (`!`, `==`, `!=`, `&&`, `||`, parentheses).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContextKeyExpr {
    True,
    False,
    Defined(String),
    Not(Box<ContextKeyExpr>),
    Equals(String, String),
    NotEquals(String, String),
    And(Vec<ContextKeyExpr>),
    Or(Vec<ContextKeyExpr>),
}

impl ContextKeyExpr {
    /// Parses a VS Code `when` expression string (e.g. `editorTextFocus && !editorReadonly && resourceLangId == 'rust'`).
    pub fn parse(input: &str) -> Self {
        let trimmed = input.trim();
        if trimmed.is_empty() || trimmed == "true" {
            return Self::True;
        }
        if trimmed == "false" {
            return Self::False;
        }

        // Split on top-level `||`
        let or_parts = split_top_level(trimmed, "||");
        if or_parts.len() > 1 {
            return Self::Or(or_parts.into_iter().map(Self::parse).collect());
        }

        // Split on top-level `&&`
        let and_parts = split_top_level(trimmed, "&&");
        if and_parts.len() > 1 {
            return Self::And(and_parts.into_iter().map(Self::parse).collect());
        }

        // Strip outer parentheses if balanced
        if let Some(inner) = strip_balanced_parens(trimmed) {
            return Self::parse(inner);
        }

        // Unary negation
        if let Some(rest) = trimmed.strip_prefix('!') {
            return Self::Not(Box::new(Self::parse(rest)));
        }

        // Binary `==` / `!=`
        if let Some((lhs, rhs)) = trimmed.split_once("==") {
            return Self::Equals(lhs.trim().to_string(), unquote(rhs.trim()));
        }
        if let Some((lhs, rhs)) = trimmed.split_once("!=") {
            return Self::NotEquals(lhs.trim().to_string(), unquote(rhs.trim()));
        }

        Self::Defined(trimmed.to_string())
    }

    /// Evaluates this expression against a context value lookup map.
    pub fn evaluate(&self, values: &HashMap<String, ContextValue>) -> bool {
        match self {
            ContextKeyExpr::True => true,
            ContextKeyExpr::False => false,
            ContextKeyExpr::Defined(key) => values
                .get(key)
                .map(ContextValue::is_truthy)
                .unwrap_or(false),
            ContextKeyExpr::Not(inner) => !inner.evaluate(values),
            ContextKeyExpr::Equals(key, expected) => values
                .get(key)
                .map(|v| v.as_comparable_string() == *expected)
                .unwrap_or(false),
            ContextKeyExpr::NotEquals(key, expected) => values
                .get(key)
                .map(|v| v.as_comparable_string() != *expected)
                .unwrap_or(true),
            ContextKeyExpr::And(items) => items.iter().all(|e| e.evaluate(values)),
            ContextKeyExpr::Or(items) => items.iter().any(|e| e.evaluate(values)),
        }
    }
}

/// Runtime context key store used by keybindings, menus, and views.
#[derive(Default)]
pub struct ContextKeyService {
    values: RwLock<HashMap<String, ContextValue>>,
}

impl ContextKeyService {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&self, key: impl Into<String>, value: ContextValue) {
        if let Ok(mut map) = self.values.write() {
            map.insert(key.into(), value);
        }
    }

    pub fn remove(&self, key: &str) {
        if let Ok(mut map) = self.values.write() {
            map.remove(key);
        }
    }

    pub fn matches(&self, expr: &ContextKeyExpr) -> bool {
        self.values
            .read()
            .map(|m| expr.evaluate(&m))
            .unwrap_or(false)
    }

    pub fn matches_when(&self, when: &str) -> bool {
        self.matches(&ContextKeyExpr::parse(when))
    }
}

fn unquote(raw: &str) -> String {
    if raw.len() >= 2
        && ((raw.starts_with('\'') && raw.ends_with('\''))
            || (raw.starts_with('"') && raw.ends_with('"')))
    {
        raw[1..raw.len() - 1].to_string()
    } else {
        raw.to_string()
    }
}

fn strip_balanced_parens(s: &str) -> Option<&str> {
    if !(s.starts_with('(') && s.ends_with(')')) {
        return None;
    }
    let mut depth = 0usize;
    for (idx, ch) in s.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 && idx < s.len() - 1 {
                    return None;
                }
            }
            _ => {}
        }
    }
    if depth == 0 {
        Some(&s[1..s.len() - 1])
    } else {
        None
    }
}

fn split_top_level<'a>(s: &'a str, op: &str) -> Vec<&'a str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut in_single = false;
    let mut in_double = false;
    let mut start = 0usize;
    let bytes = s.as_bytes();
    let op_bytes = op.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        match bytes[i] {
            b'\'' if !in_double => in_single = !in_single,
            b'"' if !in_single => in_double = !in_double,
            b'(' if !in_single && !in_double => depth += 1,
            b')' if !in_single && !in_double => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0
            && !in_single
            && !in_double
            && i + op_bytes.len() <= bytes.len()
            && &bytes[i..i + op_bytes.len()] == op_bytes
        {
            parts.push(&s[start..i]);
            i += op_bytes.len();
            start = i;
            continue;
        }
        i += 1;
    }
    parts.push(&s[start..]);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_complex_when_clause() {
        let ctx = ContextKeyService::new();
        ctx.set("editorTextFocus", ContextValue::Bool(true));
        ctx.set("editorReadonly", ContextValue::Bool(false));
        ctx.set("resourceLangId", ContextValue::Text("rust".into()));

        assert!(ctx.matches_when(
            "editorTextFocus && !editorReadonly && (resourceLangId == 'rust' || resourceLangId == 'toml')"
        ));
        assert!(!ctx.matches_when("editorReadonly || resourceLangId == 'python'"));
    }
}
