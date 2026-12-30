//! Native Built-In GitLens Pro Engine (`crates/oxide-workbench/src/contrib/git_pro.rs`, T126).
//!
//! Delivers full GitLens Pro workflows natively in `#![forbid(unsafe_code)]` Rust with zero
//! Node.js extension overhead and zero license/paywall gates:
//! - True multi-lane topological DAG Commit Graph (`compute_graph_lanes`) with branch/remote/tag pills
//! - Commit Inspector (`--numstat` + `--name-status` + instant parent..commit Side-by-Side Diff)
//! - Per-line Git Blame & Age Heatmap (`git blame --line-porcelain` -> normalized `0.0..=1.0` heat)
//! - Rename-aware File History (`--follow`) & Cursor Line History (`-L`)
//! - Stashes (list / push / apply / pop / drop), Tags, Remotes & Worktrees
//! - Search & Compare References (`base..head` commits + file diffs)
//! - Contributor Insights (commit counts, shares & recency)
//! - Pull, Push, Fetch, Cherry-Pick, Revert, Merge, Branch Delete & Checkout

use crate::contrib::git::GitError;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const FIELD_SEP: char = '\x1f';
const RECORD_SEP: char = '\x1e';

/// Kind of ref decoration attached to a commit node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GitRefKind {
    HeadBranch,
    HeadDetached,
    LocalBranch,
    RemoteBranch,
    Tag,
}

/// Parsed ref pill rendered alongside a commit in the Commit Graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitRefBadge {
    pub name: String,
    pub kind: GitRefKind,
}

/// Directed visual rail edge connecting a commit row to its parent row's lane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphEdge {
    pub from_lane: usize,
    pub to_lane: usize,
    pub color_index: usize,
    pub is_merge_edge: bool,
}

/// Single commit row with precomputed multi-lane DAG coordinates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitGraphRow {
    pub sha: String,
    pub short_sha: String,
    pub parents: Vec<String>,
    pub author: String,
    pub author_email: String,
    pub timestamp: i64,
    pub relative_time: String,
    pub subject: String,
    pub refs: Vec<GitRefBadge>,
    pub is_head: bool,
    pub lane: usize,
    pub color_index: usize,
    /// Active lanes continuing uninterrupted vertically through this row `(lane_idx, color_idx)`.
    pub pass_through_lanes: Vec<(usize, usize)>,
    /// Duplicate lanes converging into this commit node from above `(from_lane, color_idx)`.
    pub incoming_merges: Vec<(usize, usize)>,
    /// Outgoing edges down to parent lanes on the row below.
    pub outgoing_edges: Vec<GraphEdge>,
}

/// Complete computed Commit Graph payload for both the SCM sidebar Graph and Full-Screen Graph tab.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitGraphData {
    pub rows: Vec<CommitGraphRow>,
    pub max_lanes: usize,
    pub head_sha: Option<String>,
}

/// Per-file diff summary inside a commit or ref comparison.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitFileStat {
    pub status: String,
    pub path: String,
    pub additions: usize,
    pub deletions: usize,
}

/// Full details for an inspected commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitDetail {
    pub sha: String,
    pub short_sha: String,
    pub parents: Vec<String>,
    pub author: String,
    pub author_email: String,
    pub date_iso: String,
    pub relative_time: String,
    pub subject: String,
    pub body: String,
    pub files: Vec<CommitFileStat>,
    pub total_additions: usize,
    pub total_deletions: usize,
}

/// Per-line Git Blame & Heatmap annotation for an open source file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlameLineInfo {
    pub line: u32,
    pub sha: String,
    pub short_sha: String,
    pub author: String,
    pub author_email: String,
    pub author_time: i64,
    pub relative_time: String,
    pub summary: String,
    pub is_uncommitted: bool,
    /// Normalized age heat (`0.0` oldest in file -> `1.0` hottest/most recent in file).
    pub heat: f32,
}

/// Complete blame map for a single file path.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FileBlameMap {
    pub rel_path: String,
    pub lines: Vec<BlameLineInfo>,
}

impl FileBlameMap {
    /// Looks up 1-based line blame info in O(1).
    pub fn line_info(&self, line_1based: u32) -> Option<&BlameLineInfo> {
        let idx = line_1based.checked_sub(1)? as usize;
        self.lines.get(idx)
    }
}

/// Git stash record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StashEntry {
    pub index: usize,
    pub selector: String,
    pub short_sha: String,
    pub relative_time: String,
    pub message: String,
}

/// Git tag metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitTagInfo {
    pub name: String,
    pub short_sha: String,
    pub subject: String,
    pub relative_time: String,
}

/// Git remote endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitRemoteInfo {
    pub name: String,
    pub fetch_url: String,
    pub push_url: String,
}

/// Git worktree descriptor (GitLens Pro feature).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitWorktreeInfo {
    pub path: String,
    pub head_short: String,
    pub branch: String,
    pub is_bare: bool,
    pub is_main: bool,
}

/// Result of comparing two refs (`base_ref..head_ref`) in GitLens Pro Search & Compare.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefComparison {
    pub base_ref: String,
    pub head_ref: String,
    pub commits: Vec<CommitGraphRow>,
    pub files: Vec<CommitFileStat>,
    pub total_additions: usize,
    pub total_deletions: usize,
}

/// Contributor leaderboard row for GitLens Pro Insights.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContributorStat {
    pub name: String,
    pub email: String,
    pub commits: usize,
    pub share_pct: f32,
    pub latest_time: i64,
    pub latest_relative: String,
}

/// Lightweight raw commit tuple before DAG lane computation.
#[derive(Debug, Clone)]
struct RawCommit {
    sha: String,
    short_sha: String,
    parents: Vec<String>,
    author: String,
    author_email: String,
    timestamp: i64,
    relative_time: String,
    subject: String,
    refs: Vec<GitRefBadge>,
}

/// Native Rust GitLens Pro engine bound to a Git repository root.
#[derive(Debug, Clone)]
pub struct GitProService {
    repo_root: PathBuf,
}

