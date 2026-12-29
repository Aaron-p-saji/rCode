//! Unified VS Code Quick Access Router (`Ctrl+P`, `>`, `:`, `@`, `#`, `?`) & Navigation History
//! modeled on `microsoft/vscode/src/vs/workbench/contrib/codeEditor/browser/quickaccess/`
//! and `src/vs/workbench/contrib/quickaccess/`.

use oxide_base::Uri;
use std::path::{Path, PathBuf};

/// Parsed mode prefix of a VS Code Quick Access input string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuickAccessMode {
    /// Default file picker (`Ctrl+P`).
    Files(String),
    /// Command Palette (`>` / `Ctrl+Shift+P`).
    Commands(String),
    /// Go to Line / Column (`:` / `Ctrl+G`).
    GotoLine(String),
    /// Go to Symbol in Active Editor (`@` / `Ctrl+Shift+O`).
    EditorSymbols(String),
    /// Go to Symbol in Workspace (`#` / `Ctrl+T`).
    WorkspaceSymbols(String),
    /// Quick Access Prefix Help (`?`).
    Help,
}

impl QuickAccessMode {
    /// Parses a live Quick Access query into its active VS Code provider mode.
    pub fn parse(raw: &str) -> Self {
        let trimmed = raw.trim_start();
        if let Some(rest) = trimmed.strip_prefix('>') {
            Self::Commands(rest.trim_start().to_string())
        } else if let Some(rest) = trimmed.strip_prefix(':') {
            Self::GotoLine(rest.trim().to_string())
        } else if let Some(rest) = trimmed.strip_prefix('@') {
            Self::EditorSymbols(rest.trim_start().to_string())
        } else if let Some(rest) = trimmed.strip_prefix('#') {
            Self::WorkspaceSymbols(rest.trim_start().to_string())
        } else if trimmed.starts_with('?') {
            Self::Help
        } else {
            Self::Files(trimmed.to_string())
        }
    }
}

/// Parsed `:line[:col]` target supporting positive and negative (from end) VS Code offsets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GotoLineTarget {
    pub line: u32,
    pub column: u32,
}

/// Parses `:42`, `:42:5`, `:-5` (negative offset from bottom of file) into a clamped 1-based coordinate.
pub fn parse_goto_line_query(query: &str, total_lines: u32) -> Option<GotoLineTarget> {
    let total = total_lines.max(1) as i64;
    let q = query.trim().trim_start_matches(':');
    if q.is_empty() {
        return None;
    }
    let mut parts = q.split([':', ',', ' ']).filter(|s| !s.is_empty());
    let line_raw: i64 = parts.next()?.parse().ok()?;
    let col_raw: u32 = parts
        .next()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(1)
        .max(1);

    let resolved_line = if line_raw < 0 {
        (total + line_raw + 1).clamp(1, total) as u32
    } else {
        line_raw.clamp(1, total) as u32
    };

    Some(GotoLineTarget {
        line: resolved_line,
        column: col_raw,
    })
}

/// Extracted document/workspace symbol for `@` Go to Symbol, `#` Workspace Symbols, Outline & Breadcrumbs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineSymbol {
    pub name: String,
    pub kind_tag: &'static str,
    pub line: u32,
    pub detail: String,
}

/// Fast, allocation-light symbol extractor supporting Rust, TypeScript/JS, Python, Go, C/C++, and Markdown.
pub fn extract_document_symbols(text: &str) -> Vec<OutlineSymbol> {
    let mut symbols = Vec::new();
    for (idx, raw_line) in text.lines().enumerate() {
        let line_no = idx as u32 + 1;
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with("//") || trimmed.starts_with("/*") {
            continue;
        }

        // Markdown headings (`# Heading`, `## Subheading`)
        if trimmed.starts_with('#') {
            let hashes = trimmed.chars().take_while(|c| *c == '#').count();
            if hashes <= 6 {
                let heading = trimmed[hashes..].trim();
                if !heading.is_empty() {
                    symbols.push(OutlineSymbol {
                        name: heading.to_string(),
                        kind_tag: "H",
                        line: line_no,
                        detail: format!("Heading H{hashes}"),
                    });
                    continue;
                }
            }
        }

        // Strip common visibility/async prefixes
        let mut s = trimmed;
        for prefix in [
            "pub(crate) ",
            "pub(super) ",
            "pub ",
            "export default ",
            "export ",
            "async ",
            "unsafe ",
            "default ",
            "abstract ",
            "static ",
        ] {
            if let Some(rest) = s.strip_prefix(prefix) {
                s = rest.trim_start();
            }
        }

        let candidates: [(&str, &str, &str); 10] = [
            ("fn ", "fn", "function"),
            ("struct ", "st", "struct"),
            ("enum ", "en", "enum"),
            ("trait ", "tr", "trait"),
            ("impl ", "im", "impl"),
            ("mod ", "md", "module"),
            ("function ", "fn", "function"),
            ("class ", "cl", "class"),
            ("interface ", "if", "interface"),
            ("def ", "fn", "function"),
        ];

        for (kw, tag, detail) in candidates {
            if let Some(rest) = s.strip_prefix(kw) {
                let name = extract_symbol_ident(rest);
                if !name.is_empty() {
                    symbols.push(OutlineSymbol {
                        name,
                        kind_tag: tag,
                        line: line_no,
                        detail: detail.to_string(),
                    });
                }
                break;
            }
        }
    }
    symbols
}

fn extract_symbol_ident(rest: &str) -> String {
    let trimmed = rest.trim_start();
    // Skip leading generic parameters on `impl<T> Foo`
    let after_generics = if trimmed.starts_with('<') {
        trimmed
            .find('>')
            .map(|i| trimmed[i + 1..].trim_start())
            .unwrap_or(trimmed)
    } else {
        trimmed
    };
    after_generics
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == ':' || *c == '-')
        .collect()
}

