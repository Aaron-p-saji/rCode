//! Interactive GPU Desktop Workbench Shell (`OxideDesktopApp`, T030-T031 / ADR-0013).
//!
//! Renders the complete VS Code layout: Activity Bar, Primary Sidebar (Explorer, Ripgrep Search,
//! Git SCM, Live Open VSX Extension Installer), Tabbed Syntax-Highlighted `EditorView`,
//! Command Palette (`Ctrl+Shift+P`) & Quick Open (`Ctrl+P`), Integrated Terminal (`ptyHost`),
//! Toast Notifications, and Status Bar.

use crate::ui::theme_bridge::{build_highlighted_layout_job, ResolvedUiPalette};
use crate::{
    ActivityView, DebugSessionStatus, GitRepoStatus, LaunchConfiguration, NotificationSeverity,
    OxideWorkbench, PanelTab, QuickPickCategory, QuickPickItem, SearchQuery, SearchResponse,
    WorkspaceSearchService,
};
use egui::{Align, Color32, Key, Layout, RichText, ScrollArea, SidePanel, TopBottomPanel, Vec2};
use oxide_base::{CancellationToken, Uri};
use oxide_editor::{DiagnosticSeverity, ThemeScopeMatcher};
use oxide_ext_converter::{ConvertedExtension, ExtensionHandler, PullRequest};
use oxide_ext_host::ExtensionState;
use std::path::PathBuf;
use std::sync::{mpsc, Arc};
use std::time::Duration;

enum ExtPullOutcome {
    Success(Box<ConvertedExtension>),
    Failure(String),
}

/// Hardware-accelerated desktop application wrapping [`OxideWorkbench`].
pub struct OxideDesktopApp {
    workbench: Arc<OxideWorkbench>,
    handler: Arc<ExtensionHandler>,
    rt_handle: tokio::runtime::Handle,

    // Cached active editor text buffer synced with `TextModel`.
    active_editor_uri: Option<Uri>,
    editor_buffer: String,

    // Ripgrep Search sidebar state
    search_pattern: String,
    replace_pattern: String,
    search_case_sensitive: bool,
    search_use_regex: bool,
    search_results: SearchResponse,

    // Git SCM sidebar state
    git_status_cache: Option<GitRepoStatus>,
    git_commit_message: String,

    // Direct Open VSX Extension Installer sidebar state
    ext_pull_input: String,
    ext_pull_in_flight: bool,
    ext_pull_rx: Option<mpsc::Receiver<ExtPullOutcome>>,

    // Integrated Terminal (`ptyHost`) panel state
    active_terminal_id: Option<u64>,
    terminal_input: String,

    // Run & Debug (DAP 1.65) sidebar & console state
    debug_adapter_type: String,
    debug_program_input: String,
    debug_bp_line_input: String,
    debug_eval_input: String,
}

impl OxideDesktopApp {
    pub fn new(
        workbench: Arc<OxideWorkbench>,
        handler: Arc<ExtensionHandler>,
        rt_handle: tokio::runtime::Handle,
    ) -> Self {
        let mut app = Self {
            workbench,
            handler,
            rt_handle,
            active_editor_uri: None,
            editor_buffer: String::new(),
            search_pattern: String::new(),
            replace_pattern: String::new(),
            search_case_sensitive: false,
            search_use_regex: false,
            search_results: SearchResponse::default(),
            git_status_cache: None,
            git_commit_message: String::new(),
            ext_pull_input: String::new(),
            ext_pull_in_flight: false,
            ext_pull_rx: None,
            active_terminal_id: None,
            terminal_input: String::new(),
            debug_adapter_type: "lldb".to_string(),
            debug_program_input: String::new(),
            debug_bp_line_input: "1".to_string(),
            debug_eval_input: String::new(),
        };
        app.refresh_git_status();
        app.sync_active_editor_from_model();
        app
    }

    fn workspace_root(&self) -> PathBuf {
        self.workbench
            .workspace_root
            .read()
            .ok()
            .and_then(|g| g.clone())
            .unwrap_or_else(|| PathBuf::from("."))
    }

    fn sync_active_editor_from_model(&mut self) {
        let desired_uri = self
            .workbench
            .layout
            .read()
            .ok()
            .and_then(|l| l.active_tab_uri());
        if desired_uri != self.active_editor_uri {
            self.active_editor_uri = desired_uri.clone();
            if let Some(uri) = &desired_uri {
                if let Some((text, lang, _, ver)) = self.workbench.document_snapshot(uri) {
                    self.editor_buffer = text.clone();
                    let wb = Arc::clone(&self.workbench);
                    let u = uri.clone();
                    self.rt_handle.spawn(async move {
                        wb.ext_host
                            .sync_document_opened(&u, &lang, ver, &text)
                            .await;
                    });
                } else {
                    self.editor_buffer.clear();
                }
            } else {
                self.editor_buffer.clear();
            }
        }
    }

    fn refresh_git_status(&mut self) {
        self.git_status_cache = self
            .workbench
            .git
            .read()
            .ok()
            .and_then(|g| g.as_ref().and_then(|scm| scm.status().ok()));
    }

    fn ensure_terminal_spawned(&mut self) {
        if self.active_terminal_id.is_some() {
            return;
        }
        let cwd = self.workspace_root();
        match self
            .workbench
            .pty
            .spawn_terminal("Terminal", None, &cwd, 18, 110)
        {
            Ok(id) => self.active_terminal_id = Some(id),
            Err(err) => {
                if let Ok(mut n) = self.workbench.notifications.write() {
                    n.error(format!("Failed to start terminal: {err}"));
                }
            }
        }
    }