impl GitProService {
    /// Discovers the enclosing Git repository root from `start_dir`.
    pub fn discover(start_dir: &Path) -> Option<Self> {
        let output = Command::new("git")
            .args(["rev-parse", "--show-toplevel"])
            .current_dir(start_dir)
            .stdin(Stdio::null())
            .env("GIT_TERMINAL_PROMPT", "0")
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let root_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if root_str.is_empty() {
            None
        } else {
            Some(Self {
                repo_root: PathBuf::from(root_str),
            })
        }
    }

    pub fn from_root(repo_root: PathBuf) -> Self {
        Self { repo_root }
    }

    pub fn repo_root(&self) -> &Path {
        &self.repo_root
    }

    /// Loads the topological multi-lane Commit Graph across all branches/tags/remotes.
    pub fn load_commit_graph(
        &self,
        limit: usize,
        search_filter: Option<&str>,
    ) -> Result<GitGraphData, GitError> {
        let head_sha = self
            .run_git(&["rev-parse", "HEAD"])
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let limit_str = limit.clamp(1, 1000).to_string();
        let fmt = format!(
            "--format={RECORD_SEP}%H{FIELD_SEP}%h{FIELD_SEP}%P{FIELD_SEP}%an{FIELD_SEP}%ae{FIELD_SEP}%at{FIELD_SEP}%ar{FIELD_SEP}%s{FIELD_SEP}%D"
        );
        let mut args: Vec<String> = vec![
            "log".into(),
            "--all".into(),
            "--topo-order".into(),
            "-n".into(),
            limit_str,
            "--decorate=short".into(),
            fmt,
        ];
        let trimmed_filter = search_filter.map(str::trim).filter(|s| !s.is_empty());
        let raw_out = match self.run_git_owned(&args) {
            Ok(out) => out,
            Err(_) => {
                // Unborn repo (0 commits) returns empty graph cleanly.
                return Ok(GitGraphData {
                    rows: Vec::new(),
                    max_lanes: 1,
                    head_sha: None,
                });
            }
        };

        let mut raw_commits = parse_raw_commits(&raw_out);
        if let Some(q) = trimmed_filter {
            let ql = q.to_ascii_lowercase();
            raw_commits.retain(|c| {
                c.subject.to_ascii_lowercase().contains(&ql)
                    || c.author.to_ascii_lowercase().contains(&ql)
                    || c.sha.to_ascii_lowercase().starts_with(&ql)
                    || c.short_sha.to_ascii_lowercase().contains(&ql)
                    || c.refs
                        .iter()
                        .any(|r| r.name.to_ascii_lowercase().contains(&ql))
            });
        }
        // Preserve argument vector usage check clarity
        args.clear();

        Ok(compute_graph_lanes(raw_commits, head_sha))
    }

    /// Inspects a single commit's full message, parents, and per-file `--numstat` + `--name-status`.
    pub fn inspect_commit(&self, sha: &str) -> Result<CommitDetail, GitError> {
        let meta_fmt = format!(
            "--format=%H{FIELD_SEP}%h{FIELD_SEP}%P{FIELD_SEP}%an{FIELD_SEP}%ae{FIELD_SEP}%ai{FIELD_SEP}%ar{FIELD_SEP}%s{FIELD_SEP}%b"
        );
        let meta_out = self.run_git(&["show", "-s", &meta_fmt, sha])?;
        let parts: Vec<&str> = meta_out.split(FIELD_SEP).collect();
        if parts.len() < 8 {
            return Err(GitError::CommandFailed(format!(
                "unable to parse commit metadata for {sha}"
            )));
        }

        let parents: Vec<String> = parts[2]
            .split_whitespace()
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        let body = parts.get(8).copied().unwrap_or("").trim().to_string();

        // Status per path (`M`, `A`, `D`, `R100`, etc.)
        let status_out = self
            .run_git(&[
                "diff-tree",
                "--no-commit-id",
                "--name-status",
                "-r",
                "--root",
                sha,
            ])
            .unwrap_or_default();
        let mut status_map: HashMap<String, String> = HashMap::new();
        for line in status_out.lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() >= 2 {
                let code = cols[0].chars().next().unwrap_or('M').to_string();
                let path = cols.last().copied().unwrap_or("").to_string();
                if !path.is_empty() {
                    status_map.insert(path, code);
                }
            }
        }

