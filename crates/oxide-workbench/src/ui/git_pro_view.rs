//! Native Built-In Git Graph & History UI (`crates/oxide-workbench/src/ui/git_pro_view.rs`).
//!
//! Renders the full native Rust Git Graph & History experience with exact
//! `microsoft/vscode/src/vs/workbench/contrib/scm/browser/scmHistory.ts` swimlane geometry:
//! 1. Source Control Sidebar collapsible **Graph** (exact quarter-circle multi-lane DAG rails,
//!    `Auto`/`All` branch toggle, `◉ master` and remote cloud pills, Fetch/Pull/Push/Refresh)
//!    + collapsible **`> Git History`** quick-action footer.
//! 2. Full-screen center **Commit Graph & Inspector** tab (interactive multi-branch DAG table,
//!    live search, full commit body, `+N -M` file diffs -> 1-click Side-by-Side Diff, Checkout,
//!    Create Branch Here, Create Tag, Cherry-Pick, Revert, Copy SHA).
//! 3. Dedicated Activity Bar **Git Graph** sidebar (`Commits`, `File History`, `Line History`,
//!    `Branches`, `Stashes`, `Tags & Remotes`, `Worktrees`, `Compare Refs`, `Insights`).
//! 4. Asynchronous background-cached per-file **Git Blame & Age Heatmap** powering editor inline
//!    ghost annotations, Status Bar blame pill, and toggleable Heatmap Gutter!

use crate::contrib::git::GitBranchInfo;
use crate::contrib::git_pro::{
    BlameLineInfo, CommitDetail, CommitGraphRow, ContributorStat, FileBlameMap, GitGraphData,
    GitProService, GitRefBadge, GitRefKind, GitRemoteInfo, GitTagInfo, GitWorktreeInfo,
    RefComparison, StashEntry,
};
use crate::ui::icons::{icon_button, inline_icon, inline_seti_file_icon, paint_codicon, Codicon};
use crate::ui::theme_bridge::ResolvedUiPalette;
use egui::{
    pos2, vec2, Align, Align2, Color32, CornerRadius, FontId, Layout, Margin, Rect, RichText,
    ScrollArea, Sense, Stroke,
};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

/// Official `microsoft/vscode/src/vs/workbench/contrib/scm/browser/scmHistory.ts` graph palette:
/// Index `0` = `scmGraph.historyItemRefColor` (`#3794FF` chartsBlue for HEAD/main),
/// Indices `1..=5` = `scmGraph.foreground1..5`.
pub const GRAPH_LANE_COLORS: [Color32; 6] = [
    Color32::from_rgb(0x37, 0x94, 0xFF), // 0: HEAD / main blue
    Color32::from_rgb(0xFF, 0xB0, 0x00), // 1: scmGraph.foreground1 (Amber Gold)
    Color32::from_rgb(0xDC, 0x26, 0x7F), // 2: scmGraph.foreground2 (Magenta Pink)
    Color32::from_rgb(0x99, 0x4F, 0x00), // 3: scmGraph.foreground3 (Warm Rust)
    Color32::from_rgb(0x40, 0xB0, 0xA6), // 4: scmGraph.foreground4 (Teal)
    Color32::from_rgb(0xB6, 0x6D, 0xFF), // 5: scmGraph.foreground5 (Lavender Purple)
];

/// Returns the deterministic lane rail color for a swimlane color index.
pub fn lane_color(color_index: usize) -> Color32 {
    if color_index == 0 {
        GRAPH_LANE_COLORS[0]
    } else {
        GRAPH_LANE_COLORS[1 + ((color_index - 1) % 5)]
    }
}

/// Maps normalized blame age heat (`0.0` oldest -> `1.0` hottest/newest) to commit-age heatmap colors.
pub fn blame_heat_color(heat: f32) -> Color32 {
    let h = heat.clamp(0.0, 1.0);
    if h >= 0.80 {
        Color32::from_rgb(0xF9, 0x73, 0x16) // Vivid orange (most recent)
    } else if h >= 0.55 {
        Color32::from_rgb(0xF5, 0x9E, 0x0B) // Warm amber
    } else if h >= 0.30 {
        Color32::from_rgb(0x3B, 0x82, 0xF6) // Cool blue
    } else {
        Color32::from_rgb(0x47, 0x55, 0x69) // Cold slate (oldest)
    }
}

/// Formats compact inline ghost blame text for the active cursor line.
pub fn format_inline_blame_ghost(info: &BlameLineInfo) -> String {
    if info.is_uncommitted {
        return "You, Uncommitted changes".to_string();
    }
    let summary = truncate_chars(&info.summary, 52);
    format!(
        "{}, {}  \u{2022}  {} ({})",
        info.author, info.relative_time, summary, info.short_sha
    )
}

/// Formats compact Status Bar GitLens blame pill text.
pub fn format_status_bar_blame(info: &BlameLineInfo) -> String {
    if info.is_uncommitted {
        return "You (Uncommitted)".to_string();
    }
    let author_short = info
        .author
        .split_whitespace()
        .next()
        .unwrap_or(&info.author);
    format!("{author_short}, {}", info.relative_time)
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let taken: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{taken}...")
    } else {
        taken
    }
}

/// Sub-tabs inside the dedicated Activity Bar GitLens Pro view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GitProSubTab {
    #[default]
    Commits,
    FileHistory,
    LineHistory,
    Branches,
    Stashes,
    TagsRemotes,
    Worktrees,
    Compare,
    Insights,
}

impl GitProSubTab {
    pub const ALL: [(Self, &'static str); 9] = [
        (Self::Commits, "Commits"),
        (Self::FileHistory, "File"),
        (Self::LineHistory, "Line"),
        (Self::Branches, "Branches"),
        (Self::Stashes, "Stashes"),
        (Self::TagsRemotes, "Tags"),
        (Self::Worktrees, "Worktrees"),
        (Self::Compare, "Compare"),
        (Self::Insights, "Insights"),
    ];
}

/// Context passed to [`GitProViewState::render_gitlens_sidebar`].
#[derive(Debug, Clone, Copy)]
pub struct GitLensSidebarCtx<'a> {
    pub repo_root: Option<&'a Path>,
    pub active_rel_path: Option<&'a str>,
    pub active_cursor_line: u32,
    pub inline_blame_on: bool,
    pub heatmap_on: bool,
}

/// Actions emitted by [`GitProViewState`] UI surfaces back to `OxideDesktopApp`.
#[derive(Debug, Default)]
pub struct GitProUiOutcome {
    pub open_full_graph: bool,
    pub open_gitlens_sidebar: Option<GitProSubTab>,
    pub open_commit_file_diff: Option<(String, String)>,
    pub open_ref_file_diff: Option<(String, String, String)>,
    pub toggle_inline_blame: bool,
    pub toggle_heatmap_gutter: bool,
    pub copy_text: Option<String>,
    pub refresh_git_status: bool,
    pub notify_info: Option<String>,
    pub notify_error: Option<String>,
}

enum GitProAsyncEvent {
    GraphLoaded {
        generation: u64,
        data: Result<GitGraphData, String>,
    },
    CommitDetailLoaded {
        sha: String,
        detail: Result<CommitDetail, String>,
    },
    BlameLoaded {
        rel_path: String,
        blame: Result<FileBlameMap, String>,
    },
    FileHistoryLoaded {
        rel_path: String,
        rows: Vec<CommitGraphRow>,
    },
    LineHistoryLoaded {
        key: String,
        rows: Vec<CommitGraphRow>,
    },
    ProViewsLoaded {
        branches: Vec<GitBranchInfo>,
        stashes: Vec<StashEntry>,
        tags: Vec<GitTagInfo>,
        remotes: Vec<GitRemoteInfo>,
        worktrees: Vec<GitWorktreeInfo>,
        contributors: Vec<ContributorStat>,
    },
    CompareLoaded(Result<RefComparison, String>),
    ActionFinished {
        ok_msg: Option<String>,
        err_msg: Option<String>,
        refresh_all: bool,
    },
}

/// Stateful controller for all native GitLens Pro UI views & background workers.
pub struct GitProViewState {
    tx: Sender<GitProAsyncEvent>,
    rx: Receiver<GitProAsyncEvent>,

    pub scm_graph_expanded: bool,
    pub scm_gitlens_expanded: bool,
    pub graph_all_branches: bool,
    pub active_sub_tab: GitProSubTab,

    pub graph: GitGraphData,
    pub graph_loading: bool,
    pub graph_search: String,
    graph_last_query: String,
    graph_generation: u64,
    graph_initialized: bool,

    pub selected_sha: Option<String>,
    pub commit_detail: Option<CommitDetail>,
    pub detail_loading: bool,
    pub branch_at_commit_input: String,
    pub tag_at_commit_input: String,

    pub blame_cache: Option<(String, FileBlameMap)>,
    blame_in_flight: Option<String>,

    pub file_history_path: Option<String>,
    pub file_history_rows: Vec<CommitGraphRow>,
    pub line_history_key: Option<String>,
    pub line_history_rows: Vec<CommitGraphRow>,

    pub branches: Vec<GitBranchInfo>,
    pub new_branch_input: String,
    pub stashes: Vec<StashEntry>,
    pub stash_msg_input: String,
    pub stash_include_untracked: bool,
    pub tags: Vec<GitTagInfo>,
    pub new_tag_input: String,
    pub remotes: Vec<GitRemoteInfo>,
    pub worktrees: Vec<GitWorktreeInfo>,
    pub new_wt_path_input: String,
    pub new_wt_branch_input: String,

    pub compare_base_input: String,
    pub compare_head_input: String,
    pub comparison: Option<RefComparison>,
    pub compare_loading: bool,

    pub contributors: Vec<ContributorStat>,
    pro_views_initialized: bool,
    pending_ops: usize,
}

impl Default for GitProViewState {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tx,
            rx,
            scm_graph_expanded: true,
            scm_gitlens_expanded: false,
            graph_all_branches: false,
            active_sub_tab: GitProSubTab::Commits,
            graph: GitGraphData::default(),
            graph_loading: false,
            graph_search: String::new(),
            graph_last_query: String::new(),
            graph_generation: 0,
            graph_initialized: false,
            selected_sha: None,
            commit_detail: None,
            detail_loading: false,
            branch_at_commit_input: String::new(),
            tag_at_commit_input: String::new(),
            blame_cache: None,
            blame_in_flight: None,
            file_history_path: None,
            file_history_rows: Vec::new(),
            line_history_key: None,
            line_history_rows: Vec::new(),
            branches: Vec::new(),
            new_branch_input: String::new(),
            stashes: Vec::new(),
            stash_msg_input: String::new(),
            stash_include_untracked: true,
            tags: Vec::new(),
            new_tag_input: String::new(),
            remotes: Vec::new(),
            worktrees: Vec::new(),
            new_wt_path_input: String::new(),
            new_wt_branch_input: String::new(),
            compare_base_input: "HEAD~5".to_string(),
            compare_head_input: "HEAD".to_string(),
            comparison: None,
            compare_loading: false,
            contributors: Vec::new(),
            pro_views_initialized: false,
            pending_ops: 0,
        }
    }
}

impl GitProViewState {
    pub fn has_pending_work(&self) -> bool {
        self.graph_loading
            || self.detail_loading
            || self.compare_loading
            || self.blame_in_flight.is_some()
            || self.pending_ops > 0
    }

