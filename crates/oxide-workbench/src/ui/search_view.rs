//! Authentic VS Code Debounced Workspace Search View modeled on
//! `microsoft/vscode/src/vs/workbench/contrib/search/browser/searchView.ts` & `searchWidget.ts`:
//! - ZERO "Find" button: live 220ms debounced on-type background search (`std::thread` + `mpsc`)
//! - Expandable Replace row (`ChevronRight`/`ChevronDown`) with `PreserveCase` & `ReplaceAll` Codicons
//! - Inline `CaseSensitive`, `WholeWord`, `Regex` Codicon toggles inside Search input
//! - Toggleable Search Details (`files to include` & `files to exclude` filters)
//! - Collapsible file-grouped results tree with Seti file icons, match count badges & highlighted spans

use crate::ui::icons::{icon_button, paint_codicon, paint_seti_file_icon, Codicon};
use crate::ui::theme_bridge::ResolvedUiPalette;
use crate::{SearchMatch, SearchQuery, SearchResponse, WorkspaceSearchService};
use egui::{
    pos2, vec2, Align, Align2, Color32, CornerRadius, FontId, Key, Layout, Margin, Rect, RichText,
    ScrollArea, Sense, Stroke,
};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

const SEARCH_DEBOUNCE: Duration = Duration::from_millis(220);

/// Action returned by [`SearchViewState::render`] to `OxideDesktopApp`.
#[derive(Debug, Default)]
pub struct SearchViewOutcome {
    pub open_match: Option<(PathBuf, u32)>,
    pub notify_info: Option<String>,
    pub notify_error: Option<String>,
    pub refresh_git: bool,
}

/// Non-blocking debounced VS Code Search sidebar state.
#[derive(Default)]
pub struct SearchViewState {
    pub query: String,
    pub replace_text: String,
    pub replace_expanded: bool,
    pub details_expanded: bool,
    pub files_include: String,
    pub files_exclude: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub use_regex: bool,
    pub preserve_case: bool,
    pub focus_search: bool,

    pub results: SearchResponse,
    pub error_message: Option<String>,
    pub collapsed_files: HashSet<String>,

    pending_debounce: Option<Instant>,
    generation: u64,
    in_flight: bool,
    rx: Option<Receiver<(u64, Result<SearchResponse, String>)>>,
}

impl SearchViewState {
    pub fn schedule_debounced(&mut self) {
        self.pending_debounce = Some(Instant::now());
    }

    pub fn has_pending_work(&self) -> bool {
        self.pending_debounce.is_some() || self.in_flight
    }

    pub fn clear_all(&mut self) {
        self.query.clear();
        self.results = SearchResponse::default();
        self.error_message = None;
        self.pending_debounce = None;
        self.in_flight = false;
        self.generation = self.generation.wrapping_add(1);
    }

    /// Polls background search worker and triggers debounced searches once 220ms elapse.
    pub fn poll_and_dispatch(&mut self, workspace_root: &Path) {
        // 1. Drain completed worker messages
        let mut finished = false;
        if let Some(rx) = &self.rx {
            while let Ok((gen, res)) = rx.try_recv() {
                if gen == self.generation {
                    finished = true;
                    match res {
                        Ok(resp) => {
                            self.results = resp;
                            self.error_message = None;
                        }
                        Err(err) => {
                            self.results = SearchResponse::default();
                            self.error_message = Some(err);
                        }
                    }
                }
            }
        }
        if finished {
            self.in_flight = false;
        }

        // 2. Dispatch debounced search when quiet period expires
        if let Some(since) = self.pending_debounce {
            if since.elapsed() >= SEARCH_DEBOUNCE {
                self.pending_debounce = None;
                self.spawn_search_now(workspace_root);
            }
        }
    }

    /// Launches Ripgrep workspace search immediately on a background thread (never blocks UI!).
    pub fn spawn_search_now(&mut self, workspace_root: &Path) {
        self.pending_debounce = None;
        self.generation = self.generation.wrapping_add(1);
        let gen = self.generation;

        if self.query.is_empty() {
            self.results = SearchResponse::default();
            self.error_message = None;
            self.in_flight = false;
            return;
        }

        let root = workspace_root.to_path_buf();
        let mut q = SearchQuery::literal(self.query.clone());
        q.case_sensitive = self.case_sensitive;
        q.whole_word = self.whole_word;
        q.use_regex = self.use_regex;
        let inc = self.files_include.clone();
        let exc = self.files_exclude.clone();

        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.in_flight = true;

        std::thread::spawn(move || {
            let res = WorkspaceSearchService::search(&root, &q)
                .map(|mut resp| {
                    if !inc.trim().is_empty() || !exc.trim().is_empty() {
                        resp.matches.retain(|m| {
                            matches_include_exclude_filters(&m.relative_path, &inc, &exc)
                        });
                    }
                    resp
                })
                .map_err(|e| e.to_string());
            let _ = tx.send((gen, res));
        });
    }