        // Line additions & deletions per path
        let numstat_out = self
            .run_git(&[
                "diff-tree",
                "--no-commit-id",
                "--numstat",
                "-r",
                "--root",
                sha,
            ])
            .unwrap_or_default();
        let mut files = Vec::new();
        let mut total_additions = 0usize;
        let mut total_deletions = 0usize;
        for line in numstat_out.lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 3 {
                continue;
            }
            let add = cols[0].trim().parse::<usize>().unwrap_or(0);
            let del = cols[1].trim().parse::<usize>().unwrap_or(0);
            let path = cols[2].trim().to_string();
            let status = status_map
                .get(&path)
                .cloned()
                .unwrap_or_else(|| "M".to_string());
            total_additions += add;
            total_deletions += del;
            files.push(CommitFileStat {
                status,
                path,
                additions: add,
                deletions: del,
            });
        }

        Ok(CommitDetail {
            sha: parts[0].trim().to_string(),
            short_sha: parts[1].trim().to_string(),
            parents,
            author: parts[3].trim().to_string(),
            author_email: parts[4].trim().to_string(),
            date_iso: parts[5].trim().to_string(),
            relative_time: parts[6].trim().to_string(),
            subject: parts[7].trim().to_string(),
            body,
            files,
            total_additions,
            total_deletions,
        })
    }

    /// Reads file contents at a specific commit revision (returns empty string if added/absent).
    pub fn file_at_commit(&self, rev: &str, rel_path: &str) -> String {
        let normalized = rel_path.replace('\\', "/");
        let spec = format!("{rev}:{normalized}");
        self.run_git(&["show", &spec]).unwrap_or_default()
    }

    /// Returns `(parent_content, commit_content)` for opening a Side-by-Side Diff of a commit file.
    pub fn commit_file_diff_pair(&self, sha: &str, rel_path: &str) -> (String, String) {
        let parent_rev = format!("{sha}^");
        let old_text = self.file_at_commit(&parent_rev, rel_path);
        let new_text = self.file_at_commit(sha, rel_path);
        (old_text, new_text)
    }

    /// Computes full per-line Git Blame & normalized age heatmap for a repository-relative path.
    pub fn blame_file(&self, rel_path: &str) -> Result<FileBlameMap, GitError> {
        let normalized = rel_path.replace('\\', "/");
        let out = self.run_git(&["blame", "--line-porcelain", "--", &normalized])?;
        let now_ts = current_unix_timestamp();
        let lines = parse_blame_porcelain(&out, now_ts);
        Ok(FileBlameMap {
            rel_path: normalized,
            lines,
        })
    }

    /// Loads rename-aware File History (`git log --follow`) for a repository-relative path.
    pub fn file_history(
        &self,
        rel_path: &str,
        limit: usize,
    ) -> Result<Vec<CommitGraphRow>, GitError> {
        let normalized = rel_path.replace('\\', "/");
        let limit_str = limit.clamp(1, 300).to_string();
        let fmt = format!(
            "--format={RECORD_SEP}%H{FIELD_SEP}%h{FIELD_SEP}%P{FIELD_SEP}%an{FIELD_SEP}%ae{FIELD_SEP}%at{FIELD_SEP}%ar{FIELD_SEP}%s{FIELD_SEP}%D"
        );
        let out = self.run_git(&[
            "log",
            "--follow",
            "-n",
            &limit_str,
            "--decorate=short",
            &fmt,
            "--",
            &normalized,
        ])?;
        let raw = parse_raw_commits(&out);
        Ok(compute_graph_lanes(raw, None).rows)
    }

    /// Loads GitLens Line History (`git log -L <line>,<line>:<file>`) for a specific 1-based line.
    pub fn line_history(
        &self,
        rel_path: &str,
        line_1based: u32,
        limit: usize,
    ) -> Result<Vec<CommitGraphRow>, GitError> {
        let normalized = rel_path.replace('\\', "/");
        let line = line_1based.max(1);
        let range_spec = format!("{line},{line}:{normalized}");
        let limit_str = limit.clamp(1, 100).to_string();
        let fmt = format!(
            "--format={RECORD_SEP}%H{FIELD_SEP}%h{FIELD_SEP}%P{FIELD_SEP}%an{FIELD_SEP}%ae{FIELD_SEP}%at{FIELD_SEP}%ar{FIELD_SEP}%s{FIELD_SEP}%D"
        );
        let out = self.run_git(&[
            "log",
            "-L",
            &range_spec,
            "--no-patch",
            "-n",
            &limit_str,
            "--decorate=short",
            &fmt,
        ])?;
        let raw = parse_raw_commits(&out);
        Ok(compute_graph_lanes(raw, None).rows)
    }

    /// Lists all Git stashes.
    pub fn list_stashes(&self) -> Result<Vec<StashEntry>, GitError> {
        let fmt = format!("--format=%gd{FIELD_SEP}%h{FIELD_SEP}%ar{FIELD_SEP}%gs");
        let out = self.run_git(&["stash", "list", &fmt])?;
        let mut entries = Vec::new();
        for (idx, line) in out.lines().enumerate() {
            let parts: Vec<&str> = line.split(FIELD_SEP).collect();
            if parts.len() < 4 {
                continue;
            }
            entries.push(StashEntry {
                index: idx,
                selector: parts[0].trim().to_string(),
                short_sha: parts[1].trim().to_string(),
                relative_time: parts[2].trim().to_string(),
                message: parts[3].trim().to_string(),
            });
        }
        Ok(entries)
    }

    pub fn stash_push(&self, message: &str, include_untracked: bool) -> Result<String, GitError> {
        let mut args = vec!["stash", "push"];
        if include_untracked {
            args.push("-u");
        }
        let trimmed = message.trim();
        if !trimmed.is_empty() {
            args.push("-m");
            args.push(trimmed);
        }
        self.run_git(&args)
    }

    pub fn stash_apply(&self, selector: &str) -> Result<String, GitError> {
        self.run_git(&["stash", "apply", selector])
    }

    pub fn stash_pop(&self, selector: &str) -> Result<String, GitError> {
        self.run_git(&["stash", "pop", selector])
    }

    pub fn stash_drop(&self, selector: &str) -> Result<String, GitError> {
        self.run_git(&["stash", "drop", selector])
    }

    /// Lists all Git tags sorted newest first.
    pub fn list_tags(&self) -> Result<Vec<GitTagInfo>, GitError> {
        let fmt = format!(
            "--format=%(refname:short){FIELD_SEP}%(objectname:short){FIELD_SEP}%(contents:subject){FIELD_SEP}%(creatordate:relative)"
        );
        let out = self.run_git(&["tag", "--sort=-creatordate", &fmt])?;
        let mut tags = Vec::new();
        for line in out.lines() {
            let parts: Vec<&str> = line.split(FIELD_SEP).collect();
            if parts.len() < 4 {
                continue;
            }
            let name = parts[0].trim();
            if name.is_empty() {
                continue;
            }
            tags.push(GitTagInfo {
                name: name.to_string(),
                short_sha: parts[1].trim().to_string(),
                subject: parts[2].trim().to_string(),
                relative_time: parts[3].trim().to_string(),
            });
        }
        Ok(tags)
    }

    pub fn create_tag(&self, name: &str, target_rev: Option<&str>) -> Result<(), GitError> {
        let trimmed = name.trim();
        if trimmed.is_empty() || trimmed.contains(' ') {
            return Err(GitError::CommandFailed(format!(
                "invalid tag name: '{trimmed}'"
            )));
        }
        if let Some(rev) = target_rev {
            self.run_git(&["tag", trimmed, rev])?;
        } else {
            self.run_git(&["tag", trimmed])?;
        }
        Ok(())
    }

    pub fn delete_tag(&self, name: &str) -> Result<(), GitError> {
        self.run_git(&["tag", "-d", name])?;
        Ok(())
    }

    /// Lists configured Git remotes with fetch & push URLs.
    pub fn list_remotes(&self) -> Result<Vec<GitRemoteInfo>, GitError> {
        let out = self.run_git(&["remote", "-v"])?;
        let mut by_name: HashMap<String, (String, String)> = HashMap::new();
        for line in out.lines() {
            let mut ws = line.split_whitespace();
            let Some(name) = ws.next() else { continue };
            let Some(url) = ws.next() else { continue };
            let kind = ws.next().unwrap_or("(fetch)");
            let entry = by_name
                .entry(name.to_string())
                .or_insert_with(|| (url.to_string(), url.to_string()));
            if kind.contains("push") {
                entry.1 = url.to_string();
            } else {
                entry.0 = url.to_string();
            }
        }
        let mut list: Vec<GitRemoteInfo> = by_name
            .into_iter()
            .map(|(name, (fetch_url, push_url))| GitRemoteInfo {
                name,
                fetch_url,
                push_url,
            })
            .collect();
        list.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(list)
    }

    /// Lists active Git worktrees (GitLens Pro Worktrees view).
    pub fn list_worktrees(&self) -> Result<Vec<GitWorktreeInfo>, GitError> {
        let out = self.run_git(&["worktree", "list", "--porcelain"])?;
        let mut list = Vec::new();
        let mut cur_path = String::new();
        let mut cur_head = String::new();
        let mut cur_branch = String::new();
        let mut cur_bare = false;

        let flush = |list: &mut Vec<GitWorktreeInfo>,
                     path: &mut String,
                     head: &mut String,
                     branch: &mut String,
                     bare: &mut bool| {
            if !path.is_empty() {
                let is_main = list.is_empty();
                let short = if head.len() >= 7 {
                    head[..7].to_string()
                } else {
                    head.clone()
                };
                list.push(GitWorktreeInfo {
                    path: std::mem::take(path),
                    head_short: short,
                    branch: if branch.is_empty() {
                        "(detached)".to_string()
                    } else {
                        std::mem::take(branch)
                    },
                    is_bare: *bare,
                    is_main,
                });
                head.clear();
                *bare = false;
            }
        };

        for line in out.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                flush(
                    &mut list,
                    &mut cur_path,
                    &mut cur_head,
                    &mut cur_branch,
                    &mut cur_bare,
                );
            } else if let Some(p) = trimmed.strip_prefix("worktree ") {
                cur_path = p.to_string();
            } else if let Some(h) = trimmed.strip_prefix("HEAD ") {
                cur_head = h.to_string();
            } else if let Some(b) = trimmed.strip_prefix("branch ") {
                cur_branch = b.strip_prefix("refs/heads/").unwrap_or(b).to_string();
            } else if trimmed == "bare" {
                cur_bare = true;
            }
        }
        flush(
            &mut list,
            &mut cur_path,
            &mut cur_head,
            &mut cur_branch,
            &mut cur_bare,
        );
        Ok(list)
    }

    pub fn add_worktree(&self, target_path: &str, branch: &str) -> Result<String, GitError> {
        let p = target_path.trim();
        let b = branch.trim();
        if p.is_empty() || b.is_empty() {
            return Err(GitError::CommandFailed(
                "worktree path and branch are required".into(),
            ));
        }
        self.run_git(&["worktree", "add", p, b])
    }

    pub fn remove_worktree(&self, target_path: &str) -> Result<String, GitError> {
        self.run_git(&["worktree", "remove", target_path])
    }

    /// Compares two branches, tags, or commits (`base_ref..head_ref`) with commits & changed files.
    pub fn compare_refs(&self, base_ref: &str, head_ref: &str) -> Result<RefComparison, GitError> {
        let base = base_ref.trim();
        let head = head_ref.trim();
        if base.is_empty() || head.is_empty() {
            return Err(GitError::CommandFailed(
                "base and head refs cannot be empty".into(),
            ));
        }
        let range = format!("{base}..{head}");
        let fmt = format!(
            "--format={RECORD_SEP}%H{FIELD_SEP}%h{FIELD_SEP}%P{FIELD_SEP}%an{FIELD_SEP}%ae{FIELD_SEP}%at{FIELD_SEP}%ar{FIELD_SEP}%s{FIELD_SEP}%D"
        );
        let log_out = self.run_git(&["log", "--topo-order", "-n", "120", &fmt, &range])?;
        let commits = compute_graph_lanes(parse_raw_commits(&log_out), None).rows;

        let status_out = self
            .run_git(&["diff", "--name-status", &range])
            .unwrap_or_default();
        let mut status_map: HashMap<String, String> = HashMap::new();
        for line in status_out.lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() >= 2 {
                let code = cols[0].chars().next().unwrap_or('M').to_string();
                let path = cols.last().copied().unwrap_or("").to_string();
                if !path.is_empty() {
                    status_map.insert(path, code);
                }
            }
        }

        let numstat_out = self
            .run_git(&["diff", "--numstat", &range])
            .unwrap_or_default();
        let mut files = Vec::new();
        let mut total_additions = 0usize;
        let mut total_deletions = 0usize;
        for line in numstat_out.lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 3 {
                continue;
            }
            let add = cols[0].trim().parse::<usize>().unwrap_or(0);
            let del = cols[1].trim().parse::<usize>().unwrap_or(0);
            let path = cols[2].trim().to_string();
            let status = status_map
                .get(&path)
                .cloned()
                .unwrap_or_else(|| "M".to_string());
            total_additions += add;
            total_deletions += del;
            files.push(CommitFileStat {
                status,
                path,
                additions: add,
                deletions: del,
            });
        }

        Ok(RefComparison {
            base_ref: base.to_string(),
            head_ref: head.to_string(),
            commits,
            files,
            total_additions,
            total_deletions,
        })
    }

    /// Computes GitLens Pro Contributor Insights directly from `git log` (never blocks on stdin).
    pub fn contributor_stats(&self, limit: usize) -> Result<Vec<ContributorStat>, GitError> {
        let fmt = format!("--format=%an{FIELD_SEP}%ae{FIELD_SEP}%at");
        let out = self.run_git(&["log", "--all", &fmt]).unwrap_or_default();
        let now_ts = current_unix_timestamp();

        let mut agg: HashMap<String, (String, String, usize, i64)> = HashMap::new();
        let mut total_commits = 0usize;
        for line in out.lines() {
            let parts: Vec<&str> = line.split(FIELD_SEP).collect();
            if parts.len() < 3 {
                continue;
            }
            let name = parts[0].trim();
            let email = parts[1].trim();
            let ts = parts[2].trim().parse::<i64>().unwrap_or(0);
            if name.is_empty() {
                continue;
            }
            total_commits += 1;
            let key = email.to_ascii_lowercase();
            let entry = agg
                .entry(key)
                .or_insert_with(|| (name.to_string(), email.to_string(), 0, ts));
            entry.2 += 1;
            if ts > entry.3 {
                entry.3 = ts;
            }
        }

        let mut list: Vec<ContributorStat> = agg
            .into_values()
            .map(|(name, email, commits, latest_time)| {
                let share_pct = if total_commits > 0 {
                    (commits as f32 / total_commits as f32) * 100.0
                } else {
                    0.0
                };
                ContributorStat {
                    name,
                    email,
                    commits,
                    share_pct,
                    latest_time,
                    latest_relative: format_relative_time(latest_time, now_ts),
                }
            })
            .collect();
        list.sort_by(|a, b| b.commits.cmp(&a.commits).then_with(|| a.name.cmp(&b.name)));
        list.truncate(limit.clamp(1, 100));
        Ok(list)
    }

    // --- Direct Git Actions (Pull, Push, Fetch, Cherry-Pick, Revert, Merge, Delete, Checkout) ---

    pub fn fetch_all(&self) -> Result<String, GitError> {
        self.run_git(&["fetch", "--all", "--prune"])
    }

    pub fn pull_current(&self) -> Result<String, GitError> {
        self.run_git(&["pull"])
    }

    pub fn push_current(&self) -> Result<String, GitError> {
        self.run_git(&["push"])
    }

    pub fn cherry_pick(&self, sha: &str) -> Result<String, GitError> {
        self.run_git(&["cherry-pick", sha])
    }

    pub fn revert_commit(&self, sha: &str) -> Result<String, GitError> {
        self.run_git(&["revert", "--no-edit", sha])
    }

    pub fn checkout_ref(&self, target: &str) -> Result<String, GitError> {
        let clean = target.strip_prefix("origin/").unwrap_or(target);
        self.run_git(&["checkout", clean])
    }

    pub fn merge_branch(&self, branch: &str) -> Result<String, GitError> {
        self.run_git(&["merge", branch])
    }

    pub fn delete_branch(&self, branch: &str, force: bool) -> Result<String, GitError> {
        let flag = if force { "-D" } else { "-d" };
        self.run_git(&["branch", flag, branch])
    }

    pub fn create_branch_at(&self, name: &str, start_point: &str) -> Result<String, GitError> {
        let trimmed = name.trim();
        if trimmed.is_empty() || trimmed.contains(' ') {
            return Err(GitError::CommandFailed(format!(
                "invalid branch name: '{trimmed}'"
            )));
        }
        self.run_git(&["checkout", "-b", trimmed, start_point])
    }

    fn run_git(&self, args: &[&str]) -> Result<String, GitError> {
        let output = Command::new("git")
            .args(args)
            .current_dir(&self.repo_root)
            .stdin(Stdio::null())
            .env("GIT_TERMINAL_PROMPT", "0")
            .output()?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
            let msg = if !stderr.is_empty() { stderr } else { stdout };
            return Err(GitError::CommandFailed(msg));
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    fn run_git_owned(&self, args: &[String]) -> Result<String, GitError> {
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        self.run_git(&refs)
    }
}