    /// Drains background Git worker results cleanly without blocking the UI thread.
    pub fn poll(
        &mut self,
        ctx: &egui::Context,
        repo_root: Option<&Path>,
        outcome: &mut GitProUiOutcome,
    ) {
        let mut received_any = false;
        while let Ok(ev) = self.rx.try_recv() {
            received_any = true;
            match ev {
                GitProAsyncEvent::GraphLoaded { generation, data } => {
                    if generation == self.graph_generation {
                        self.graph_loading = false;
                        if let Ok(g) = data {
                            self.graph = g;
                            if self.selected_sha.is_none() {
                                if let Some(first) = self.graph.rows.first() {
                                    let sha = first.sha.clone();
                                    self.selected_sha = Some(sha.clone());
                                    if let Some(root) = repo_root {
                                        self.request_inspect_commit(root, sha);
                                    }
                                }
                            }
                        }
                    }
                }
                GitProAsyncEvent::CommitDetailLoaded { sha, detail } => {
                    if self.selected_sha.as_deref() == Some(sha.as_str()) {
                        self.detail_loading = false;
                        if let Ok(d) = detail {
                            self.commit_detail = Some(d);
                        }
                    }
                }
                GitProAsyncEvent::BlameLoaded { rel_path, blame } => {
                    if self.blame_in_flight.as_deref() == Some(rel_path.as_str()) {
                        self.blame_in_flight = None;
                    }
                    if let Ok(map) = blame {
                        self.blame_cache = Some((rel_path, map));
                    }
                }
                GitProAsyncEvent::FileHistoryLoaded { rel_path, rows } => {
                    self.file_history_path = Some(rel_path);
                    self.file_history_rows = rows;
                }
                GitProAsyncEvent::LineHistoryLoaded { key, rows } => {
                    self.line_history_key = Some(key);
                    self.line_history_rows = rows;
                }
                GitProAsyncEvent::ProViewsLoaded {
                    branches,
                    stashes,
                    tags,
                    remotes,
                    worktrees,
                    contributors,
                } => {
                    self.pending_ops = self.pending_ops.saturating_sub(1);
                    self.branches = branches;
                    self.stashes = stashes;
                    self.tags = tags;
                    self.remotes = remotes;
                    self.worktrees = worktrees;
                    self.contributors = contributors;
                }
                GitProAsyncEvent::CompareLoaded(res) => {
                    self.compare_loading = false;
                    match res {
                        Ok(cmp) => self.comparison = Some(cmp),
                        Err(e) => outcome.notify_error = Some(format!("Compare failed: {e}")),
                    }
                }
                GitProAsyncEvent::ActionFinished {
                    ok_msg,
                    err_msg,
                    refresh_all,
                } => {
                    self.pending_ops = self.pending_ops.saturating_sub(1);
                    if let Some(m) = ok_msg {
                        outcome.notify_info = Some(m);
                    }
                    if let Some(e) = err_msg {
                        outcome.notify_error = Some(e);
                    }
                    if refresh_all {
                        outcome.refresh_git_status = true;
                        if let Some(root) = repo_root {
                            self.refresh_graph(root);
                            self.refresh_pro_views(root);
                        }
                    }
                }
            }
        }
        if received_any {
            ctx.request_repaint();
        }
    }

    /// Triggers initial graph load once a repository root is discovered.
    pub fn ensure_graph_loaded(&mut self, repo_root: &Path) {
        if !self.graph_initialized {
            self.graph_initialized = true;
            self.refresh_graph(repo_root);
        }
    }

    /// Triggers initial GitLens Pro sidebar metadata load (branches, stashes, tags, worktrees, insights).
    pub fn ensure_pro_views_loaded(&mut self, repo_root: &Path) {
        if !self.pro_views_initialized {
            self.pro_views_initialized = true;
            self.refresh_pro_views(repo_root);
        }
    }

    /// Invalidates cached blame for the active file (e.g., on `Ctrl+S` or commit).
    pub fn invalidate_blame(&mut self) {
        self.blame_cache = None;
        self.blame_in_flight = None;
    }

    /// Ensures per-line Git blame is asynchronously loaded for `rel_path` without blocking UI.
    pub fn ensure_blame_for_file(&mut self, repo_root: &Path, rel_path: &str) {
        let norm = rel_path.replace('\\', "/");
        if self.blame_cache.as_ref().is_some_and(|(p, _)| p == &norm)
            || self.blame_in_flight.as_deref() == Some(norm.as_str())
        {
            return;
        }
        self.blame_in_flight = Some(norm.clone());
        let tx = self.tx.clone();
        let root = repo_root.to_path_buf();
        std::thread::spawn(move || {
            let svc = GitProService::from_root(root);
            let res = svc.blame_file(&norm).map_err(|e| e.to_string());
            let _ = tx.send(GitProAsyncEvent::BlameLoaded {
                rel_path: norm,
                blame: res,
            });
        });
    }

    /// Looks up cached [`BlameLineInfo`] for `(rel_path, line_1based)` if already loaded.
    pub fn cached_blame_for_line(
        &self,
        rel_path: &str,
        line_1based: u32,
    ) -> Option<&BlameLineInfo> {
        let norm = rel_path.replace('\\', "/");
        self.blame_cache
            .as_ref()
            .filter(|(p, _)| p == &norm)
            .and_then(|(_, map)| map.line_info(line_1based))
    }

    /// Returns the full cached [`FileBlameMap`] if it matches `rel_path`.
    pub fn cached_blame_map(&self, rel_path: &str) -> Option<&FileBlameMap> {
        let norm = rel_path.replace('\\', "/");
        self.blame_cache
            .as_ref()
            .filter(|(p, _)| p == &norm)
            .map(|(_, map)| map)
    }

    pub fn refresh_graph(&mut self, repo_root: &Path) {
        self.graph_generation = self.graph_generation.wrapping_add(1);
        let gen = self.graph_generation;
        self.graph_loading = true;
        self.graph_last_query = self.graph_search.clone();
        let filter = if self.graph_search.trim().is_empty() {
            None
        } else {
            Some(self.graph_search.trim().to_string())
        };
        let tx = self.tx.clone();
        let root = repo_root.to_path_buf();
        let all_branches = self.graph_all_branches;
        std::thread::spawn(move || {
            let svc = GitProService::from_root(root);
            let res = svc
                .load_commit_graph(120, all_branches, filter.as_deref())
                .map_err(|e| e.to_string());
            let _ = tx.send(GitProAsyncEvent::GraphLoaded {
                generation: gen,
                data: res,
            });
        });
    }

    pub fn request_inspect_commit(&mut self, repo_root: &Path, sha: String) {
        self.selected_sha = Some(sha.clone());
        self.detail_loading = true;
        let tx = self.tx.clone();
        let root = repo_root.to_path_buf();
        std::thread::spawn(move || {
            let svc = GitProService::from_root(root);
            let res = svc.inspect_commit(&sha).map_err(|e| e.to_string());
            let _ = tx.send(GitProAsyncEvent::CommitDetailLoaded { sha, detail: res });
        });
    }

    pub fn refresh_pro_views(&mut self, repo_root: &Path) {
        self.pending_ops += 1;
        let tx = self.tx.clone();
        let root = repo_root.to_path_buf();
        std::thread::spawn(move || {
            let svc = GitProService::from_root(root.clone());
            let branches = crate::GitScmService::discover(&root)
                .and_then(|s| s.list_branch_infos().ok())
                .unwrap_or_default();
            let stashes = svc.list_stashes().unwrap_or_default();
            let tags = svc.list_tags().unwrap_or_default();
            let remotes = svc.list_remotes().unwrap_or_default();
            let worktrees = svc.list_worktrees().unwrap_or_default();
            let contributors = svc.contributor_stats(25).unwrap_or_default();
            let _ = tx.send(GitProAsyncEvent::ProViewsLoaded {
                branches,
                stashes,
                tags,
                remotes,
                worktrees,
                contributors,
            });
        });
    }

    pub fn ensure_file_history(&mut self, repo_root: &Path, rel_path: &str) {
        let norm = rel_path.replace('\\', "/");
        if self.file_history_path.as_deref() == Some(norm.as_str()) {
            return;
        }
        self.file_history_path = Some(norm.clone());
        let tx = self.tx.clone();
        let root = repo_root.to_path_buf();
        std::thread::spawn(move || {
            let svc = GitProService::from_root(root);
            let rows = svc.file_history(&norm, 60).unwrap_or_default();
            let _ = tx.send(GitProAsyncEvent::FileHistoryLoaded {
                rel_path: norm,
                rows,
            });
        });
    }

    pub fn ensure_line_history(&mut self, repo_root: &Path, rel_path: &str, line: u32) {
        let norm = rel_path.replace('\\', "/");
        let key = format!("{norm}:{line}");
        if self.line_history_key.as_deref() == Some(key.as_str()) {
            return;
        }
        self.line_history_key = Some(key.clone());
        let tx = self.tx.clone();
        let root = repo_root.to_path_buf();
        std::thread::spawn(move || {
            let svc = GitProService::from_root(root);
            let rows = svc.line_history(&norm, line, 40).unwrap_or_default();
            let _ = tx.send(GitProAsyncEvent::LineHistoryLoaded { key, rows });
        });
    }

    pub fn trigger_compare(&mut self, repo_root: &Path, base: String, head: String) {
        self.compare_base_input = base.clone();
        self.compare_head_input = head.clone();
        self.compare_loading = true;
        let tx = self.tx.clone();
        let root = repo_root.to_path_buf();
        std::thread::spawn(move || {
            let svc = GitProService::from_root(root);
            let res = svc.compare_refs(&base, &head).map_err(|e| e.to_string());
            let _ = tx.send(GitProAsyncEvent::CompareLoaded(res));
        });
    }

    fn spawn_git_action<F>(&mut self, repo_root: &Path, ok_label: String, action: F)
    where
        F: FnOnce(&GitProService) -> Result<String, crate::GitError> + Send + 'static,
    {
        self.pending_ops += 1;
        let tx = self.tx.clone();
        let root = repo_root.to_path_buf();
        std::thread::spawn(move || {
            let svc = GitProService::from_root(root);
            let ev = match action(&svc) {
                Ok(_) => GitProAsyncEvent::ActionFinished {
                    ok_msg: Some(ok_label),
                    err_msg: None,
                    refresh_all: true,
                },
                Err(err) => GitProAsyncEvent::ActionFinished {
                    ok_msg: None,
                    err_msg: Some(format!("Git action failed: {err}")),
                    refresh_all: false,
                },
            };
            let _ = tx.send(ev);
        });
    }

