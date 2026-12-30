//! Native Parallel SIMD Ripgrep Workspace Search & Replace mirroring
//! `src/vs/workbench/contrib/search/` & `src/vs/base/common/search.ts` (`ADR-0011`, `T034`, `T134`).
//!
//! Links BurntSushi's multi-threaded `ignore::WalkParallel`, `grep-regex`, `grep-searcher`, and
//! SIMD `memchr::memmem` directly in-process with zero external subprocess spawn or IPC overhead.

use grep_regex::RegexMatcherBuilder;
use grep_searcher::sinks::UTF8;
use grep_searcher::{BinaryDetection, SearcherBuilder};
use ignore::{WalkBuilder, WalkState};
use memchr::memmem;
use oxide_base::Uri;
use regex::RegexBuilder;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SearchError {
    #[error("invalid search pattern: {0}")]
    InvalidPattern(String),
    #[error("I/O error during replace: {0}")]
    Io(#[from] std::io::Error),
}

/// Parameters controlling workspace full-text / regex search and replace.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchQuery {
    pub pattern: String,
    pub case_sensitive: bool,
    pub use_regex: bool,
    pub whole_word: bool,
    #[serde(default)]
    pub preserve_case: bool,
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
            preserve_case: false,
            respect_gitignore: true,
            include_hidden: false,
            max_results: 2_000,
        }
    }
}

/// Exact 1:1 port of VS Code `buildReplaceStringWithCasePreserved` (`src/vs/base/common/search.ts`).
///
/// Preserves ALL-UPPERCASE, all-lowercase, TitleCase, camelCase, hyphen-separated (`kebab-case`),
/// and underscore-separated (`snake_case`) casing from `matched` onto `pattern`.
pub fn build_replace_string_with_case_preserved(matched: &str, pattern: &str) -> String {
    if matched.is_empty() || pattern.is_empty() {
        return pattern.to_string();
    }
    let has_hyphens = has_matching_delimiter_parts(matched, pattern, '-');
    let has_underscores = has_matching_delimiter_parts(matched, pattern, '_');
    if has_hyphens && !has_underscores {
        return preserve_case_delimited(matched, pattern, '-');
    } else if !has_hyphens && has_underscores {
        return preserve_case_delimited(matched, pattern, '_');
    }

    if matched.to_uppercase() == matched && matched.chars().any(|c| c.is_alphabetic()) {
        pattern.to_uppercase()
    } else if matched.to_lowercase() == matched && matched.chars().any(|c| c.is_alphabetic()) {
        pattern.to_lowercase()
    } else {
        let mut m_chars = matched.chars();
        let mut p_chars = pattern.chars();
        match (m_chars.next(), p_chars.next()) {
            (Some(mc), Some(pc)) if mc.is_uppercase() => {
                let mut out = pc.to_uppercase().to_string();
                out.push_str(p_chars.as_str());
                out
            }
            (Some(mc), Some(pc)) if mc.is_lowercase() => {
                let mut out = pc.to_lowercase().to_string();
                out.push_str(p_chars.as_str());
                out
            }
            _ => pattern.to_string(),
        }
    }
}

fn has_matching_delimiter_parts(matched: &str, pattern: &str, delim: char) -> bool {
    matched.contains(delim)
        && pattern.contains(delim)
        && matched.split(delim).count() == pattern.split(delim).count()
}