    fn start_async_extension_pull(&mut self, extension_id: String) {
        let trimmed = extension_id.trim().to_string();
        if trimmed.is_empty() || self.ext_pull_in_flight {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.ext_pull_rx = Some(rx);
        self.ext_pull_in_flight = true;

        let handler = Arc::clone(&self.handler);
        self.rt_handle.spawn(async move {
            let outcome = match handler.pull_and_convert(PullRequest::by_id(trimmed)).await {
                Ok(converted) => ExtPullOutcome::Success(Box::new(converted)),
                Err(err) => ExtPullOutcome::Failure(err.to_string()),
            };
            let _ = tx.send(outcome);
        });
    }

    fn poll_async_extension_pull(&mut self) {
        let Some(rx) = &self.ext_pull_rx else {
            return;
        };
        if let Ok(outcome) = rx.try_recv() {
            self.ext_pull_in_flight = false;
            self.ext_pull_rx = None;
            match outcome {
                ExtPullOutcome::Success(converted) => {
                    let ext_id = converted.manifest.extension_id.clone();
                    let ms = converted.report.conversion_duration_ms;
                    let tier = converted.manifest.execution_tier;
                    match self.workbench.mount_converted_extension(&converted) {
                        Ok(()) => {
                            if let Ok(mut n) = self.workbench.notifications.write() {
                                n.info(format!(
                                    "Installed {ext_id} ({tier:?}) in {ms} ms — ready to use!"
                                ));
                            }
                        }
                        Err(err) => {
                            if let Ok(mut n) = self.workbench.notifications.write() {
                                n.error(format!("Failed mounting {ext_id}: {err}"));
                            }
                        }
                    }
                }
                ExtPullOutcome::Failure(msg) => {
                    if let Ok(mut n) = self.workbench.notifications.write() {
                        n.error(format!("Extension pull failed: {msg}"));
                    }
                }
            }
        }
    }

    fn activate_extension_async(&self, extension_id: String) {
        let wb = Arc::clone(&self.workbench);
        self.rt_handle.spawn(async move {
            match wb.ext_host.activate_extension(&extension_id, "*").await {
                Ok(()) => {
                    if let Ok(mut n) = wb.notifications.write() {
                        n.info(format!(
                            "Activated extension '{extension_id}' in isolated host."
                        ));
                    }
                }
                Err(err) => {
                    if let Ok(mut n) = wb.notifications.write() {
                        n.error(format!("Activation failed for '{extension_id}': {err}"));
                    }
                }
            }
        });
    }

    fn execute_extension_command_async(&self, command_id: String) {
        let wb = Arc::clone(&self.workbench);
        self.rt_handle.spawn(async move {
            match wb
                .ext_host
                .execute_extension_command(&command_id, vec![], CancellationToken::none())
                .await
            {
                Ok(val) => {
                    if !val.is_null() {
                        if let Ok(mut n) = wb.notifications.write() {
                            n.info(format!("Command '{command_id}' -> {val}"));
                        }
                    }
                }
                Err(err) => {
                    if let Ok(mut n) = wb.notifications.write() {
                        n.error(format!("Command '{command_id}' failed: {err}"));
                    }
                }
            }
        });
    }

    fn start_lsp_for_active_file(&self) {
        let Some(uri) = self.active_editor_uri.clone() else {
            if let Ok(mut n) = self.workbench.notifications.write() {
                n.warn("Open a source file first to start its native LSP server.");
            }
            return;
        };
        let Some((text, lang, _, ver)) = self.workbench.document_snapshot(&uri) else {
            return;
        };
        let root = self.workspace_root();
        let wb = Arc::clone(&self.workbench);
        self.rt_handle.spawn(async move {
            match wb
                .lsp
                .ensure_client_for_language(
                    &lang,
                    &root,
                    Arc::clone(&wb.diagnostics),
                    Some(Arc::clone(&wb.output_channels)),
                )
                .await
            {
                Ok(client) => {
                    let _ = client.did_open(&uri, &lang, ver as i64, &text);
                    if let Ok(mut n) = wb.notifications.write() {
                        n.info(format!(
                            "LSP server '{}' attached for {lang}.",
                            client.server_id()
                        ));
                    }
                }
                Err(err) => {
                    if let Ok(mut n) = wb.notifications.write() {
                        n.warn(format!("LSP unavailable for '{lang}': {err}"));
                    }
                }
            }
        });
    }

    fn open_command_palette(&mut self) {
        let mut items = vec![
            QuickPickItem {
                id: "view.toggleSidebar".into(),
                label: "View: Toggle Primary Side Bar".into(),
                description: Some("Ctrl+B".into()),
                category: QuickPickCategory::Command,
            },
            QuickPickItem {
                id: "view.toggleTerminal".into(),
                label: "View: Toggle Integrated Terminal".into(),
                description: Some("Ctrl+`".into()),
                category: QuickPickCategory::Command,
            },
            QuickPickItem {
                id: "view.showProblems".into(),
                label: "View: Show Problems Panel".into(),
                description: Some("Diagnostics".into()),
                category: QuickPickCategory::Command,
            },
            QuickPickItem {
                id: "view.showOutput".into(),
                label: "View: Show Output Panel".into(),
                description: Some("Extension & LSP Logs".into()),
                category: QuickPickCategory::Command,
            },
            QuickPickItem {
                id: "lsp.startActive".into(),
                label: "LSP: Start Language Server for Active File".into(),
                description: Some("Tier 1 Native".into()),
                category: QuickPickCategory::Command,
            },
            QuickPickItem {
                id: "file.save".into(),
                label: "File: Save Active File".into(),
                description: Some("Ctrl+S".into()),
                category: QuickPickCategory::Command,
            },
            QuickPickItem {
                id: "git.refresh".into(),
                label: "Git: Refresh Status".into(),
                description: None,
                category: QuickPickCategory::Command,
            },
        ];

        // Include contributed & dynamically registered extension commands.
        let mut seen_ext_cmds = std::collections::HashSet::new();
        for ext in self.workbench.ext_host.list_extensions() {
            for cmd in ext.contributes.commands {
                if seen_ext_cmds.insert(cmd.command.clone()) {
                    items.push(QuickPickItem {
                        id: format!("extcmd:{}", cmd.command),
                        label: format!("Ext: {}", cmd.title),
                        description: Some(cmd.command),
                        category: QuickPickCategory::Command,
                    });
                }
            }
        }
        if let Ok(dyn_cmds) = self.workbench.ext_commands.read() {
            for cmd in dyn_cmds.iter() {
                if seen_ext_cmds.insert(cmd.clone()) {
                    items.push(QuickPickItem {
                        id: format!("extcmd:{cmd}"),
                        label: format!("Ext: {cmd}"),
                        description: Some("Active JS Host".into()),
                        category: QuickPickCategory::Command,
                    });
                }
            }
        }

        // Include auto-detected & extension-registered Workspace Tasks (`TaskService`).
        for task in self.workbench.tasks.list_tasks() {
            items.push(QuickPickItem {
                id: format!("task:{}", task.id),
                label: format!("Tasks: Run {}", task.name),
                description: Some(task.command),
                category: QuickPickCategory::Command,
            });
        }

        if let Ok(themes) = self.workbench.themes.read() {
            for t in themes.list() {
                items.push(QuickPickItem {
                    id: format!("theme:{}", t.id),
                    label: format!("Preferences: Color Theme -> {}", t.label),
                    description: Some(t.ui_theme.clone()),
                    category: QuickPickCategory::Theme,
                });
            }
        }

        if let Ok(mut qp) = self.workbench.quick_pick.write() {
            qp.open("Type a command or theme name...", items);
        }
    }

    fn open_file_quick_open(&mut self) {
        let files = self
            .workbench
            .explorer
            .read()
            .ok()
            .and_then(|g| g.as_ref().map(|e| e.collect_quick_open_files(3_000)))
            .unwrap_or_default();
        let root = self.workspace_root();
        let items: Vec<QuickPickItem> = files
            .into_iter()
            .map(|p| {
                let rel = p
                    .strip_prefix(&root)
                    .unwrap_or(&p)
                    .to_string_lossy()
                    .replace('\\', "/");
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| rel.clone());
                QuickPickItem {
                    id: format!("file:{}", p.display()),
                    label: name,
                    description: Some(rel),
                    category: QuickPickCategory::File,
                }
            })
            .collect();

        if let Ok(mut qp) = self.workbench.quick_pick.write() {
            qp.open("Search workspace files by name (Ctrl+P)...", items);
        }
    }