/// Parses `git log` custom-formatted records separated by `\x1e` and `\x1f`.
fn parse_raw_commits(raw: &str) -> Vec<RawCommit> {
    let mut commits = Vec::new();
    for rec in raw.split(RECORD_SEP) {
        let trimmed = rec.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parts: Vec<&str> = trimmed.split(FIELD_SEP).collect();
        if parts.len() < 8 {
            continue;
        }
        let sha = parts[0].trim().to_string();
        if sha.is_empty() {
            continue;
        }
        let short_sha = parts[1].trim().to_string();
        let parents: Vec<String> = parts[2]
            .split_whitespace()
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .collect();
        let author = parts[3].trim().to_string();
        let author_email = parts[4].trim().to_string();
        let timestamp = parts[5].trim().parse::<i64>().unwrap_or(0);
        let relative_time = parts[6].trim().to_string();
        let subject = parts[7].trim().to_string();
        let refs = parse_ref_decorations(parts.get(8).copied().unwrap_or(""));
        commits.push(RawCommit {
            sha,
            short_sha,
            parents,
            author,
            author_email,
            timestamp,
            relative_time,
            subject,
            refs,
        });
    }
    commits
}

/// Parses `%D` (`HEAD -> master, origin/master, tag: v1.0, feature/x`) into structured pills.
pub fn parse_ref_decorations(raw: &str) -> Vec<GitRefBadge> {
    let mut badges = Vec::new();
    for item in raw.split(',') {
        let s = item.trim();
        if s.is_empty() || s.ends_with("/HEAD") {
            continue;
        }
        if let Some(br) = s.strip_prefix("HEAD -> ") {
            badges.push(GitRefBadge {
                name: br.trim().to_string(),
                kind: GitRefKind::HeadBranch,
            });
        } else if s == "HEAD" {
            badges.push(GitRefBadge {
                name: "HEAD".to_string(),
                kind: GitRefKind::HeadDetached,
            });
        } else if let Some(tag) = s.strip_prefix("tag: ") {
            badges.push(GitRefBadge {
                name: tag.trim().to_string(),
                kind: GitRefKind::Tag,
            });
        } else if s.contains('/') && (s.starts_with("origin/") || s.starts_with("upstream/")) {
            badges.push(GitRefBadge {
                name: s.to_string(),
                kind: GitRefKind::RemoteBranch,
            });
        } else {
            badges.push(GitRefBadge {
                name: s.to_string(),
                kind: GitRefKind::LocalBranch,
            });
        }
    }
    badges
}