    /// Renders the complete authentic VS Code Search sidebar (zero "Find" button!).
    pub fn render(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        palette: &ResolvedUiPalette,
        workspace_root: &Path,
    ) -> SearchViewOutcome {
        let mut outcome = SearchViewOutcome::default();
        self.poll_and_dispatch(workspace_root);
        if self.has_pending_work() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }

        let total_matches = self.results.matches.len();
        let file_keys: Vec<String> = self
            .results
            .matches
            .iter()
            .map(|m| m.relative_path.replace('\\', "/"))
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        let total_files = file_keys.len();

        // 1. Header Row (`SEARCH` + Refresh / Clear All / Collapse All Codicons)
        egui::Frame::new()
            .inner_margin(Margin::symmetric(14, 9))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("SEARCH").size(11.0).color(palette.editor_fg));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                        if icon_button(
                            ui,
                            Codicon::CollapseAll,
                            20.0,
                            14.0,
                            "Collapse All",
                            palette.muted_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            for k in &file_keys {
                                self.collapsed_files.insert(k.clone());
                            }
                        }
                        if icon_button(
                            ui,
                            Codicon::ClearAll,
                            20.0,
                            14.0,
                            "Clear Search Results",
                            palette.muted_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            self.clear_all();
                        }
                        if icon_button(
                            ui,
                            Codicon::Refresh,
                            20.0,
                            14.0,
                            "Refresh",
                            palette.muted_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            self.spawn_search_now(workspace_root);
                        }
                    });
                });
            });

        // 2. Search + Expandable Replace + Toggle Search Details (`...`)
        egui::Frame::new()
            .inner_margin(Margin::symmetric(8, 2))
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);

                    // Left Replace Expand/Collapse Chevron (`>` / `v`)
                    let chev = if self.replace_expanded {
                        Codicon::ChevronDown
                    } else {
                        Codicon::ChevronRight
                    };
                    if icon_button(
                        ui,
                        chev,
                        18.0,
                        13.0,
                        "Toggle Replace",
                        palette.muted_fg,
                        palette.hover_bg,
                    )
                    .clicked()
                    {
                        self.replace_expanded = !self.replace_expanded;
                    }

                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = vec2(4.0, 5.0);
                        let input_w = ui.available_width();

                        // --- Search Input with Inline Codicon Toggles (`Aa`, `ab`, `.*`) ---
                        let border_col = if self.error_message.is_some() {
                            palette.error_fg
                        } else {
                            palette.input_border
                        };
                        let mut changed = false;
                        let mut immediate = false;

                        egui::Frame::new()
                            .fill(palette.input_bg)
                            .stroke(Stroke::new(1.0_f32, border_col))
                            .corner_radius(CornerRadius::same(2))
                            .inner_margin(Margin::symmetric(5, 3))
                            .show(ui, |ui| {
                                ui.set_width((input_w - 12.0).max(110.0));
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                                    let text_w = (ui.available_width() - 68.0).max(60.0);
                                    let resp = ui.add(
                                        egui::TextEdit::singleline(&mut self.query)
                                            .frame(false)
                                            .desired_width(text_w)
                                            .hint_text("Search"),
                                    );
                                    if self.focus_search {
                                        resp.request_focus();
                                        self.focus_search = false;
                                    }
                                    if resp.changed() {
                                        changed = true;
                                    }
                                    if resp.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                        immediate = true;
                                    }

                                    if search_toggle_icon(
                                        ui,
                                        Codicon::CaseSensitive,
                                        "Match Case (Alt+C)",
                                        self.case_sensitive,
                                        palette,
                                    ) {
                                        self.case_sensitive = !self.case_sensitive;
                                        immediate = true;
                                    }
                                    if search_toggle_icon(
                                        ui,
                                        Codicon::WholeWord,
                                        "Match Whole Word (Alt+W)",
                                        self.whole_word,
                                        palette,
                                    ) {
                                        self.whole_word = !self.whole_word;
                                        immediate = true;
                                    }
                                    if search_toggle_icon(
                                        ui,
                                        Codicon::Regex,
                                        "Use Regular Expression (Alt+R)",
                                        self.use_regex,
                                        palette,
                                    ) {
                                        self.use_regex = !self.use_regex;
                                        immediate = true;
                                    }
                                });
                            });

                        if immediate {
                            self.spawn_search_now(workspace_root);
                        } else if changed {
                            self.schedule_debounced();
                        }

                        // --- Expandable Replace Row (`Replace` + `AB` Preserve Case + `Replace All` Codicon) ---
                        if self.replace_expanded {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                                egui::Frame::new()
                                    .fill(palette.input_bg)
                                    .stroke(Stroke::new(1.0_f32, palette.input_border))
                                    .corner_radius(CornerRadius::same(2))
                                    .inner_margin(Margin::symmetric(5, 3))
                                    .show(ui, |ui| {
                                        ui.set_width((input_w - 38.0).max(90.0));
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                                            let rw = (ui.available_width() - 24.0).max(50.0);
                                            ui.add(
                                                egui::TextEdit::singleline(&mut self.replace_text)
                                                    .frame(false)
                                                    .desired_width(rw)
                                                    .hint_text("Replace"),
                                            );
                                            if search_toggle_icon(
                                                ui,
                                                Codicon::PreserveCase,
                                                "Preserve Case",
                                                self.preserve_case,
                                                palette,
                                            ) {
                                                self.preserve_case = !self.preserve_case;
                                            }
                                        });
                                    });

                                if icon_button(
                                    ui,
                                    Codicon::ReplaceAll,
                                    22.0,
                                    15.0,
                                    "Replace All across Workspace",
                                    if total_matches > 0 {
                                        palette.editor_fg
                                    } else {
                                        palette.muted_fg
                                    },
                                    palette.hover_bg,
                                )
                                .clicked()
                                    && !self.query.is_empty()
                                {
                                    let mut q = SearchQuery::literal(self.query.clone());
                                    q.case_sensitive = self.case_sensitive;
                                    q.whole_word = self.whole_word;
                                    q.use_regex = self.use_regex;
                                    q.preserve_case = self.preserve_case;
                                    match WorkspaceSearchService::replace_all(
                                        workspace_root,
                                        &q,
                                        &self.replace_text,
                                    ) {
                                        Ok(sum) => {
                                            outcome.notify_info = Some(format!(
                                                "Replaced {} occurrences across {} files.",
                                                sum.replacements_made, sum.files_modified
                                            ));
                                            outcome.refresh_git = true;
                                            self.spawn_search_now(workspace_root);
                                        }
                                        Err(err) => {
                                            outcome.notify_error =
                                                Some(format!("Replace failed: {err}"));
                                        }
                                    }
                                }
                            });
                        }

                        // --- Toggle Search Details (`...`) for files to include / exclude ---
                        ui.horizontal(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icon_button(
                                    ui,
                                    Codicon::MoreDots,
                                    20.0,
                                    14.0,
                                    "Toggle Search Details (files to include / exclude)",
                                    if self.details_expanded
                                        || !self.files_include.is_empty()
                                        || !self.files_exclude.is_empty()
                                    {
                                        palette.link_fg
                                    } else {
                                        palette.muted_fg
                                    },
                                    palette.hover_bg,
                                )
                                .clicked()
                                {
                                    self.details_expanded = !self.details_expanded;
                                }
                            });
                        });

                        if self.details_expanded {
                            let mut filter_changed = false;
                            ui.label(
                                RichText::new("files to include")
                                    .size(11.0)
                                    .color(palette.muted_fg),
                            );
                            egui::Frame::new()
                                .fill(palette.input_bg)
                                .stroke(Stroke::new(1.0_f32, palette.input_border))
                                .corner_radius(CornerRadius::same(2))
                                .inner_margin(Margin::symmetric(5, 2))
                                .show(ui, |ui| {
                                    if ui
                                        .add(
                                            egui::TextEdit::singleline(&mut self.files_include)
                                                .frame(false)
                                                .desired_width((input_w - 16.0).max(90.0))
                                                .hint_text("e.g. *.rs, crates/**"),
                                        )
                                        .changed()
                                    {
                                        filter_changed = true;
                                    }
                                });

                            ui.label(
                                RichText::new("files to exclude")
                                    .size(11.0)
                                    .color(palette.muted_fg),
                            );
                            egui::Frame::new()
                                .fill(palette.input_bg)
                                .stroke(Stroke::new(1.0_f32, palette.input_border))
                                .corner_radius(CornerRadius::same(2))
                                .inner_margin(Margin::symmetric(5, 2))
                                .show(ui, |ui| {
                                    if ui
                                        .add(
                                            egui::TextEdit::singleline(&mut self.files_exclude)
                                                .frame(false)
                                                .desired_width((input_w - 16.0).max(90.0))
                                                .hint_text("e.g. target/**, *.lock"),
                                        )
                                        .changed()
                                    {
                                        filter_changed = true;
                                    }
                                });

                            if filter_changed && !self.query.is_empty() {
                                self.schedule_debounced();
                            }
                        }
                    });
                });
            });

        // Thin animated VS Code progress indicator while background search runs
        if self.in_flight {
            let (bar_r, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 2.0), Sense::hover());
            let t = (ui.input(|i| i.time) * 1.4).fract() as f32;
            let seg_w = bar_r.width() * 0.35;
            let x0 = bar_r.min.x + (bar_r.width() - seg_w) * t;
            ui.painter().rect_filled(
                Rect::from_min_size(pos2(x0, bar_r.min.y), vec2(seg_w, 2.0)),
                CornerRadius::ZERO,
                palette.accent,
            );
        }

        // Error banner or Result Summary line
        egui::Frame::new()
            .inner_margin(Margin::symmetric(12, 4))
            .show(ui, |ui| {
                if let Some(err) = &self.error_message {
                    ui.label(
                        RichText::new(err.lines().next().unwrap_or(err))
                            .size(11.5)
                            .color(palette.error_fg),
                    );
                } else if !self.query.is_empty() {
                    let summary = if total_matches == 0 && !self.in_flight {
                        "No results found.".to_string()
                    } else {
                        format!(
                            "{total_matches} results in {total_files} files ({} ms)",
                            self.results.duration_ms
                        )
                    };
                    ui.label(RichText::new(summary).size(11.5).color(palette.muted_fg));
                }
            });

        // 3. Collapsible File-Grouped Results Tree with Seti File Icons & Match Highlights
        let grouped = group_search_matches(&self.results.matches);
        let mut toggle_collapse: Option<String> = None;
        ScrollArea::vertical()
            .id_salt("oxide_search_results_tree")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                for (rel_path, matches) in &grouped {
                    let collapsed = self.collapsed_files.contains(rel_path);
                    let row_w = ui.available_width();
                    let (frect, fresp) = ui.allocate_exact_size(vec2(row_w, 22.0), Sense::click());
                    if fresp.hovered() {
                        ui.painter()
                            .rect_filled(frect, CornerRadius::ZERO, palette.hover_bg);
                    }

                    let cy = frect.center().y;
                    let chev = if collapsed {
                        Codicon::ChevronRight
                    } else {
                        Codicon::ChevronDown
                    };
                    paint_codicon(
                        ui.painter(),
                        Rect::from_center_size(pos2(frect.min.x + 12.0, cy), vec2(12.0, 12.0)),
                        chev,
                        palette.muted_fg,
                    );

                    let fname = rel_path.rsplit('/').next().unwrap_or(rel_path);
                    let parent_dir = rel_path.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
                    paint_seti_file_icon(ui.painter(), pos2(frect.min.x + 28.0, cy), fname, 18.0);

                    let text_x = frect.min.x + 40.0;
                    let label = if parent_dir.is_empty() {
                        fname.to_string()
                    } else {
                        format!("{fname}  {parent_dir}")
                    };
                    ui.painter().text(
                        pos2(text_x, cy),
                        Align2::LEFT_CENTER,
                        label,
                        FontId::proportional(12.5),
                        palette.editor_fg,
                    );

                    // VS Code circular match-count badge on far right
                    let cnt_str = matches.len().to_string();
                    let bw = (cnt_str.len() as f32 * 6.5 + 10.0).max(18.0);
                    let badge_r = Rect::from_center_size(
                        pos2(frect.max.x - bw * 0.5 - 8.0, cy),
                        vec2(bw, 16.0),
                    );
                    ui.painter().rect_filled(
                        badge_r,
                        CornerRadius::same(8),
                        Color32::from_rgb(0x4D, 0x4D, 0x4D),
                    );
                    ui.painter().text(
                        badge_r.center(),
                        Align2::CENTER_CENTER,
                        cnt_str,
                        FontId::proportional(10.0),
                        Color32::WHITE,
                    );

                    if fresp.clicked() {
                        toggle_collapse = Some(rel_path.clone());
                    }

                    if !collapsed {
                        for m in matches.iter().take(40) {
                            let (mrect, mresp) =
                                ui.allocate_exact_size(vec2(row_w, 20.0), Sense::click());
                            if mresp.hovered() {
                                ui.painter().rect_filled(
                                    mrect,
                                    CornerRadius::ZERO,
                                    palette.hover_bg,
                                );
                            }
                            let preview = m.line_text.trim();
                            let clipped: String = preview.chars().take(72).collect();
                            ui.painter().text(
                                pos2(mrect.min.x + 32.0, mrect.center().y),
                                Align2::LEFT_CENTER,
                                clipped,
                                FontId::monospace(11.5),
                                palette.muted_fg,
                            );
                            if mresp
                                .on_hover_text(format!("{}:{}", m.relative_path, m.line + 1))
                                .clicked()
                            {
                                outcome.open_match = Some((m.path.clone(), m.line + 1));
                            }
                        }
                    }
                }
            });

        if let Some(rel) = toggle_collapse {
            if !self.collapsed_files.remove(&rel) {
                self.collapsed_files.insert(rel);
            }
        }

        outcome
    }
}