fn preserve_case_delimited(matched: &str, pattern: &str, delim: char) -> String {
    matched
        .split(delim)
        .zip(pattern.split(delim))
        .map(|(m_part, p_part)| build_replace_string_with_case_preserved(m_part, p_part))
        .collect::<Vec<_>>()
        .join(&delim.to_string())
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

/// Native Multi-Core SIMD Ripgrep workspace search and replace engine.
pub struct WorkspaceSearchService;

impl WorkspaceSearchService {
    /// Executes a multi-threaded `.gitignore`-aware Ripgrep search across `root` with
    /// zero external process spawning and SIMD fast-paths.
    pub fn search(root: &Path, query: &SearchQuery) -> Result<SearchResponse, SearchError> {
        let started = Instant::now();
        if query.pattern.is_empty() {
            return Ok(SearchResponse::default());
        }

        let matcher = Arc::new(
            RegexMatcherBuilder::new()
                .case_insensitive(!query.case_sensitive)
                .fixed_strings(!query.use_regex)
                .word(query.whole_word)
                .build(&query.pattern)
                .map_err(|e| SearchError::InvalidPattern(e.to_string()))?,
        );

        let highlight_re = Arc::new(build_highlight_regex(query)?);
        let fast_literal = (!query.use_regex && query.case_sensitive && !query.whole_word)
            .then(|| Arc::new(query.pattern.as_bytes().to_vec()));

        let threads = std::thread::available_parallelism()
            .map(|n| n.get().clamp(1, 8))
            .unwrap_or(4);

        let matches = Arc::new(Mutex::new(Vec::<SearchMatch>::new()));
        let match_count = Arc::new(AtomicUsize::new(0));
        let files_searched = Arc::new(AtomicUsize::new(0));
        let truncated = Arc::new(AtomicBool::new(false));
        let max_results = query.max_results.max(1);
        let root_buf = root.to_path_buf();

        let walker = WalkBuilder::new(root)
            .hidden(!query.include_hidden)
            .git_ignore(query.respect_gitignore)
            .git_global(query.respect_gitignore)
            .git_exclude(query.respect_gitignore)
            .threads(threads)
            .build_parallel();

        walker.run(|| {
            let matcher = Arc::clone(&matcher);
            let highlight_re = Arc::clone(&highlight_re);
            let fast_literal = fast_literal.clone();
            let matches = Arc::clone(&matches);
            let match_count = Arc::clone(&match_count);
            let files_searched = Arc::clone(&files_searched);
            let truncated = Arc::clone(&truncated);
            let root_buf = root_buf.clone();
            let mut searcher = SearcherBuilder::new()
                .binary_detection(BinaryDetection::quit(b'\x00'))
                .line_number(true)
                .build();

            Box::new(move |entry_res| {
                if match_count.load(Ordering::Relaxed) >= max_results {
                    truncated.store(true, Ordering::Relaxed);
                    return WalkState::Quit;
                }
                let Ok(entry) = entry_res else {
                    return WalkState::Continue;
                };
                if !entry.file_type().map(|ft| ft.is_file()).unwrap_or(false) {
                    return WalkState::Continue;
                }

                let path = entry.path().to_path_buf();
                files_searched.fetch_add(1, Ordering::Relaxed);
                let relative_path = path
                    .strip_prefix(&root_buf)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                let uri = Uri::file(&path);
                let mut local_matches = Vec::new();

                let _ = searcher.search_path(
                    &*matcher,
                    &path,
                    UTF8(|line_num, line| {
                        let cur = match_count.fetch_add(1, Ordering::Relaxed);
                        if cur >= max_results {
                            truncated.store(true, Ordering::Relaxed);
                            return Ok(false);
                        }
                        let clean_line = line.trim_end_matches(['\r', '\n']);
                        let spans: Vec<(u32, u32)> = if let Some(needle) = &fast_literal {
                            memmem::find_iter(clean_line.as_bytes(), needle.as_slice())
                                .map(|start| {
                                    let end = start + needle.len();
                                    let s = clean_line[..start].encode_utf16().count() as u32;
                                    let e =
                                        s + clean_line[start..end].encode_utf16().count() as u32;
                                    (s, e)
                                })
                                .collect()
                        } else {
                            highlight_re
                                .find_iter(clean_line)
                                .map(|m| {
                                    let s = clean_line[..m.start()].encode_utf16().count() as u32;
                                    let e =
                                        s + clean_line[m.start()..m.end()].encode_utf16().count()
                                            as u32;
                                    (s, e)
                                })
                                .collect()
                        };

                        local_matches.push(SearchMatch {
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

                if !local_matches.is_empty() {
                    if let Ok(mut guard) = matches.lock() {
                        guard.extend(local_matches);
                    }
                }
                WalkState::Continue
            })
        });

        let mut final_matches = matches
            .lock()
            .map(|mut g| std::mem::take(&mut *g))
            .unwrap_or_default();
        final_matches.sort_by(|a, b| {
            a.relative_path
                .cmp(&b.relative_path)
                .then_with(|| a.line.cmp(&b.line))
        });
        if final_matches.len() > max_results {
            final_matches.truncate(max_results);
            truncated.store(true, Ordering::Relaxed);
        }

        Ok(SearchResponse {
            matches: final_matches,
            files_searched: files_searched.load(Ordering::Relaxed),
            truncated: truncated.load(Ordering::Relaxed),
            duration_ms: started.elapsed().as_millis() as u64,
        })
    }

    /// Replaces all occurrences matching `query` with `replacement` across matched workspace files,
    /// supporting VS Code Regex capture groups and `preserve_case` casing semantics.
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
            let updated = if query.preserve_case {
                re.replace_all(&original, |caps: &regex::Captures| {
                    let matched = caps.get(0).map(|m| m.as_str()).unwrap_or("");
                    let expanded = if query.use_regex {
                        let mut buf = String::new();
                        caps.expand(replacement, &mut buf);
                        buf
                    } else {
                        replacement.to_string()
                    };
                    build_replace_string_with_case_preserved(matched, &expanded)
                })
                .into_owned()
            } else if query.use_regex {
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
        assert!(res.matches.iter().all(|m| m.relative_path == "main.rs"));

        let summary = WorkspaceSearchService::replace_all(tmp.path(), &query, "oxide_ready")
            .expect("replace");
        assert_eq!(summary.files_modified, 1);
        assert_eq!(summary.replacements_made, 2);

        let updated = std::fs::read_to_string(tmp.path().join("main.rs")).expect("read");
        assert!(updated.contains("fn oxide_ready()"));
    }

    #[test]
    fn vscode_preserve_case_replace_matches_all_casing_conventions() {
        assert_eq!(
            build_replace_string_with_case_preserved("FOO", "bar"),
            "BAR"
        );
        assert_eq!(
            build_replace_string_with_case_preserved("foo", "Bar"),
            "bar"
        );
        assert_eq!(
            build_replace_string_with_case_preserved("FooBar", "bazQux"),
            "BazQux"
        );
        assert_eq!(
            build_replace_string_with_case_preserved("fooBar", "BazQux"),
            "bazQux"
        );
        assert_eq!(
            build_replace_string_with_case_preserved("Foo-BAR", "baz-qux"),
            "Baz-QUX"
        );
        assert_eq!(
            build_replace_string_with_case_preserved("OLD_name", "new_val"),
            "NEW_val"
        );

        let tmp = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            tmp.path().join("sample.rs"),
            "const FOO: i32 = 1;\nstruct Foo;\nlet foo = 2;\n",
        )
        .expect("write");
        let mut q = SearchQuery::literal("foo");
        q.preserve_case = true;
        let sum = WorkspaceSearchService::replace_all(tmp.path(), &q, "bar").expect("replace");
        assert_eq!(sum.replacements_made, 3);
        let out = std::fs::read_to_string(tmp.path().join("sample.rs")).expect("read");
        assert_eq!(out, "const BAR: i32 = 1;\nstruct Bar;\nlet bar = 2;\n");
    }
}