    /// Renders the Source Control Sidebar bottom **Graph** + **`> GitLens`** section
    /// matching `microsoft/vscode` Source Control Graph pixel-for-pixel.
    pub fn render_scm_graph_section(
        &mut self,
        ui: &mut egui::Ui,
        palette: &ResolvedUiPalette,
        repo_root: &Path,
        inline_blame_on: bool,
        heatmap_on: bool,
    ) -> GitProUiOutcome {
        let mut outcome = GitProUiOutcome::default();
        self.ensure_graph_loaded(repo_root);

        // Collapsible `v Graph  $(git-branch) Auto` header + VS Code action toolbar (full-bleed edge-to-edge)
        let mut toggle_graph = false;
        egui::Frame::new()
            .inner_margin(Margin::symmetric(8, 3))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(3.0, 0.0);
                    let chev = if self.scm_graph_expanded {
                        Codicon::ChevronDown
                    } else {
                        Codicon::ChevronRight
                    };
                    inline_icon(ui, chev, 12.0, palette.muted_fg);
                    if ui
                        .selectable_label(
                            false,
                            RichText::new("Graph")
                                .size(12.0)
                                .strong()
                                .color(palette.editor_fg),
                        )
                        .clicked()
                    {
                        toggle_graph = true;
                    }
                    inline_icon(ui, Codicon::GitBranch, 12.0, palette.muted_fg);
                    let mode_lbl = if self.graph_all_branches {
                        "All"
                    } else {
                        "Auto"
                    };
                    if ui
                        .selectable_label(
                            false,
                            RichText::new(mode_lbl).size(11.0).color(palette.muted_fg),
                        )
                        .on_hover_text("Toggle Graph Scope: Auto (HEAD branch) vs All branches")
                        .clicked()
                    {
                        self.graph_all_branches = !self.graph_all_branches;
                        self.refresh_graph(repo_root);
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing = vec2(1.0, 0.0);
                        if icon_button(
                            ui,
                            Codicon::Refresh,
                            20.0,
                            13.0,
                            "Refresh Graph",
                            palette.muted_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            self.refresh_graph(repo_root);
                        }
                        if icon_button(
                            ui,
                            Codicon::CloudUpload,
                            20.0,
                            13.0,
                            "Push",
                            palette.muted_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            self.spawn_git_action(
                                repo_root,
                                "Pushed branch to remote.".into(),
                                |s| s.push_current(),
                            );
                        }
                        if icon_button(
                            ui,
                            Codicon::CloudDownload,
                            20.0,
                            13.0,
                            "Pull",
                            palette.muted_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            self.spawn_git_action(
                                repo_root,
                                "Pulled latest changes.".into(),
                                |s| s.pull_current(),
                            );
                        }
                        if icon_button(
                            ui,
                            Codicon::Sync,
                            20.0,
                            13.0,
                            "Fetch All Remotes",
                            palette.muted_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            self.spawn_git_action(repo_root, "Fetched all remotes.".into(), |s| {
                                s.fetch_all()
                            });
                        }
                        if icon_button(
                            ui,
                            Codicon::Target,
                            20.0,
                            13.0,
                            "Open Full Commit Graph",
                            palette.link_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            outcome.open_full_graph = true;
                        }
                    });
                });
            });
        if toggle_graph {
            self.scm_graph_expanded = !self.scm_graph_expanded;
        }

        if self.scm_graph_expanded {
            let reserved_footer = if self.scm_gitlens_expanded {
                136.0
            } else {
                28.0
            };
            let graph_h = (ui.available_height() - reserved_footer).max(80.0);
            let mut clicked_sha: Option<String> = None;

            if self.graph_loading && self.graph.rows.is_empty() {
                ui.label(
                    RichText::new("Loading commit graph...")
                        .size(11.5)
                        .color(palette.muted_fg),
                );
            } else if self.graph.rows.is_empty() {
                ui.label(
                    RichText::new("No commits yet.")
                        .size(11.5)
                        .color(palette.muted_fg),
                );
            } else {
                let lanes_cap = self.graph.max_lanes.clamp(1, 5);
                let lane_col_w = ((lanes_cap + 1) as f32) * 11.0;
                ScrollArea::vertical()
                    .id_salt("oxide_scm_graph_scroll")
                    .max_height(graph_h)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                        for row in self.graph.rows.iter().take(45) {
                            let is_sel = self.selected_sha.as_deref() == Some(row.sha.as_str());
                            let w = ui.available_width();
                            let (rect, resp) =
                                ui.allocate_exact_size(vec2(w, 22.0), Sense::click());
                            if is_sel {
                                ui.painter().rect_filled(rect, 0.0, palette.selection_bg);
                            } else if resp.hovered() {
                                ui.painter().rect_filled(rect, 0.0, palette.hover_bg);
                            }

                            // Exact VS Code scmHistory.ts swimlane rails on the left
                            let lane_rect = Rect::from_min_max(
                                rect.min,
                                pos2(rect.min.x + lane_col_w, rect.max.y),
                            );
                            paint_graph_lane_cell(
                                ui.painter(),
                                lane_rect,
                                row,
                                11.0,
                                if is_sel {
                                    palette.selection_bg
                                } else {
                                    palette.sidebar_bg
                                },
                            );

                            // In `Auto` mode keep compact SCM rows clean like VS Code (only HEAD/remote/tag pills);
                            // in `All` mode display all local & remote pills.
                            let mut right_x = rect.max.x - 2.0;
                            let visible_refs: Vec<&GitRefBadge> = row
                                .refs
                                .iter()
                                .filter(|b| {
                                    self.graph_all_branches
                                        || matches!(
                                            b.kind,
                                            GitRefKind::HeadBranch
                                                | GitRefKind::HeadDetached
                                                | GitRefKind::Tag
                                        )
                                        || (row.is_head
                                            && matches!(b.kind, GitRefKind::RemoteBranch))
                                })
                                .collect();
                            for badge in visible_refs.iter().rev().take(2) {
                                right_x = paint_compact_ref_pill(
                                    ui.painter(),
                                    badge,
                                    right_x,
                                    rect.center().y,
                                    palette,
                                );
                                right_x -= 3.0;
                            }

                            // Commit subject clipped cleanly between lanes and ref pills
                            let text_clip = Rect::from_min_max(
                                pos2(lane_rect.max.x + 2.0, rect.min.y),
                                pos2(right_x.max(lane_rect.max.x + 24.0), rect.max.y),
                            );
                            let fg = if row.is_head {
                                Color32::WHITE
                            } else {
                                palette.editor_fg
                            };
                            let font = if row.is_head {
                                FontId::new(12.0, crate::ui::fonts::ui_semibold_family())
                            } else {
                                FontId::proportional(12.0)
                            };
                            ui.painter().with_clip_rect(text_clip).text(
                                pos2(text_clip.min.x, rect.center().y),
                                Align2::LEFT_CENTER,
                                &row.subject,
                                font,
                                fg,
                            );

                            let tip = format!(
                                "{}  ({})\n{} \u{2022} {}\nClick to inspect in Full Commit Graph",
                                row.subject, row.short_sha, row.author, row.relative_time
                            );
                            if resp.on_hover_text(tip).clicked() {
                                clicked_sha = Some(row.sha.clone());
                            }
                        }
                    });
            }

            if let Some(sha) = clicked_sha {
                self.request_inspect_commit(repo_root, sha);
                outcome.open_full_graph = true;
            }
        }

        // Collapsible `> Git History` footer bar right underneath Graph (full-bleed edge-to-edge)
        let gl_top = ui.available_rect_before_wrap();
        ui.painter().line_segment(
            [
                pos2(gl_top.min.x, gl_top.min.y),
                pos2(gl_top.max.x, gl_top.min.y),
            ],
            Stroke::new(1.0_f32, palette.border),
        );
        egui::Frame::new()
            .inner_margin(Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                    let chev = if self.scm_gitlens_expanded {
                        Codicon::ChevronDown
                    } else {
                        Codicon::ChevronRight
                    };
                    inline_icon(ui, chev, 12.0, palette.muted_fg);
                    if ui
                        .selectable_label(
                            false,
                            RichText::new("Git History")
                                .size(12.0)
                                .strong()
                                .color(palette.editor_fg),
                        )
                        .clicked()
                    {
                        self.scm_gitlens_expanded = !self.scm_gitlens_expanded;
                    }
                });
            });

        if self.scm_gitlens_expanded {
            ui.add_space(3.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                if gitlens_quick_row(ui, Codicon::GitGraphIcon, "Open Full Commit Graph", palette)
                    .clicked()
                {
                    outcome.open_full_graph = true;
                }
                if gitlens_quick_row(
                    ui,
                    Codicon::GitCommit,
                    if inline_blame_on {
                        "Inline Current-Line Blame: ON"
                    } else {
                        "Inline Current-Line Blame: OFF"
                    },
                    palette,
                )
                .clicked()
                {
                    outcome.toggle_inline_blame = true;
                }
                if gitlens_quick_row(
                    ui,
                    Codicon::Flame,
                    if heatmap_on {
                        "Blame Heatmap Gutter: ON"
                    } else {
                        "Blame Heatmap Gutter: OFF"
                    },
                    palette,
                )
                .clicked()
                {
                    outcome.toggle_heatmap_gutter = true;
                }
                if gitlens_quick_row(
                    ui,
                    Codicon::GitCompare,
                    "Search & Compare References...",
                    palette,
                )
                .clicked()
                {
                    outcome.open_gitlens_sidebar = Some(GitProSubTab::Compare);
                }
                if gitlens_quick_row(
                    ui,
                    Codicon::Organization,
                    "Worktrees, Stashes & Contributors...",
                    palette,
                )
                .clicked()
                {
                    outcome.open_gitlens_sidebar = Some(GitProSubTab::Insights);
                }
            });
        }

        outcome
    }

    /// Full-Screen Center **Commit Graph & Inspector** Tab.
    pub fn render_commit_graph_tab(
        &mut self,
        ui: &mut egui::Ui,
        palette: &ResolvedUiPalette,
        repo_root: &Path,
    ) -> GitProUiOutcome {
        let mut outcome = GitProUiOutcome::default();
        self.ensure_graph_loaded(repo_root);

        // Top Toolbar
        egui::Frame::new()
            .fill(palette.sidebar_bg)
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    inline_icon(ui, Codicon::GitGraphIcon, 16.0, palette.link_fg);
                    ui.label(
                        RichText::new("Commit Graph")
                            .size(14.0)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.add_space(6.0);
                    let scope_label = if self.graph_all_branches {
                        "All Branches"
                    } else {
                        "Auto (HEAD)"
                    };
                    if small_action_btn(ui, scope_label, palette)
                        .on_hover_text(
                            "Toggle between current branch (Auto) and all branches (All)",
                        )
                        .clicked()
                    {
                        self.graph_all_branches = !self.graph_all_branches;
                        self.refresh_graph(repo_root);
                    }
                    ui.add_space(8.0);

                    // Live Search Commits input
                    let search_w = (ui.available_width() - 250.0).clamp(160.0, 340.0);
                    egui::Frame::new()
                        .fill(palette.input_bg)
                        .stroke(Stroke::new(1.0_f32, palette.input_border))
                        .corner_radius(CornerRadius::same(3))
                        .inner_margin(Margin::symmetric(6, 3))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                inline_icon(ui, Codicon::Search, 12.0, palette.muted_fg);
                                let resp = ui.add(
                                    egui::TextEdit::singleline(&mut self.graph_search)
                                        .frame(false)
                                        .desired_width(search_w)
                                        .hint_text("Search commits, authors, SHAs, branches..."),
                                );
                                if resp.changed() && self.graph_search != self.graph_last_query {
                                    self.refresh_graph(repo_root);
                                }
                            });
                        });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                        if icon_button(
                            ui,
                            Codicon::Refresh,
                            24.0,
                            14.0,
                            "Refresh Commit Graph",
                            palette.editor_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            self.refresh_graph(repo_root);
                        }
                        if icon_button(
                            ui,
                            Codicon::CloudUpload,
                            24.0,
                            14.0,
                            "Push Current Branch",
                            palette.editor_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            self.spawn_git_action(repo_root, "Pushed to remote.".into(), |s| {
                                s.push_current()
                            });
                        }
                        if icon_button(
                            ui,
                            Codicon::CloudDownload,
                            24.0,
                            14.0,
                            "Pull Current Branch",
                            palette.editor_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            self.spawn_git_action(
                                repo_root,
                                "Pulled latest changes.".into(),
                                |s| s.pull_current(),
                            );
                        }
                        if icon_button(
                            ui,
                            Codicon::Sync,
                            24.0,
                            14.0,
                            "Fetch All Remotes",
                            palette.editor_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            self.spawn_git_action(repo_root, "Fetched all remotes.".into(), |s| {
                                s.fetch_all()
                            });
                        }
                        ui.label(
                            RichText::new(format!("{} commits", self.graph.rows.len()))
                                .size(11.5)
                                .color(palette.muted_fg),
                        );
                    });
                });
            });

        let total_w = ui.available_width();
        let inspector_w = (total_w * 0.37).clamp(280.0, 440.0);
        let table_w = (total_w - inspector_w - 2.0).max(320.0);
        let avail_h = ui.available_height();

        let mut select_sha: Option<String> = None;

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

            // LEFT 63%: Multi-lane Commit Graph Table
            ui.allocate_ui_with_layout(
                vec2(table_w, avail_h),
                Layout::top_down(Align::Min),
                |ui| {
                    let lanes_w = ((self.graph.max_lanes.clamp(1, 8)) as f32) * 14.0 + 16.0;
                    let author_w = 128.0_f32;
                    let time_w = 96.0_f32;
                    let sha_w = 64.0_f32;

                    // Column Header
                    egui::Frame::new()
                        .fill(palette.card_bg)
                        .inner_margin(Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            let (hr, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 16.0),
                                Sense::hover(),
                            );
                            let p = ui.painter();
                            p.text(
                                pos2(hr.min.x + 4.0, hr.center().y),
                                Align2::LEFT_CENTER,
                                "GRAPH",
                                FontId::proportional(10.5),
                                palette.muted_fg,
                            );
                            p.text(
                                pos2(hr.min.x + lanes_w + 6.0, hr.center().y),
                                Align2::LEFT_CENTER,
                                "COMMIT MESSAGE & REFS",
                                FontId::proportional(10.5),
                                palette.muted_fg,
                            );
                            p.text(
                                pos2(hr.max.x - sha_w - time_w - author_w, hr.center().y),
                                Align2::LEFT_CENTER,
                                "AUTHOR",
                                FontId::proportional(10.5),
                                palette.muted_fg,
                            );
                            p.text(
                                pos2(hr.max.x - sha_w - time_w, hr.center().y),
                                Align2::LEFT_CENTER,
                                "DATE",
                                FontId::proportional(10.5),
                                palette.muted_fg,
                            );
                            p.text(
                                pos2(hr.max.x - sha_w, hr.center().y),
                                Align2::LEFT_CENTER,
                                "SHA",
                                FontId::proportional(10.5),
                                palette.muted_fg,
                            );
                        });

                    ScrollArea::vertical()
                        .id_salt("oxide_full_commit_graph_table")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                            for row in &self.graph.rows {
                                let is_sel = self.selected_sha.as_deref() == Some(row.sha.as_str());
                                let w = ui.available_width();
                                let (rect, resp) =
                                    ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
                                if is_sel {
                                    ui.painter().rect_filled(rect, 0.0, palette.selection_bg);
                                } else if resp.hovered() {
                                    ui.painter().rect_filled(rect, 0.0, palette.hover_bg);
                                }
                                ui.painter().line_segment(
                                    [rect.left_bottom(), rect.right_bottom()],
                                    Stroke::new(0.5_f32, palette.border.gamma_multiply(0.5)),
                                );

                                // Graph Lanes
                                let lane_rect = Rect::from_min_max(
                                    pos2(rect.min.x + 8.0, rect.min.y),
                                    pos2(rect.min.x + 8.0 + lanes_w, rect.max.y),
                                );
                                paint_graph_lane_cell(
                                    ui.painter(),
                                    lane_rect,
                                    row,
                                    14.0,
                                    if is_sel {
                                        palette.selection_bg
                                    } else {
                                        palette.editor_bg
                                    },
                                );

                                // Ref pills right next to graph lanes + Subject
                                let right_cols_start =
                                    rect.max.x - sha_w - time_w - author_w - 12.0;
                                let mut x = lane_rect.max.x + 4.0;
                                for badge in row.refs.iter().take(3) {
                                    x = paint_inline_ref_pill(
                                        ui.painter(),
                                        badge,
                                        x,
                                        rect.center().y,
                                        palette,
                                    );
                                    x += 4.0;
                                }

                                let msg_clip = Rect::from_min_max(
                                    pos2(x, rect.min.y),
                                    pos2(right_cols_start.max(x + 30.0), rect.max.y),
                                );
                                ui.painter().with_clip_rect(msg_clip).text(
                                    pos2(msg_clip.min.x, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    &row.subject,
                                    if row.is_head {
                                        FontId::new(12.5, crate::ui::fonts::ui_semibold_family())
                                    } else {
                                        FontId::proportional(12.5)
                                    },
                                    if row.is_head || is_sel {
                                        Color32::WHITE
                                    } else {
                                        palette.editor_fg
                                    },
                                );

                                // Author, Date, Short SHA columns
                                let author_clip = Rect::from_min_max(
                                    pos2(rect.max.x - sha_w - time_w - author_w - 4.0, rect.min.y),
                                    pos2(rect.max.x - sha_w - time_w - 6.0, rect.max.y),
                                );
                                ui.painter().with_clip_rect(author_clip).text(
                                    pos2(author_clip.min.x, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    &row.author,
                                    FontId::proportional(11.5),
                                    palette.muted_fg,
                                );
                                let date_clip = Rect::from_min_max(
                                    pos2(rect.max.x - sha_w - time_w - 4.0, rect.min.y),
                                    pos2(rect.max.x - sha_w - 6.0, rect.max.y),
                                );
                                ui.painter().with_clip_rect(date_clip).text(
                                    pos2(date_clip.min.x, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    &row.relative_time,
                                    FontId::proportional(11.5),
                                    palette.muted_fg,
                                );
                                ui.painter().text(
                                    pos2(rect.max.x - sha_w - 4.0, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    &row.short_sha,
                                    FontId::monospace(11.5),
                                    palette.link_fg,
                                );

                                if resp.clicked() {
                                    select_sha = Some(row.sha.clone());
                                }
                            }
                        });
                },
            );

            // Vertical divider
            let div_r = ui.available_rect_before_wrap();
            ui.painter().line_segment(
                [div_r.left_top(), pos2(div_r.min.x, div_r.min.y + avail_h)],
                Stroke::new(1.0_f32, palette.border),
            );
            ui.add_space(1.0);

            // RIGHT 37%: Live Commit Inspector
            ui.allocate_ui_with_layout(
                vec2(inspector_w, avail_h),
                Layout::top_down(Align::Min),
                |ui| {
                    egui::Frame::new()
                        .fill(palette.sidebar_bg)
                        .inner_margin(Margin::symmetric(12, 10))
                        .show(ui, |ui| {
                            self.render_commit_inspector_pane(ui, palette, repo_root, &mut outcome);
                        });
                },
            );
        });

        if let Some(sha) = select_sha {
            self.request_inspect_commit(repo_root, sha);
        }

        outcome
    }

    fn render_commit_inspector_pane(
        &mut self,
        ui: &mut egui::Ui,
        palette: &ResolvedUiPalette,
        repo_root: &Path,
        outcome: &mut GitProUiOutcome,
    ) {
        ui.horizontal(|ui| {
            inline_icon(ui, Codicon::GitCommit, 14.0, palette.link_fg);
            ui.label(
                RichText::new("COMMIT INSPECTOR")
                    .size(11.0)
                    .strong()
                    .color(palette.muted_fg),
            );
        });
        ui.add_space(6.0);

        if self.detail_loading {
            ui.label(
                RichText::new("Inspecting commit...")
                    .size(12.0)
                    .color(palette.muted_fg),
            );
            return;
        }
        let Some(detail) = self.commit_detail.clone() else {
            ui.label(
                RichText::new(
                    "Select any commit in the graph to inspect its diff, metadata, and actions.",
                )
                .size(12.0)
                .color(palette.muted_fg),
            );
            return;
        };

        ScrollArea::vertical()
            .id_salt("oxide_commit_inspector_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.label(
                    RichText::new(&detail.subject)
                        .size(13.5)
                        .strong()
                        .color(Color32::WHITE),
                );
                if !detail.body.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(&detail.body)
                            .size(12.0)
                            .color(palette.editor_fg),
                    );
                }
                ui.add_space(6.0);

                // Author, date, SHA + Copy SHA
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&detail.author)
                            .size(12.0)
                            .strong()
                            .color(palette.editor_fg),
                    );
                    ui.label(
                        RichText::new(format!("<{}>", detail.author_email))
                            .size(11.0)
                            .color(palette.muted_fg),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{} ({})", detail.relative_time, detail.date_iso))
                            .size(11.0)
                            .color(palette.muted_fg),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&detail.short_sha)
                            .monospace()
                            .size(12.0)
                            .color(palette.link_fg),
                    );
                    if icon_button(
                        ui,
                        Codicon::Copy,
                        20.0,
                        12.0,
                        "Copy Full Commit SHA",
                        palette.muted_fg,
                        palette.hover_bg,
                    )
                    .clicked()
                    {
                        outcome.copy_text = Some(detail.sha.clone());
                        outcome.notify_info = Some(format!("Copied SHA {}", detail.short_sha));
                    }
                });

                ui.add_space(8.0);
                // 1-Click GitLens Pro Commit Actions
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                    if small_action_btn(ui, "Checkout", palette).clicked() {
                        let sha = detail.sha.clone();
                        self.spawn_git_action(
                            repo_root,
                            format!("Checked out {}", detail.short_sha),
                            move |s| s.checkout_ref(&sha),
                        );
                    }
                    if small_action_btn(ui, "Cherry-Pick", palette).clicked() {
                        let sha = detail.sha.clone();
                        self.spawn_git_action(
                            repo_root,
                            format!("Cherry-picked {}", detail.short_sha),
                            move |s| s.cherry_pick(&sha),
                        );
                    }
                    if small_action_btn(ui, "Revert", palette).clicked() {
                        let sha = detail.sha.clone();
                        self.spawn_git_action(
                            repo_root,
                            format!("Reverted {}", detail.short_sha),
                            move |s| s.revert_commit(&sha),
                        );
                    }
                });

                ui.add_space(6.0);
                // Create Branch at Commit / Create Tag at Commit
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.branch_at_commit_input)
                            .desired_width(135.0)
                            .hint_text("New branch name..."),
                    );
                    if small_action_btn(ui, "Branch Here", palette).clicked()
                        && !self.branch_at_commit_input.trim().is_empty()
                    {
                        let br = self.branch_at_commit_input.trim().to_string();
                        let sha = detail.sha.clone();
                        self.branch_at_commit_input.clear();
                        self.spawn_git_action(
                            repo_root,
                            format!("Created branch '{br}' at {}", detail.short_sha),
                            move |s| s.create_branch_at(&br, &sha),
                        );
                    }
                });
                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.tag_at_commit_input)
                            .desired_width(135.0)
                            .hint_text("New tag (e.g. v1.0)..."),
                    );
                    if small_action_btn(ui, "Tag Here", palette).clicked()
                        && !self.tag_at_commit_input.trim().is_empty()
                    {
                        let tag = self.tag_at_commit_input.trim().to_string();
                        let sha = detail.sha.clone();
                        self.tag_at_commit_input.clear();
                        self.spawn_git_action(
                            repo_root,
                            format!("Created tag '{tag}'"),
                            move |s| s.create_tag(&tag, Some(&sha)).map(|()| String::new()),
                        );
                    }
                });

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(4.0);

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("FILES CHANGED ({})", detail.files.len()))
                            .size(11.0)
                            .strong()
                            .color(palette.muted_fg),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("-{}", detail.total_deletions))
                                .size(11.0)
                                .color(palette.gutter_deleted),
                        );
                        ui.label(
                            RichText::new(format!("+{}", detail.total_additions))
                                .size(11.0)
                                .color(palette.gutter_added),
                        );
                    });
                });
                ui.add_space(4.0);

                for file in &detail.files {
                    let fname = file.path.rsplit('/').next().unwrap_or(&file.path);
                    let st_col = match file.status.as_str() {
                        "A" => palette.gutter_added,
                        "D" => palette.gutter_deleted,
                        _ => Color32::from_rgb(0xE2, 0xC0, 0x8D),
                    };
                    let row_resp = ui
                        .horizontal(|ui| {
                            ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                            inline_seti_file_icon(ui, fname, 14.0);
                            let resp = ui.selectable_label(
                                false,
                                RichText::new(fname).size(12.0).color(st_col),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(&file.status)
                                        .size(10.5)
                                        .strong()
                                        .color(st_col),
                                );
                                if file.deletions > 0 {
                                    ui.label(
                                        RichText::new(format!("-{}", file.deletions))
                                            .size(10.5)
                                            .color(palette.gutter_deleted),
                                    );
                                }
                                if file.additions > 0 {
                                    ui.label(
                                        RichText::new(format!("+{}", file.additions))
                                            .size(10.5)
                                            .color(palette.gutter_added),
                                    );
                                }
                            });
                            resp
                        })
                        .inner;
                    if row_resp
                        .on_hover_text(format!(
                            "{}\nClick to open Side-by-Side Diff ({}^..{})",
                            file.path, detail.short_sha, detail.short_sha
                        ))
                        .clicked()
                    {
                        outcome.open_commit_file_diff =
                            Some((detail.sha.clone(), file.path.clone()));
                    }
                }
            });
    }

    /// Renders the dedicated Activity Bar **GitLens Pro** Sidebar (`Commits`, `File`, `Line`,
    /// `Branches`, `Stashes`, `Tags`, `Worktrees`, `Compare`, `Insights`).
    pub fn render_gitlens_sidebar(
        &mut self,
        ui: &mut egui::Ui,
        palette: &ResolvedUiPalette,
        sctx: GitLensSidebarCtx<'_>,
    ) -> GitProUiOutcome {
        let GitLensSidebarCtx {
            repo_root,
            active_rel_path,
            active_cursor_line,
            inline_blame_on,
            heatmap_on,
        } = sctx;
        let mut outcome = GitProUiOutcome::default();

        // Sidebar Header
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("GIT GRAPH")
                    .size(11.0)
                    .strong()
                    .color(palette.muted_fg),
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                if let Some(root) = repo_root {
                    if icon_button(
                        ui,
                        Codicon::Refresh,
                        20.0,
                        13.0,
                        "Refresh Git Graph & History Views",
                        palette.muted_fg,
                        palette.hover_bg,
                    )
                    .clicked()
                    {
                        self.refresh_graph(root);
                        self.refresh_pro_views(root);
                        self.file_history_path = None;
                        self.line_history_key = None;
                        self.invalidate_blame();
                    }
                }
                if icon_button(
                    ui,
                    Codicon::Flame,
                    20.0,
                    13.0,
                    "Toggle Blame Heatmap Gutter",
                    if heatmap_on {
                        Color32::from_rgb(0xF9, 0x73, 0x16)
                    } else {
                        palette.muted_fg
                    },
                    palette.hover_bg,
                )
                .clicked()
                {
                    outcome.toggle_heatmap_gutter = true;
                }
                if icon_button(
                    ui,
                    Codicon::GitCommit,
                    20.0,
                    13.0,
                    "Toggle Current-Line Blame Annotation",
                    if inline_blame_on {
                        palette.link_fg
                    } else {
                        palette.muted_fg
                    },
                    palette.hover_bg,
                )
                .clicked()
                {
                    outcome.toggle_inline_blame = true;
                }
                if icon_button(
                    ui,
                    Codicon::GitGraphIcon,
                    20.0,
                    13.0,
                    "Open Full-Screen Commit Graph",
                    palette.link_fg,
                    palette.hover_bg,
                )
                .clicked()
                {
                    outcome.open_full_graph = true;
                }
            });
        });

        let Some(root) = repo_root else {
            ui.add_space(8.0);
            ui.label(
                RichText::new("No Git repository detected in the current workspace.")
                    .size(12.0)
                    .color(palette.muted_fg),
            );
            return outcome;
        };

        self.ensure_graph_loaded(root);
        self.ensure_pro_views_loaded(root);

        ui.add_space(5.0);
        // Full-width primary Pro CTA: Open Commit Graph
        let graph_btn = egui::Button::new(
            RichText::new("Open Full Commit Graph")
                .size(12.0)
                .color(Color32::WHITE),
        )
        .fill(palette.button_bg)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(2));
        if ui
            .add_sized(vec2(ui.available_width(), 24.0), graph_btn)
            .clicked()
        {
            outcome.open_full_graph = true;
        }

        ui.add_space(6.0);
        // Wrapped sub-tab pills for all 9 GitLens Pro views
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
            for (tab, label) in GitProSubTab::ALL {
                let sel = self.active_sub_tab == tab;
                let btn = egui::Button::new(RichText::new(label).size(11.0).color(if sel {
                    Color32::WHITE
                } else {
                    palette.muted_fg
                }))
                .fill(if sel { palette.accent } else { palette.card_bg })
                .stroke(Stroke::new(
                    1.0_f32,
                    if sel { palette.accent } else { palette.border },
                ))
                .corner_radius(CornerRadius::same(3));
                if ui.add(btn).clicked() {
                    self.active_sub_tab = tab;
                    if matches!(
                        tab,
                        GitProSubTab::Branches
                            | GitProSubTab::Stashes
                            | GitProSubTab::TagsRemotes
                            | GitProSubTab::Worktrees
                            | GitProSubTab::Insights
                    ) {
                        self.refresh_pro_views(root);
                    }
                }
            }
        });
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(4.0);

        ScrollArea::vertical()
            .id_salt("oxide_gitlens_sidebar_body")
            .auto_shrink([false, false])
            .show(ui, |ui| match self.active_sub_tab {
                GitProSubTab::Commits => {
                    self.render_sidebar_commits(ui, palette, root, &mut outcome);
                }
                GitProSubTab::FileHistory => {
                    self.render_sidebar_file_history(
                        ui,
                        palette,
                        root,
                        active_rel_path,
                        &mut outcome,
                    );
                }
                GitProSubTab::LineHistory => {
                    self.render_sidebar_line_history(
                        ui,
                        palette,
                        root,
                        active_rel_path,
                        active_cursor_line,
                        &mut outcome,
                    );
                }
                GitProSubTab::Branches => {
                    self.render_sidebar_branches(ui, palette, root, &mut outcome);
                }
                GitProSubTab::Stashes => {
                    self.render_sidebar_stashes(ui, palette, root);
                }
                GitProSubTab::TagsRemotes => {
                    self.render_sidebar_tags_remotes(ui, palette, root);
                }
                GitProSubTab::Worktrees => {
                    self.render_sidebar_worktrees(ui, palette, root);
                }
                GitProSubTab::Compare => {
                    self.render_sidebar_compare(ui, palette, root, &mut outcome);
                }
                GitProSubTab::Insights => {
                    self.render_sidebar_insights(ui, palette);
                }
            });

        outcome
    }

    fn render_sidebar_commits(
        &mut self,
        ui: &mut egui::Ui,
        palette: &ResolvedUiPalette,
        root: &Path,
        outcome: &mut GitProUiOutcome,
    ) {
        egui::Frame::new()
            .fill(palette.input_bg)
            .stroke(Stroke::new(1.0_f32, palette.input_border))
            .corner_radius(CornerRadius::same(2))
            .inner_margin(Margin::symmetric(6, 3))
            .show(ui, |ui| {
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.graph_search)
                        .frame(false)
                        .desired_width(f32::INFINITY)
                        .hint_text("Filter commits, authors, SHAs..."),
                );
                if resp.changed() && self.graph_search != self.graph_last_query {
                    self.refresh_graph(root);
                }
            });
        ui.add_space(4.0);

        let lanes_cap = self.graph.max_lanes.clamp(1, 5);
        let lane_col_w = ((lanes_cap + 1) as f32) * 11.0;
        let mut clicked: Option<String> = None;
        for row in self.graph.rows.iter().take(80) {
            let w = ui.available_width();
            let (rect, resp) = ui.allocate_exact_size(vec2(w, 22.0), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(rect, 0.0, palette.hover_bg);
            }
            let lane_rect = Rect::from_min_max(rect.min, pos2(rect.min.x + lane_col_w, rect.max.y));
            paint_graph_lane_cell(ui.painter(), lane_rect, row, 11.0, palette.sidebar_bg);

            let text_clip = Rect::from_min_max(
                pos2(lane_rect.max.x + 2.0, rect.min.y),
                pos2((rect.max.x - 60.0).max(lane_rect.max.x + 20.0), rect.max.y),
            );
            ui.painter().with_clip_rect(text_clip).text(
                pos2(text_clip.min.x, rect.center().y),
                Align2::LEFT_CENTER,
                &row.subject,
                FontId::proportional(11.5),
                if row.is_head {
                    Color32::WHITE
                } else {
                    palette.editor_fg
                },
            );
            ui.painter().text(
                pos2(rect.max.x - 2.0, rect.center().y),
                Align2::RIGHT_CENTER,
                &row.short_sha,
                FontId::monospace(10.5),
                palette.link_fg,
            );
            if resp
                .on_hover_text(format!(
                    "{}\n{} \u{2022} {} ({})",
                    row.subject, row.author, row.relative_time, row.short_sha
                ))
                .clicked()
            {
                clicked = Some(row.sha.clone());
            }
        }
        if let Some(sha) = clicked {
            self.request_inspect_commit(root, sha);
            outcome.open_full_graph = true;
        }
    }

    fn render_sidebar_file_history(
        &mut self,
        ui: &mut egui::Ui,
        palette: &ResolvedUiPalette,
        root: &Path,
        active_rel_path: Option<&str>,
        outcome: &mut GitProUiOutcome,
    ) {
        let Some(rel) = active_rel_path else {
            ui.label(
                RichText::new("Open any file in the editor to view its rename-aware File History.")
                    .size(12.0)
                    .color(palette.muted_fg),
            );
            return;
        };
        self.ensure_file_history(root, rel);
        ui.label(
            RichText::new(format!("FILE HISTORY: {rel}"))
                .size(11.0)
                .strong()
                .color(palette.link_fg),
        );
        ui.add_space(4.0);
        if self.file_history_rows.is_empty() {
            ui.label(
                RichText::new("No commits found for this file.")
                    .size(11.5)
                    .color(palette.muted_fg),
            );
            return;
        }
        for row in &self.file_history_rows {
            let resp = ui.selectable_label(
                false,
                RichText::new(format!(
                    "{}  {} ({})",
                    row.short_sha,
                    truncate_chars(&row.subject, 34),
                    row.relative_time
                ))
                .size(11.5)
                .color(palette.editor_fg),
            );
            if resp
                .on_hover_text(format!(
                    "{}\n{} \u{2022} {}\nClick to open Side-by-Side Diff for {rel}",
                    row.subject, row.author, row.relative_time
                ))
                .clicked()
            {
                outcome.open_commit_file_diff = Some((row.sha.clone(), rel.to_string()));
            }
        }
    }

    fn render_sidebar_line_history(
        &mut self,
        ui: &mut egui::Ui,
        palette: &ResolvedUiPalette,
        root: &Path,
        active_rel_path: Option<&str>,
        line: u32,
        outcome: &mut GitProUiOutcome,
    ) {
        let Some(rel) = active_rel_path else {
            ui.label(
                RichText::new(
                    "Open a file and place your cursor on any line to see its Line History.",
                )
                .size(12.0)
                .color(palette.muted_fg),
            );
            return;
        };
        self.ensure_line_history(root, rel, line.max(1));
        ui.label(
            RichText::new(format!("LINE HISTORY: {rel}:{}", line.max(1)))
                .size(11.0)
                .strong()
                .color(palette.link_fg),
        );
        ui.add_space(4.0);
        if self.line_history_rows.is_empty() {
            ui.label(
                RichText::new("No commit history recorded for this line yet.")
                    .size(11.5)
                    .color(palette.muted_fg),
            );
            return;
        }
        for row in &self.line_history_rows {
            let resp = ui.selectable_label(
                false,
                RichText::new(format!(
                    "{}  {} ({})",
                    row.short_sha,
                    truncate_chars(&row.subject, 34),
                    row.relative_time
                ))
                .size(11.5)
                .color(palette.editor_fg),
            );
            if resp
                .on_hover_text(format!(
                    "{}\n{} \u{2022} {}\nClick to diff this revision",
                    row.subject, row.author, row.relative_time
                ))
                .clicked()
            {
                outcome.open_commit_file_diff = Some((row.sha.clone(), rel.to_string()));
            }
        }
    }

    fn render_sidebar_branches(
        &mut self,
        ui: &mut egui::Ui,
        palette: &ResolvedUiPalette,
        root: &Path,
        _outcome: &mut GitProUiOutcome,
    ) {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.new_branch_input)
                    .desired_width((ui.available_width() - 56.0).max(80.0))
                    .hint_text("New branch..."),
            );
            if small_action_btn(ui, "Create", palette).clicked()
                && !self.new_branch_input.trim().is_empty()
            {
                let br = self.new_branch_input.trim().to_string();
                self.new_branch_input.clear();
                self.spawn_git_action(root, format!("Created & switched to '{br}'"), move |s| {
                    s.create_branch_at(&br, "HEAD")
                });
            }
        });
        ui.add_space(6.0);

        let branches = self.branches.clone();
        for b in branches {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                inline_icon(
                    ui,
                    if b.is_remote {
                        Codicon::Cloud
                    } else {
                        Codicon::GitBranch
                    },
                    12.0,
                    if b.is_current {
                        palette.link_fg
                    } else {
                        palette.muted_fg
                    },
                );
                let label = if b.is_current {
                    format!("{} *", b.name)
                } else {
                    b.name.clone()
                };
                if ui
                    .selectable_label(
                        b.is_current,
                        RichText::new(truncate_chars(&label, 22)).size(11.5).color(
                            if b.is_current {
                                Color32::WHITE
                            } else {
                                palette.editor_fg
                            },
                        ),
                    )
                    .on_hover_text(format!(
                        "{} ({})\nClick to checkout",
                        b.name, b.commit_short
                    ))
                    .clicked()
                    && !b.is_current
                {
                    let target = b.name.clone();
                    self.spawn_git_action(root, format!("Switched to '{target}'"), move |s| {
                        s.checkout_ref(&target)
                    });
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = vec2(1.0, 0.0);
                    if !b.is_current && !b.is_remote {
                        if icon_button(
                            ui,
                            Codicon::Trash,
                            18.0,
                            11.0,
                            "Delete Branch",
                            palette.muted_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            let name = b.name.clone();
                            self.spawn_git_action(
                                root,
                                format!("Deleted branch '{name}'"),
                                move |s| s.delete_branch(&name, false),
                            );
                        }
                        if icon_button(
                            ui,
                            Codicon::GitMerge,
                            18.0,
                            11.0,
                            "Merge into Current Branch",
                            palette.muted_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            let name = b.name.clone();
                            self.spawn_git_action(
                                root,
                                format!("Merged '{name}' into current branch"),
                                move |s| s.merge_branch(&name),
                            );
                        }
                    }
                    if icon_button(
                        ui,
                        Codicon::GitCompare,
                        18.0,
                        11.0,
                        "Compare with HEAD",
                        palette.muted_fg,
                        palette.hover_bg,
                    )
                    .clicked()
                    {
                        self.active_sub_tab = GitProSubTab::Compare;
                        self.trigger_compare(root, b.name.clone(), "HEAD".into());
                    }
                });
            });
        }
    }

    fn render_sidebar_stashes(
        &mut self,
        ui: &mut egui::Ui,
        palette: &ResolvedUiPalette,
        root: &Path,
    ) {
        ui.add(
            egui::TextEdit::singleline(&mut self.stash_msg_input)
                .desired_width(f32::INFINITY)
                .hint_text("Optional stash message..."),
        );
        ui.add_space(3.0);
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.stash_include_untracked, "Include untracked");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if small_action_btn(ui, "Stash Changes", palette).clicked() {
                    let msg = self.stash_msg_input.clone();
                    let untracked = self.stash_include_untracked;
                    self.stash_msg_input.clear();
                    self.spawn_git_action(root, "Stashed working changes.".into(), move |s| {
                        s.stash_push(&msg, untracked)
                    });
                }
            });
        });
        ui.add_space(6.0);
        if self.stashes.is_empty() {
            ui.label(
                RichText::new("No stashes in this repository.")
                    .size(11.5)
                    .color(palette.muted_fg),
            );
            return;
        }
        let stashes = self.stashes.clone();
        for st in stashes {
            egui::Frame::new()
                .fill(palette.card_bg)
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(6, 5))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(&st.message)
                            .size(11.5)
                            .strong()
                            .color(palette.editor_fg),
                    );
                    ui.label(
                        RichText::new(format!("{} \u{2022} {}", st.selector, st.relative_time))
                            .size(10.5)
                            .color(palette.muted_fg),
                    );
                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        if small_action_btn(ui, "Apply", palette).clicked() {
                            let sel = st.selector.clone();
                            self.spawn_git_action(root, format!("Applied {sel}"), move |s| {
                                s.stash_apply(&sel)
                            });
                        }
                        if small_action_btn(ui, "Pop", palette).clicked() {
                            let sel = st.selector.clone();
                            self.spawn_git_action(root, format!("Popped {sel}"), move |s| {
                                s.stash_pop(&sel)
                            });
                        }
                        if small_action_btn(ui, "Drop", palette).clicked() {
                            let sel = st.selector.clone();
                            self.spawn_git_action(root, format!("Dropped {sel}"), move |s| {
                                s.stash_drop(&sel)
                            });
                        }
                    });
                });
            ui.add_space(4.0);
        }
    }

    fn render_sidebar_tags_remotes(
        &mut self,
        ui: &mut egui::Ui,
        palette: &ResolvedUiPalette,
        root: &Path,
    ) {
        ui.label(
            RichText::new("TAGS")
                .size(10.5)
                .strong()
                .color(palette.muted_fg),
        );
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.new_tag_input)
                    .desired_width((ui.available_width() - 62.0).max(80.0))
                    .hint_text("v1.0.0"),
            );
            if small_action_btn(ui, "Tag HEAD", palette).clicked()
                && !self.new_tag_input.trim().is_empty()
            {
                let name = self.new_tag_input.trim().to_string();
                self.new_tag_input.clear();
                self.spawn_git_action(root, format!("Created tag '{name}'"), move |s| {
                    s.create_tag(&name, None).map(|()| String::new())
                });
            }
        });
        ui.add_space(4.0);
        let tags = self.tags.clone();
        if tags.is_empty() {
            ui.label(RichText::new("No tags.").size(11.5).color(palette.muted_fg));
        } else {
            for t in tags {
                ui.horizontal(|ui| {
                    inline_icon(ui, Codicon::Tag, 12.0, Color32::from_rgb(0xE5, 0xA5, 0x0A));
                    ui.label(
                        RichText::new(format!("{} ({})", t.name, t.short_sha))
                            .size(11.5)
                            .color(palette.editor_fg),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(
                            ui,
                            Codicon::Trash,
                            18.0,
                            11.0,
                            "Delete Tag",
                            palette.muted_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            let name = t.name.clone();
                            self.spawn_git_action(
                                root,
                                format!("Deleted tag '{name}'"),
                                move |s| s.delete_tag(&name).map(|()| String::new()),
                            );
                        }
                    });
                });
            }
        }

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(4.0);
        ui.label(
            RichText::new("REMOTES")
                .size(10.5)
                .strong()
                .color(palette.muted_fg),
        );
        for rem in &self.remotes {
            ui.horizontal(|ui| {
                inline_icon(
                    ui,
                    Codicon::Cloud,
                    12.0,
                    Color32::from_rgb(0xA3, 0x71, 0xF7),
                );
                ui.label(
                    RichText::new(&rem.name)
                        .size(11.5)
                        .strong()
                        .color(palette.editor_fg),
                );
            });
            ui.label(
                RichText::new(&rem.fetch_url)
                    .size(10.5)
                    .color(palette.muted_fg),
            );
        }
    }

    fn render_sidebar_worktrees(
        &mut self,
        ui: &mut egui::Ui,
        palette: &ResolvedUiPalette,
        root: &Path,
    ) {
        ui.label(
            RichText::new("GIT WORKTREES")
                .size(10.5)
                .strong()
                .color(palette.muted_fg),
        );
        ui.add_space(3.0);
        ui.add(
            egui::TextEdit::singleline(&mut self.new_wt_path_input)
                .desired_width(f32::INFINITY)
                .hint_text("Worktree folder path..."),
        );
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.new_wt_branch_input)
                    .desired_width((ui.available_width() - 50.0).max(80.0))
                    .hint_text("Branch..."),
            );
            if small_action_btn(ui, "Add", palette).clicked()
                && !self.new_wt_path_input.trim().is_empty()
                && !self.new_wt_branch_input.trim().is_empty()
            {
                let p = self.new_wt_path_input.trim().to_string();
                let b = self.new_wt_branch_input.trim().to_string();
                self.new_wt_path_input.clear();
                self.new_wt_branch_input.clear();
                self.spawn_git_action(root, format!("Added worktree at {p}"), move |s| {
                    s.add_worktree(&p, &b)
                });
            }
        });
        ui.add_space(6.0);
        let wts = self.worktrees.clone();
        for wt in wts {
            egui::Frame::new()
                .fill(palette.card_bg)
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(6, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        inline_icon(ui, Codicon::FolderLibrary, 12.0, palette.link_fg);
                        ui.label(
                            RichText::new(format!("{} ({})", wt.branch, wt.head_short))
                                .size(11.5)
                                .strong()
                                .color(Color32::WHITE),
                        );
                        if !wt.is_main {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icon_button(
                                    ui,
                                    Codicon::Trash,
                                    18.0,
                                    11.0,
                                    "Remove Worktree",
                                    palette.muted_fg,
                                    palette.hover_bg,
                                )
                                .clicked()
                                {
                                    let p = wt.path.clone();
                                    self.spawn_git_action(
                                        root,
                                        format!("Removed worktree {p}"),
                                        move |s| s.remove_worktree(&p),
                                    );
                                }
                            });
                        }
                    });
                    ui.label(RichText::new(&wt.path).size(10.5).color(palette.muted_fg));
                });
            ui.add_space(4.0);
        }
    }

    fn render_sidebar_compare(
        &mut self,
        ui: &mut egui::Ui,
        palette: &ResolvedUiPalette,
        root: &Path,
        outcome: &mut GitProUiOutcome,
    ) {
        ui.label(
            RichText::new("COMPARE REFERENCES")
                .size(10.5)
                .strong()
                .color(palette.muted_fg),
        );
        ui.add_space(3.0);
        ui.add(
            egui::TextEdit::singleline(&mut self.compare_base_input)
                .desired_width(f32::INFINITY)
                .hint_text("Base ref (e.g. HEAD~5 or main)"),
        );
        ui.add_space(2.0);
        ui.add(
            egui::TextEdit::singleline(&mut self.compare_head_input)
                .desired_width(f32::INFINITY)
                .hint_text("Head ref (e.g. HEAD or feature)"),
        );
        ui.add_space(4.0);
        if ui
            .add_sized(
                vec2(ui.available_width(), 24.0),
                egui::Button::new(
                    RichText::new("Compare Refs")
                        .size(11.5)
                        .color(Color32::WHITE),
                )
                .fill(palette.button_bg)
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(2)),
            )
            .clicked()
        {
            let b = self.compare_base_input.clone();
            let h = self.compare_head_input.clone();
            self.trigger_compare(root, b, h);
        }

        ui.add_space(6.0);
        if self.compare_loading {
            ui.label(
                RichText::new("Comparing references...")
                    .size(11.5)
                    .color(palette.muted_fg),
            );
            return;
        }
        if let Some(cmp) = &self.comparison {
            ui.label(
                RichText::new(format!(
                    "{}..{}  ({} commits, {} files, +{} -{})",
                    cmp.base_ref,
                    cmp.head_ref,
                    cmp.commits.len(),
                    cmp.files.len(),
                    cmp.total_additions,
                    cmp.total_deletions
                ))
                .size(11.0)
                .color(palette.link_fg),
            );
            ui.add_space(4.0);
            for file in &cmp.files {
                let fname = file.path.rsplit('/').next().unwrap_or(&file.path);
                let resp = ui
                    .horizontal(|ui| {
                        inline_seti_file_icon(ui, fname, 13.0);
                        let r = ui.selectable_label(
                            false,
                            RichText::new(fname).size(11.5).color(palette.editor_fg),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("+{} -{}", file.additions, file.deletions))
                                    .size(10.5)
                                    .color(palette.muted_fg),
                            );
                        });
                        r
                    })
                    .inner;
                if resp
                    .on_hover_text(format!(
                        "{}\nClick to open Side-by-Side Diff ({}..{})",
                        file.path, cmp.base_ref, cmp.head_ref
                    ))
                    .clicked()
                {
                    outcome.open_ref_file_diff = Some((
                        cmp.base_ref.clone(),
                        cmp.head_ref.clone(),
                        file.path.clone(),
                    ));
                }
            }
        }
    }

    fn render_sidebar_insights(&self, ui: &mut egui::Ui, palette: &ResolvedUiPalette) {
        ui.label(
            RichText::new("CONTRIBUTORS")
                .size(10.5)
                .strong()
                .color(palette.muted_fg),
        );
        ui.add_space(4.0);
        if self.contributors.is_empty() {
            ui.label(
                RichText::new("No contributor activity yet.")
                    .size(11.5)
                    .color(palette.muted_fg),
            );
            return;
        }
        let max_c = self
            .contributors
            .iter()
            .map(|c| c.commits)
            .max()
            .unwrap_or(1)
            .max(1);
        for c in &self.contributors {
            egui::Frame::new()
                .fill(palette.card_bg)
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(6, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&c.name)
                                .size(11.5)
                                .strong()
                                .color(Color32::WHITE),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{} ({:.0}%)", c.commits, c.share_pct))
                                    .size(11.0)
                                    .color(palette.link_fg),
                            );
                        });
                    });
                    ui.label(
                        RichText::new(format!("Last commit: {}", c.latest_relative))
                            .size(10.5)
                            .color(palette.muted_fg),
                    );
                    let bar_w = ui.available_width();
                    let (bar_r, _) = ui.allocate_exact_size(vec2(bar_w, 4.0), Sense::hover());
                    ui.painter()
                        .rect_filled(bar_r, CornerRadius::same(2), palette.input_bg);
                    let frac = (c.commits as f32 / max_c as f32).clamp(0.05, 1.0);
                    let fill_r = Rect::from_min_max(
                        bar_r.min,
                        pos2(bar_r.min.x + bar_r.width() * frac, bar_r.max.y),
                    );
                    ui.painter()
                        .rect_filled(fill_r, CornerRadius::same(2), palette.accent);
                });
            ui.add_space(4.0);
        }
    }
}