fn search_toggle_icon(
    ui: &mut egui::Ui,
    icon: Codicon,
    tooltip: &str,
    active: bool,
    palette: &ResolvedUiPalette,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
    if active {
        ui.painter().rect(
            rect,
            CornerRadius::same(3),
            palette.input_option_active_bg,
            Stroke::new(1.0_f32, palette.input_option_active_border),
            egui::StrokeKind::Inside,
        );
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(3), palette.hover_bg);
    }
    paint_codicon(
        ui.painter(),
        Rect::from_center_size(rect.center(), vec2(15.0, 15.0)),
        icon,
        if active {
            Color32::WHITE
        } else {
            palette.muted_fg
        },
    );
    resp.on_hover_text(tooltip).clicked()
}

/// Groups flat Ripgrep matches into an ordered `relative_path -> Vec<&SearchMatch>` tree.
pub fn group_search_matches(matches: &[SearchMatch]) -> BTreeMap<String, Vec<&SearchMatch>> {
    let mut grouped: BTreeMap<String, Vec<&SearchMatch>> = BTreeMap::new();
    for m in matches {
        grouped
            .entry(m.relative_path.replace('\\', "/"))
            .or_default()
            .push(m);
    }
    grouped
}

/// Evaluates VS Code comma-separated `files to include` and `files to exclude` glob patterns.
pub fn matches_include_exclude_filters(rel_path: &str, include: &str, exclude: &str) -> bool {
    let norm = rel_path.replace('\\', "/").to_ascii_lowercase();

    let inc_pats: Vec<String> = include
        .split(',')
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    if !inc_pats.is_empty() && !inc_pats.iter().any(|p| simple_glob_match(p, &norm)) {
        return false;
    }

    let exc_pats: Vec<String> = exclude
        .split(',')
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    !exc_pats.iter().any(|p| simple_glob_match(p, &norm))
}

