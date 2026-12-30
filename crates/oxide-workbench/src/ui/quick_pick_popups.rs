//! Authentic Top-Center VS Code Quick Pick Popups modeled directly on
//! `microsoft/vscode/extensions/git/src/commands.ts` (`git.checkout`, `Create new branch...`)
//! and `microsoft/vscode/src/vs/workbench/browser/parts/editor/editorStatus.ts`
//! (Indentation, Encoding, EOL, Language Mode, Color Theme with live preview, and Remote pickers).

use crate::contrib::git::GitBranchInfo;
use crate::ui::icons::{paint_codicon, Codicon};
use crate::ui::notifications_center::SUPPORTED_LANGUAGE_MODES;
use crate::ui::theme_bridge::ResolvedUiPalette;
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Key, Margin, Order, Rect, RichText,
    ScrollArea, Sense, Stroke, Vec2,
};

/// Active top-center Status Bar / Git Quick Pick popup mode.
#[derive(Debug, Clone)]
pub enum StatusQuickPick {
    GitCheckout {
        branches: Vec<GitBranchInfo>,
    },
    GitCreateBranch {
        from_ref: Option<String>,
    },
    GitPickBaseRef {
        branches: Vec<GitBranchInfo>,
    },
    ColorTheme {
        original_theme_id: String,
        themes: Vec<(String, String, String)>, // (id, label, ui_theme)
    },
    FileIconTheme {
        current: String,
        themes: Vec<(String, String)>, // (id, label)
    },
    LanguageMode {
        current: String,
    },
    EndOfLine {
        current: String,
    },
    Indentation {
        current_tab_size: u8,
    },
    Encoding {
        current: String,
    },
    RemoteWindow,
}

/// Action emitted back to `OxideDesktopApp` when the user confirms or previews an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusQuickPickAction {
    CheckoutBranch(String),
    CreateBranch {
        name: String,
        from_ref: Option<String>,
    },
    PreviewTheme(String),
    ApplyTheme(String),
    RevertTheme(String),
    SetIconTheme(String),
    SetLanguage(String),
    SetEol {
        to_crlf: bool,
    },
    SetTabSize(u8),
    ConvertIndentToSpaces,
    ConvertIndentToTabs,
    SetEncoding(String),
    OpenCommandPalette,
    OpenExtensions,
    Notify(String),
}

/// Single rendered row inside a VS Code Quick Pick popup.
#[derive(Debug, Clone)]
struct PickRow {
    id: String,
    icon: Codicon,
    label: String,
    description: String,
    is_active: bool,
}

/// Interactive state machine for all VS Code Status Bar & Git Branch Quick Pick popups.
#[derive(Debug, Default)]
pub struct StatusQuickPickState {
    pub active: Option<StatusQuickPick>,
    pub query: String,
    pub selected: usize,
    pub focus_input: bool,
    pub opened_frame: u64,
}

impl StatusQuickPickState {
    pub fn open(&mut self, kind: StatusQuickPick) {
        self.active = Some(kind);
        self.query.clear();
        self.selected = 0;
        self.focus_input = true;
        self.opened_frame = u64::MAX; // stamped on first render frame
    }

    pub fn is_open(&self) -> bool {
        self.active.is_some()
    }

    /// Closes the active Quick Pick and returns a theme ID to revert if a live theme preview was active.
    pub fn close_and_take_revert(&mut self) -> Option<String> {
        let revert = match &self.active {
            Some(StatusQuickPick::ColorTheme {
                original_theme_id, ..
            }) => Some(original_theme_id.clone()),
            _ => None,
        };
        self.close();
        revert
    }

    pub fn close(&mut self) {
        self.active = None;
        self.query.clear();
        self.selected = 0;
        self.opened_frame = 0;
    }

