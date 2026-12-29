//! Full VS Code Explorer View modeled on
//! `microsoft/vscode/src/vs/workbench/contrib/files/browser/views/explorerView.ts`
//! and `fileActions.ts`: filter-on-type, right-click context menus, inline rename (`F2`),
//! delete confirmation modal, Git status badges, Reveal in OS Explorer, and clickable Outline.

use crate::ui::icons::{file_type_badge, icon_button, inline_icon, paint_codicon, Codicon};
use crate::ui::quick_access::extract_document_symbols;
use crate::ui::theme_bridge::ResolvedUiPalette;
use crate::{ExplorerNode, GitRepoStatus, OxideWorkbench};
use egui::{
    pos2, vec2, Align, Color32, CornerRadius, FontId, Key, Layout, Margin, Rect, RichText,
    ScrollArea, Sense, Stroke,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// High-level action emitted by [`ExplorerViewState::render`] for `OxideDesktopApp` to execute.
#[derive(Debug, Default)]
pub struct ExplorerOutcome {
    pub open_file: Option<PathBuf>,
    pub open_to_side: Option<PathBuf>,
    pub jump_to_line: Option<u32>,
    pub copy_text: Option<String>,
    pub refresh_git: bool,
    pub notify_info: Option<String>,
    pub notify_error: Option<String>,
}

/// Interactive state for the VS Code Explorer sidebar.
#[derive(Debug, Default)]
pub struct ExplorerViewState {
    pub filter_visible: bool,
    pub filter_query: String,
    pub creating_new_file: bool,
    pub creating_new_folder: bool,
    pub create_parent_dir: Option<PathBuf>,
    pub new_entry_name: String,
    pub renaming_path: Option<PathBuf>,
    pub rename_input: String,
    pub rename_focus: bool,
    pub confirm_delete_path: Option<PathBuf>,
    pub selected_path: Option<PathBuf>,
    pub outline_expanded: bool,
    pub timeline_expanded: bool,
}

impl ExplorerViewState {
    pub fn start_new_file(&mut self, parent: Option<PathBuf>) {
        self.creating_new_file = true;
        self.creating_new_folder = false;
        self.create_parent_dir = parent;
        self.new_entry_name.clear();
    }

    pub fn start_new_folder(&mut self, parent: Option<PathBuf>) {
        self.creating_new_folder = true;
        self.creating_new_file = false;
        self.create_parent_dir = parent;
        self.new_entry_name.clear();
    }

    pub fn start_rename(&mut self, path: PathBuf) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.renaming_path = Some(path);
        self.rename_input = name;
        self.rename_focus = true;
    }

    /// Renders the complete Explorer sidebar (`Explorer` header, workspace toolbar, filter box,
    /// vector file tree with Git badges & context menus, inline rename, and bottom Outline/Timeline).
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        palette: &ResolvedUiPalette,
        workbench: &Arc<OxideWorkbench>,
        workspace_root: &Path,
        workspace_name: &str,
        active_file_path: Option<&Path>,
        editor_buffer: &str,
        git_status: Option<&GitRepoStatus>,
    ) -> ExplorerOutcome {
        let mut outcome = ExplorerOutcome::default();

        // F2 renames the currently selected Explorer node (just like VS Code)
        if ui.input(|i| i.key_pressed(Key::F2)) && self.renaming_path.is_none() {
            if let Some(sel) = self.selected_path.clone() {
                self.start_rename(sel);
            }
        }

        // 1. Top "Explorer" Title Row (35px)
        egui::Frame::new()
            .inner_margin(Margin::symmetric(14, 9))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Explorer")
                            .size(11.5)
                            .color(palette.editor_fg),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                        if icon_button(
                            ui,
                            Codicon::Search,
                            20.0,
                            12.0,
                            "Filter Files in Explorer",
                            if self.filter_visible {
                                palette.link_fg
                            } else {
                                palette.muted_fg
                            },
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            self.filter_visible = !self.filter_visible;
                            if !self.filter_visible {
                                self.filter_query.clear();
                            }
                        }
                    });
                });
            });

        // Optional Filter-on-Type Search Box
        if self.filter_visible {
            egui::Frame::new()
                .inner_margin(Margin::symmetric(10, 2))
                .show(ui, |ui| {
                    egui::Frame::new()
                        .fill(palette.input_bg)
                        .stroke(Stroke::new(1.0_f32, palette.input_border))
                        .corner_radius(CornerRadius::same(2))
                        .inner_margin(Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.filter_query)
                                        .frame(false)
                                        .desired_width(ui.available_width() - 20.0)
                                        .hint_text("Filter files..."),
                                );
                                if !self.filter_query.is_empty()
                                    && icon_button(
                                        ui,
                                        Codicon::CloseX,
                                        16.0,
                                        9.0,
                                        "Clear Filter",
                                        palette.muted_fg,
                                        palette.hover_bg,
                                    )
                                    .clicked()
                                {
                                    self.filter_query.clear();
                                }
                            });
                        });
                });
        }

        // 2. Workspace Section Header (`v rust-vscode` + 4 crisp vector actions)
        egui::Frame::new()
            .inner_margin(Margin::symmetric(6, 3))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                    inline_icon(ui, Codicon::ChevronDown, 12.0, palette.editor_fg);
                    ui.label(
                        RichText::new(workspace_name)
                            .size(11.5)
                            .strong()
                            .color(palette.editor_fg),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                        if icon_button(
                            ui,
                            Codicon::CollapseAll,
                            20.0,
                            13.0,
                            "Collapse Folders in Explorer",
                            palette.muted_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            if let Ok(mut exp) = workbench.explorer.write() {
                                *exp = Some(crate::ExplorerTreeModel::open(
                                    workspace_root.to_path_buf(),
                                ));
                            }
                        }
                        if icon_button(
                            ui,
                            Codicon::Refresh,
                            20.0,
                            13.0,
                            "Refresh Explorer",
                            palette.muted_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            if let Ok(mut exp) = workbench.explorer.write() {
                                if let Some(tree) = exp.as_mut() {
                                    tree.refresh();
                                }
                            }
                            outcome.refresh_git = true;
                        }
                        if icon_button(
                            ui,
                            Codicon::NewFolder,
                            20.0,
                            13.0,
                            "New Folder...",
                            palette.muted_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            self.start_new_folder(None);
                        }
                        if icon_button(
                            ui,
                            Codicon::NewFile,
                            20.0,
                            13.0,
                            "New File...",
                            palette.muted_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            self.start_new_file(None);
                        }
                    });
                });
            });

        // Inline New File / New Folder input
        if self.creating_new_file || self.creating_new_folder {
            egui::Frame::new()
                .inner_margin(Margin::symmetric(10, 4))
                .show(ui, |ui| {
                    let base_dir = self
                        .create_parent_dir
                        .clone()
                        .unwrap_or_else(|| workspace_root.to_path_buf());
                    if let Ok(rel) = base_dir.strip_prefix(workspace_root) {
                        if !rel.as_os_str().is_empty() {
                            ui.label(
                                RichText::new(format!(
                                    "In {}/",
                                    rel.to_string_lossy().replace('\\', "/")
                                ))
                                .size(10.0)
                                .color(palette.muted_fg),
                            );
                        }
                    }
                    ui.horizontal(|ui| {
                        let hint = if self.creating_new_folder {
                            "folder-name"
                        } else {
                            "filename.rs"
                        };
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.new_entry_name)
                                .hint_text(hint)
                                .desired_width(ui.available_width() - 36.0),
                        );
                        resp.request_focus();
                        if ui.input(|i| i.key_pressed(Key::Escape)) {
                            self.creating_new_file = false;
                            self.creating_new_folder = false;
                            self.create_parent_dir = None;
                        }
                        let submit = ui.small_button("OK").clicked()
                            || (ui.input(|i| i.key_pressed(Key::Enter))
                                && !self.new_entry_name.trim().is_empty());
                        if submit && !self.new_entry_name.trim().is_empty() {
                            let target = base_dir.join(self.new_entry_name.trim());
                            if self.creating_new_folder {
                                if let Err(e) = std::fs::create_dir_all(&target) {
                                    outcome.notify_error =
                                        Some(format!("Create folder failed: {e}"));
                                }
                            } else {
                                if let Some(parent) = target.parent() {
                                    let _ = std::fs::create_dir_all(parent);
                                }
                                match std::fs::write(&target, "") {
                                    Ok(()) => outcome.open_file = Some(target),
                                    Err(e) => {
                                        outcome.notify_error =
                                            Some(format!("Create file failed: {e}"));
                                    }
                                }
                            }
                            if let Ok(mut exp) = workbench.explorer.write() {
                                if let Some(tree) = exp.as_mut() {
                                    tree.refresh();
                                }
                            }
                            outcome.refresh_git = true;
                            self.creating_new_file = false;
                            self.creating_new_folder = false;
                            self.create_parent_dir = None;
                            self.new_entry_name.clear();
                        }
                    });
                });
        }

        // Reserve bottom space for pinned `Outline` & `Timeline` accordions
        let bottom_reserve = if self.outline_expanded || self.timeline_expanded {
            175.0
        } else {
            54.0
        };
        let tree_height = (ui.available_height() - bottom_reserve).max(120.0);

        let all_rows = workbench
            .explorer
            .read()
            .ok()
            .and_then(|g| g.as_ref().map(|t| t.rows().to_vec()))
            .unwrap_or_default();
        let rows = filter_explorer_rows(&all_rows, &self.filter_query);
        let git_badges = build_git_badge_map(git_status);

        let mut dir_to_toggle: Option<PathBuf> = None;
        let mut rename_commit: Option<(PathBuf, String)> = None;
        let mut rename_cancel = false;

        ScrollArea::vertical()
            .id_salt("oxide_explorer_tree")
            .max_height(tree_height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 1.0);
                for node in rows {
                    let is_active = active_file_path == Some(node.path.as_path());
                    let is_selected = self.selected_path.as_deref() == Some(node.path.as_path());
                    let is_renaming = self.renaming_path.as_deref() == Some(node.path.as_path());

                    if is_renaming {
                        ui.horizontal(|ui| {
                            ui.add_space(10.0 + (node.depth as f32) * 12.0);
                            let resp = ui.add(
                                egui::TextEdit::singleline(&mut self.rename_input)
                                    .desired_width(ui.available_width() - 8.0),
                            );
                            if self.rename_focus {
                                resp.request_focus();
                                self.rename_focus = false;
                            }
                            if ui.input(|i| i.key_pressed(Key::Escape)) {
                                rename_cancel = true;
                            } else if ui.input(|i| i.key_pressed(Key::Enter)) {
                                rename_commit =
                                    Some((node.path.clone(), self.rename_input.clone()));
                            }
                        });
                        continue;
                    }

                    let row_w = ui.available_width();
                    let (row_rect, row_resp) =
                        ui.allocate_exact_size(vec2(row_w, 22.0), Sense::click());

                    if is_active || is_selected {
                        ui.painter()
                            .rect_filled(row_rect, 0.0, palette.selection_bg);
                    } else if row_resp.hovered() {
                        ui.painter().rect_filled(row_rect, 0.0, palette.hover_bg);
                    }

                    // Look up Git status badge (`M`, `A`, `U`, `D`)
                    let rel_key = node
                        .path
                        .strip_prefix(workspace_root)
                        .unwrap_or(&node.path)
                        .to_string_lossy()
                        .replace('\\', "/");
                    let git_badge = git_badges.get(&rel_key).copied();

                    let mut x = row_rect.min.x + 8.0 + (node.depth as f32) * 12.0;
                    let cy = row_rect.center().y;
                    let painter = ui.painter();

                    if node.is_dir {
                        let chev = if node.expanded {
                            Codicon::ChevronDown
                        } else {
                            Codicon::ChevronRight
                        };
                        paint_codicon(
                            painter,
                            Rect::from_center_size(pos2(x + 5.0, cy), vec2(10.0, 10.0)),
                            chev,
                            palette.muted_fg,
                        );
                        x += 14.0;
                        let folder = if node.expanded {
                            Codicon::FolderOpen
                        } else {
                            Codicon::FolderClosed
                        };
                        paint_codicon(
                            painter,
                            Rect::from_center_size(pos2(x + 7.0, cy), vec2(14.0, 13.0)),
                            folder,
                            palette.muted_fg,
                        );
                        x += 18.0;
                    } else {
                        x += 10.0;
                        let (badge, bcol) = file_type_badge(&node.name);
                        painter.text(
                            pos2(x + 8.0, cy),
                            egui::Align2::CENTER_CENTER,
                            badge,
                            FontId::monospace(9.5),
                            bcol,
                        );
                        x += 20.0;
                    }

                    let name_col = if is_active || is_selected {
                        Color32::WHITE
                    } else if let Some((_, gcol)) = git_badge {
                        gcol
                    } else {
                        palette.editor_fg
                    };

                    painter.text(
                        pos2(x, cy),
                        egui::Align2::LEFT_CENTER,
                        &node.name,
                        FontId::proportional(12.5),
                        name_col,
                    );

                    if let Some((letter, gcol)) = git_badge {
                        painter.text(
                            pos2(row_rect.max.x - 10.0, cy),
                            egui::Align2::RIGHT_CENTER,
                            letter,
                            FontId::monospace(10.5),
                            gcol,
                        );
                    }

                    if row_resp.clicked() {
                        self.selected_path = Some(node.path.clone());
                        if node.is_dir {
                            dir_to_toggle = Some(node.path.clone());
                        } else {
                            outcome.open_file = Some(node.path.clone());
                        }
                    }

                    // Authentic VS Code Right-Click Context Menu
                    let node_path = node.path.clone();
                    let is_dir = node.is_dir;
                    let rel_copy = rel_key.clone();
                    row_resp.context_menu(|ui| {
                        if is_dir {
                            if ui.button("New File...").clicked() {
                                self.start_new_file(Some(node_path.clone()));
                                ui.close_menu();
                            }
                            if ui.button("New Folder...").clicked() {
                                self.start_new_folder(Some(node_path.clone()));
                                ui.close_menu();
                            }
                            ui.separator();
                        } else {
                            if ui.button("Open").clicked() {
                                outcome.open_file = Some(node_path.clone());
                                ui.close_menu();
                            }
                            if ui.button("Open to the Side").clicked() {
                                outcome.open_to_side = Some(node_path.clone());
                                ui.close_menu();
                            }
                            ui.separator();
                        }
                        if ui.button("Rename   F2").clicked() {
                            self.start_rename(node_path.clone());
                            ui.close_menu();
                        }
                        if ui.button("Delete").clicked() {
                            self.confirm_delete_path = Some(node_path.clone());
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Copy Path").clicked() {
                            outcome.copy_text = Some(node_path.display().to_string());
                            outcome.notify_info = Some("Copied absolute path to clipboard.".into());
                            ui.close_menu();
                        }
                        if ui.button("Copy Relative Path").clicked() {
                            outcome.copy_text = Some(rel_copy.clone());
                            outcome.notify_info = Some("Copied relative path to clipboard.".into());
                            ui.close_menu();
                        }
                        if ui.button("Reveal in File Explorer").clicked() {
                            reveal_in_os_explorer(&node_path);
                            ui.close_menu();
                        }
                    });
                }
            });

        if rename_cancel {
            self.renaming_path = None;
        }
        if let Some((old_path, new_name)) = rename_commit {
            self.renaming_path = None;
            match safe_rename_target(&old_path, &new_name) {
                Ok(new_path) => {
                    if new_path != old_path {
                        match std::fs::rename(&old_path, &new_path) {
                            Ok(()) => {
                                if let Ok(mut exp) = workbench.explorer.write() {
                                    if let Some(tree) = exp.as_mut() {
                                        tree.refresh();
                                    }
                                }
                                outcome.refresh_git = true;
                                outcome.notify_info =
                                    Some(format!("Renamed to '{}'", new_name.trim()));
                            }
                            Err(e) => {
                                outcome.notify_error = Some(format!("Rename failed: {e}"));
                            }
                        }
                    }
                }
                Err(msg) => outcome.notify_error = Some(msg),
            }
        }

        if let Some(dir) = dir_to_toggle {
            if let Ok(mut exp) = workbench.explorer.write() {
                if let Some(tree) = exp.as_mut() {
                    tree.toggle_dir(&dir);
                }
            }
        }

        // Delete Confirmation Dialog Modal
        if let Some(del_path) = self.confirm_delete_path.clone() {
            let fname = del_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| del_path.display().to_string());
            let mut close_dialog = false;
            egui::Window::new("Delete Entry")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "Are you sure you want to permanently delete '{fname}'?"
                        ))
                        .size(13.0),
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        let del_btn =
                            egui::Button::new(RichText::new("Delete").color(Color32::WHITE))
                                .fill(palette.error_fg)
                                .stroke(Stroke::NONE);
                        if ui.add(del_btn).clicked() {
                            let res = if del_path.is_dir() {
                                std::fs::remove_dir_all(&del_path)
                            } else {
                                std::fs::remove_file(&del_path)
                            };
                            match res {
                                Ok(()) => {
                                    if let Ok(mut exp) = workbench.explorer.write() {
                                        if let Some(tree) = exp.as_mut() {
                                            tree.refresh();
                                        }
                                    }
                                    outcome.refresh_git = true;
                                    outcome.notify_info = Some(format!("Deleted '{fname}'"));
                                }
                                Err(e) => {
                                    outcome.notify_error = Some(format!("Delete failed: {e}"));
                                }
                            }
                            close_dialog = true;
                        }
                        if ui.button("Cancel").clicked() || ui.input(|i| i.key_pressed(Key::Escape))
                        {
                            close_dialog = true;
                        }
                    });
                });
            if close_dialog {
                self.confirm_delete_path = None;
            }
        }

        // 3. Pinned Bottom Accordions: Clickable `Outline` & `Timeline`
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

            if self.timeline_expanded {
                egui::Frame::new()
                    .inner_margin(Margin::symmetric(14, 4))
                    .show(ui, |ui| {
                        let branch = git_status
                            .map(|g| format!("Branch: {} ({} changes)", g.branch, g.changes.len()))
                            .unwrap_or_else(|| "No Git history in folder.".into());
                        ui.label(RichText::new(branch).size(11.0).color(palette.muted_fg));
                    });
            }
            if explorer_accordion_bar(ui, "Timeline", self.timeline_expanded, palette).clicked() {
                self.timeline_expanded = !self.timeline_expanded;
            }

            if self.outline_expanded {
                ScrollArea::vertical()
                    .id_salt("oxide_outline_scroll")
                    .max_height(110.0)
                    .show(ui, |ui| {
                        egui::Frame::new()
                            .inner_margin(Margin::symmetric(10, 4))
                            .show(ui, |ui| {
                                let symbols = extract_document_symbols(editor_buffer);
                                if symbols.is_empty() {
                                    ui.label(
                                        RichText::new("No symbols found in active editor.")
                                            .size(11.0)
                                            .color(palette.muted_fg),
                                    );
                                } else {
                                    for sym in symbols {
                                        let clicked = ui
                                            .horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(sym.kind_tag)
                                                        .monospace()
                                                        .size(9.5)
                                                        .color(palette.link_fg),
                                                );
                                                let r = ui.selectable_label(
                                                    false,
                                                    RichText::new(&sym.name)
                                                        .size(11.5)
                                                        .color(palette.editor_fg),
                                                );
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        ui.label(
                                                            RichText::new(format!(":{}", sym.line))
                                                                .monospace()
                                                                .size(10.0)
                                                                .color(palette.muted_fg),
                                                        );
                                                    },
                                                );
                                                r.clicked()
                                            })
                                            .inner;
                                        if clicked {
                                            outcome.jump_to_line = Some(sym.line);
                                        }
                                    }
                                }
                            });
                    });
            }
            if explorer_accordion_bar(ui, "Outline", self.outline_expanded, palette).clicked() {
                self.outline_expanded = !self.outline_expanded;
            }
        });

        outcome
    }
}