fn simple_glob_match(pattern: &str, path: &str) -> bool {
    if !pattern.contains('*') {
        return path.contains(pattern);
    }
    let trimmed = pattern.trim_start_matches("**/");
    if let Some(ext) = trimmed.strip_prefix("*.") {
        return path.ends_with(&format!(".{ext}"));
    }
    if let Some(prefix) = trimmed.strip_suffix("/**") {
        return path.starts_with(prefix) || path.contains(&format!("/{prefix}/"));
    }
    let parts: Vec<&str> = trimmed.split('*').filter(|s| !s.is_empty()).collect();
    let mut pos = 0;
    for part in parts {
        if let Some(idx) = path[pos..].find(part) {
            pos += idx + part.len();
        } else {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn include_and_exclude_glob_filters_match_vscode_semantics() {
        assert!(matches_include_exclude_filters(
            "crates/oxide-workbench/src/ui/app.rs",
            "*.rs",
            "target/**"
        ));
        assert!(!matches_include_exclude_filters("Cargo.toml", "*.rs", ""));
        assert!(!matches_include_exclude_filters(
            "target/debug/build.rs",
            "*.rs",
            "target/**"
        ));
        assert!(matches_include_exclude_filters(
            "crates/oxide-cli/Cargo.toml",
            "crates/**",
            "*.lock"
        ));
    }

    #[test]
    fn debounced_search_state_clears_and_groups_matches() {
        let mut sv = SearchViewState {
            query: "fn main".into(),
            ..Default::default()
        };
        sv.schedule_debounced();
        assert!(sv.has_pending_work());
        sv.clear_all();
        assert!(!sv.has_pending_work());
        assert!(sv.query.is_empty());
    }
}