/// Computes multi-lane curved DAG graph layout matching VS Code Source Control Graph & GitLens Pro.
fn compute_graph_lanes(commits: Vec<RawCommit>, head_sha: Option<String>) -> GitGraphData {
    // Active tracks: each slot holds `Some((expected_commit_sha, color_index))` or `None` if free.
    let mut lanes: Vec<Option<(String, usize)>> = Vec::new();
    let mut next_color: usize = 0;
    let mut rows = Vec::with_capacity(commits.len());
    let mut max_lanes = 1usize;

    for commit in commits {
        // 1. Find existing lane expecting this commit, or allocate the first free lane.
        let (commit_lane, commit_color) = if let Some(pos) = lanes
            .iter()
            .position(|slot| slot.as_ref().is_some_and(|(s, _)| s == &commit.sha))
        {
            let col = lanes[pos].as_ref().map(|(_, c)| *c).unwrap_or(0);
            (pos, col)
        } else if let Some(free) = lanes.iter().position(Option::is_none) {
            let col = next_color % 8;
            next_color = next_color.wrapping_add(1);
            lanes[free] = Some((commit.sha.clone(), col));
            (free, col)
        } else {
            let col = next_color % 8;
            next_color = next_color.wrapping_add(1);
            let idx = lanes.len();
            lanes.push(Some((commit.sha.clone(), col)));
            (idx, col)
        };

        // 2. Collect pass-through lanes and any duplicate lanes also converging into this commit.
        let mut pass_through_lanes = Vec::new();
        let mut incoming_merges = Vec::new();
        for (idx, slot) in lanes.iter_mut().enumerate() {
            if idx == commit_lane {
                continue;
            }
            if let Some((expected, col)) = slot.as_ref() {
                if expected == &commit.sha {
                    incoming_merges.push((idx, *col));
                    *slot = None;
                } else {
                    pass_through_lanes.push((idx, *col));
                }
            }
        }

        // 3. Route outgoing edges to parents (first parent keeps lane unless already tracked).
        let mut outgoing_edges = Vec::new();
        if commit.parents.is_empty() {
            lanes[commit_lane] = None;
        } else {
            // First parent
            let first_parent = &commit.parents[0];
            if let Some(existing) = lanes
                .iter()
                .enumerate()
                .find(|(i, s)| {
                    *i != commit_lane && s.as_ref().is_some_and(|(sh, _)| sh == first_parent)
                })
                .map(|(i, _)| i)
            {
                // Merge back into existing parent lane
                lanes[commit_lane] = None;
                outgoing_edges.push(GraphEdge {
                    from_lane: commit_lane,
                    to_lane: existing,
                    color_index: commit_color,
                    is_merge_edge: false,
                });
            } else {
                lanes[commit_lane] = Some((first_parent.clone(), commit_color));
                outgoing_edges.push(GraphEdge {
                    from_lane: commit_lane,
                    to_lane: commit_lane,
                    color_index: commit_color,
                    is_merge_edge: false,
                });
            }

            // Secondary merge parents (branch off into distinct colored lanes)
            for parent_sha in commit.parents.iter().skip(1) {
                if let Some((existing, col)) = lanes.iter().enumerate().find_map(|(i, s)| {
                    s.as_ref()
                        .filter(|(sh, _)| sh == parent_sha)
                        .map(|(_, c)| (i, *c))
                }) {
                    outgoing_edges.push(GraphEdge {
                        from_lane: commit_lane,
                        to_lane: existing,
                        color_index: col,
                        is_merge_edge: true,
                    });
                } else {
                    let branch_col = next_color % 8;
                    next_color = next_color.wrapping_add(1);
                    let target_lane = if let Some(free) = lanes.iter().position(Option::is_none) {
                        lanes[free] = Some((parent_sha.clone(), branch_col));
                        free
                    } else {
                        let idx = lanes.len();
                        lanes.push(Some((parent_sha.clone(), branch_col)));
                        idx
                    };
                    outgoing_edges.push(GraphEdge {
                        from_lane: commit_lane,
                        to_lane: target_lane,
                        color_index: branch_col,
                        is_merge_edge: true,
                    });
                }
            }
        }

        // Trim trailing empty slots to keep graph compact
        while lanes.last().is_some_and(Option::is_none) {
            lanes.pop();
        }
        max_lanes = max_lanes.max(lanes.len()).max(commit_lane + 1).max(
            outgoing_edges
                .iter()
                .map(|e| e.to_lane + 1)
                .max()
                .unwrap_or(1),
        );

        let is_head = head_sha.as_deref() == Some(commit.sha.as_str())
            || commit
                .refs
                .iter()
                .any(|r| matches!(r.kind, GitRefKind::HeadBranch | GitRefKind::HeadDetached));

        rows.push(CommitGraphRow {
            sha: commit.sha,
            short_sha: commit.short_sha,
            parents: commit.parents,
            author: commit.author,
            author_email: commit.author_email,
            timestamp: commit.timestamp,
            relative_time: commit.relative_time,
            subject: commit.subject,
            refs: commit.refs,
            is_head,
            lane: commit_lane,
            color_index: commit_color,
            pass_through_lanes,
            incoming_merges,
            outgoing_edges,
        });
    }

    GitGraphData {
        rows,
        max_lanes,
        head_sha,
    }
}