/// Paints a smooth quarter-ellipse arc in screen space (zero overshoot at any scroll Y offset).
fn paint_arc(
    painter: &egui::Painter,
    center: egui::Pos2,
    rx: f32,
    ry: f32,
    start_deg: f32,
    end_deg: f32,
    stroke: Stroke,
) {
    const SEGMENTS: usize = 8;
    let mut pts = Vec::with_capacity(SEGMENTS + 1);
    for i in 0..=SEGMENTS {
        let t = i as f32 / SEGMENTS as f32;
        let rad = (start_deg + (end_deg - start_deg) * t).to_radians();
        pts.push(pos2(center.x + rx * rad.cos(), center.y + ry * rad.sin()));
    }
    painter.add(egui::Shape::line(pts, stroke));
}

/// Exact 1:1 Rust port of `microsoft/vscode/src/vs/workbench/contrib/scm/browser/scmHistory.ts`
/// (`renderSCMHistoryItemGraph`): draws crisp quarter-circle swimlane rails, lane shifts,
/// merge forks, and HEAD/merge/regular commit circles with zero dangling stubs or loop overshoot.
fn paint_graph_lane_cell(
    painter: &egui::Painter,
    rect: Rect,
    row: &CommitGraphRow,
    lane_spacing: f32,
    node_core_bg: Color32,
) {
    let w = lane_spacing;
    let lane_x =
        |index: usize| -> f32 { (rect.min.x + w * (index as f32 + 0.85)).min(rect.max.x - 4.0) };
    let top_y = rect.min.y;
    let cy = rect.center().y;
    let bot_y = rect.max.y;
    let half_h = (cy - top_y).max(1.0);
    let sw = 1.5_f32;

    let input_index = row.input_swimlanes.iter().position(|n| n.sha == row.sha);
    let circle_index = input_index.unwrap_or(row.input_swimlanes.len());
    let circle_color_idx = row
        .output_swimlanes
        .get(circle_index)
        .or_else(|| row.input_swimlanes.get(circle_index))
        .map(|n| n.color_index)
        .unwrap_or(row.color_index);

    // 1. Walk `input_swimlanes` (pass-through rails, left-shifted S-curves, and converging merges)
    let mut output_idx = 0usize;
    for (idx, in_node) in row.input_swimlanes.iter().enumerate() {
        let color = lane_color(in_node.color_index);
        let stroke = Stroke::new(sw, color);

        if in_node.sha == row.sha {
            if idx != circle_index {
                // Converging branch merging smoothly from `idx` down-and-left into `circle_index`
                let x_in = lane_x(idx);
                let x_prev = lane_x(idx.saturating_sub(1));
                let rx = (x_in - x_prev).max(1.0);
                paint_arc(painter, pos2(x_prev, top_y), rx, half_h, 0.0, 90.0, stroke);
                let x_target = lane_x(circle_index);
                if (x_prev - x_target).abs() > 0.5 {
                    painter.line_segment([pos2(x_prev, cy), pos2(x_target, cy)], stroke);
                }
            } else if !row.parents.is_empty() {
                output_idx += 1;
            }
        } else if output_idx < row.output_swimlanes.len()
            && row.output_swimlanes[output_idx].sha == in_node.sha
        {
            if idx == output_idx {
                // Uninterrupted vertical rail `|`
                let x = lane_x(idx);
                painter.line_segment([pos2(x, top_y), pos2(x, bot_y)], stroke);
            } else {
                // Lane shifts smoothly from `idx` to `output_idx` (VS Code rounded S-bend)
                let x_in = lane_x(idx);
                let x_out = lane_x(output_idx);
                let r = 5.0_f32.min(w * 0.45).min(half_h * 0.48);
                if x_in > x_out {
                    painter.line_segment([pos2(x_in, top_y), pos2(x_in, cy - r)], stroke);
                    paint_arc(painter, pos2(x_in - r, cy - r), r, r, 0.0, 90.0, stroke);
                    if x_in - r > x_out + r {
                        painter.line_segment([pos2(x_in - r, cy), pos2(x_out + r, cy)], stroke);
                    }
                    paint_arc(painter, pos2(x_out + r, cy + r), r, r, 270.0, 180.0, stroke);
                    painter.line_segment([pos2(x_out, cy + r), pos2(x_out, bot_y)], stroke);
                } else {
                    painter.line_segment([pos2(x_in, top_y), pos2(x_in, cy - r)], stroke);
                    paint_arc(painter, pos2(x_in + r, cy - r), r, r, 180.0, 90.0, stroke);
                    if x_out - r > x_in + r {
                        painter.line_segment([pos2(x_in + r, cy), pos2(x_out - r, cy)], stroke);
                    }
                    paint_arc(painter, pos2(x_out - r, cy + r), r, r, 270.0, 360.0, stroke);
                    painter.line_segment([pos2(x_out, cy + r), pos2(x_out, bot_y)], stroke);
                }
            }
            output_idx += 1;
        }
    }

    // 2. Remaining merge parent(s) branching out horizontally then curving smoothly down `╮`
    for parent_sha in row.parents.iter().skip(1) {
        let Some(parent_out_idx) = row
            .output_swimlanes
            .iter()
            .rposition(|n| &n.sha == parent_sha)
        else {
            continue;
        };
        let color = lane_color(row.output_swimlanes[parent_out_idx].color_index);
        let stroke = Stroke::new(sw, color);
        let x_circle = lane_x(circle_index);
        let x_parent = lane_x(parent_out_idx);

        if parent_out_idx > circle_index {
            let x_bend = lane_x(parent_out_idx - 1);
            let rx = (x_parent - x_bend).max(1.0);
            if (x_bend - x_circle).abs() > 0.5 {
                painter.line_segment([pos2(x_circle, cy), pos2(x_bend, cy)], stroke);
            }
            paint_arc(
                painter,
                pos2(x_bend, bot_y),
                rx,
                (bot_y - cy).max(1.0),
                270.0,
                360.0,
                stroke,
            );
        } else if parent_out_idx < circle_index {
            let x_bend = lane_x(parent_out_idx + 1);
            let rx = (x_bend - x_parent).max(1.0);
            if (x_circle - x_bend).abs() > 0.5 {
                painter.line_segment([pos2(x_circle, cy), pos2(x_bend, cy)], stroke);
            }
            paint_arc(
                painter,
                pos2(x_bend, bot_y),
                rx,
                (bot_y - cy).max(1.0),
                270.0,
                180.0,
                stroke,
            );
        }
    }

    let node_x = lane_x(circle_index);
    let node_col = lane_color(circle_color_idx);

    // 3. Draw vertical line INTO node ONLY if an input swimlane actually entered this commit!
    if let Some(in_idx) = input_index {
        let in_col = lane_color(row.input_swimlanes[in_idx].color_index);
        painter.line_segment(
            [pos2(node_x, top_y), pos2(node_x, cy)],
            Stroke::new(sw, in_col),
        );
    }

    // 4. Draw vertical line OUT OF node ONLY if this commit has a parent
    if !row.parents.is_empty() {
        painter.line_segment(
            [pos2(node_x, cy), pos2(node_x, bot_y)],
            Stroke::new(sw, node_col),
        );
    }

    // 5. Commit Circle (HEAD = `◉` ring + dot, Merge = `◎` ring + dot, Normal = `●` filled dot)
    let center = pos2(node_x, cy);
    if row.is_head {
        painter.circle_filled(center, 4.5, node_core_bg);
        painter.circle_stroke(center, 4.5, Stroke::new(1.8_f32, node_col));
        painter.circle_filled(center, 1.6, node_col);
    } else if row.parents.len() > 1 {
        painter.circle_filled(center, 4.1, node_core_bg);
        painter.circle_stroke(center, 4.1, Stroke::new(1.6_f32, node_col));
        painter.circle_filled(center, 1.5, node_col);
    } else {
        painter.circle_filled(center, 3.4, node_col);
    }
}