fn explorer_accordion_bar(
    ui: &mut egui::Ui,
    title: &str,
    expanded: bool,
    palette: &ResolvedUiPalette,
) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 24.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 0.0, palette.hover_bg);
    }
    ui.painter().line_segment(
        [rect.left_top(), rect.right_top()],
        Stroke::new(1.0_f32, palette.border),
    );
    let chev = if expanded {
        Codicon::ChevronDown
    } else {
        Codicon::ChevronRight
    };
    paint_codicon(
        ui.painter(),
        Rect::from_center_size(pos2(rect.min.x + 12.0, rect.center().y), vec2(10.0, 10.0)),
        chev,
        palette.muted_fg,
    );
    ui.painter().text(
        pos2(rect.min.x + 22.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        title,
        FontId::proportional(11.5),
        palette.editor_fg,
    );
    resp
}

/// Builds a map of normalized relative path -> `(badge_letter, color)` from Git status.
pub fn build_git_badge_map(
    git_status: Option<&GitRepoStatus>,
) -> HashMap<String, (&'static str, Color32)> {
    let mut map = HashMap::new();
    let Some(st) = git_status else {
        return map;
    };
    for change in &st.changes {
        let norm = change.path.replace('\\', "/");
        let badge = change
            .staged
            .or(change.unstaged)
            .map(|s| s.badge())
            .unwrap_or("M");
        let (letter, color) = match badge {
            "?" | "U" => ("U", Color32::from_rgb(0x73, 0xC9, 0x91)),
            "A" => ("A", Color32::from_rgb(0x73, 0xC9, 0x91)),
            "D" => ("D", Color32::from_rgb(0xC7, 0x4E, 0x39)),
            _ => ("M", Color32::from_rgb(0xE2, 0xC0, 0x8D)),
        };
        map.insert(norm, (letter, color));
    }
    map
}