    fn execute_quick_pick_item(&mut self, item: QuickPickItem) {
        if let Some(theme_id) = item.id.strip_prefix("theme:") {
            self.workbench.set_active_theme(theme_id);
            if let Ok(mut n) = self.workbench.notifications.write() {
                n.info(format!("Switched color theme to {}", item.label));
            }
        } else if let Some(file_str) = item.id.strip_prefix("file:") {
            if let Err(err) = self.workbench.open_file_from_disk(&PathBuf::from(file_str)) {
                if let Ok(mut n) = self.workbench.notifications.write() {
                    n.error(format!("Could not open file: {err}"));
                }
            }
            self.sync_active_editor_from_model();
        } else if let Some(cmd_id) = item.id.strip_prefix("extcmd:") {
            self.execute_extension_command_async(cmd_id.to_string());
        } else if let Some(task_id) = item.id.strip_prefix("task:") {
            if let Some(def) = self
                .workbench
                .tasks
                .list_tasks()
                .into_iter()
                .find(|t| t.id == task_id)
            {
                let channel = format!("Task: {}", def.name);
                let _exec_id = self.workbench.tasks.execute_shell_task(
                    def.name,
                    def.command,
                    def.cwd,
                    Arc::clone(&self.workbench.output_channels),
                );
                if let Ok(mut out) = self.workbench.output_channels.write() {
                    out.reveal(&channel);
                }
                if let Ok(mut l) = self.workbench.layout.write() {
                    l.panel_visible = true;
                    l.active_panel = PanelTab::Output;
                }
            }
        } else {
            match item.id.as_str() {
                "view.toggleSidebar" => {
                    if let Ok(mut l) = self.workbench.layout.write() {
                        l.primary_sidebar_visible = !l.primary_sidebar_visible;
                    }
                }
                "view.toggleTerminal" => {
                    let mut opened = false;
                    if let Ok(mut l) = self.workbench.layout.write() {
                        l.panel_visible = !l.panel_visible;
                        l.active_panel = PanelTab::Terminal;
                        opened = l.panel_visible;
                    }
                    if opened {
                        self.ensure_terminal_spawned();
                    }
                }
                "view.showProblems" => {
                    if let Ok(mut l) = self.workbench.layout.write() {
                        l.panel_visible = true;
                        l.active_panel = PanelTab::Problems;
                    }
                }
                "view.showOutput" => {
                    if let Ok(mut l) = self.workbench.layout.write() {
                        l.panel_visible = true;
                        l.active_panel = PanelTab::Output;
                    }
                }
                "lsp.startActive" => self.start_lsp_for_active_file(),
                "file.save" => {
                    if let Some(uri) = self.active_editor_uri.clone() {
                        let _ = self.workbench.save_document(&uri);
                    }
                }
                "git.refresh" => self.refresh_git_status(),
                _ => {}
            }
        }
    }

    fn handle_global_shortcuts(&mut self, ctx: &egui::Context) {
        let (cmd_s, cmd_shift_p, cmd_p, cmd_b, cmd_backtick, cmd_z, cmd_y) = ctx.input(|i| {
            let cmd = i.modifiers.command;
            let shift = i.modifiers.shift;
            (
                cmd && !shift && i.key_pressed(Key::S),
                cmd && shift && i.key_pressed(Key::P),
                cmd && !shift && i.key_pressed(Key::P),
                cmd && !shift && i.key_pressed(Key::B),
                cmd && i.key_pressed(Key::Backtick),
                cmd && !shift && i.key_pressed(Key::Z),
                cmd && !shift && i.key_pressed(Key::Y),
            )
        });

        if cmd_s {
            if let Some(uri) = self.active_editor_uri.clone() {
                self.workbench
                    .replace_document_text(&uri, &self.editor_buffer);
                if let Err(err) = self.workbench.save_document(&uri) {
                    if let Ok(mut n) = self.workbench.notifications.write() {
                        n.error(format!("Save failed: {err}"));
                    }
                }
                self.refresh_git_status();
            }
        }
        if cmd_shift_p {
            self.open_command_palette();
        } else if cmd_p {
            self.open_file_quick_open();
        }
        if cmd_b {
            if let Ok(mut l) = self.workbench.layout.write() {
                l.primary_sidebar_visible = !l.primary_sidebar_visible;
            }
        }
        if cmd_backtick {
            let mut opened = false;
            if let Ok(mut l) = self.workbench.layout.write() {
                l.panel_visible = !l.panel_visible;
                l.active_panel = PanelTab::Terminal;
                opened = l.panel_visible;
            }
            if opened {
                self.ensure_terminal_spawned();
            }
        }
        if cmd_z {
            if let Some(uri) = self.active_editor_uri.clone() {
                if self.workbench.undo_document(&uri) {
                    if let Some((text, _, _, _)) = self.workbench.document_snapshot(&uri) {
                        self.editor_buffer = text;
                    }
                }
            }
        }
        if cmd_y {
            if let Some(uri) = self.active_editor_uri.clone() {
                if self.workbench.redo_document(&uri) {
                    if let Some((text, _, _, _)) = self.workbench.document_snapshot(&uri) {
                        self.editor_buffer = text;
                    }
                }
            }
        }
    }

