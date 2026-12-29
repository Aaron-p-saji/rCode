//! Native Ripgrep Workspace Search & Replace mirroring `src/vs/workbench/contrib/search/` (ADR-0011, T034).
//!
//! Links BurntSushi's `ignore`, `grep-regex`, and `grep-searcher` directly in Rust with zero external
//! subprocess spawn overhead.

use grep_regex::RegexMatcherBuilder;
use grep_searcher::sinks::UTF8;
use grep_searcher::{BinaryDetection, SearcherBuilder};
use ignore::WalkBuilder;
use oxide_base::Uri;
use regex::RegexBuilder;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Instant;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SearchError {
    #[error("invalid search pattern: {0}")]
    InvalidPattern(String),
    #[error("I/O error during replace: {0}")]
    Io(#[from] std::io::Error),
}

/// Parameters controlling workspace full-text / regex search.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchQuery {
    pub pattern: String,
    pub case_sensitive: bool,
    pub use_regex: bool,
    pub whole_word: bool,
    pub respect_gitignore: bool,
    pub include_hidden: bool,
    pub max_results: usize,
}

impl SearchQuery {
    pub fn literal(pattern: impl Into<String>) -> Self {
        Self {
            pattern: pattern.into(),
            case_sensitive: false,
            use_regex: false,
            whole_word: false,
            respect_gitignore: true,
            include_hidden: false,
            max_results: 2_000,
        }
    }
}

/// Single matching line inside a workspace file (0-based line, UTF-16 match column spans).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchMatch {
    pub uri: Uri,
    pub path: PathBuf,
    pub relative_path: String,
    pub line: u32,
    pub line_text: String,
    pub match_spans_utf16: Vec<(u32, u32)>,
}

/// Aggregated workspace search output.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    pub matches: Vec<SearchMatch>,
    pub files_searched: usize,
    pub truncated: bool,
    pub duration_ms: u64,
}

/// Summary returned by [`WorkspaceSearchService::replace_all`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplaceSummary {
    pub files_modified: usize,
    pub replacements_made: usize,
}

/// Native Ripgrep-powered workspace search and replace engine.
pub struct WorkspaceSearchService;

impl WorkspaceSearchService {
    /// Executes a `.gitignore`-aware Ripgrep search across `root`.
    pub fn search(root: &Path, query: &SearchQuery) -> Result<SearchResponse, SearchError> {
        let started = Instant::now();
        if query.pattern.is_empty() {
            return Ok(SearchResponse::default());
        }

        let matcher = RegexMatcherBuilder::new()
            .case_insensitive(!query.case_sensitive)
            .fixed_strings(!query.use_regex)
            .word(query.whole_word)
            .build(&query.pattern)
            .map_err(|e| SearchError::InvalidPattern(e.to_string()))?;

        let highlight_re = build_highlight_regex(query)?;

        let mut searcher = SearcherBuilder::new()
            .binary_detection(BinaryDetection::quit(b'\x00'))
            .line_number(true)
            .build();

        let walker = WalkBuilder::new(root)
            .hidden(!query.include_hidden)
            .git_ignore(query.respect_gitignore)
            .git_global(query.respect_gitignore)
            .git_exclude(query.respect_gitignore)
            .build();

        let mut matches = Vec::new();
        let mut files_searched = 0usize;
        let mut truncated = false;

        for entry in walker.flatten() {
            if matches.len() >= query.max_results {
                truncated = true;
                break;
            }
            if !entry.file_type().map(|ft| ft.is_file()).unwrap_or(false) {
                continue;
            }
            let path = entry.path().to_path_buf();
            files_searched += 1;
            let relative_path = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let uri = Uri::file(&path);

            let _ = searcher.search_path(
                &matcher,
                &path,
                UTF8(|line_num, line| {
                    if matches.len() >= query.max_results {
                        truncated = true;
                        return Ok(false);
                    }
                    let clean_line = line.trim_end_matches(['\r', '\n']);
                    let spans: Vec<(u32, u32)> = highlight_re
                        .find_iter(clean_line)
                        .map(|m| {
                            let s = clean_line[..m.start()].encode_utf16().count() as u32;
                            let e = s + clean_line[m.start()..m.end()].encode_utf16().count() as u32;
                            (s, e)
                        })
                        .collect();

                    matches.push(SearchMatch {
                        uri: uri.clone(),
                        path: path.clone(),
                        relative_path: relative_path.clone(),
                        line: line_num.saturating_sub(1) as u32,
                        line_text: clean_line.to_string(),
                        match_spans_utf16: spans,
                    });
                    Ok(true)
                }),
            );
        }

        Ok(SearchResponse {
            matches,
            files_searched,
            truncated,
            duration_ms: started.elapsed().as_millis() as u64,
        })
    }

    /// Replaces all occurrences matching `query` with `replacement` across matched workspace files.
    pub fn replace_all(
        root: &Path,
        query: &SearchQuery,
        replacement: &str,
    ) -> Result<ReplaceSummary, SearchError> {
        let search_res = Self::search(root, query)?;
        let re = build_highlight_regex(query)?;

        let mut unique_files = HashSet::new();
        for m in &search_res.matches {
            unique_files.insert(m.path.clone());
        }

        let mut files_modified = 0usize;
        let mut replacements_made = 0usize;

        for file_path in unique_files {
            let Ok(original) = std::fs::read_to_string(&file_path) else {
                continue;
            };
            let count = re.find_iter(&original).count();
            if count == 0 {
                continue;
            }
            let updated = if query.use_regex {
                re.replace_all(&original, replacement).into_owned()
            } else {
                re.replace_all(&original, regex::NoExpand(replacement))
                    .into_owned()
            };
            if updated != original {
                std::fs::write(&file_path, updated)?;
                files_modified += 1;
                replacements_made += count;
            }
        }

        Ok(ReplaceSummary {
            files_modified,
            replacements_made,
        })
    }
}

fn build_highlight_regex(query: &SearchQuery) -> Result<regex::Regex, SearchError> {
    let base = if query.use_regex {
        query.pattern.clone()
    } else {
        regex::escape(&query.pattern)
    };
    let pat = if query.whole_word {
        format!(r"\b(?:{base})\b")
    } else {
        base
    };
    RegexBuilder::new(&pat)
        .case_insensitive(!query.case_sensitive)
        .build()
        .map_err(|e| SearchError::InvalidPattern(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn searches_and_replaces_workspace_respecting_gitignore() {
        let tmp = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(tmp.path().join(".git")).expect("git marker");
        std::fs::write(tmp.path().join(".gitignore"), "ignored.txt\n").expect("gitignore");
        std::fs::write(tmp.path().join("ignored.txt"), "oxide_token\n").expect("ignored");
        std::fs::write(
            tmp.path().join("main.rs"),
            "fn oxide_token() {\n    let x = oxide_token;\n}\n",
        )
        .expect("main.rs");

        let query = SearchQuery::literal("oxide_token");
        let res = WorkspaceSearchService::search(tmp.path(), &query).expect("search");
        assert_eq!(res.matches.len(), 2);
        assert!(res
            .matches
            .iter()
            .all(|m| m.relative_path == "main.rs"));

        let summary =
            WorkspaceSearchService::replace_all(tmp.path(), &query, "oxide_ready").expect("replace");
        assert_eq!(summary.files_modified, 1);
        assert_eq!(summary.replacements_made, 2);

        let after = std::fs::read_to_string(tmp.path().join("main.rs")).expect("read");
        assert!(after.contains("oxide_ready") && !after.contains("oxide_token"));
    }
}