/// Parses `git blame --line-porcelain` output into 1-based line annotations with age heatmap.
pub fn parse_blame_porcelain(raw: &str, now_ts: i64) -> Vec<BlameLineInfo> {
    #[derive(Clone, Default)]
    struct CommitMeta {
        author: String,
        author_email: String,
        author_time: i64,
        summary: String,
    }

    let mut cache: HashMap<String, CommitMeta> = HashMap::new();
    let mut lines: Vec<BlameLineInfo> = Vec::new();
    let mut cur_sha = String::new();
    let mut cur_line: u32 = 0;
    let mut cur_meta = CommitMeta::default();

    for raw_line in raw.lines() {
        if raw_line.starts_with('\t') {
            if !cur_sha.is_empty() && cur_line > 0 {
                let meta = cache
                    .entry(cur_sha.clone())
                    .or_insert_with(|| cur_meta.clone());
                if !cur_meta.author.is_empty() {
                    *meta = cur_meta.clone();
                }
                let is_uncommitted = cur_sha.chars().all(|c| c == '0');
                let short_sha = if is_uncommitted {
                    "0000000".to_string()
                } else if cur_sha.len() >= 7 {
                    cur_sha[..7].to_string()
                } else {
                    cur_sha.clone()
                };
                let author = if is_uncommitted {
                    "You".to_string()
                } else if meta.author.is_empty() {
                    "Unknown".to_string()
                } else {
                    meta.author.clone()
                };
                let summary = if is_uncommitted {
                    "Uncommitted changes".to_string()
                } else {
                    meta.summary.clone()
                };
                let relative_time = if is_uncommitted {
                    "uncommitted".to_string()
                } else {
                    format_relative_time(meta.author_time, now_ts)
                };
                lines.push(BlameLineInfo {
                    line: cur_line,
                    sha: cur_sha.clone(),
                    short_sha,
                    author,
                    author_email: meta.author_email.clone(),
                    author_time: meta.author_time,
                    relative_time,
                    summary,
                    is_uncommitted,
                    heat: 0.5,
                });
            }
            cur_sha.clear();
            cur_line = 0;
            cur_meta = CommitMeta::default();
            continue;
        }

        if cur_sha.is_empty() {
            // Header line: `<40-hex-sha> <orig-line> <final-line> [<num-lines>]`
            let mut ws = raw_line.split_whitespace();
            if let (Some(sha), Some(_orig), Some(final_ln)) = (ws.next(), ws.next(), ws.next()) {
                if sha.len() >= 7 && sha.chars().all(|c| c.is_ascii_hexdigit()) {
                    cur_sha = sha.to_string();
                    cur_line = final_ln.parse::<u32>().unwrap_or(0);
                    if let Some(prev) = cache.get(&cur_sha) {
                        cur_meta = prev.clone();
                    }
                }
            }
        } else if let Some(v) = raw_line.strip_prefix("author ") {
            cur_meta.author = v.trim().to_string();
        } else if let Some(v) = raw_line.strip_prefix("author-mail ") {
            cur_meta.author_email = v.trim().trim_matches(|c| c == '<' || c == '>').to_string();
        } else if let Some(v) = raw_line.strip_prefix("author-time ") {
            cur_meta.author_time = v.trim().parse::<i64>().unwrap_or(0);
        } else if let Some(v) = raw_line.strip_prefix("summary ") {
            cur_meta.summary = v.trim().to_string();
        }
    }

    // Normalize GitLens Pro Age Heatmap across non-uncommitted commit timestamps (`0.0` oldest -> `1.0` newest)
    let mut min_ts = i64::MAX;
    let mut max_ts = i64::MIN;
    for l in &lines {
        if !l.is_uncommitted && l.author_time > 0 {
            min_ts = min_ts.min(l.author_time);
            max_ts = max_ts.max(l.author_time);
        }
    }
    let span = if max_ts > min_ts {
        (max_ts - min_ts) as f32
    } else {
        0.0
    };
    for l in &mut lines {
        if l.is_uncommitted {
            l.heat = 1.0;
        } else if span > 0.0 && l.author_time >= min_ts {
            l.heat = ((l.author_time - min_ts) as f32 / span).clamp(0.0, 1.0);
        } else {
            l.heat = 0.75;
        }
    }

    lines
}