/// Paints a right-aligned compact ref pill (`◉ master` or purple cloud) for the narrow SCM sidebar Graph.
fn paint_compact_ref_pill(
    painter: &egui::Painter,
    badge: &GitRefBadge,
    right_x: f32,
    cy: f32,
    palette: &ResolvedUiPalette,
) -> f32 {
    match badge.kind {
        GitRefKind::RemoteBranch => {
            let r = Rect::from_center_size(pos2(right_x - 8.5, cy), vec2(17.0, 16.0));
            painter.rect_filled(
                r,
                CornerRadius::same(8),
                Color32::from_rgb(0x7C, 0x3A, 0xED),
            );
            paint_codicon(
                painter,
                Rect::from_center_size(r.center(), vec2(11.0, 11.0)),
                Codicon::Cloud,
                Color32::WHITE,
            );
            r.min.x
        }
        GitRefKind::HeadBranch | GitRefKind::HeadDetached => {
            let label = truncate_chars(&badge.name, 12);
            let gal = painter.layout_no_wrap(label, FontId::proportional(10.5), Color32::WHITE);
            let w = gal.size().x + 22.0;
            let r = Rect::from_min_max(pos2(right_x - w, cy - 8.0), pos2(right_x, cy + 8.0));
            painter.rect_filled(r, CornerRadius::same(8), palette.accent);
            paint_codicon(
                painter,
                Rect::from_center_size(pos2(r.min.x + 8.5, cy), vec2(10.0, 10.0)),
                Codicon::Target,
                Color32::WHITE,
            );
            painter.galley(
                pos2(r.min.x + 16.0, cy - gal.size().y * 0.5),
                gal,
                Color32::WHITE,
            );
            r.min.x
        }
        GitRefKind::Tag => {
            let label = truncate_chars(&badge.name, 10);
            let col = Color32::from_rgb(0xE5, 0xA5, 0x0A);
            let gal = painter.layout_no_wrap(label, FontId::proportional(10.0), col);
            let w = gal.size().x + 10.0;
            let r = Rect::from_min_max(pos2(right_x - w, cy - 7.5), pos2(right_x, cy + 7.5));
            painter.rect_stroke(
                r,
                CornerRadius::same(6),
                Stroke::new(1.0_f32, col),
                egui::StrokeKind::Inside,
            );
            painter.galley(pos2(r.min.x + 5.0, cy - gal.size().y * 0.5), gal, col);
            r.min.x
        }
        GitRefKind::LocalBranch => {
            let label = truncate_chars(&badge.name, 12);
            let col = Color32::from_rgb(0x2E, 0xC2, 0x7E);
            let gal = painter.layout_no_wrap(label, FontId::proportional(10.0), col);
            let w = gal.size().x + 10.0;
            let r = Rect::from_min_max(pos2(right_x - w, cy - 7.5), pos2(right_x, cy + 7.5));
            painter.rect_stroke(
                r,
                CornerRadius::same(6),
                Stroke::new(1.0_f32, col),
                egui::StrokeKind::Inside,
            );
            painter.galley(pos2(r.min.x + 5.0, cy - gal.size().y * 0.5), gal, col);
            r.min.x
        }
    }
}