/// Filters Explorer rows by case-insensitive substring match while preserving matching files/dirs.
pub fn filter_explorer_rows(rows: &[ExplorerNode], query: &str) -> Vec<ExplorerNode> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return rows.to_vec();
    }
    rows.iter()
        .filter(|n| n.name.to_lowercase().contains(&q))
        .cloned()
        .collect()
}

/// Validates a rename target name against empty names or directory traversal segments.
pub fn safe_rename_target(old_path: &Path, new_name: &str) -> Result<PathBuf, String> {
    let trimmed = new_name.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
    {
        return Err(format!("Invalid file name: '{trimmed}'"));
    }
    let parent = old_path
        .parent()
        .ok_or_else(|| "Cannot rename filesystem root".to_string())?;
    Ok(parent.join(trimmed))
}

fn reveal_in_os_explorer(path: &Path) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer")
            .arg(format!("/select,{}", path.display()))
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open")
            .arg("-R")
            .arg(path)
            .spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(dir) = if path.is_dir() {
            Some(path)
        } else {
            path.parent()
        } {
            let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contrib::git::{GitChangeEntry, GitFileStatus};

    #[test]
    fn safe_rename_rejects_traversal_and_accepts_siblings() {
        let orig = PathBuf::from("/ws/src/main.rs");
        assert!(safe_rename_target(&orig, "../evil.rs").is_err());
        assert!(safe_rename_target(&orig, "").is_err());
        assert!(safe_rename_target(&orig, "sub/file.rs").is_err());
        assert_eq!(
            safe_rename_target(&orig, "lib.rs").ok(),
            Some(PathBuf::from("/ws/src/lib.rs"))
        );
    }

    #[test]
    fn builds_git_badges_and_filters_explorer_rows() {
        let status = GitRepoStatus {
            root: PathBuf::from("/ws"),
            branch: "master".into(),
            ahead: 0,
            behind: 0,
            changes: vec![
                GitChangeEntry {
                    path: "src/app.rs".into(),
                    staged: None,
                    unstaged: Some(GitFileStatus::Modified),
                },
                GitChangeEntry {
                    path: "notes.md".into(),
                    staged: None,
                    unstaged: Some(GitFileStatus::Untracked),
                },
            ],
        };
        let badges = build_git_badge_map(Some(&status));
        assert_eq!(badges.get("src/app.rs").map(|(l, _)| *l), Some("M"));
        assert_eq!(badges.get("notes.md").map(|(l, _)| *l), Some("U"));

        let nodes = vec![
            ExplorerNode {
                path: PathBuf::from("/ws/src"),
                relative_path: "src".into(),
                name: "src".into(),
                is_dir: true,
                depth: 0,
                expanded: true,
            },
            ExplorerNode {
                path: PathBuf::from("/ws/Cargo.toml"),
                relative_path: "Cargo.toml".into(),
                name: "Cargo.toml".into(),
                is_dir: false,
                depth: 0,
                expanded: false,
            },
        ];
        let filtered = filter_explorer_rows(&nodes, "cargo");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].name, "Cargo.toml");
    }
}
