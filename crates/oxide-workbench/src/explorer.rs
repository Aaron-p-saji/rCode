//! Virtualized Workspace File Explorer TreeView model (`ExplorerTreeModel`, T032).

use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_EXPLORER_EXCLUDES: &[&str] = &[".git", "target", "node_modules"];

/// Single flattened row in the virtualized File Explorer tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplorerNode {
    pub path: PathBuf,
    pub relative_path: String,
    pub name: String,
    pub is_dir: bool,
    pub depth: usize,
    pub expanded: bool,
}

/// Pure-Rust File Explorer tree state supporting lazy expand/collapse and fast flat-row rendering.
#[derive(Debug, Clone)]
pub struct ExplorerTreeModel {
    root: PathBuf,
    expanded_dirs: HashSet<PathBuf>,
    show_hidden: bool,
    rows: Vec<ExplorerNode>,
}

impl ExplorerTreeModel {
    pub fn open(root: PathBuf) -> Self {
        let mut expanded_dirs = HashSet::new();
        expanded_dirs.insert(root.clone());
        let mut model = Self {
            root,
            expanded_dirs,
            show_hidden: false,
            rows: Vec::new(),
        };
        model.refresh();
        model
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn rows(&self) -> &[ExplorerNode] {
        &self.rows
    }

    pub fn set_show_hidden(&mut self, show: bool) {
        self.show_hidden = show;
        self.refresh();
    }

    pub fn toggle_dir(&mut self, dir: &Path) {
        if !self.expanded_dirs.remove(dir) {
            self.expanded_dirs.insert(dir.to_path_buf());
        }
        self.refresh();
    }

    pub fn expand_dir(&mut self, dir: &Path) {
        if self.expanded_dirs.insert(dir.to_path_buf()) {
            self.refresh();
        }
    }

    /// Rebuilds the flattened visible row list in VS Code sort order (directories first, case-insensitive).
    pub fn refresh(&mut self) {
        self.rows.clear();
        let root = self.root.clone();
        self.populate_dir(&root, 0);
    }

    /// Enumerates workspace files respecting `.gitignore` for `Ctrl+P` Quick Open.
    pub fn collect_quick_open_files(&self, max_files: usize) -> Vec<PathBuf> {
        let mut files = Vec::new();
        let walker = WalkBuilder::new(&self.root)
            .hidden(!self.show_hidden)
            .git_ignore(true)
            .build();
        for entry in walker.flatten() {
            if files.len() >= max_files {
                break;
            }
            if entry.file_type().map(|ft| ft.is_file()).unwrap_or(false) {
                files.push(entry.into_path());
            }
        }
        files.sort();
        files
    }

    fn populate_dir(&mut self, dir: &Path, depth: usize) {
        let Ok(read_dir) = fs::read_dir(dir) else {
            return;
        };

        let mut entries: Vec<(bool, String, PathBuf)> = read_dir
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                if !self.show_hidden && name.starts_with('.') && name != ".rules" {
                    return None;
                }
                if DEFAULT_EXPLORER_EXCLUDES.iter().any(|&ex| ex == name) {
                    return None;
                }
                let path = entry.path();
                let is_dir = entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false);
                Some((is_dir, name, path))
            })
            .collect();

        // VS Code ordering: directories first, then alphabetical case-insensitive.
        entries.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.to_ascii_lowercase().cmp(&b.1.to_ascii_lowercase()))
        });

        for (is_dir, name, path) in entries {
            let expanded = is_dir && self.expanded_dirs.contains(&path);
            let relative_path = path
                .strip_prefix(&self.root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            self.rows.push(ExplorerNode {
                path: path.clone(),
                relative_path,
                name,
                is_dir,
                depth,
                expanded,
            });
            if expanded {
                self.populate_dir(&path, depth + 1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_directories_before_files_and_toggles_expansion() {
        let tmp = tempfile::tempdir().expect("tempdir");
        fs::create_dir_all(tmp.path().join("src")).expect("mkdir");
        fs::write(tmp.path().join("src/main.rs"), "fn main() {}").expect("main");
        fs::write(tmp.path().join("Cargo.toml"), "[package]").expect("toml");

        let mut tree = ExplorerTreeModel::open(tmp.path().to_path_buf());
        assert_eq!(tree.rows().len(), 2);
        assert!(tree.rows()[0].is_dir);
        assert_eq!(tree.rows()[0].name, "src");
        assert_eq!(tree.rows()[1].name, "Cargo.toml");

        let src_path = tmp.path().join("src");
        tree.toggle_dir(&src_path);
        assert_eq!(tree.rows().len(), 3);
        assert_eq!(tree.rows()[1].name, "main.rs");
        assert_eq!(tree.rows()[1].depth, 1);
    }
}