/// Scans up to `max_files` workspace source files for `#` Workspace Symbols matching `query`.
pub fn search_workspace_symbols(
    files: &[PathBuf],
    workspace_root: &Path,
    query: &str,
    max_results: usize,
) -> Vec<(PathBuf, String, OutlineSymbol)> {
    let q_lower = query.to_lowercase();
    let mut results = Vec::new();
    for path in files.iter().take(120) {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(
            ext.as_str(),
            "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "go" | "md" | "c" | "cpp" | "h"
        ) {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(path) else {
            continue;
        };
        if content.len() > 256 * 1024 {
            continue;
        }
        let rel = path
            .strip_prefix(workspace_root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        for sym in extract_document_symbols(&content) {
            if q_lower.is_empty() || sym.name.to_lowercase().contains(&q_lower) {
                results.push((path.clone(), rel.clone(), sym));
                if results.len() >= max_results {
                    return results;
                }
            }
        }
    }
    results
}

/// Recorded editor location for VS Code Back (`Alt+Left`) / Forward (`Alt+Right`) navigation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavigationLocation {
    pub uri: Uri,
    pub line: u32,
}

/// VS Code-style bounded navigation history stack (`historyService.ts`).
#[derive(Debug, Default)]
pub struct NavigationHistory {
    entries: Vec<NavigationLocation>,
    cursor: Option<usize>,
}

impl NavigationHistory {
    pub fn record(&mut self, uri: Uri, line: u32) {
        let loc = NavigationLocation { uri, line };
        if let Some(idx) = self.cursor {
            if self.entries.get(idx) == Some(&loc) {
                return;
            }
            self.entries.truncate(idx + 1);
        }
        self.entries.push(loc);
        if self.entries.len() > 64 {
            let overflow = self.entries.len() - 64;
            self.entries.drain(0..overflow);
        }
        self.cursor = Some(self.entries.len() - 1);
    }

    pub fn can_go_back(&self) -> bool {
        self.cursor.is_some_and(|i| i > 0)
    }

    pub fn can_go_forward(&self) -> bool {
        self.cursor.is_some_and(|i| i + 1 < self.entries.len())
    }

    pub fn go_back(&mut self) -> Option<NavigationLocation> {
        let idx = self.cursor?;
        if idx == 0 {
            return None;
        }
        let next = idx - 1;
        self.cursor = Some(next);
        self.entries.get(next).cloned()
    }

    pub fn go_forward(&mut self) -> Option<NavigationLocation> {
        let idx = self.cursor?;
        if idx + 1 >= self.entries.len() {
            return None;
        }
        let next = idx + 1;
        self.cursor = Some(next);
        self.entries.get(next).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_access_mode_parses_all_vscode_prefixes() {
        assert_eq!(
            QuickAccessMode::parse("main.rs"),
            QuickAccessMode::Files("main.rs".into())
        );
        assert_eq!(
            QuickAccessMode::parse("> theme"),
            QuickAccessMode::Commands("theme".into())
        );
        assert_eq!(
            QuickAccessMode::parse(":42:8"),
            QuickAccessMode::GotoLine("42:8".into())
        );
        assert_eq!(
            QuickAccessMode::parse("@render"),
            QuickAccessMode::EditorSymbols("render".into())
        );
        assert_eq!(
            QuickAccessMode::parse("#Workbench"),
            QuickAccessMode::WorkspaceSymbols("Workbench".into())
        );
        assert_eq!(QuickAccessMode::parse("?"), QuickAccessMode::Help);
    }

    #[test]
    fn goto_line_parses_positive_negative_and_column() {
        assert_eq!(
            parse_goto_line_query("42:7", 100),
            Some(GotoLineTarget {
                line: 42,
                column: 7
            })
        );
        assert_eq!(
            parse_goto_line_query("-1", 100),
            Some(GotoLineTarget {
                line: 100,
                column: 1
            })
        );
        assert_eq!(
            parse_goto_line_query("999", 50),
            Some(GotoLineTarget {
                line: 50,
                column: 1
            })
        );
    }

    #[test]
    fn extracts_rust_ts_and_markdown_symbols() {
        let src = "# OxideCode\npub struct Workbench {}\npub async fn start_lsp() {}\nexport class EditorView {}\n";
        let syms = extract_document_symbols(src);
        assert_eq!(syms.len(), 4);
        assert_eq!(syms[0].name, "OxideCode");
        assert_eq!(syms[0].kind_tag, "H");
        assert_eq!(syms[1].name, "Workbench");
        assert_eq!(syms[2].name, "start_lsp");
        assert_eq!(syms[3].name, "EditorView");
    }

    #[test]
    fn navigation_history_back_forward_and_branch_truncate_work() {
        let mut h = NavigationHistory::default();
        let a = Uri::parse("file:///a.rs").expect("uri a");
        let b = Uri::parse("file:///b.rs").expect("uri b");
        let c = Uri::parse("file:///c.rs").expect("uri c");
        h.record(a.clone(), 1);
        h.record(b.clone(), 10);
        assert!(h.can_go_back());
        assert!(!h.can_go_forward());

        assert_eq!(h.go_back().map(|l| (l.uri, l.line)), Some((a.clone(), 1)));
        assert!(h.can_go_forward());
        assert_eq!(
            h.go_forward().map(|l| (l.uri, l.line)),
            Some((b.clone(), 10))
        );

        // Go back then visit C -> forward history B is truncated
        let _ = h.go_back();
        h.record(c.clone(), 20);
        assert!(!h.can_go_forward());
        assert_eq!(h.go_back().map(|l| l.uri), Some(a));
    }
}