    /// Renders the active VS Code Quick Pick popup anchored at top-center (`y = 38px`).
    /// Auto-dismisses cleanly on `Escape` OR any mouse press outside the popup bounds!
    pub fn render(
        &mut self,
        ctx: &egui::Context,
        palette: &ResolvedUiPalette,
    ) -> Vec<StatusQuickPickAction> {
        let mut actions = Vec::new();
        let Some(kind) = self.active.clone() else {
            return actions;
        };

        let frame_nr = ctx.cumulative_pass_nr();
        if self.opened_frame == u64::MAX {
            self.opened_frame = frame_nr;
        }
        let can_dismiss_outside = frame_nr > self.opened_frame;

        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
        if esc {
            if let StatusQuickPick::ColorTheme {
                original_theme_id, ..
            } = &kind
            {
                actions.push(StatusQuickPickAction::RevertTheme(
                    original_theme_id.clone(),
                ));
            }
            self.close();
            return actions;
        }

        // Special single-input mode for creating a new Git branch (`git checkout -b <name>`)
        if let StatusQuickPick::GitCreateBranch { from_ref } = &kind {
            let mut commit_name: Option<String> = None;
            let title = match from_ref {
                Some(r) => format!("Create new branch from '{r}'"),
                None => "Create new branch".to_string(),
            };
            let win_resp = egui::Window::new("Git Create Branch")
                .title_bar(false)
                .resizable(false)
                .order(Order::Foreground)
                .frame(quick_pick_frame(palette))
                .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 38.0))
                .default_width(580.0)
                .min_width(580.0)
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(&title)
                            .size(12.0)
                            .strong()
                            .color(palette.editor_fg),
                    );
                    ui.add_space(4.0);
                    egui::Frame::new()
                        .fill(palette.input_bg)
                        .stroke(Stroke::new(1.0_f32, palette.accent))
                        .corner_radius(CornerRadius::same(2))
                        .inner_margin(Margin::symmetric(6, 4))
                        .show(ui, |ui| {
                            let resp = ui.add(
                                egui::TextEdit::singleline(&mut self.query)
                                    .frame(false)
                                    .desired_width(f32::INFINITY)
                                    .hint_text("Branch name (e.g. feat/my-branch)"),
                            );
                            if self.focus_input {
                                resp.request_focus();
                                self.focus_input = false;
                            }
                            if ui.input(|i| i.key_pressed(Key::Enter)) {
                                commit_name = Some(self.query.trim().to_string());
                            }
                        });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            "Please provide a new branch name (Press 'Enter' to confirm or 'Escape' to cancel)",
                        )
                        .size(11.0)
                        .color(palette.muted_fg),
                    );
                });

            if can_dismiss_outside {
                if let Some(ir) = win_resp {
                    if clicked_outside(ctx, ir.response.rect) {
                        self.close();
                        return actions;
                    }
                }
            }

            if let Some(name) = commit_name {
                if !name.is_empty() {
                    actions.push(StatusQuickPickAction::CreateBranch {
                        name,
                        from_ref: from_ref.clone(),
                    });
                    self.close();
                }
            }
            return actions;
        }

        let (placeholder, rows) = build_rows_for_pick(&kind, &self.query);
        if !rows.is_empty() && self.selected >= rows.len() {
            self.selected = 0;
        }

        let mut chosen_id: Option<String> = None;
        let mut selection_moved = false;

        let win_resp = egui::Window::new("Status Quick Pick")
            .title_bar(false)
            .resizable(false)
            .order(Order::Foreground)
            .frame(quick_pick_frame(palette))
            .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 38.0))
            .default_width(580.0)
            .min_width(580.0)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(palette.input_bg)
                    .stroke(Stroke::new(1.0_f32, palette.accent))
                    .corner_radius(CornerRadius::same(2))
                    .inner_margin(Margin::symmetric(6, 4))
                    .show(ui, |ui| {
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.query)
                                .frame(false)
                                .desired_width(f32::INFINITY)
                                .hint_text(placeholder),
                        );
                        if self.focus_input {
                            resp.request_focus();
                            self.focus_input = false;
                        }
                        if resp.changed() {
                            self.selected = 0;
                            selection_moved = true;
                        }
                    });

                if ui.input(|i| i.key_pressed(Key::ArrowDown)) && !rows.is_empty() {
                    self.selected = (self.selected + 1) % rows.len();
                    selection_moved = true;
                }
                if ui.input(|i| i.key_pressed(Key::ArrowUp)) && !rows.is_empty() {
                    self.selected = if self.selected == 0 {
                        rows.len() - 1
                    } else {
                        self.selected - 1
                    };
                    selection_moved = true;
                }
                if ui.input(|i| i.key_pressed(Key::Enter)) {
                    chosen_id = rows.get(self.selected).map(|r| r.id.clone());
                }

                ui.add_space(4.0);
                ScrollArea::vertical()
                    .id_salt("oxide_status_quick_pick_scroll")
                    .max_height(310.0)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
                        for (idx, row) in rows.iter().enumerate() {
                            let is_sel = idx == self.selected;
                            let w = ui.available_width();
                            let (rect, resp) =
                                ui.allocate_exact_size(vec2(w, 24.0), Sense::click());
                            if is_sel {
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(3),
                                    palette.selection_bg,
                                );
                            } else if resp.hovered() {
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(3),
                                    palette.hover_bg,
                                );
                            }

                            let icon_col = if is_sel {
                                Color32::WHITE
                            } else if row.is_active {
                                palette.link_fg
                            } else {
                                palette.muted_fg
                            };
                            paint_codicon(
                                ui.painter(),
                                Rect::from_center_size(
                                    pos2(rect.min.x + 14.0, rect.center().y),
                                    vec2(14.0, 14.0),
                                ),
                                row.icon,
                                icon_col,
                            );

                            ui.painter().text(
                                pos2(rect.min.x + 28.0, rect.center().y),
                                Align2::LEFT_CENTER,
                                &row.label,
                                FontId::proportional(13.0),
                                if is_sel {
                                    Color32::WHITE
                                } else {
                                    palette.editor_fg
                                },
                            );

                            if !row.description.is_empty() {
                                ui.painter().text(
                                    pos2(rect.max.x - 10.0, rect.center().y),
                                    Align2::RIGHT_CENTER,
                                    &row.description,
                                    FontId::proportional(11.5),
                                    if is_sel {
                                        Color32::from_rgb(0xDD, 0xDD, 0xDD)
                                    } else {
                                        palette.muted_fg
                                    },
                                );
                            }

                            if resp.clicked() {
                                chosen_id = Some(row.id.clone());
                            }
                        }
                    });
            });

        // Dismiss automatically when user clicks anywhere outside the Quick Pick window
        if can_dismiss_outside && chosen_id.is_none() {
            if let Some(ir) = win_resp {
                if clicked_outside(ctx, ir.response.rect) {
                    if let StatusQuickPick::ColorTheme {
                        original_theme_id, ..
                    } = &kind
                    {
                        actions.push(StatusQuickPickAction::RevertTheme(
                            original_theme_id.clone(),
                        ));
                    }
                    self.close();
                    return actions;
                }
            }
        }

        // Live Color Theme preview on arrow-key navigation (matching VS Code!)
        if selection_moved {
            if let StatusQuickPick::ColorTheme { .. } = &kind {
                if let Some(row) = rows.get(self.selected) {
                    actions.push(StatusQuickPickAction::PreviewTheme(row.id.clone()));
                }
            }
        }

        if let Some(id) = chosen_id {
            match kind {
                StatusQuickPick::GitCheckout { branches } => {
                    if id == "__create_branch__" {
                        self.open(StatusQuickPick::GitCreateBranch { from_ref: None });
                        return actions;
                    } else if id == "__create_branch_from__" {
                        self.open(StatusQuickPick::GitPickBaseRef { branches });
                        return actions;
                    } else if let Some(br) = id.strip_prefix("branch:") {
                        actions.push(StatusQuickPickAction::CheckoutBranch(br.to_string()));
                    }
                    self.close();
                }
                StatusQuickPick::GitPickBaseRef { .. } => {
                    if let Some(br) = id.strip_prefix("base:") {
                        self.open(StatusQuickPick::GitCreateBranch {
                            from_ref: Some(br.to_string()),
                        });
                        return actions;
                    }
                    self.close();
                }
                StatusQuickPick::ColorTheme { .. } => {
                    actions.push(StatusQuickPickAction::ApplyTheme(id));
                    self.close();
                }
                StatusQuickPick::FileIconTheme { .. } => {
                    actions.push(StatusQuickPickAction::SetIconTheme(id));
                    self.close();
                }
                StatusQuickPick::LanguageMode { .. } => {
                    actions.push(StatusQuickPickAction::SetLanguage(id));
                    self.close();
                }
                StatusQuickPick::EndOfLine { .. } => {
                    actions.push(StatusQuickPickAction::SetEol {
                        to_crlf: id == "CRLF",
                    });
                    self.close();
                }
                StatusQuickPick::Indentation { .. } => {
                    match id.as_str() {
                        "spaces:2" => actions.push(StatusQuickPickAction::SetTabSize(2)),
                        "spaces:4" => actions.push(StatusQuickPickAction::SetTabSize(4)),
                        "spaces:8" => actions.push(StatusQuickPickAction::SetTabSize(8)),
                        "convert:spaces" => {
                            actions.push(StatusQuickPickAction::ConvertIndentToSpaces)
                        }
                        "convert:tabs" => actions.push(StatusQuickPickAction::ConvertIndentToTabs),
                        _ => {}
                    }
                    self.close();
                }
                StatusQuickPick::Encoding { .. } => {
                    actions.push(StatusQuickPickAction::SetEncoding(id));
                    self.close();
                }
                StatusQuickPick::RemoteWindow => {
                    match id.as_str() {
                        "remote.serve" => actions.push(StatusQuickPickAction::Notify(
                            "Run `oxide remote serve --bind 127.0.0.1:7843 --token <secret>` in Terminal to expose this workspace over authenticated binary RPC."
                                .into(),
                        )),
                        "remote.commands" => {
                            actions.push(StatusQuickPickAction::OpenCommandPalette)
                        }
                        "remote.extensions" => {
                            actions.push(StatusQuickPickAction::OpenExtensions)
                        }
                        _ => {}
                    }
                    self.close();
                }
                StatusQuickPick::GitCreateBranch { .. } => {}
            }
        }

        actions
    }
}

