//! Source Control Management (Git SCM) service mirroring `src/vs/workbench/contrib/git/` (T036).
//!
//! Combines repository status/staging/commit/branch workflows with `oxide-editor`'s Myers O(ND)
//! line diff engine for gutter change indicators and inline diff previews.

use oxide_editor::{compute_line_diff, LineDiffHunk};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum GitError {
    #[error("not inside a Git repository: {0}")]
    NotARepository(String),
    #[error("git command failed: {0}")]
    CommandFailed(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GitFileStatus {
    Modified,
    Added,
    Deleted,
    Renamed,
    Untracked,
    Conflicted,
}

impl GitFileStatus {
    pub fn badge(self) -> &'static str {
        match self {
            Self::Modified => "M",
            Self::Added => "A",
            Self::Deleted => "D",
            Self::Renamed => "R",
            Self::Untracked => "U",
            Self::Conflicted => "!",
        }
    }
}

/// Single working-tree or index entry parsed from `git status --porcelain=v1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitChangeEntry {
    pub path: String,
    pub staged: Option<GitFileStatus>,
    pub unstaged: Option<GitFileStatus>,
}

/// Detailed local or remote Git branch metadata for the VS Code Checkout Quick Pick.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitBranchInfo {
    pub name: String,
    pub commit_short: String,
    pub is_current: bool,
    pub is_remote: bool,
    pub upstream: Option<String>,
}

/// Snapshot of the active Git repository status.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitRepoStatus {
    pub root: PathBuf,
    pub branch: String,
    pub ahead: u32,
    pub behind: u32,
    pub changes: Vec<GitChangeEntry>,
}

/// Native Git SCM coordinator for a workspace folder.
#[derive(Debug, Clone)]
pub struct GitScmService {
    repo_root: PathBuf,
}