/// Paints a left-to-right inline ref pill in the Full-Screen Commit Graph table.
fn paint_inline_ref_pill(
    painter: &egui::Painter,
    badge: &GitRefBadge,
    left_x: f32,
    cy: f32,
    palette: &ResolvedUiPalette,
) -> f32 {
    let (bg, fg, icon) = match badge.kind {
        GitRefKind::HeadBranch | GitRefKind::HeadDetached => {
            (palette.accent, Color32::WHITE, Some(Codicon::Target))
        }
        GitRefKind::RemoteBranch => (
            Color32::from_rgb(0x6D, 0x28, 0xD9),
            Color32::WHITE,
            Some(Codicon::Cloud),
        ),
        GitRefKind::Tag => (
            Color32::from_rgba_unmultiplied(0xE5, 0xA5, 0x0A, 0x35),
            Color32::from_rgb(0xF5, 0xC2, 0x11),
            Some(Codicon::Tag),
        ),
        GitRefKind::LocalBranch => (
            Color32::from_rgba_unmultiplied(0x2E, 0xC2, 0x7E, 0x35),
            Color32::from_rgb(0x57, 0xE3, 0x89),
            Some(Codicon::GitBranch),
        ),
    };
    let label = truncate_chars(&badge.name, 22);
    let gal = painter.layout_no_wrap(label, FontId::proportional(10.5), fg);
    let icon_pad = if icon.is_some() { 14.0 } else { 0.0 };
    let w = gal.size().x + icon_pad + 10.0;
    let r = Rect::from_min_max(pos2(left_x, cy - 8.5), pos2(left_x + w, cy + 8.5));
    painter.rect_filled(r, CornerRadius::same(8), bg);
    let mut tx = r.min.x + 5.0;
    if let Some(ic) = icon {
        paint_codicon(
            painter,
            Rect::from_center_size(pos2(tx + 5.0, cy), vec2(10.0, 10.0)),
            ic,
            fg,
        );
        tx += 13.0;
    }
    painter.galley(pos2(tx, cy - gal.size().y * 0.5), gal, fg);
    r.max.x
}