    fn render_activity_bar(&mut self, ctx: &egui::Context, palette: &ResolvedUiPalette) {
        SidePanel::left("oxide_activity_bar")
            .resizable(false)
            .exact_width(48.0)
            .frame(
                egui::Frame::new()
                    .fill(palette.activity_bar_bg)
                    .inner_margin(4.0),
            )
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    let buttons = [
                        ("EXP", "Explorer", ActivityView::Explorer),
                        ("SRC", "Search (Ripgrep)", ActivityView::Search),
                        ("GIT", "Source Control", ActivityView::SourceControl),
                        ("DBG", "Run & Debug (DAP 1.65)", ActivityView::RunAndDebug),
                        ("EXT", "Extensions (.rvx)", ActivityView::Extensions),
                    ];
                    let current = self
                        .workbench
                        .layout
                        .read()
                        .map(|l| (l.active_activity.clone(), l.primary_sidebar_visible))
                        .unwrap_or((ActivityView::Explorer, true));

                    for (label, tip, view) in buttons {
                        let selected = current.1 && current.0 == view;
                        let btn =
                            egui::Button::new(RichText::new(label).strong().color(if selected {
                                palette.accent
                            } else {
                                palette.editor_fg
                            }))
                            .min_size(Vec2::new(38.0, 34.0));
                        if ui.add(btn).on_hover_text(tip).clicked() {
                            if let Ok(mut l) = self.workbench.layout.write() {
                                if l.active_activity == view {
                                    l.primary_sidebar_visible = !l.primary_sidebar_visible;
                                } else {
                                    l.active_activity = view.clone();
                                    l.primary_sidebar_visible = true;
                                }
                            }
                            if view == ActivityView::SourceControl {
                                self.refresh_git_status();
                            }
                        }
                        ui.add_space(4.0);
                    }

                    ui.separator();
                    if ui
                        .add(egui::Button::new("TRM").min_size(Vec2::new(38.0, 32.0)))
                        .on_hover_text("Toggle Integrated Terminal (Ctrl+`)")
                        .clicked()
                    {
                        let mut opened = false;
                        if let Ok(mut l) = self.workbench.layout.write() {
                            l.panel_visible = !l.panel_visible;
                            l.active_panel = PanelTab::Terminal;
                            opened = l.panel_visible;
                        }
                        if opened {
                            self.ensure_terminal_spawned();
                        }
                    }
                    ui.add_space(4.0);
                    if ui
                        .add(egui::Button::new("CMD").min_size(Vec2::new(38.0, 32.0)))
                        .on_hover_text("Command Palette (Ctrl+Shift+P)")
                        .clicked()
                    {
                        self.open_command_palette();
                    }
                });
            });
    }

    fn render_primary_sidebar(&mut self, ctx: &egui::Context, palette: &ResolvedUiPalette) {
        let (visible, active_view) = self
            .workbench
            .layout
            .read()
            .map(|l| (l.primary_sidebar_visible, l.active_activity.clone()))
            .unwrap_or((false, ActivityView::Explorer));
        if !visible {
            return;
        }

        SidePanel::left("oxide_primary_sidebar")
            .resizable(true)
            .default_width(270.0)
            .min_width(180.0)
            .frame(
                egui::Frame::new()
                    .fill(palette.sidebar_bg)
                    .inner_margin(8.0),
            )
            .show(ctx, |ui| match active_view {
                ActivityView::Explorer => self.render_explorer_panel(ui, palette),
                ActivityView::Search => self.render_search_panel(ui, palette),
                ActivityView::SourceControl => self.render_git_panel(ui, palette),
                ActivityView::RunAndDebug => self.render_debug_panel(ui, palette),
                ActivityView::Extensions => self.render_extensions_panel(ui, palette),
                _ => {
                    ui.label("Additional extension views load dynamically.");
                }
            });
    }

    fn render_explorer_panel(&mut self, ui: &mut egui::Ui, palette: &ResolvedUiPalette) {
        ui.horizontal(|ui| {
            ui.heading("EXPLORER");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button("Refresh").clicked() {
                    if let Ok(mut exp) = self.workbench.explorer.write() {
                        if let Some(tree) = exp.as_mut() {
                            tree.refresh();
                        }
                    }
                }
            });
        });
        ui.separator();

        let rows = self
            .workbench
            .explorer
            .read()
            .ok()
            .and_then(|g| g.as_ref().map(|t| t.rows().to_vec()))
            .unwrap_or_default();

        let mut dir_to_toggle: Option<PathBuf> = None;
        let mut file_to_open: Option<PathBuf> = None;

        ScrollArea::vertical().show(ui, |ui| {
            for node in rows {
                ui.horizontal(|ui| {
                    ui.add_space((node.depth as f32) * 14.0);
                    let icon = if node.is_dir {
                        if node.expanded {
                            "v "
                        } else {
                            "> "
                        }
                    } else {
                        "  "
                    };
                    let label = format!("{icon}{}", node.name);
                    let text = if node.is_dir {
                        RichText::new(label).strong().color(palette.accent)
                    } else {
                        RichText::new(label).color(palette.editor_fg)
                    };
                    if ui.selectable_label(false, text).clicked() {
                        if node.is_dir {
                            dir_to_toggle = Some(node.path.clone());
                        } else {
                            file_to_open = Some(node.path.clone());
                        }
                    }
                });
            }
        });

        if let Some(dir) = dir_to_toggle {
            if let Ok(mut exp) = self.workbench.explorer.write() {
                if let Some(tree) = exp.as_mut() {
                    tree.toggle_dir(&dir);
                }
            }
        }
        if let Some(file) = file_to_open {
            if let Err(err) = self.workbench.open_file_from_disk(&file) {
                if let Ok(mut n) = self.workbench.notifications.write() {
                    n.error(format!("Open failed: {err}"));
                }
            }
            self.sync_active_editor_from_model();
        }
    }

    fn render_search_panel(&mut self, ui: &mut egui::Ui, palette: &ResolvedUiPalette) {
        ui.heading("SEARCH (RIPGREP)");
        ui.separator();

        let run_search = ui
            .add(
                egui::TextEdit::singleline(&mut self.search_pattern)
                    .hint_text("Search workspace...")
                    .desired_width(f32::INFINITY),
            )
            .lost_focus()
            && ui.input(|i| i.key_pressed(Key::Enter));

        ui.horizontal(|ui| {
            ui.checkbox(&mut self.search_case_sensitive, "Aa");
            ui.checkbox(&mut self.search_use_regex, ".*");
            if ui.button("Find").clicked() || run_search {
                let root = self.workspace_root();
                let mut query = SearchQuery::literal(self.search_pattern.clone());
                query.case_sensitive = self.search_case_sensitive;
                query.use_regex = self.search_use_regex;
                match WorkspaceSearchService::search(&root, &query) {
                    Ok(res) => self.search_results = res,
                    Err(err) => {
                        if let Ok(mut n) = self.workbench.notifications.write() {
                            n.error(format!("Search error: {err}"));
                        }
                    }
                }
            }
        });

        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.replace_pattern)
                    .hint_text("Replace with...")
                    .desired_width(150.0),
            );
            if ui.button("Replace All").clicked() && !self.search_pattern.is_empty() {
                let root = self.workspace_root();
                let mut query = SearchQuery::literal(self.search_pattern.clone());
                query.case_sensitive = self.search_case_sensitive;
                query.use_regex = self.search_use_regex;
                match WorkspaceSearchService::replace_all(&root, &query, &self.replace_pattern) {
                    Ok(summary) => {
                        if let Ok(mut n) = self.workbench.notifications.write() {
                            n.info(format!(
                                "Replaced {} matches across {} file(s)",
                                summary.replacements_made, summary.files_modified
                            ));
                        }
                        if let Ok(res) = WorkspaceSearchService::search(&root, &query) {
                            self.search_results = res;
                        }
                    }
                    Err(err) => {
                        if let Ok(mut n) = self.workbench.notifications.write() {
                            n.error(format!("Replace failed: {err}"));
                        }
                    }
                }
            }
        });

        ui.label(
            RichText::new(format!(
                "{} matches in {} files ({} ms)",
                self.search_results.matches.len(),
                self.search_results.files_searched,
                self.search_results.duration_ms
            ))
            .small()
            .color(palette.muted_fg),
        );
        ui.separator();

        let mut open_path: Option<PathBuf> = None;
        ScrollArea::vertical().show(ui, |ui| {
            for hit in &self.search_results.matches {
                let header = format!("{}:{}", hit.relative_path, hit.line + 1);
                if ui
                    .selectable_label(false, RichText::new(header).strong().color(palette.accent))
                    .clicked()
                {
                    open_path = Some(hit.path.clone());
                }
                ui.label(
                    RichText::new(hit.line_text.trim())
                        .monospace()
                        .small()
                        .color(palette.editor_fg),
                );
                ui.add_space(4.0);
            }
        });

        if let Some(p) = open_path {
            let _ = self.workbench.open_file_from_disk(&p);
            self.sync_active_editor_from_model();
        }
    }

    fn render_git_panel(&mut self, ui: &mut egui::Ui, palette: &ResolvedUiPalette) {
        ui.horizontal(|ui| {
            ui.heading("SOURCE CONTROL");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button("Refresh").clicked() {
                    self.refresh_git_status();
                }
            });
        });
        ui.separator();

        let Some(status) = self.git_status_cache.clone() else {
            ui.label("No Git repository detected in workspace.");
            return;
        };

        ui.label(
            RichText::new(format!(
                "Branch: {} (↑{} ↓{})",
                status.branch, status.ahead, status.behind
            ))
            .strong()
            .color(palette.accent),
        );

        ui.add(
            egui::TextEdit::multiline(&mut self.git_commit_message)
                .desired_rows(2)
                .desired_width(f32::INFINITY)
                .hint_text("Commit message..."),
        );

        ui.horizontal(|ui| {
            if ui.button("Stage All").clicked() {
                if let Ok(guard) = self.workbench.git.read() {
                    if let Some(scm) = guard.as_ref() {
                        let _ = scm.stage_all();
                    }
                }
                self.refresh_git_status();
            }
            if ui.button("Commit").clicked() && !self.git_commit_message.trim().is_empty() {
                let res = self
                    .workbench
                    .git
                    .read()
                    .ok()
                    .and_then(|g| g.as_ref().map(|scm| scm.commit(&self.git_commit_message)));
                match res {
                    Some(Ok(_)) => {
                        self.git_commit_message.clear();
                        if let Ok(mut n) = self.workbench.notifications.write() {
                            n.info("Git commit created.");
                        }
                        self.refresh_git_status();
                    }
                    Some(Err(err)) => {
                        if let Ok(mut n) = self.workbench.notifications.write() {
                            n.error(format!("Commit failed: {err}"));
                        }
                    }
                    None => {}
                }
            }
        });

        ui.separator();
        let mut stage_path: Option<String> = None;
        let mut unstage_path: Option<String> = None;
        let mut open_rel: Option<String> = None;

        ScrollArea::vertical().show(ui, |ui| {
            for change in &status.changes {
                ui.horizontal(|ui| {
                    let badge = change
                        .staged
                        .or(change.unstaged)
                        .map(|s| s.badge())
                        .unwrap_or(" ");
                    ui.label(
                        RichText::new(badge)
                            .monospace()
                            .strong()
                            .color(palette.accent),
                    );
                    if ui.selectable_label(false, &change.path).clicked() {
                        open_rel = Some(change.path.clone());
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if change.staged.is_some() && ui.small_button("-").clicked() {
                            unstage_path = Some(change.path.clone());
                        }
                        if change.unstaged.is_some() && ui.small_button("+").clicked() {
                            stage_path = Some(change.path.clone());
                        }
                    });
                });
            }
        });

        if let Some(p) = stage_path {
            if let Ok(g) = self.workbench.git.read() {
                if let Some(scm) = g.as_ref() {
                    let _ = scm.stage_file(&p);
                }
            }
            self.refresh_git_status();
        }
        if let Some(p) = unstage_path {
            if let Ok(g) = self.workbench.git.read() {
                if let Some(scm) = g.as_ref() {
                    let _ = scm.unstage_file(&p);
                }
            }
            self.refresh_git_status();
        }
        if let Some(rel) = open_rel {
            let full = status.root.join(rel);
            let _ = self.workbench.open_file_from_disk(&full);
            self.sync_active_editor_from_model();
        }
    }

    fn render_debug_panel(&mut self, ui: &mut egui::Ui, palette: &ResolvedUiPalette) {
        ui.heading("RUN & DEBUG (DAP 1.65)");
        ui.separator();

        let adapters = self.workbench.debug.list_adapter_types();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Adapter:").small());
            egui::ComboBox::from_id_salt("oxide_dap_adapter_combo")
                .selected_text(&self.debug_adapter_type)
                .show_ui(ui, |ui| {
                    for a in &adapters {
                        ui.selectable_value(&mut self.debug_adapter_type, a.clone(), a);
                    }
                });
        });

        ui.add(
            egui::TextEdit::singleline(&mut self.debug_program_input)
                .hint_text("Program binary or script path...")
                .desired_width(f32::INFINITY),
        );

        let snap = self.workbench.debug.snapshot();
        ui.horizontal(|ui| {
            if ui.button("Start").clicked() && !self.debug_program_input.trim().is_empty() {
                let wb = Arc::clone(&self.workbench);
                let root = self.workspace_root();
                let cfg = LaunchConfiguration {
                    name: format!("Debug {}", self.debug_adapter_type),
                    debug_type: self.debug_adapter_type.clone(),
                    request: "launch".into(),
                    program: self.debug_program_input.trim().to_string(),
                    args: vec![],
                    cwd: Some(root.display().to_string()),
                };
                self.rt_handle.spawn(async move {
                    if let Err(err) = wb.debug.start_session(&root, &cfg).await {
                        if let Ok(mut n) = wb.notifications.write() {
                            n.error(format!("DAP start failed: {err}"));
                        }
                    }
                });
            }
            if ui.button("Stop").clicked() {
                let wb = Arc::clone(&self.workbench);
                self.rt_handle.spawn(async move {
                    wb.debug.stop_active_session().await;
                });
            }
            if let DebugSessionStatus::Stopped { thread_id, .. } = snap.status {
                if ui.small_button("Cont").clicked() {
                    let wb = Arc::clone(&self.workbench);
                    self.rt_handle.spawn(async move {
                        if let Some(c) = wb.debug.active_client().await {
                            let _ = c.continue_execution(thread_id).await;
                        }
                    });
                }
                if ui.small_button("Over").clicked() {
                    let wb = Arc::clone(&self.workbench);
                    self.rt_handle.spawn(async move {
                        if let Some(c) = wb.debug.active_client().await {
                            let _ = c.next_step(thread_id).await;
                        }
                    });
                }
                if ui.small_button("In").clicked() {
                    let wb = Arc::clone(&self.workbench);
                    self.rt_handle.spawn(async move {
                        if let Some(c) = wb.debug.active_client().await {
                            let _ = c.step_in(thread_id).await;
                        }
                    });
                }
            }
        });

        ui.label(
            RichText::new(format!("Status: {:?}", snap.status))
                .small()
                .color(palette.accent),
        );
        ui.separator();

        // Breakpoints CRUD for active file
        ui.label(RichText::new("BREAKPOINTS").strong().small());
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.debug_bp_line_input)
                    .desired_width(48.0)
                    .hint_text("Line"),
            );
            if ui.small_button("+ Add on Active File").clicked() {
                if let (Some(uri), Ok(line)) = (
                    self.active_editor_uri.clone(),
                    self.debug_bp_line_input.trim().parse::<u32>(),
                ) {
                    if line > 0 {
                        self.workbench.debug.add_breakpoint(uri, line, None);
                    }
                }
            }
        });

        let bps = self.workbench.debug.list_breakpoints();
        let mut toggle_bp: Option<String> = None;
        let mut remove_bp: Option<String> = None;
        for bp in bps {
            ui.horizontal(|ui| {
                let mut en = bp.enabled;
                if ui.checkbox(&mut en, "").changed() {
                    toggle_bp = Some(bp.id.clone());
                }
                let fname = bp.uri.path().rsplit('/').next().unwrap_or("file");
                ui.label(RichText::new(format!("{fname}:{}", bp.line)).small());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("x").clicked() {
                        remove_bp = Some(bp.id.clone());
                    }
                });
            });
        }
        if let Some(id) = toggle_bp {
            self.workbench.debug.toggle_breakpoint(&id);
        }
        if let Some(id) = remove_bp {
            self.workbench.debug.remove_breakpoint(&id);
        }

        ui.separator();
        ui.label(RichText::new("CALL STACK").strong().small());
        if snap.stack_frames.is_empty() {
            ui.label(RichText::new("Not paused.").small().color(palette.muted_fg));
        } else {
            for f in &snap.stack_frames {
                ui.label(RichText::new(format!("{} (line {})", f.name, f.line)).small());
            }
        }

        ui.separator();
        ui.label(RichText::new("VARIABLES").strong().small());
        if snap.variables.is_empty() {
            ui.label(RichText::new("No locals.").small().color(palette.muted_fg));
        } else {
            ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                for v in &snap.variables {
                    ui.label(
                        RichText::new(format!("{} = {}", v.name, v.value))
                            .monospace()
                            .small(),
                    );
                }
            });
        }
    }

    fn render_extensions_panel(&mut self, ui: &mut egui::Ui, palette: &ResolvedUiPalette) {
        ui.heading("EXTENSIONS (OPEN VSX)");
        ui.separator();
        ui.label(
            RichText::new("Pull any VS Code extension directly by ID -> converts to .rvx:")
                .small()
                .color(palette.muted_fg),
        );
        ui.add(
            egui::TextEdit::singleline(&mut self.ext_pull_input)
                .hint_text("e.g. dracula-theme.theme-dracula")
                .desired_width(f32::INFINITY),
        );

        let clicked = ui
            .add_enabled(
                !self.ext_pull_in_flight,
                egui::Button::new(if self.ext_pull_in_flight {
                    "Pulling & Converting..."
                } else {
                    "Pull & Convert (.rvx)"
                }),
            )
            .clicked();
        if clicked {
            let id = self.ext_pull_input.clone();
            self.start_async_extension_pull(id);
        }

        ui.separator();
        ui.label(RichText::new("INSTALLED .RVX EXTENSIONS").strong().small());
        let installed = self.workbench.ext_host.list_extensions();
        ScrollArea::vertical().show(ui, |ui| {
            if installed.is_empty() {
                ui.label(
                    RichText::new("No extensions installed yet.")
                        .small()
                        .color(palette.muted_fg),
                );
            }
            let mut activate_id: Option<String> = None;
            for ext in installed {
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&ext.manifest.display_name).strong());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            match &ext.state {
                                ExtensionState::Active => {
                                    ui.label(
                                        RichText::new("ACTIVE")
                                            .small()
                                            .strong()
                                            .color(Color32::from_rgb(0x22, 0xC5, 0x5E)),
                                    );
                                }
                                ExtensionState::Failed(msg) => {
                                    ui.label(
                                        RichText::new("FAILED")
                                            .small()
                                            .strong()
                                            .color(Color32::from_rgb(0xEF, 0x44, 0x44)),
                                    )
                                    .on_hover_text(msg);
                                }
                                _ => {
                                    if ui.small_button("Activate").clicked() {
                                        activate_id = Some(ext.manifest.extension_id.clone());
                                    }
                                }
                            }
                        });
                    });
                    ui.label(
                        RichText::new(format!(
                            "{} v{} | {:?}",
                            ext.manifest.extension_id,
                            ext.manifest.version,
                            ext.manifest.execution_tier
                        ))
                        .small()
                        .color(palette.muted_fg),
                    );
                });
            }
            if let Some(id) = activate_id {
                self.activate_extension_async(id);
            }
        });
    }

    fn render_bottom_panel(&mut self, ctx: &egui::Context, palette: &ResolvedUiPalette) {
        let (visible, active_panel) = self
            .workbench
            .layout
            .read()
            .map(|l| (l.panel_visible, l.active_panel.clone()))
            .unwrap_or((false, PanelTab::Terminal));
        if !visible {
            return;
        }

        TopBottomPanel::bottom("oxide_bottom_panel")
            .resizable(true)
            .default_height(210.0)
            .min_height(100.0)
            .frame(egui::Frame::new().fill(palette.panel_bg).inner_margin(6.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (tab, label) in [
                        (PanelTab::Terminal, "TERMINAL"),
                        (PanelTab::Output, "OUTPUT"),
                        (PanelTab::Problems, "PROBLEMS"),
                        (PanelTab::DebugConsole, "DEBUG CONSOLE"),
                    ] {
                        let sel = active_panel == tab;
                        if ui.selectable_label(sel, label).clicked() {
                            if let Ok(mut l) = self.workbench.layout.write() {
                                l.active_panel = tab.clone();
                            }
                            if tab == PanelTab::Terminal {
                                self.ensure_terminal_spawned();
                            }
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("Close").clicked() {
                            if let Ok(mut l) = self.workbench.layout.write() {
                                l.panel_visible = false;
                            }
                        }
                    });
                });
                ui.separator();

                match active_panel {
                    PanelTab::Terminal => {
                        self.ensure_terminal_spawned();
                        if let Some(id) = self.active_terminal_id {
                            if let Ok(snap) = self.workbench.pty.snapshot(id) {
                                ScrollArea::vertical()
                                    .max_height(130.0)
                                    .stick_to_bottom(true)
                                    .show(ui, |ui| {
                                        for line in &snap.lines {
                                            ui.label(
                                                RichText::new(line.trim_end())
                                                    .monospace()
                                                    .color(palette.editor_fg),
                                            );
                                        }
                                    });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(">").monospace().color(palette.accent));
                                    let resp = ui.add(
                                        egui::TextEdit::singleline(&mut self.terminal_input)
                                            .font(egui::TextStyle::Monospace)
                                            .desired_width(f32::INFINITY)
                                            .hint_text("Type shell command and press Enter..."),
                                    );
                                    if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
                                    {
                                        let payload = format!("{}\r\n", self.terminal_input);
                                        let _ =
                                            self.workbench.pty.write_input(id, payload.as_bytes());
                                        self.terminal_input.clear();
                                        resp.request_focus();
                                    }
                                });
                            }
                        }
                        ctx.request_repaint_after(Duration::from_millis(80));
                    }
                    PanelTab::Output => {
                        let (channels, active_name, content) = self
                            .workbench
                            .output_channels
                            .read()
                            .map(|o| {
                                let names = o.channel_names();
                                let sel = o
                                    .active_channel
                                    .clone()
                                    .or_else(|| names.first().cloned())
                                    .unwrap_or_default();
                                let body = o.content(&sel).to_string();
                                (names, sel, body)
                            })
                            .unwrap_or_default();

                        if channels.is_empty() {
                            ui.label(
                                RichText::new(
                                    "No extension or LSP output channels registered yet.",
                                )
                                .small()
                                .color(palette.muted_fg),
                            );
                        } else {
                            let mut chosen = active_name.clone();
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Channel:").small());
                                egui::ComboBox::from_id_salt("oxide_output_channel_combo")
                                    .selected_text(&chosen)
                                    .show_ui(ui, |ui| {
                                        for name in &channels {
                                            ui.selectable_value(&mut chosen, name.clone(), name);
                                        }
                                    });
                                if ui.small_button("Clear").clicked() {
                                    if let Ok(mut o) = self.workbench.output_channels.write() {
                                        o.clear(&chosen);
                                    }
                                }
                            });
                            if chosen != active_name {
                                if let Ok(mut o) = self.workbench.output_channels.write() {
                                    o.reveal(&chosen);
                                }
                            }
                            ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
                                ui.label(
                                    RichText::new(content)
                                        .monospace()
                                        .small()
                                        .color(palette.editor_fg),
                                );
                            });
                        }
                    }
                    PanelTab::Problems => {
                        let diags = self
                            .workbench
                            .diagnostics
                            .read()
                            .map(|d| d.all())
                            .unwrap_or_default();
                        if diags.is_empty() {
                            ui.label(
                                RichText::new("No problems detected in workspace.")
                                    .small()
                                    .color(palette.muted_fg),
                            );
                        } else {
                            let mut open_diag_path: Option<PathBuf> = None;
                            ScrollArea::vertical().show(ui, |ui| {
                                for d in &diags {
                                    let (badge, color) = match d.severity {
                                        DiagnosticSeverity::Error => {
                                            ("[ERR]", Color32::from_rgb(0xEF, 0x44, 0x44))
                                        }
                                        DiagnosticSeverity::Warning => {
                                            ("[WRN]", Color32::from_rgb(0xEA, 0xB3, 0x08))
                                        }
                                        DiagnosticSeverity::Information => {
                                            ("[INF]", Color32::from_rgb(0x3B, 0x82, 0xF6))
                                        }
                                        DiagnosticSeverity::Hint => ("[HNT]", palette.muted_fg),
                                    };
                                    let file_name =
                                        d.uri.path().rsplit('/').next().unwrap_or("file");
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(badge).monospace().strong().color(color),
                                        );
                                        let label = format!(
                                            "{}  ({}:{} [{}])",
                                            d.message,
                                            file_name,
                                            d.line + 1,
                                            d.source
                                        );
                                        if ui.selectable_label(false, label).clicked()
                                            && d.uri.scheme() == "file"
                                        {
                                            open_diag_path = Some(PathBuf::from(d.uri.fs_path()));
                                        }
                                    });
                                }
                            });
                            if let Some(p) = open_diag_path {
                                let _ = self.workbench.open_file_from_disk(&p);
                                self.sync_active_editor_from_model();
                            }
                        }
                    }
                    PanelTab::DebugConsole => {
                        let snap = self.workbench.debug.snapshot();
                        ScrollArea::vertical()
                            .max_height(130.0)
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                if snap.console_lines.is_empty() {
                                    ui.label(
                                        RichText::new("Debug Console ready (start a DAP session from DBG sidebar).")
                                            .small()
                                            .color(palette.muted_fg),
                                    );
                                } else {
                                    for line in &snap.console_lines {
                                        ui.label(
                                            RichText::new(line)
                                                .monospace()
                                                .small()
                                                .color(palette.editor_fg),
                                        );
                                    }
                                }
                            });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("eval>").monospace().color(palette.accent));
                            let resp = ui.add(
                                egui::TextEdit::singleline(&mut self.debug_eval_input)
                                    .font(egui::TextStyle::Monospace)
                                    .desired_width(f32::INFINITY)
                                    .hint_text("Evaluate expression in active DAP frame..."),
                            );
                            if resp.lost_focus()
                                && ui.input(|i| i.key_pressed(Key::Enter))
                                && !self.debug_eval_input.trim().is_empty()
                            {
                                let expr = self.debug_eval_input.trim().to_string();
                                let frame_id = snap.stack_frames.first().map(|f| f.id);
                                let wb = Arc::clone(&self.workbench);
                                self.rt_handle.spawn(async move {
                                    if let Some(c) = wb.debug.active_client().await {
                                        let _ = c.evaluate(&expr, frame_id).await;
                                    }
                                });
                                self.debug_eval_input.clear();
                                resp.request_focus();
                            }
                        });
                    }
                    PanelTab::Custom(_) => {}
                }
            });
    }

    fn render_status_bar(&mut self, ctx: &egui::Context, palette: &ResolvedUiPalette) {
        TopBottomPanel::bottom("oxide_status_bar")
            .exact_height(24.0)
            .frame(
                egui::Frame::new()
                    .fill(palette.status_bar_bg)
                    .inner_margin(4.0),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let branch = self
                        .git_status_cache
                        .as_ref()
                        .map(|g| format!("git:{}", g.branch))
                        .unwrap_or_else(|| "no-git".into());
                    ui.label(RichText::new(branch).small().color(palette.status_bar_fg));
                    ui.separator();

                    let ext_count = self.workbench.ext_host.list_extensions().len();
                    ui.label(
                        RichText::new(format!("Exts: {ext_count}"))
                            .small()
                            .color(palette.status_bar_fg),
                    );
                    ui.separator();

                    let (err_count, warn_count) = self
                        .workbench
                        .diagnostics
                        .read()
                        .map(|d| d.counts())
                        .unwrap_or((0, 0));
                    let diag_text = format!("E:{err_count} W:{warn_count}");
                    if ui
                        .selectable_label(
                            false,
                            RichText::new(diag_text)
                                .small()
                                .color(palette.status_bar_fg),
                        )
                        .on_hover_text("Toggle Problems Panel")
                        .clicked()
                    {
                        if let Ok(mut l) = self.workbench.layout.write() {
                            l.panel_visible = true;
                            l.active_panel = PanelTab::Problems;
                        }
                    }

                    let (test_total, test_passed, test_failed, _) = self
                        .workbench
                        .testing
                        .read()
                        .map(|t| t.summary())
                        .unwrap_or((0, 0, 0, 0));
                    if test_total > 0 {
                        ui.separator();
                        ui.label(
                            RichText::new(format!(
                                "Tests: {test_passed}/{test_total} (fail:{test_failed})"
                            ))
                            .small()
                            .color(palette.status_bar_fg),
                        );
                    }

                    // Render live extension status bar items (`MainThreadStatusBar`).
                    let ext_sb_items = self
                        .workbench
                        .status_bar
                        .read()
                        .map(|s| s.list())
                        .unwrap_or_default();
                    let mut run_sb_cmd: Option<String> = None;
                    for item in ext_sb_items {
                        ui.separator();
                        let resp = ui.selectable_label(
                            false,
                            RichText::new(&item.text)
                                .small()
                                .color(palette.status_bar_fg),
                        );
                        let resp = if !item.tooltip.is_empty() {
                            resp.on_hover_text(&item.tooltip)
                        } else {
                            resp
                        };
                        if resp.clicked() {
                            if let Some(cmd) = item.command {
                                run_sb_cmd = Some(cmd);
                            }
                        }
                    }
                    if let Some(cmd) = run_sb_cmd {
                        self.execute_extension_command_async(cmd);
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        // Live Color Theme Picker
                        let (active_id, active_label, all_themes) = self
                            .workbench
                            .themes
                            .read()
                            .map(|t| {
                                let act = t.active();
                                (
                                    act.map(|a| a.id.clone()).unwrap_or_default(),
                                    act.map(|a| a.label.clone())
                                        .unwrap_or_else(|| "Theme".into()),
                                    t.list()
                                        .into_iter()
                                        .map(|th| (th.id.clone(), th.label.clone()))
                                        .collect::<Vec<_>>(),
                                )
                            })
                            .unwrap_or_default();

                        let mut chosen = active_id.clone();
                        egui::ComboBox::from_id_salt("oxide_theme_combo")
                            .selected_text(
                                RichText::new(active_label)
                                    .small()
                                    .color(palette.status_bar_fg),
                            )
                            .show_ui(ui, |ui| {
                                for (id, label) in all_themes {
                                    ui.selectable_value(&mut chosen, id, label);
                                }
                            });
                        if chosen != active_id {
                            self.workbench.set_active_theme(&chosen);
                        }

                        if let Some(uri) = &self.active_editor_uri {
                            if let Some((_, lang, _, ver)) = self.workbench.document_snapshot(uri) {
                                ui.label(
                                    RichText::new(format!("UTF-8 | {lang} | v{ver}"))
                                        .small()
                                        .color(palette.status_bar_fg),
                                );
                            }
                        }
                    });
                });
            });
    }

    fn render_editor_area(
        &mut self,
        ctx: &egui::Context,
        palette: &ResolvedUiPalette,
        matcher: &ThemeScopeMatcher,
    ) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(palette.editor_bg).inner_margin(0.0))
            .show(ctx, |ui| {
                // 1. Editor Tabs Bar
                let tabs = self
                    .workbench
                    .layout
                    .read()
                    .ok()
                    .and_then(|l| {
                        l.editor_groups
                            .iter()
                            .find(|g| g.id == l.active_group_id)
                            .map(|g| (g.tabs.clone(), g.active_tab))
                    })
                    .unwrap_or_default();

                let mut activate_uri: Option<Uri> = None;
                let mut close_uri: Option<Uri> = None;

                egui::Frame::new()
                    .fill(palette.tab_inactive_bg)
                    .inner_margin(4.0)
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for (idx, tab) in tabs.0.iter().enumerate() {
                                let is_active = tabs.1 == Some(idx);
                                let title = if tab.is_dirty {
                                    format!("{} *", tab.label)
                                } else {
                                    tab.label.clone()
                                };
                                let fill = if is_active {
                                    palette.tab_active_bg
                                } else {
                                    palette.tab_inactive_bg
                                };
                                egui::Frame::new().fill(fill).inner_margin(4.0).show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        if ui
                                            .selectable_label(is_active, title)
                                            .clicked()
                                        {
                                            activate_uri = Some(tab.uri.clone());
                                        }
                                        if ui.small_button("x").clicked() {
                                            close_uri = Some(tab.uri.clone());
                                        }
                                    });
                                });
                            }
                        });
                    });

                if let Some(uri) = activate_uri {
                    if let Ok(mut l) = self.workbench.layout.write() {
                        let label = uri.path().rsplit('/').next().unwrap_or("File").to_string();
                        l.open_tab(uri, label);
                    }
                    self.sync_active_editor_from_model();
                }
                if let Some(uri) = close_uri {
                    self.workbench.close_document(&uri);
                    self.sync_active_editor_from_model();
                }

                // 2. Editor Canvas (`EditorView` with Line Gutter + TextMate Syntax Highlighting)
                let Some(active_uri) = self.active_editor_uri.clone() else {
                    ui.centered_and_justified(|ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(80.0);
                            ui.heading(RichText::new("OxideCode").size(28.0).color(palette.accent));
                            ui.label("Visual Studio Code Rebuilt in Rust + Universal .rvx Extension Converter");
                            ui.add_space(12.0);
                            ui.label("Ctrl+Shift+P  Command Palette & Theme Switcher");
                            ui.label("Ctrl+P        Quick Open Workspace Files");
                            ui.label("Ctrl+B        Toggle Primary Side Bar");
                            ui.label("Ctrl+`        Toggle Integrated Terminal");
                        });
                    });
                    return;
                };

                let lang_id = self
                    .workbench
                    .document_snapshot(&active_uri)
                    .map(|(_, l, _, _)| l)
                    .unwrap_or_else(|| "plaintext".into());

                let tokenizer = self
                    .workbench
                    .highlighters
                    .read()
                    .ok()
                    .and_then(|hl| hl.for_language(&lang_id));

                let line_count = self.editor_buffer.lines().count().max(1);
                let gutter_text: String = (1..=line_count)
                    .map(|n| format!("{n:>4}"))
                    .collect::<Vec<_>>()
                    .join("\n");

                let palette_copy = *palette;
                let matcher_ref = matcher;
                let tok_ref = tokenizer.as_deref();

                ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(gutter_text)
                                .monospace()
                                .size(14.0)
                                .color(palette.muted_fg),
                        );
                        ui.add_space(8.0);

                        let mut layouter = |ui: &egui::Ui, text: &str, wrap_width: f32| {
                            let job = build_highlighted_layout_job(
                                text,
                                wrap_width,
                                14.0,
                                &palette_copy,
                                tok_ref,
                                matcher_ref,
                            );
                            ui.fonts(|f| f.layout_job(job))
                        };

                        let resp = ui.add_sized(
                            ui.available_size(),
                            egui::TextEdit::multiline(&mut self.editor_buffer)
                                .font(egui::TextStyle::Monospace)
                                .code_editor()
                                .lock_focus(true)
                                .layouter(&mut layouter),
                        );
                        if resp.changed() {
                            self.workbench
                                .replace_document_text(&active_uri, &self.editor_buffer);
                        }
                    });
                });
            });
    }

    fn render_quick_pick_modal(&mut self, ctx: &egui::Context, palette: &ResolvedUiPalette) {
        let is_open = self
            .workbench
            .quick_pick
            .read()
            .map(|q| q.is_open)
            .unwrap_or(false);
        if !is_open {
            return;
        }

        let mut chosen_item: Option<QuickPickItem> = None;
        let mut should_close = ctx.input(|i| i.key_pressed(Key::Escape));

        egui::Window::new("Command Palette")
            .title_bar(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, 48.0))
            .default_width(560.0)
            .min_width(560.0)
            .show(ctx, |ui| {
                let (mut query, placeholder, filtered, sel_idx) = self
                    .workbench
                    .quick_pick
                    .read()
                    .map(|q| {
                        (
                            q.query.clone(),
                            q.placeholder.clone(),
                            q.filtered_items()
                                .into_iter()
                                .take(12)
                                .cloned()
                                .collect::<Vec<_>>(),
                            q.selected_index,
                        )
                    })
                    .unwrap_or_default();

                let resp = ui.add(
                    egui::TextEdit::singleline(&mut query)
                        .hint_text(placeholder)
                        .desired_width(f32::INFINITY),
                );
                resp.request_focus();

                if let Ok(mut qp) = self.workbench.quick_pick.write() {
                    if qp.query != query {
                        qp.set_query(query);
                    }
                    if ui.input(|i| i.key_pressed(Key::ArrowDown)) {
                        qp.move_selection(1);
                    }
                    if ui.input(|i| i.key_pressed(Key::ArrowUp)) {
                        qp.move_selection(-1);
                    }
                    if ui.input(|i| i.key_pressed(Key::Enter)) {
                        chosen_item = qp.selected_item();
                        should_close = true;
                    }
                }

                ui.separator();
                for (idx, item) in filtered.into_iter().enumerate() {
                    let is_sel = idx == sel_idx;
                    ui.horizontal(|ui| {
                        if ui.selectable_label(is_sel, &item.label).clicked() {
                            chosen_item = Some(item.clone());
                            should_close = true;
                        }
                        if let Some(desc) = &item.description {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new(desc).small().color(palette.muted_fg));
                            });
                        }
                    });
                }
            });

        if should_close {
            if let Ok(mut qp) = self.workbench.quick_pick.write() {
                qp.close();
            }
        }
        if let Some(item) = chosen_item {
            self.execute_quick_pick_item(item);
        }
    }

    fn render_notifications(&mut self, ctx: &egui::Context) {
        let active = self
            .workbench
            .notifications
            .read()
            .map(|n| n.active().into_iter().cloned().collect::<Vec<_>>())
            .unwrap_or_default();
        if active.is_empty() {
            return;
        }

        let mut dismiss_id: Option<u64> = None;
        egui::Area::new(egui::Id::new("oxide_notifications"))
            .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-12.0, -34.0))
            .show(ctx, |ui| {
                for notif in active.iter().rev().take(4) {
                    let color = match notif.severity {
                        NotificationSeverity::Info => Color32::from_rgb(0x3B, 0x82, 0xF6),
                        NotificationSeverity::Warning => Color32::from_rgb(0xEA, 0xB3, 0x08),
                        NotificationSeverity::Error => Color32::from_rgb(0xEF, 0x44, 0x44),
                    };
                    egui::Frame::popup(ui.style())
                        .stroke(egui::Stroke::new(1.5_f32, color))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(&notif.message);
                                if ui.small_button("x").clicked() {
                                    dismiss_id = Some(notif.id);
                                }
                            });
                        });
                    ui.add_space(4.0);
                }
            });

        if let Some(id) = dismiss_id {
            if let Ok(mut n) = self.workbench.notifications.write() {
                n.dismiss(id);
            }
        }
    }
}