impl GitScmService {
    /// Discovers the enclosing Git repository root from `start_dir`.
    pub fn discover(start_dir: &Path) -> Option<Self> {
        let output = Command::new("git")
            .args(["rev-parse", "--show-toplevel"])
            .current_dir(start_dir)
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

    pub fn repo_root(&self) -> &Path {
        &self.repo_root
    }

    /// Queries branch, ahead/behind counts, and all staged/unstaged/untracked files.
    pub fn status(&self) -> Result<GitRepoStatus, GitError> {
        let out = self.run_git(&["status", "--porcelain=v1", "--branch"])?;
        let mut branch = "HEAD".to_string();
        let mut ahead = 0u32;
        let mut behind = 0u32;
        let mut changes = Vec::new();

        for line in out.lines() {
            if let Some(header) = line.strip_prefix("## ") {
                let (br, a, b) = parse_branch_header(header);
                branch = br;
                ahead = a;
                behind = b;
                continue;
            }
            if line.len() < 4 {
                continue;
            }
            let bytes = line.as_bytes();
            let x = bytes[0] as char;
            let y = bytes[1] as char;
            let raw_path = line[3..].trim();
            let path = raw_path
                .split(" -> ")
                .last()
                .unwrap_or(raw_path)
                .trim_matches('"')
                .to_string();

            if x == '?' && y == '?' {
                changes.push(GitChangeEntry {
                    path,
                    staged: None,
                    unstaged: Some(GitFileStatus::Untracked),
                });
            } else {
                changes.push(GitChangeEntry {
                    path,
                    staged: map_status_char(x),
                    unstaged: map_status_char(y),
                });
            }
        }

        Ok(GitRepoStatus {
            root: self.repo_root.clone(),
            branch,
            ahead,
            behind,
            changes,
        })
    }

    /// Computes Myers O(ND) [`LineDiffHunk`]s between `HEAD:<rel_path>` and the current working copy
    /// for editor gutter indicators and diff previews.
    pub fn diff_working_file_hunks(&self, rel_path: &str) -> Result<Vec<LineDiffHunk>, GitError> {
        let normalized = rel_path.replace('\\', "/");
        let head_spec = format!("HEAD:{normalized}");
        let old_text = self.run_git(&["show", &head_spec]).unwrap_or_default();
        let full_path = self.repo_root.join(&normalized);
        let new_text = std::fs::read_to_string(&full_path).unwrap_or_default();
        Ok(compute_line_diff(&old_text, &new_text))
    }

    pub fn stage_file(&self, rel_path: &str) -> Result<(), GitError> {
        self.run_git(&["add", "--", rel_path])?;
        Ok(())
    }

    pub fn stage_all(&self) -> Result<(), GitError> {
        self.run_git(&["add", "-A"])?;
        Ok(())
    }

    pub fn unstage_file(&self, rel_path: &str) -> Result<(), GitError> {
        if self
            .run_git(&["restore", "--staged", "--", rel_path])
            .is_err()
        {
            // Fallback for unborn HEAD repositories.
            self.run_git(&["rm", "--cached", "--", rel_path])?;
        }
        Ok(())
    }

    pub fn unstage_all(&self) -> Result<(), GitError> {
        if self.run_git(&["reset", "HEAD"]).is_err() {
            let _ = self.run_git(&["rm", "-r", "--cached", "."]);
        }
        Ok(())
    }

    pub fn discard_all(&self) -> Result<(), GitError> {
        self.run_git(&["checkout", "--", "."])?;
        Ok(())
    }

    pub fn commit(&self, message: &str) -> Result<String, GitError> {
        let trimmed = message.trim();
        if trimmed.is_empty() {
            return Err(GitError::CommandFailed(
                "commit message cannot be empty".into(),
            ));
        }
        self.run_git(&["commit", "-m", trimmed])
    }

    pub fn commit_amend(&self, message: &str) -> Result<String, GitError> {
        let trimmed = message.trim();
        if trimmed.is_empty() {
            self.run_git(&["commit", "--amend", "--no-edit"])
        } else {
            self.run_git(&["commit", "--amend", "-m", trimmed])
        }
    }

    pub fn pull(&self) -> Result<String, GitError> {
        self.run_git(&["pull"])
    }

    pub fn push(&self) -> Result<String, GitError> {
        self.run_git(&["push"])
    }

    pub fn branches(&self) -> Result<Vec<String>, GitError> {
        let out = self.run_git(&["branch", "--format=%(refname:short)"])?;
        Ok(out
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect())
    }

    pub fn list_branch_infos(&self) -> Result<Vec<GitBranchInfo>, GitError> {
        let out = self.run_git(&[
            "branch",
            "-a",
            "--format=%(HEAD)|%(refname:short)|%(objectname:short)|%(upstream:short)|%(refname)",
        ])?;
        let mut list = Vec::new();
        for line in out.lines() {
            let parts: Vec<&str> = line.split('|').collect();
            if parts.len() < 5 {
                continue;
            }
            let name = parts[1].trim().to_string();
            if name.is_empty() || name.ends_with("/HEAD") {
                continue;
            }
            let is_current = parts[0].trim() == "*";
            let commit_short = parts[2].trim().to_string();
            let upstream = {
                let u = parts[3].trim();
                if u.is_empty() {
                    None
                } else {
                    Some(u.to_string())
                }
            };
            let is_remote = parts[4].trim().starts_with("refs/remotes/");
            list.push(GitBranchInfo {
                name,
                commit_short,
                is_current,
                is_remote,
                upstream,
            });
        }
        Ok(list)
    }

    pub fn checkout_branch(&self, branch: &str) -> Result<(), GitError> {
        let target = branch.strip_prefix("origin/").unwrap_or(branch);
        self.run_git(&["checkout", target])?;
        Ok(())
    }

    pub fn create_branch(&self, name: &str, start_point: Option<&str>) -> Result<(), GitError> {
        let trimmed = name.trim();
        if trimmed.is_empty() || trimmed.contains(' ') {
            return Err(GitError::CommandFailed(format!(
                "invalid branch name: '{trimmed}'"
            )));
        }
        if let Some(base) = start_point {
            self.run_git(&["checkout", "-b", trimmed, base])?;
        } else {
            self.run_git(&["checkout", "-b", trimmed])?;
        }
        Ok(())
    }

    pub fn discard_file(&self, rel_path: &str) -> Result<(), GitError> {
        self.run_git(&["checkout", "--", rel_path])?;
        Ok(())
    }

    pub fn fetch_all(&self) -> Result<String, GitError> {
        self.run_git(&["fetch", "--all", "--prune"])
    }

    fn run_git(&self, args: &[&str]) -> Result<String, GitError> {
        let output = Command::new("git")
            .args(args)
            .current_dir(&self.repo_root)
            .output()?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(GitError::CommandFailed(stderr));
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

fn map_status_char(ch: char) -> Option<GitFileStatus> {
    match ch {
        'M' => Some(GitFileStatus::Modified),
        'A' => Some(GitFileStatus::Added),
        'D' => Some(GitFileStatus::Deleted),
        'R' | 'C' => Some(GitFileStatus::Renamed),
        'U' => Some(GitFileStatus::Conflicted),
        _ => None,
    }
}

fn parse_branch_header(header: &str) -> (String, u32, u32) {
    let trimmed = header.strip_prefix("No commits yet on ").unwrap_or(header);
    let mut ahead = 0u32;
    let mut behind = 0u32;

    if let Some(bracket_start) = trimmed.find('[') {
        if let Some(bracket_end) = trimmed[bracket_start..].find(']') {
            let inside = &trimmed[bracket_start + 1..bracket_start + bracket_end];
            for part in inside.split(',') {
                let p = part.trim();
                if let Some(num) = p.strip_prefix("ahead ") {
                    ahead = num.trim().parse().unwrap_or(0);
                } else if let Some(num) = p.strip_prefix("behind ") {
                    behind = num.trim().parse().unwrap_or(0);
                }
            }
        }
    }

    let branch_part = trimmed
        .split("...")
        .next()
        .unwrap_or(trimmed)
        .split(" [")
        .next()
        .unwrap_or(trimmed)
        .trim()
        .to_string();

    (branch_part, ahead, behind)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_branch_ahead_behind_header() {
        let (br, a, b) = parse_branch_header("master...origin/master [ahead 2, behind 1]");
        assert_eq!(br, "master");
        assert_eq!(a, 2);
        assert_eq!(b, 1);
    }

    #[test]
    fn discovers_and_commits_in_temp_git_repo() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let run = |args: &[&str]| {
            let st = Command::new("git")
                .args(args)
                .current_dir(tmp.path())
                .status()
                .expect("git exec");
            assert!(st.success(), "git {args:?} failed");
        };

        run(&["init"]);
        run(&["config", "user.email", "test@oxidecode.dev"]);
        run(&["config", "user.name", "Oxide Test"]);

        std::fs::write(tmp.path().join("hello.rs"), "fn main() {}\n").expect("write");
        let scm = GitScmService::discover(tmp.path()).expect("discover");
        let st = scm.status().expect("status");
        assert_eq!(st.changes.len(), 1);
        assert_eq!(st.changes[0].unstaged, Some(GitFileStatus::Untracked));

        scm.stage_file("hello.rs").expect("stage");
        scm.commit("initial commit").expect("commit");

        std::fs::write(
            tmp.path().join("hello.rs"),
            "fn main() {\n    println!(\"hi\");\n}\n",
        )
        .expect("modify");
        let hunks = scm.diff_working_file_hunks("hello.rs").expect("diff hunks");
        assert_eq!(hunks.len(), 1);

        // Create and switch branches cleanly
        scm.create_branch("feature/ui-test", None)
            .expect("create branch");
        let infos = scm.list_branch_infos().expect("list branch infos");
        assert!(infos
            .iter()
            .any(|b| b.name == "feature/ui-test" && b.is_current));
        assert!(scm.create_branch("bad name", None).is_err());
    }
}
