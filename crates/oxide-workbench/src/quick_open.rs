//! Command Palette & Quick Open fuzzy-matching state machine (`QuickPickModel`, T032).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuickPickCategory {
    Command,
    File,
    Theme,
    Extension,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickPickItem {
    pub id: String,
    pub label: String,
    pub description: Option<String>,
    pub category: QuickPickCategory,
}

/// Framework-agnostic Command Palette / Quick Open model.
#[derive(Debug, Default, Clone)]
pub struct QuickPickModel {
    pub is_open: bool,
    pub placeholder: String,
    pub query: String,
    pub items: Vec<QuickPickItem>,
    pub selected_index: usize,
}

impl QuickPickModel {
    pub fn open(&mut self, placeholder: impl Into<String>, items: Vec<QuickPickItem>) {
        self.is_open = true;
        self.placeholder = placeholder.into();
        self.query.clear();
        self.items = items;
        self.selected_index = 0;
    }

    pub fn close(&mut self) {
        self.is_open = false;
        self.query.clear();
        self.selected_index = 0;
    }

    pub fn set_query(&mut self, query: impl Into<String>) {
        self.query = query.into();
        self.selected_index = 0;
    }

    /// Returns matching items sorted by descending fuzzy match score.
    pub fn filtered_items(&self) -> Vec<&QuickPickItem> {
        let q = self.query.trim();
        if q.is_empty() {
            return self.items.iter().collect();
        }
        let mut scored: Vec<(i32, &QuickPickItem)> = self
            .items
            .iter()
            .filter_map(|item| {
                let best_label = fuzzy_score(q, &item.label);
                let best_desc = item
                    .description
                    .as_deref()
                    .and_then(|d| fuzzy_score(q, d).map(|s| s - 5));
                let score = match (best_label, best_desc) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    (Some(a), None) => Some(a),
                    (None, Some(b)) => Some(b),
                    (None, None) => None,
                }?;
                Some((score, item))
            })
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.label.cmp(&b.1.label)));
        scored.into_iter().map(|(_, item)| item).collect()
    }

    pub fn move_selection(&mut self, delta: isize) {
        let count = self.filtered_items().len();
        if count == 0 {
            self.selected_index = 0;
            return;
        }
        let next = (self.selected_index as isize + delta).rem_euclid(count as isize);
        self.selected_index = next as usize;
    }

    pub fn selected_item(&self) -> Option<QuickPickItem> {
        let filtered = self.filtered_items();
        filtered.get(self.selected_index).copied().cloned()
    }
}

/// VS Code-style fuzzy subsequence scorer rewarding prefixes, camelCase, path boundaries, and consecutive runs.
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i32> {
    let q_chars: Vec<char> = query.chars().map(|c| c.to_ascii_lowercase()).collect();
    if q_chars.is_empty() {
        return Some(0);
    }
    let c_orig: Vec<char> = candidate.chars().collect();
    let c_lower: Vec<char> = c_orig.iter().map(|c| c.to_ascii_lowercase()).collect();

    let mut score = 0i32;
    let mut qi = 0usize;
    let mut prev_match: Option<usize> = None;

    for (ci, &ch) in c_lower.iter().enumerate() {
        if qi < q_chars.len() && ch == q_chars[qi] {
            score += 10;
            if ci == 0 {
                score += 15;
            }
            if prev_match == Some(ci.saturating_sub(1)) && ci > 0 {
                score += 12;
            }
            if ci > 0 {
                let prev = c_orig[ci - 1];
                if prev == '/'
                    || prev == '\\'
                    || prev == '_'
                    || prev == '-'
                    || prev == ' '
                    || prev == '.'
                    || (prev.is_ascii_lowercase() && c_orig[ci].is_ascii_uppercase())
                {
                    score += 14;
                }
            }
            prev_match = Some(ci);
            qi += 1;
        }
    }

    if qi == q_chars.len() {
        // Mild preference for tighter / shorter candidates.
        Some(score - (c_orig.len() as i32 / 8))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_matcher_ranks_exact_and_camel_case_matches_first() {
        let mut qp = QuickPickModel::default();
        qp.open(
            "Run Command",
            vec![
                QuickPickItem {
                    id: "a".into(),
                    label: "View: Toggle Primary Side Bar".into(),
                    description: None,
                    category: QuickPickCategory::Command,
                },
                QuickPickItem {
                    id: "b".into(),
                    label: "Preferences: Color Theme".into(),
                    description: None,
                    category: QuickPickCategory::Command,
                },
            ],
        );
        qp.set_query("ctheme");
        let results = qp.filtered_items();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, "b");
    }
}