/// Formats a compact human-readable relative time string (`"just now"`, `"12 minutes ago"`, etc.).
pub fn format_relative_time(unix_ts: i64, now_ts: i64) -> String {
    if unix_ts <= 0 {
        return "unknown".to_string();
    }
    let diff = (now_ts - unix_ts).max(0);
    if diff < 60 {
        "just now".to_string()
    } else if diff < 3600 {
        let m = diff / 60;
        if m == 1 {
            "1 minute ago".to_string()
        } else {
            format!("{m} minutes ago")
        }
    } else if diff < 86_400 {
        let h = diff / 3600;
        if h == 1 {
            "1 hour ago".to_string()
        } else {
            format!("{h} hours ago")
        }
    } else if diff < 86_400 * 30 {
        let d = diff / 86_400;
        if d == 1 {
            "1 day ago".to_string()
        } else {
            format!("{d} days ago")
        }
    } else if diff < 86_400 * 365 {
        let mo = diff / (86_400 * 30);
        if mo == 1 {
            "1 month ago".to_string()
        } else {
            format!("{mo} months ago")
        }
    } else {
        let yr = diff / (86_400 * 365);
        if yr == 1 {
            "1 year ago".to_string()
        } else {
            format!("{yr} years ago")
        }
    }
}

fn current_unix_timestamp() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git_in(dir: &Path, args: &[&str]) {
        let st = Command::new("git")
            .args(args)
            .current_dir(dir)
            .stdin(Stdio::null())
            .status()
            .expect("run git");
        assert!(st.success(), "git {args:?} failed");
    }

    #[test]
    fn parses_ref_decorations_into_head_remote_local_and_tag_pills() {
        let badges = parse_ref_decorations(
            "HEAD -> master, origin/master, origin/HEAD, tag: v1.2.0, feature/gitlens",
        );
        assert_eq!(badges.len(), 4);
        assert_eq!(badges[0].name, "master");
        assert_eq!(badges[0].kind, GitRefKind::HeadBranch);
        assert_eq!(badges[1].name, "origin/master");
        assert_eq!(badges[1].kind, GitRefKind::RemoteBranch);
        assert_eq!(badges[2].name, "v1.2.0");
        assert_eq!(badges[2].kind, GitRefKind::Tag);
        assert_eq!(badges[3].name, "feature/gitlens");
        assert_eq!(badges[3].kind, GitRefKind::LocalBranch);
    }

    #[test]
    fn parses_blame_porcelain_with_normalized_age_heatmap() {
        let sample = "\
1111111111111111111111111111111111111111 1 1 1
author Alice Dev
author-mail <alice@oxidecode.dev>
author-time 1700000000
summary initial commit
\tfn main() {
2222222222222222222222222222222222222222 2 2 1
author Bob Rust
author-mail <bob@oxidecode.dev>
author-time 1700086400
summary add hello print
\t    println!(\"hello\");
0000000000000000000000000000000000000000 3 3 1
author Not Committed Yet
author-mail <not.committed.yet>
author-time 1700090000
summary Version of file
\t}
";
        let lines = parse_blame_porcelain(sample, 1700090000);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].author, "Alice Dev");
        assert!((lines[0].heat - 0.0).abs() < 0.001);
        assert_eq!(lines[1].author, "Bob Rust");
        assert!((lines[1].heat - 1.0).abs() < 0.001);
        assert!(lines[2].is_uncommitted);
        assert_eq!(lines[2].author, "You");
        assert!((lines[2].heat - 1.0).abs() < 0.001);
    }

    #[test]
    fn full_git_pro_lifecycle_graph_blame_history_stashes_tags_compare_and_insights() {
        let tmp = tempfile::tempdir().expect("tempdir");
        git_in(tmp.path(), &["init"]);
        git_in(tmp.path(), &["config", "user.email", "pro@oxidecode.dev"]);
        git_in(tmp.path(), &["config", "user.name", "Oxide Pro"]);

        // Commit 1 on default branch
        std::fs::write(
            tmp.path().join("app.rs"),
            "fn main() {\n    let x = 1;\n}\n",
        )
        .expect("write");
        git_in(tmp.path(), &["add", "."]);
        git_in(tmp.path(), &["commit", "-m", "feat: initial app"]);
        let base_branch = String::from_utf8_lossy(
            &Command::new("git")
                .args(["rev-parse", "--abbrev-ref", "HEAD"])
                .current_dir(tmp.path())
                .output()
                .expect("branch")
                .stdout,
        )
        .trim()
        .to_string();

        // Create feature branch with 1 commit, then merge --no-ff to test multi-lane DAG!
        git_in(tmp.path(), &["checkout", "-b", "feature/graph"]);
        std::fs::write(
            tmp.path().join("app.rs"),
            "fn main() {\n    let x = 2;\n    println!(\"{x}\");\n}\n",
        )
        .expect("write");
        git_in(tmp.path(), &["add", "."]);
        git_in(tmp.path(), &["commit", "-m", "feat: feature commit"]);

        git_in(tmp.path(), &["checkout", &base_branch]);
        git_in(
            tmp.path(),
            &[
                "merge",
                "--no-ff",
                "feature/graph",
                "-m",
                "Merge feature/graph",
            ],
        );

        let pro = GitProService::discover(tmp.path()).expect("discover");

        // 1. Multi-lane DAG Commit Graph
        let graph = pro.load_commit_graph(50, None).expect("graph");
        assert_eq!(graph.rows.len(), 3);
        assert!(
            graph.max_lanes >= 2,
            "merge commit should allocate >= 2 lanes"
        );
        assert!(graph.rows[0].is_head);
        assert_eq!(graph.rows[0].parents.len(), 2);
        assert!(graph.rows[0].outgoing_edges.iter().any(|e| e.is_merge_edge));

        // 2. Commit Inspector & Side-by-Side Diff Pair
        let feature_sha = graph.rows[1].sha.clone();
        let detail = pro.inspect_commit(&feature_sha).expect("inspect");
        assert_eq!(detail.subject, "feat: feature commit");
        assert_eq!(detail.files.len(), 1);
        assert_eq!(detail.files[0].path, "app.rs");
        assert!(detail.total_additions >= 2);
        let (old_src, new_src) = pro.commit_file_diff_pair(&feature_sha, "app.rs");
        assert!(old_src.contains("let x = 1;"));
        assert!(new_src.contains("let x = 2;"));

        // 3. Blame + File History + Line History
        let blame = pro.blame_file("app.rs").expect("blame");
        assert_eq!(blame.lines.len(), 4);
        assert_eq!(blame.line_info(2).expect("line 2").author, "Oxide Pro");
        let fhist = pro.file_history("app.rs", 10).expect("file history");
        assert!(fhist.len() >= 2);
        let lhist = pro.line_history("app.rs", 2, 10).expect("line history");
        assert!(!lhist.is_empty());

        // 4. Tags, Worktrees & Contributor Insights
        pro.create_tag("v0.1.0", None).expect("tag");
        let tags = pro.list_tags().expect("list tags");
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].name, "v0.1.0");
        let wts = pro.list_worktrees().expect("worktrees");
        assert_eq!(wts.len(), 1);
        assert!(wts[0].is_main);
        let insights = pro.contributor_stats(10).expect("insights");
        assert_eq!(insights.len(), 1);
        assert_eq!(insights[0].commits, 3);

        // 5. Compare References (`HEAD~1..feature/graph`)
        let cmp = pro
            .compare_refs(&format!("{base_branch}~1"), "feature/graph")
            .expect("compare");
        assert_eq!(cmp.commits.len(), 1);
        assert_eq!(cmp.files.len(), 1);

        // 6. Stash Push / List / Pop
        std::fs::write(tmp.path().join("app.rs"), "// stashed edit\n").expect("write");
        pro.stash_push("wip stash test", false).expect("stash push");
        let stashes = pro.list_stashes().expect("list stashes");
        assert_eq!(stashes.len(), 1);
        assert!(stashes[0].message.contains("wip stash test"));
        pro.stash_pop(&stashes[0].selector).expect("stash pop");
        assert!(pro.list_stashes().expect("after pop").is_empty());
    }
}