impl eframe::App for OxideDesktopApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_async_extension_pull();
        self.handle_global_shortcuts(ctx);
        self.sync_active_editor_from_model();

        let (palette, matcher) = self
            .workbench
            .themes
            .read()
            .ok()
            .and_then(|t| {
                t.active().map(|active| {
                    (
                        ResolvedUiPalette::from_theme(active),
                        ThemeScopeMatcher::from_token_colors_json(&active.token_colors),
                    )
                })
            })
            .unwrap_or_else(|| {
                let default_reg = crate::ThemeRegistry::default();
                let active = default_reg
                    .active()
                    .cloned()
                    .unwrap_or_else(|| crate::ColorTheme {
                        id: "fallback".into(),
                        label: "Oxide Dark+".into(),
                        ui_theme: "vs-dark".into(),
                        colors: Default::default(),
                        token_colors: Vec::new(),
                    });
                (
                    ResolvedUiPalette::from_theme(&active),
                    ThemeScopeMatcher::from_token_colors_json(&active.token_colors),
                )
            });

        palette.apply_to_egui(ctx);

        self.render_status_bar(ctx, &palette);
        self.render_activity_bar(ctx, &palette);
        self.render_primary_sidebar(ctx, &palette);
        self.render_bottom_panel(ctx, &palette);
        self.render_editor_area(ctx, &palette, &matcher);
        self.render_quick_pick_modal(ctx, &palette);
        self.render_notifications(ctx);

        if self.ext_pull_in_flight {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }
}

/// Launches the native hardware-accelerated OxideCode Desktop Workbench window.
pub fn launch_desktop_app(
    workbench: Arc<OxideWorkbench>,
    handler: Arc<ExtensionHandler>,
    rt_handle: tokio::runtime::Handle,
) -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1400.0, 860.0])
            .with_min_inner_size([800.0, 520.0])
            .with_title("OxideCode — Rust IDE"),
        ..Default::default()
    };

    let app = OxideDesktopApp::new(workbench, handler, rt_handle);
    eframe::run_native("OxideCode", options, Box::new(move |_cc| Ok(Box::new(app))))
        .map_err(|e| e.to_string())
}