fn gitlens_quick_row(
    ui: &mut egui::Ui,
    icon: Codicon,
    label: &str,
    palette: &ResolvedUiPalette,
) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 22.0), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(3), palette.hover_bg);
    }
    paint_codicon(
        ui.painter(),
        Rect::from_center_size(pos2(rect.min.x + 12.0, rect.center().y), vec2(12.0, 12.0)),
        icon,
        palette.link_fg,
    );
    ui.painter().text(
        pos2(rect.min.x + 24.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(11.5),
        palette.editor_fg,
    );
    resp
}

fn small_action_btn(ui: &mut egui::Ui, label: &str, palette: &ResolvedUiPalette) -> egui::Response {
    let btn = egui::Button::new(RichText::new(label).size(11.0).color(palette.editor_fg))
        .fill(palette.input_bg)
        .stroke(Stroke::new(1.0_f32, palette.input_border))
        .corner_radius(CornerRadius::same(3));
    ui.add(btn)
}

/// Computes repo-relative path for an absolute file path inside `repo_root`.
pub fn repo_relative_path(repo_root: &Path, file_path: &Path) -> Option<String> {
    let norm_root = strip_verbatim_prefix(repo_root);
    let norm_file = strip_verbatim_prefix(file_path);
    norm_file
        .strip_prefix(&norm_root)
        .ok()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .filter(|s| !s.is_empty())
}