fn clicked_outside(ctx: &egui::Context, rect: Rect) -> bool {
    ctx.input(|i| {
        i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !rect.contains(p))
    })
}

fn quick_pick_frame(palette: &ResolvedUiPalette) -> egui::Frame {
    egui::Frame::new()
        .fill(palette.quick_input_bg)
        .stroke(Stroke::new(1.0_f32, palette.input_border))
        .corner_radius(CornerRadius::same(6))
        .shadow(egui::Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: Color32::from_black_alpha(150),
        })
        .inner_margin(Margin::symmetric(8, 8))
}

fn build_rows_for_pick(kind: &StatusQuickPick, query: &str) -> (&'static str, Vec<PickRow>) {
    let ql = query.trim().to_lowercase();
    let matches_q = |label: &str, desc: &str| {
        ql.is_empty() || label.to_lowercase().contains(&ql) || desc.to_lowercase().contains(&ql)
    };

    match kind {
        StatusQuickPick::GitCheckout { branches } => {
            let mut rows = Vec::new();
            if matches_q("Create new branch...", "") {
                rows.push(PickRow {
                    id: "__create_branch__".into(),
                    icon: Codicon::Plus,
                    label: "Create new branch...".into(),
                    description: String::new(),
                    is_active: false,
                });
            }
            if matches_q("Create new branch from...", "") {
                rows.push(PickRow {
                    id: "__create_branch_from__".into(),
                    icon: Codicon::Plus,
                    label: "Create new branch from...".into(),
                    description: String::new(),
                    is_active: false,
                });
            }
            for b in branches {
                let desc = if b.is_remote {
                    format!("Remote branch at {}", b.commit_short)
                } else if b.is_current {
                    format!("Current · {}", b.commit_short)
                } else {
                    b.commit_short.clone()
                };
                if matches_q(&b.name, &desc) {
                    rows.push(PickRow {
                        id: format!("branch:{}", b.name),
                        icon: if b.is_current {
                            Codicon::Check
                        } else {
                            Codicon::GitBranch
                        },
                        label: b.name.clone(),
                        description: desc,
                        is_active: b.is_current,
                    });
                }
            }
            (
                "Select a ref to checkout or type to filter branches...",
                rows,
            )
        }
        StatusQuickPick::GitPickBaseRef { branches } => {
            let rows = branches
                .iter()
                .filter(|b| matches_q(&b.name, &b.commit_short))
                .map(|b| PickRow {
                    id: format!("base:{}", b.name),
                    icon: Codicon::GitBranch,
                    label: b.name.clone(),
                    description: b.commit_short.clone(),
                    is_active: b.is_current,
                })
                .collect();
            ("Select a ref to create the new branch from...", rows)
        }
        StatusQuickPick::ColorTheme { themes, .. } => {
            let rows = themes
                .iter()
                .filter(|(id, label, ui)| matches_q(label, ui) || matches_q(id, ""))
                .map(|(id, label, ui)| PickRow {
                    id: id.clone(),
                    icon: Codicon::Star,
                    label: label.clone(),
                    description: ui.clone(),
                    is_active: false,
                })
                .collect();
            ("Select Color Theme (Up/Down Keys to Preview)", rows)
        }
        StatusQuickPick::FileIconTheme { current, themes } => {
            let rows = themes
                .iter()
                .filter(|(id, label)| matches_q(label, id))
                .map(|(id, label)| {
                    let act = id == current;
                    PickRow {
                        id: id.clone(),
                        icon: if act {
                            Codicon::Check
                        } else {
                            Codicon::Explorer
                        },
                        label: label.clone(),
                        description: if act { "Active".into() } else { id.clone() },
                        is_active: act,
                    }
                })
                .collect();
            ("Select File Icon Theme", rows)
        }
        StatusQuickPick::LanguageMode { current } => {
            let rows = SUPPORTED_LANGUAGE_MODES
                .iter()
                .filter(|&&lang| matches_q(lang, ""))
                .map(|&lang| PickRow {
                    id: lang.to_string(),
                    icon: if lang == current {
                        Codicon::Check
                    } else {
                        Codicon::OpenFile
                    },
                    label: lang.to_string(),
                    description: if lang == current {
                        "Configured".into()
                    } else {
                        String::new()
                    },
                    is_active: lang == current,
                })
                .collect();
            ("Select Language Mode", rows)
        }
        StatusQuickPick::EndOfLine { current } => {
            let rows = [
                ("LF", "Line Feed (\\n)"),
                ("CRLF", "Carriage Return + Line Feed (\\r\\n)"),
            ]
            .into_iter()
            .filter(|(k, d)| matches_q(k, d))
            .map(|(k, d)| PickRow {
                id: k.to_string(),
                icon: if k == current {
                    Codicon::Check
                } else {
                    Codicon::Edit
                },
                label: k.to_string(),
                description: d.to_string(),
                is_active: k == current,
            })
            .collect();
            ("Select End of Line Sequence", rows)
        }
        StatusQuickPick::Indentation { current_tab_size } => {
            let entries = [
                ("spaces:2", "Indent Using Spaces: 2", *current_tab_size == 2),
                ("spaces:4", "Indent Using Spaces: 4", *current_tab_size == 4),
                ("spaces:8", "Indent Using Spaces: 8", *current_tab_size == 8),
                ("convert:spaces", "Convert Indentation to Spaces", false),
                ("convert:tabs", "Convert Indentation to Tabs", false),
            ];
            let rows = entries
                .into_iter()
                .filter(|(_, lbl, _)| matches_q(lbl, ""))
                .map(|(id, lbl, active)| PickRow {
                    id: id.to_string(),
                    icon: if active {
                        Codicon::Check
                    } else {
                        Codicon::Edit
                    },
                    label: lbl.to_string(),
                    description: if active {
                        "Active".into()
                    } else {
                        String::new()
                    },
                    is_active: active,
                })
                .collect();
            ("Select Indentation Action", rows)
        }
        StatusQuickPick::Encoding { current } => {
            let encodings = [
                "UTF-8",
                "UTF-8 with BOM",
                "UTF-16 LE",
                "UTF-16 BE",
                "Windows 1252",
            ];
            let rows = encodings
                .into_iter()
                .filter(|e| matches_q(e, ""))
                .map(|e| PickRow {
                    id: e.to_string(),
                    icon: if e == current {
                        Codicon::Check
                    } else {
                        Codicon::OpenFile
                    },
                    label: e.to_string(),
                    description: if e == current {
                        "Current".into()
                    } else {
                        "Reopen / Save".into()
                    },
                    is_active: e == current,
                })
                .collect();
            ("Select File Encoding", rows)
        }
        StatusQuickPick::RemoteWindow => {
            let rows = vec![
                PickRow {
                    id: "remote.serve".into(),
                    icon: Codicon::RemoteArrows,
                    label: "Start Headless Remote Server (oxide remote serve)".into(),
                    description: "Authenticated TCP binary RPC".into(),
                    is_active: false,
                },
                PickRow {
                    id: "remote.extensions".into(),
                    icon: Codicon::Extensions,
                    label: "Install Remote / SSH Extensions (.vsix -> .rvx)".into(),
                    description: "Open VSX Marketplace".into(),
                    is_active: false,
                },
                PickRow {
                    id: "remote.commands".into(),
                    icon: Codicon::TerminalBox,
                    label: "Open Command Palette...".into(),
                    description: "Ctrl+Shift+P".into(),
                    is_active: false,
                },
            ];
            ("Select an option to open a Remote Window", rows)
        }
        StatusQuickPick::GitCreateBranch { .. } => ("Branch name", Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_checkout_quick_pick_lists_create_actions_and_filters_branches() {
        let branches = vec![
            GitBranchInfo {
                name: "master".into(),
                commit_short: "d11c2b6".into(),
                is_current: true,
                is_remote: false,
                upstream: Some("origin/master".into()),
            },
            GitBranchInfo {
                name: "phase-10/exact-vscode-frontend".into(),
                commit_short: "5c8fd7a".into(),
                is_current: false,
                is_remote: false,
                upstream: None,
            },
        ];
        let kind = StatusQuickPick::GitCheckout { branches };
        let (_, all) = build_rows_for_pick(&kind, "");
        assert_eq!(all[0].label, "Create new branch...");
        assert_eq!(all[1].label, "Create new branch from...");
        assert_eq!(all.len(), 4);

        let (_, filtered) = build_rows_for_pick(&kind, "phase-10");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].label, "phase-10/exact-vscode-frontend");
    }

    #[test]
    fn indentation_and_eol_picks_mark_active_item() {
        let (_, eol_rows) = build_rows_for_pick(
            &StatusQuickPick::EndOfLine {
                current: "CRLF".into(),
            },
            "",
        );
        assert!(eol_rows.iter().any(|r| r.label == "CRLF" && r.is_active));

        let (_, ind_rows) = build_rows_for_pick(
            &StatusQuickPick::Indentation {
                current_tab_size: 2,
            },
            "",
        );
        assert!(ind_rows.iter().any(|r| r.id == "spaces:2" && r.is_active));
    }
}