fn strip_verbatim_prefix(p: &Path) -> PathBuf {
    let s = p.to_string_lossy().replace('\\', "/");
    let stripped = s
        .strip_prefix("//?/")
        .or_else(|| s.strip_prefix("//./"))
        .unwrap_or(&s);
    PathBuf::from(stripped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blame_heatmap_color_transitions_from_cold_to_hot_orange() {
        let cold = blame_heat_color(0.0);
        let warm = blame_heat_color(0.6);
        let hot = blame_heat_color(1.0);
        assert_ne!(cold, warm);
        assert_ne!(warm, hot);
        assert_eq!(hot, Color32::from_rgb(0xF9, 0x73, 0x16));
    }

    #[test]
    fn inline_blame_and_status_bar_format_committed_and_uncommitted_lines() {
        let committed = BlameLineInfo {
            line: 10,
            sha: "1234567890abcdef".into(),
            short_sha: "1234567".into(),
            author: "Aaron Saji".into(),
            author_email: "aaron@oxidecode.dev".into(),
            author_time: 1700000000,
            relative_time: "5 minutes ago".into(),
            summary: "feat(git): add native GitLens Pro engine".into(),
            is_uncommitted: false,
            heat: 0.9,
        };
        let ghost = format_inline_blame_ghost(&committed);
        assert!(ghost.contains("Aaron Saji, 5 minutes ago"));
        assert!(ghost.contains("(1234567)"));
        assert_eq!(format_status_bar_blame(&committed), "Aaron, 5 minutes ago");

        let uncommitted = BlameLineInfo {
            is_uncommitted: true,
            ..committed
        };
        assert_eq!(
            format_inline_blame_ghost(&uncommitted),
            "You, Uncommitted changes"
        );
        assert_eq!(format_status_bar_blame(&uncommitted), "You (Uncommitted)");
    }

    #[test]
    fn repo_relative_path_handles_windows_verbatim_prefixes() {
        let root = Path::new(r"\\?\D:\Other Proj\rust-vscode");
        let file = Path::new(r"D:\Other Proj\rust-vscode\crates\oxide-workbench\src\lib.rs");
        assert_eq!(
            repo_relative_path(root, file).as_deref(),
            Some("crates/oxide-workbench/src/lib.rs")
        );
    }
}
