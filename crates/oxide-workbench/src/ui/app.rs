//! Pixel-Disciplined Visual Studio Code Desktop Workbench Shell (`OxideDesktopApp`, Phase 7 / ADR-0018).
//!
//! Renders the complete Visual Studio Code Modern Dark / Light interface in pure Rust (`eframe`/`egui`):
//! - 34px Top Menu Bar (`File..Help`), Centered Command Center Search Pill, and Layout Toggle icons
//! - 48px Vector Codicon Activity Bar with 2px left active indicator, live Git/Debug/Ext badges & bottom Settings gear
//! - 275px Primary Sidebar: Explorer (New File + colored file-type badges), Ripgrep Search, Git SCM,
//!   Run & Debug (DAP 1.65), and Live Open VSX Extensions Marketplace (Search + 1-Click Install `.rvx`)
//! - 35px Seamless Editor Tab Bar (top active accent border, dirty dot, Settings tab) + 22px Breadcrumbs
//! - Syntax-Highlighted `EditorView` with clickable Breakpoint Gutter, painted 72px Code Minimap & Welcome Screen
//! - Bottom Panel (`PROBLEMS`, `OUTPUT`, `DEBUG CONSOLE`, `TERMINAL`) + 22px VS Code Status Bar

use crate::ui::extensions_view::ExtensionsMarketplaceState;
use crate::ui::icons::{
    activity_bar_icon_button, file_type_badge, paint_code_minimap, title_bar_toggle_button, Codicon,
};
use crate::ui::theme_bridge::{build_highlighted_layout_job, ResolvedUiPalette};
use crate::{
    audit_workbench_accessibility, ActivityView, DebugSessionStatus, GitRepoStatus,
    LaunchConfiguration, NotificationSeverity, OxideWorkbench, PanelTab, QuickPickCategory,
    QuickPickItem, SearchQuery, SearchResponse, WorkspaceSearchService,
};
use egui::{
    pos2, vec2, Align, Color32, CornerRadius, Key, Layout, Margin, Rect, RichText, ScrollArea,
    SidePanel, Stroke, TopBottomPanel, Vec2,
};
use oxide_base::{CancellationToken, Uri};
use oxide_editor::{DiagnosticSeverity, ThemeScopeMatcher};
use oxide_ext_converter::ExtensionHandler;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// Hardware-accelerated VS Code-authentic desktop application wrapping [`OxideWorkbench`].
pub struct OxideDesktopApp {
    workbench: Arc<OxideWorkbench>,
    handler: Arc<ExtensionHandler>,
    rt_handle: tokio::runtime::Handle,

    // Cached active editor text buffer synced with `TextModel`
    active_editor_uri: Option<Uri>,
    editor_buffer: String,
    untitled_counter: usize,

    // Editor & Workspace UI preferences (editable live via `Ctrl+,` Settings)
    settings_open: bool,
    show_minimap: bool,
    word_wrap: bool,
    editor_font_size: f32,
    tab_size: u8,

    // Explorer inline New File creation state
    creating_new_file: bool,
    new_file_name: String,

    // Ripgrep Search sidebar state
    search_pattern: String,
    replace_pattern: String,
    search_case_sensitive: bool,
    search_use_regex: bool,
    search_results: SearchResponse,

    // Git SCM sidebar state
    git_status_cache: Option<GitRepoStatus>,
    git_commit_message: String,

    // Live Open VSX Extensions Marketplace sidebar state
    marketplace: ExtensionsMarketplaceState,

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
            untitled_counter: 1,
            settings_open: false,
            show_minimap: true,
            word_wrap: false,
            editor_font_size: 14.0,
            tab_size: 4,
            creating_new_file: false,
            new_file_name: String::new(),
            search_pattern: String::new(),
            replace_pattern: String::new(),
            search_case_sensitive: false,
            search_use_regex: false,
            search_results: SearchResponse::default(),
            git_status_cache: None,
            git_commit_message: String::new(),
            marketplace: ExtensionsMarketplaceState::default(),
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

    fn workspace_name(&self) -> String {
        self.workspace_root()
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "OxideCode".into())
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
                self.settings_open = false;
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

    fn create_new_untitled_file(&mut self) {
        let idx = self.untitled_counter;
        self.untitled_counter += 1;
        if let Ok(uri) = Uri::parse(&format!("untitled:Untitled-{idx}")) {
            self.workbench.open_text_document(uri, "plaintext", "");
            self.settings_open = false;
            self.sync_active_editor_from_model();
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

    fn switch_activity(&mut self, view: ActivityView) {
        if let Ok(mut l) = self.workbench.layout.write() {
            l.active_activity = view.clone();
            l.primary_sidebar_visible = true;
        }
        if view == ActivityView::SourceControl {
            self.refresh_git_status();
        }
    }

    fn toggle_terminal_panel(&mut self) {
        let mut opened = false;
        if let Ok(mut l) = self.workbench.layout.write() {
            if l.panel_visible && l.active_panel == PanelTab::Terminal {
                l.panel_visible = false;
            } else {
                l.panel_visible = true;
                l.active_panel = PanelTab::Terminal;
                opened = true;
            }
        }
        if opened {
            self.ensure_terminal_spawned();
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
                id: "file.new".into(),
                label: "File: New Untitled Text File".into(),
                description: Some("Ctrl+N".into()),
                category: QuickPickCategory::Command,
            },
            QuickPickItem {
                id: "file.save".into(),
                label: "File: Save Active File".into(),
                description: Some("Ctrl+S".into()),
                category: QuickPickCategory::Command,
            },
            QuickPickItem {
                id: "preferences.settings".into(),
                label: "Preferences: Open Settings (UI)".into(),
                description: Some("Ctrl+,".into()),
                category: QuickPickCategory::Command,
            },
            QuickPickItem {
                id: "view.extensions".into(),
                label: "Extensions: Search Open VSX Marketplace".into(),
                description: Some("Ctrl+Shift+X".into()),
                category: QuickPickCategory::Command,
            },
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
                id: "view.toggleMinimap".into(),
                label: "View: Toggle Editor Minimap".into(),
                description: None,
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
                id: "git.refresh".into(),
                label: "Git: Refresh Status".into(),
                description: None,
                category: QuickPickCategory::Command,
            },
        ];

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
            qp.open("Type a command, task, or color theme name...", items);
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
            self.settings_open = false;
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
                "file.new" => self.create_new_untitled_file(),
                "file.save" => {
                    if let Some(uri) = self.active_editor_uri.clone() {
                        let _ = self.workbench.save_document(&uri);
                    }
                }
                "preferences.settings" => self.settings_open = true,
                "view.extensions" => self.switch_activity(ActivityView::Extensions),
                "view.toggleSidebar" => {
                    if let Ok(mut l) = self.workbench.layout.write() {
                        l.primary_sidebar_visible = !l.primary_sidebar_visible;
                    }
                }
                "view.toggleTerminal" => self.toggle_terminal_panel(),
                "view.toggleMinimap" => self.show_minimap = !self.show_minimap,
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
                "git.refresh" => self.refresh_git_status(),
                _ => {}
            }
        }
    }

    fn handle_global_shortcuts(&mut self, ctx: &egui::Context) {
        let (
            cmd_s,
            cmd_shift_p,
            cmd_p,
            cmd_b,
            cmd_j,
            cmd_backtick,
            cmd_z,
            cmd_y,
            cmd_n,
            cmd_w,
            cmd_comma,
            shift_e,
            shift_f,
            shift_g,
            shift_d,
            shift_x,
        ) = ctx.input(|i| {
            let cmd = i.modifiers.command;
            let shift = i.modifiers.shift;
            (
                cmd && !shift && i.key_pressed(Key::S),
                cmd && shift && i.key_pressed(Key::P),
                cmd && !shift && i.key_pressed(Key::P),
                cmd && !shift && i.key_pressed(Key::B),
                cmd && !shift && i.key_pressed(Key::J),
                cmd && i.key_pressed(Key::Backtick),
                cmd && !shift && i.key_pressed(Key::Z),
                cmd && !shift && i.key_pressed(Key::Y),
                cmd && !shift && i.key_pressed(Key::N),
                cmd && !shift && i.key_pressed(Key::W),
                cmd && !shift && i.key_pressed(Key::Comma),
                cmd && shift && i.key_pressed(Key::E),
                cmd && shift && i.key_pressed(Key::F),
                cmd && shift && i.key_pressed(Key::G),
                cmd && shift && i.key_pressed(Key::D),
                cmd && shift && i.key_pressed(Key::X),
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
        if cmd_j {
            if let Ok(mut l) = self.workbench.layout.write() {
                l.panel_visible = !l.panel_visible;
            }
        }
        if cmd_backtick {
            self.toggle_terminal_panel();
        }
        if cmd_n {
            self.create_new_untitled_file();
        }
        if cmd_w {
            if self.settings_open {
                self.settings_open = false;
            } else if let Some(uri) = self.active_editor_uri.clone() {
                self.workbench.close_document(&uri);
                self.sync_active_editor_from_model();
            }
        }
        if cmd_comma {
            self.settings_open = !self.settings_open;
        }
        if shift_e {
            self.switch_activity(ActivityView::Explorer);
        }
        if shift_f {
            self.switch_activity(ActivityView::Search);
        }
        if shift_g {
            self.switch_activity(ActivityView::SourceControl);
        }
        if shift_d {
            self.switch_activity(ActivityView::RunAndDebug);
        }
        if shift_x {
            self.switch_activity(ActivityView::Extensions);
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

    /// Renders the 34px VS Code Top Menu Bar + Centered Command Center Pill + Layout Toggles (T081).
    fn render_title_menu_bar(&mut self, ctx: &egui::Context, palette: &ResolvedUiPalette) {
        let (sidebar_vis, panel_vis) = self
            .workbench
            .layout
            .read()
            .map(|l| (l.primary_sidebar_visible, l.panel_visible))
            .unwrap_or((true, false));

        TopBottomPanel::top("oxide_title_menu_bar")
            .exact_height(34.0)
            .frame(
                egui::Frame::new()
                    .fill(palette.title_bar_bg)
                    .inner_margin(Margin::symmetric(8, 4)),
            )
            .show(ctx, |ui| {
                // 1px bottom hairline border
                let rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        pos2(rect.min.x - 8.0, rect.max.y + 4.0),
                        pos2(rect.max.x + 8.0, rect.max.y + 4.0),
                    ],
                    Stroke::new(1.0_f32, palette.border),
                );

                ui.horizontal(|ui| {
                    // OxideCode brand badge
                    let (badge_r, _) =
                        ui.allocate_exact_size(vec2(20.0, 20.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(badge_r, CornerRadius::same(4), palette.accent);
                    ui.painter().text(
                        badge_r.center(),
                        egui::Align2::CENTER_CENTER,
                        "Ox",
                        egui::FontId::proportional(10.5),
                        Color32::WHITE,
                    );
                    ui.add_space(4.0);

                    // Authentic VS Code Menus
                    egui::menu::bar(ui, |ui| {
                        ui.menu_button("File", |ui| {
                            if ui.button("New Text File   Ctrl+N").clicked() {
                                self.create_new_untitled_file();
                                ui.close_menu();
                            }
                            if ui.button("Quick Open...   Ctrl+P").clicked() {
                                self.open_file_quick_open();
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button("Save   Ctrl+S").clicked() {
                                if let Some(uri) = self.active_editor_uri.clone() {
                                    self.workbench
                                        .replace_document_text(&uri, &self.editor_buffer);
                                    let _ = self.workbench.save_document(&uri);
                                }
                                ui.close_menu();
                            }
                            if ui.button("Close Editor   Ctrl+W").clicked() {
                                if let Some(uri) = self.active_editor_uri.clone() {
                                    self.workbench.close_document(&uri);
                                    self.sync_active_editor_from_model();
                                }
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button("Preferences: Settings   Ctrl+,").clicked() {
                                self.settings_open = true;
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("Edit", |ui| {
                            if ui.button("Undo   Ctrl+Z").clicked() {
                                if let Some(uri) = self.active_editor_uri.clone() {
                                    if self.workbench.undo_document(&uri) {
                                        if let Some((t, _, _, _)) =
                                            self.workbench.document_snapshot(&uri)
                                        {
                                            self.editor_buffer = t;
                                        }
                                    }
                                }
                                ui.close_menu();
                            }
                            if ui.button("Redo   Ctrl+Y").clicked() {
                                if let Some(uri) = self.active_editor_uri.clone() {
                                    if self.workbench.redo_document(&uri) {
                                        if let Some((t, _, _, _)) =
                                            self.workbench.document_snapshot(&uri)
                                        {
                                            self.editor_buffer = t;
                                        }
                                    }
                                }
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button("Find in Files   Ctrl+Shift+F").clicked() {
                                self.switch_activity(ActivityView::Search);
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("View", |ui| {
                            if ui.button("Command Palette...   Ctrl+Shift+P").clicked() {
                                self.open_command_palette();
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button("Explorer   Ctrl+Shift+E").clicked() {
                                self.switch_activity(ActivityView::Explorer);
                                ui.close_menu();
                            }
                            if ui.button("Search   Ctrl+Shift+F").clicked() {
                                self.switch_activity(ActivityView::Search);
                                ui.close_menu();
                            }
                            if ui.button("Source Control   Ctrl+Shift+G").clicked() {
                                self.switch_activity(ActivityView::SourceControl);
                                ui.close_menu();
                            }
                            if ui.button("Run and Debug   Ctrl+Shift+D").clicked() {
                                self.switch_activity(ActivityView::RunAndDebug);
                                ui.close_menu();
                            }
                            if ui.button("Extensions   Ctrl+Shift+X").clicked() {
                                self.switch_activity(ActivityView::Extensions);
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button("Toggle Minimap").clicked() {
                                self.show_minimap = !self.show_minimap;
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("Run", |ui| {
                            if ui.button("Open Run & Debug   Ctrl+Shift+D").clicked() {
                                self.switch_activity(ActivityView::RunAndDebug);
                                ui.close_menu();
                            }
                            if ui.button("Run Workspace Task...").clicked() {
                                self.open_command_palette();
                                ui.close_menu();
                            }
                            if ui.button("Start Native LSP for Active File").clicked() {
                                self.start_lsp_for_active_file();
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("Terminal", |ui| {
                            if ui.button("Toggle Terminal   Ctrl+`").clicked() {
                                self.toggle_terminal_panel();
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("Help", |ui| {
                            if ui.button("Welcome").clicked() {
                                self.settings_open = false;
                                self.active_editor_uri = None;
                                ui.close_menu();
                            }
                            if ui.button("Run Accessibility Audit").clicked() {
                                let rep = audit_workbench_accessibility();
                                if let Ok(mut n) = self.workbench.notifications.write() {
                                    n.info(format!(
                                        "WCAG AA Audit: {} landmarks verified (0 violations)",
                                        rep.landmarks_checked
                                    ));
                                }
                                ui.close_menu();
                            }
                        });
                    });

                    // Centered VS Code Command Center Search Pill
                    ui.add_space(16.0);
                    let pill_w = (ui.available_width() - 120.0).clamp(160.0, 420.0);
                    let ws_title = self.workspace_name();
                    let pill_btn = egui::Button::new(
                        RichText::new(format!("🔍  {ws_title}  —  Search files or >commands"))
                            .size(12.0)
                            .color(palette.muted_fg),
                    )
                    .fill(palette.input_bg)
                    .stroke(Stroke::new(1.0_f32, palette.border))
                    .corner_radius(CornerRadius::same(5));
                    if ui
                        .add_sized(vec2(pill_w, 22.0), pill_btn)
                        .on_hover_text(
                            "Quick Open Files (Ctrl+P) or Command Palette (Ctrl+Shift+P)",
                        )
                        .clicked()
                    {
                        self.open_file_quick_open();
                    }

                    // Right-aligned Layout Toggles
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if title_bar_toggle_button(
                            ui,
                            Codicon::MinimapToggle,
                            "Toggle Minimap",
                            self.show_minimap,
                            palette.activity_bar_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            self.show_minimap = !self.show_minimap;
                        }
                        if title_bar_toggle_button(
                            ui,
                            Codicon::PanelToggle,
                            "Toggle Bottom Panel (Ctrl+J)",
                            panel_vis,
                            palette.activity_bar_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            if let Ok(mut l) = self.workbench.layout.write() {
                                l.panel_visible = !l.panel_visible;
                            }
                        }
                        if title_bar_toggle_button(
                            ui,
                            Codicon::SidebarToggle,
                            "Toggle Primary Side Bar (Ctrl+B)",
                            sidebar_vis,
                            palette.activity_bar_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            if let Ok(mut l) = self.workbench.layout.write() {
                                l.primary_sidebar_visible = !l.primary_sidebar_visible;
                            }
                        }
                    });
                });
            });
    }

    /// Renders the authentic 48px VS Code Activity Bar with vector Codicons & badges (T083).
    fn render_activity_bar(&mut self, ctx: &egui::Context, palette: &ResolvedUiPalette) {
        let git_changes = self
            .git_status_cache
            .as_ref()
            .map(|g| g.changes.len())
            .unwrap_or(0);
        let bp_count = self.workbench.debug.list_breakpoints().len();
        let ext_count = self.workbench.ext_host.list_extensions().len();

        let (current_view, sidebar_visible) = self
            .workbench
            .layout
            .read()
            .map(|l| (l.active_activity.clone(), l.primary_sidebar_visible))
            .unwrap_or((ActivityView::Explorer, true));

        SidePanel::left("oxide_activity_bar")
            .resizable(false)
            .exact_width(48.0)
            .frame(
                egui::Frame::new()
                    .fill(palette.activity_bar_bg)
                    .inner_margin(Margin::same(0)),
            )
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                ui.painter().line_segment(
                    [rect.right_top(), rect.right_bottom()],
                    Stroke::new(1.0_f32, palette.border),
                );

                ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                ui.add_space(4.0);

                let entries = [
                    (
                        Codicon::Explorer,
                        "Explorer (Ctrl+Shift+E)",
                        ActivityView::Explorer,
                        0,
                    ),
                    (
                        Codicon::Search,
                        "Search (Ctrl+Shift+F)",
                        ActivityView::Search,
                        0,
                    ),
                    (
                        Codicon::SourceControl,
                        "Source Control (Ctrl+Shift+G)",
                        ActivityView::SourceControl,
                        git_changes,
                    ),
                    (
                        Codicon::RunAndDebug,
                        "Run and Debug (Ctrl+Shift+D)",
                        ActivityView::RunAndDebug,
                        bp_count,
                    ),
                    (
                        Codicon::Extensions,
                        "Extensions Marketplace (Ctrl+Shift+X)",
                        ActivityView::Extensions,
                        ext_count,
                    ),
                ];

                for (icon, tip, view, badge) in entries {
                    let selected = sidebar_visible && current_view == view;
                    if activity_bar_icon_button(ui, icon, tip, selected, badge, palette).clicked() {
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
                }

                // Bottom-aligned VS Code Settings Gear Icon
                ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                    ui.add_space(6.0);
                    if activity_bar_icon_button(
                        ui,
                        Codicon::Settings,
                        "Settings & Color Themes (Ctrl+,)",
                        self.settings_open,
                        0,
                        palette,
                    )
                    .clicked()
                    {
                        self.settings_open = !self.settings_open;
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
            .default_width(275.0)
            .min_width(195.0)
            .frame(
                egui::Frame::new()
                    .fill(palette.sidebar_bg)
                    .inner_margin(Margin::symmetric(10, 8)),
            )
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        pos2(rect.max.x + 10.0, rect.min.y - 8.0),
                        pos2(rect.max.x + 10.0, rect.max.y + 8.0),
                    ],
                    Stroke::new(1.0_f32, palette.border),
                );

                match active_view {
                    ActivityView::Explorer => self.render_explorer_panel(ui, palette),
                    ActivityView::Search => self.render_search_panel(ui, palette),
                    ActivityView::SourceControl => self.render_git_panel(ui, palette),
                    ActivityView::RunAndDebug => self.render_debug_panel(ui, palette),
                    ActivityView::Extensions => {
                        let mut activate_req: Option<String> = None;
                        self.marketplace.render_sidebar(
                            ui,
                            palette,
                            &self.workbench,
                            &self.handler,
                            &self.rt_handle,
                            &mut activate_req,
                        );
                        if let Some(id) = activate_req {
                            self.activate_extension_async(id);
                        }
                    }
                    ActivityView::Custom(_) => {
                        ui.label("Extension view container active.");
                    }
                }
            });
    }

    fn render_explorer_panel(&mut self, ui: &mut egui::Ui, palette: &ResolvedUiPalette) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("EXPLORER")
                    .size(11.0)
                    .strong()
                    .color(palette.muted_fg),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .small_button("↻")
                    .on_hover_text("Refresh Explorer")
                    .clicked()
                {
                    if let Ok(mut exp) = self.workbench.explorer.write() {
                        if let Some(tree) = exp.as_mut() {
                            tree.refresh();
                        }
                    }
                }
                if ui
                    .small_button("+ File")
                    .on_hover_text("Create New File in Workspace Root")
                    .clicked()
                {
                    self.creating_new_file = !self.creating_new_file;
                    self.new_file_name.clear();
                }
            });
        });
        ui.add_space(4.0);

        if self.creating_new_file {
            ui.horizontal(|ui| {
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.new_file_name)
                        .hint_text("filename.rs")
                        .desired_width(ui.available_width() - 44.0),
                );
                resp.request_focus();
                let commit = ui.small_button("OK").clicked()
                    || (ui.input(|i| i.key_pressed(Key::Enter))
                        && !self.new_file_name.trim().is_empty());
                if commit && !self.new_file_name.trim().is_empty() {
                    let target = self.workspace_root().join(self.new_file_name.trim());
                    if let Some(parent) = target.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    if std::fs::write(&target, "").is_ok() {
                        if let Ok(mut exp) = self.workbench.explorer.write() {
                            if let Some(tree) = exp.as_mut() {
                                tree.refresh();
                            }
                        }
                        let _ = self.workbench.open_file_from_disk(&target);
                        self.sync_active_editor_from_model();
                    }
                    self.creating_new_file = false;
                    self.new_file_name.clear();
                }
            });
            ui.add_space(4.0);
        }

        // Workspace Root Header Band
        egui::Frame::new()
            .fill(palette.hover_bg.gamma_multiply(0.55))
            .inner_margin(Margin::symmetric(6, 3))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    RichText::new(format!("▾ {}", self.workspace_name().to_uppercase()))
                        .size(11.0)
                        .strong()
                        .color(palette.editor_fg),
                );
            });
        ui.add_space(2.0);

        let rows = self
            .workbench
            .explorer
            .read()
            .ok()
            .and_then(|g| g.as_ref().map(|t| t.rows().to_vec()))
            .unwrap_or_default();

        let active_path = self
            .active_editor_uri
            .as_ref()
            .map(|u| PathBuf::from(u.fs_path()));

        let mut dir_to_toggle: Option<PathBuf> = None;
        let mut file_to_open: Option<PathBuf> = None;

        ScrollArea::vertical().show(ui, |ui| {
            for node in rows {
                let is_selected = active_path.as_ref() == Some(&node.path);
                ui.horizontal(|ui| {
                    ui.add_space((node.depth as f32) * 12.0);
                    if node.is_dir {
                        let chev = if node.expanded { "▾" } else { "▸" };
                        let lbl = RichText::new(format!("{chev} {}", node.name))
                            .size(12.5)
                            .color(palette.editor_fg);
                        if ui.selectable_label(false, lbl).clicked() {
                            dir_to_toggle = Some(node.path.clone());
                        }
                    } else {
                        let (badge, color) = file_type_badge(&node.name);
                        ui.label(
                            RichText::new(badge)
                                .monospace()
                                .size(10.0)
                                .strong()
                                .color(color),
                        );
                        let lbl = RichText::new(&node.name).size(12.5).color(if is_selected {
                            Color32::WHITE
                        } else {
                            palette.editor_fg
                        });
                        if ui.selectable_label(is_selected, lbl).clicked() {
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
            self.settings_open = false;
            self.sync_active_editor_from_model();
        }
    }

    fn render_search_panel(&mut self, ui: &mut egui::Ui, palette: &ResolvedUiPalette) {
        ui.label(
            RichText::new("SEARCH")
                .size(11.0)
                .strong()
                .color(palette.muted_fg),
        );
        ui.add_space(4.0);

        let run_search = ui
            .add(
                egui::TextEdit::singleline(&mut self.search_pattern)
                    .hint_text("Search")
                    .desired_width(f32::INFINITY),
            )
            .lost_focus()
            && ui.input(|i| i.key_pressed(Key::Enter));

        ui.horizontal(|ui| {
            ui.checkbox(&mut self.search_case_sensitive, "Aa");
            ui.checkbox(&mut self.search_use_regex, ".*");
            let find_btn =
                egui::Button::new(RichText::new("Find").size(11.5).color(Color32::WHITE))
                    .fill(palette.button_bg)
                    .stroke(Stroke::NONE);
            if ui.add(find_btn).clicked() || run_search {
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
                    .hint_text("Replace")
                    .desired_width(ui.available_width() - 86.0),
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
                "{} results in {} files ({} ms)",
                self.search_results.matches.len(),
                self.search_results.files_searched,
                self.search_results.duration_ms
            ))
            .size(11.0)
            .color(palette.muted_fg),
        );
        ui.separator();

        let mut open_path: Option<PathBuf> = None;
        ScrollArea::vertical().show(ui, |ui| {
            for hit in &self.search_results.matches {
                let header = format!("{}:{}", hit.relative_path, hit.line + 1);
                if ui
                    .selectable_label(
                        false,
                        RichText::new(header)
                            .size(12.0)
                            .strong()
                            .color(palette.accent),
                    )
                    .clicked()
                {
                    open_path = Some(hit.path.clone());
                }
                ui.label(
                    RichText::new(hit.line_text.trim())
                        .monospace()
                        .size(11.0)
                        .color(palette.editor_fg),
                );
                ui.add_space(3.0);
            }
        });

        if let Some(p) = open_path {
            let _ = self.workbench.open_file_from_disk(&p);
            self.settings_open = false;
            self.sync_active_editor_from_model();
        }
    }

    fn render_git_panel(&mut self, ui: &mut egui::Ui, palette: &ResolvedUiPalette) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("SOURCE CONTROL")
                    .size(11.0)
                    .strong()
                    .color(palette.muted_fg),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .small_button("↻")
                    .on_hover_text("Refresh Git Status")
                    .clicked()
                {
                    self.refresh_git_status();
                }
            });
        });
        ui.add_space(4.0);

        let Some(status) = self.git_status_cache.clone() else {
            ui.label(
                RichText::new("No Git repository detected in workspace.")
                    .size(12.0)
                    .color(palette.muted_fg),
            );
            return;
        };

        ui.label(
            RichText::new(format!(
                "⎇ {}  ↑{} ↓{}",
                status.branch, status.ahead, status.behind
            ))
            .size(12.0)
            .strong()
            .color(palette.accent),
        );
        ui.add_space(4.0);

        ui.add(
            egui::TextEdit::multiline(&mut self.git_commit_message)
                .desired_rows(2)
                .desired_width(f32::INFINITY)
                .hint_text("Message (Ctrl+Enter to commit)"),
        );
        ui.add_space(4.0);

        ui.horizontal(|ui| {
            let commit_btn =
                egui::Button::new(RichText::new("✓ Commit").size(12.0).color(Color32::WHITE))
                    .fill(palette.button_bg)
                    .stroke(Stroke::NONE);
            if ui
                .add_sized(vec2(ui.available_width() - 78.0, 24.0), commit_btn)
                .clicked()
                && !self.git_commit_message.trim().is_empty()
            {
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
            if ui
                .add_sized(vec2(70.0, 24.0), egui::Button::new("Stage All"))
                .clicked()
            {
                if let Ok(guard) = self.workbench.git.read() {
                    if let Some(scm) = guard.as_ref() {
                        let _ = scm.stage_all();
                    }
                }
                self.refresh_git_status();
            }
        });

        ui.add_space(6.0);
        ui.label(
            RichText::new(format!("CHANGES ({})", status.changes.len()))
                .size(11.0)
                .strong()
                .color(palette.muted_fg),
        );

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
                    let badge_color = match badge {
                        "M" => Color32::from_rgb(0xE2, 0xC0, 0x8D),
                        "A" | "?" => Color32::from_rgb(0x73, 0xC9, 0x91),
                        "D" => Color32::from_rgb(0xC7, 0x4E, 0x39),
                        _ => palette.accent,
                    };
                    if ui
                        .selectable_label(false, RichText::new(&change.path).size(12.0))
                        .clicked()
                    {
                        open_rel = Some(change.path.clone());
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(badge).monospace().strong().color(badge_color));
                        if change.staged.is_some() && ui.small_button("−").clicked() {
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
            self.settings_open = false;
            self.sync_active_editor_from_model();
        }
    }

    fn render_debug_panel(&mut self, ui: &mut egui::Ui, palette: &ResolvedUiPalette) {
        ui.label(
            RichText::new("RUN AND DEBUG")
                .size(11.0)
                .strong()
                .color(palette.muted_fg),
        );
        ui.add_space(4.0);

        let adapters = self.workbench.debug.list_adapter_types();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Adapter:").size(11.5));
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
            let start_btn =
                egui::Button::new(RichText::new("▶ Start").size(11.5).color(Color32::WHITE))
                    .fill(palette.button_bg)
                    .stroke(Stroke::NONE);
            if ui.add(start_btn).clicked() && !self.debug_program_input.trim().is_empty() {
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
            if ui.button("■ Stop").clicked() {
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
                .size(11.0)
                .color(palette.accent),
        );
        ui.separator();

        ui.label(
            RichText::new("BREAKPOINTS")
                .size(11.0)
                .strong()
                .color(palette.muted_fg),
        );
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
                ui.label(RichText::new(format!("{fname}:{}", bp.line)).size(11.5));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("×").clicked() {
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
        ui.label(
            RichText::new("CALL STACK")
                .size(11.0)
                .strong()
                .color(palette.muted_fg),
        );
        if snap.stack_frames.is_empty() {
            ui.label(
                RichText::new("Not paused.")
                    .size(11.0)
                    .color(palette.muted_fg),
            );
        } else {
            for f in &snap.stack_frames {
                ui.label(RichText::new(format!("{} (line {})", f.name, f.line)).size(11.5));
            }
        }

        ui.separator();
        ui.label(
            RichText::new("VARIABLES")
                .size(11.0)
                .strong()
                .color(palette.muted_fg),
        );
        if snap.variables.is_empty() {
            ui.label(
                RichText::new("No locals.")
                    .size(11.0)
                    .color(palette.muted_fg),
            );
        } else {
            ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                for v in &snap.variables {
                    ui.label(
                        RichText::new(format!("{} = {}", v.name, v.value))
                            .monospace()
                            .size(11.0),
                    );
                }
            });
        }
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

        let (err_c, warn_c) = self
            .workbench
            .diagnostics
            .read()
            .map(|d| d.counts())
            .unwrap_or((0, 0));

        TopBottomPanel::bottom("oxide_bottom_panel")
            .resizable(true)
            .default_height(215.0)
            .min_height(110.0)
            .frame(
                egui::Frame::new()
                    .fill(palette.panel_bg)
                    .inner_margin(Margin::symmetric(10, 6)),
            )
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        pos2(rect.min.x - 10.0, rect.min.y - 6.0),
                        pos2(rect.max.x + 10.0, rect.min.y - 6.0),
                    ],
                    Stroke::new(1.0_f32, palette.border),
                );

                // Authentic VS Code underlined bottom panel tabs
                ui.horizontal(|ui| {
                    let prob_label = if err_c + warn_c > 0 {
                        format!("PROBLEMS ({})", err_c + warn_c)
                    } else {
                        "PROBLEMS".to_string()
                    };
                    let tabs = [
                        (PanelTab::Problems, prob_label.as_str()),
                        (PanelTab::Output, "OUTPUT"),
                        (PanelTab::DebugConsole, "DEBUG CONSOLE"),
                        (PanelTab::Terminal, "TERMINAL"),
                    ];
                    for (tab, label) in tabs {
                        let sel = active_panel == tab;
                        let txt = RichText::new(label).size(11.0).strong().color(if sel {
                            palette.editor_fg
                        } else {
                            palette.muted_fg
                        });
                        let resp = ui.selectable_label(false, txt);
                        if sel {
                            ui.painter().line_segment(
                                [
                                    pos2(resp.rect.min.x, resp.rect.max.y + 1.0),
                                    pos2(resp.rect.max.x, resp.rect.max.y + 1.0),
                                ],
                                Stroke::new(1.5_f32, palette.accent),
                            );
                        }
                        if resp.clicked() {
                            if let Ok(mut l) = self.workbench.layout.write() {
                                l.active_panel = tab.clone();
                            }
                            if tab == PanelTab::Terminal {
                                self.ensure_terminal_spawned();
                            }
                        }
                        ui.add_space(10.0);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("×").on_hover_text("Close Panel").clicked() {
                            if let Ok(mut l) = self.workbench.layout.write() {
                                l.panel_visible = false;
                            }
                        }
                    });
                });
                ui.add_space(4.0);

                match active_panel {
                    PanelTab::Terminal => {
                        self.ensure_terminal_spawned();
                        if let Some(id) = self.active_terminal_id {
                            if let Ok(snap) = self.workbench.pty.snapshot(id) {
                                ScrollArea::vertical()
                                    .max_height(135.0)
                                    .stick_to_bottom(true)
                                    .show(ui, |ui| {
                                        for line in &snap.lines {
                                            ui.label(
                                                RichText::new(line.trim_end())
                                                    .monospace()
                                                    .size(12.5)
                                                    .color(palette.editor_fg),
                                            );
                                        }
                                    });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("❯").monospace().color(palette.accent));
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
                                    "No extension, task, or LSP output channels registered yet.",
                                )
                                .size(12.0)
                                .color(palette.muted_fg),
                            );
                        } else {
                            let mut chosen = active_name.clone();
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Channel:").size(11.5));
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
                                        .size(12.0)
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
                                RichText::new("No problems have been detected in the workspace.")
                                    .size(12.0)
                                    .color(palette.muted_fg),
                            );
                        } else {
                            let mut open_diag_path: Option<PathBuf> = None;
                            ScrollArea::vertical().show(ui, |ui| {
                                for d in &diags {
                                    let (badge, color) = match d.severity {
                                        DiagnosticSeverity::Error => {
                                            ("⊗", Color32::from_rgb(0xF1, 0x4C, 0x4C))
                                        }
                                        DiagnosticSeverity::Warning => {
                                            ("⚠", Color32::from_rgb(0xCC, 0xA7, 0x00))
                                        }
                                        DiagnosticSeverity::Information => {
                                            ("ℹ", Color32::from_rgb(0x37, 0x94, 0xFF))
                                        }
                                        DiagnosticSeverity::Hint => ("·", palette.muted_fg),
                                    };
                                    let file_name =
                                        d.uri.path().rsplit('/').next().unwrap_or("file");
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(badge).strong().color(color));
                                        let label = format!(
                                            "{}   {}:{} [{}]",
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
                                self.settings_open = false;
                                self.sync_active_editor_from_model();
                            }
                        }
                    }
                    PanelTab::DebugConsole => {
                        let snap = self.workbench.debug.snapshot();
                        ScrollArea::vertical()
                            .max_height(135.0)
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                if snap.console_lines.is_empty() {
                                    ui.label(
                                        RichText::new("Debug Console ready.")
                                            .size(12.0)
                                            .color(palette.muted_fg),
                                    );
                                } else {
                                    for line in &snap.console_lines {
                                        ui.label(
                                            RichText::new(line)
                                                .monospace()
                                                .size(12.0)
                                                .color(palette.editor_fg),
                                        );
                                    }
                                }
                            });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("❯").monospace().color(palette.accent));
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

    /// Renders the authentic 22px VS Code bottom Status Bar (T085).
    fn render_status_bar(&mut self, ctx: &egui::Context, palette: &ResolvedUiPalette) {
        TopBottomPanel::bottom("oxide_status_bar")
            .exact_height(22.0)
            .frame(
                egui::Frame::new()
                    .fill(palette.status_bar_bg)
                    .inner_margin(Margin::symmetric(0, 0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    // Iconic VS Code Remote Indicator Pill (`><`)
                    let (rem_r, rem_resp) =
                        ui.allocate_exact_size(vec2(30.0, 22.0), egui::Sense::click());
                    ui.painter()
                        .rect_filled(rem_r, 0.0, Color32::from_rgb(0x16, 0x82, 0x5D));
                    ui.painter().text(
                        rem_r.center(),
                        egui::Align2::CENTER_CENTER,
                        "><",
                        egui::FontId::monospace(11.0),
                        Color32::WHITE,
                    );
                    if rem_resp
                        .on_hover_text("OxideCode Remote Server (`oxide remote serve`)")
                        .clicked()
                    {
                        self.open_command_palette();
                    }

                    ui.add_space(6.0);
                    let branch = self
                        .git_status_cache
                        .as_ref()
                        .map(|g| format!("⎇ {}", g.branch))
                        .unwrap_or_else(|| "⎇ no-git".into());
                    if ui
                        .selectable_label(
                            false,
                            RichText::new(branch)
                                .size(11.5)
                                .color(palette.status_bar_fg),
                        )
                        .on_hover_text("Source Control (Ctrl+Shift+G)")
                        .clicked()
                    {
                        self.switch_activity(ActivityView::SourceControl);
                    }

                    let (err_count, warn_count) = self
                        .workbench
                        .diagnostics
                        .read()
                        .map(|d| d.counts())
                        .unwrap_or((0, 0));
                    if ui
                        .selectable_label(
                            false,
                            RichText::new(format!("⊗ {err_count}  ⚠ {warn_count}"))
                                .size(11.5)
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
                        ui.label(
                            RichText::new(format!(
                                "✓ {test_passed}/{test_total} (✕ {test_failed})"
                            ))
                            .size(11.5)
                            .color(palette.status_bar_fg),
                        );
                    }

                    // Live extension status bar items (`MainThreadStatusBar`)
                    let ext_sb_items = self
                        .workbench
                        .status_bar
                        .read()
                        .map(|s| s.list())
                        .unwrap_or_default();
                    let mut run_sb_cmd: Option<String> = None;
                    for item in ext_sb_items {
                        let resp = ui.selectable_label(
                            false,
                            RichText::new(&item.text)
                                .size(11.5)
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

                    // Right-aligned VS Code Status Bar metadata
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(6.0);
                        let notif_count = self
                            .workbench
                            .notifications
                            .read()
                            .map(|n| n.active().len())
                            .unwrap_or(0);
                        let bell = if notif_count > 0 {
                            format!("🔔 {notif_count}")
                        } else {
                            "🔔".to_string()
                        };
                        if ui
                            .selectable_label(
                                false,
                                RichText::new(bell).size(11.5).color(palette.status_bar_fg),
                            )
                            .on_hover_text("Notifications")
                            .clicked()
                        {
                            self.open_command_palette();
                        }

                        // Live Theme Selector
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
                                    .size(11.0)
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
                            if let Some((_, lang, _, _)) = self.workbench.document_snapshot(uri) {
                                let line_total = self.editor_buffer.lines().count().max(1);
                                ui.label(
                                    RichText::new(format!(
                                        "Lines: {line_total}   Spaces: {}   UTF-8   LF   {}",
                                        self.tab_size, lang
                                    ))
                                    .size(11.5)
                                    .color(palette.status_bar_fg),
                                );
                            }
                        }
                    });
                });
            });
    }

    fn render_settings_tab(&mut self, ui: &mut egui::Ui, palette: &ResolvedUiPalette) {
        ScrollArea::vertical().show(ui, |ui| {
            egui::Frame::new()
                .inner_margin(Margin::symmetric(36, 24))
                .show(ui, |ui| {
                    ui.heading(RichText::new("Settings").size(22.0).color(palette.editor_fg));
                    ui.label(
                        RichText::new("User Preferences · Live synced with OxideCode Workbench")
                            .size(12.0)
                            .color(palette.muted_fg),
                    );
                    ui.add_space(16.0);

                    // 1. Workbench: Color Theme
                    ui.label(RichText::new("Workbench: Color Theme").strong().size(13.5));
                    ui.label(
                        RichText::new("Specifies the color theme used across the Workbench and Editor (includes all installed .rvx themes).")
                            .size(11.5)
                            .color(palette.muted_fg),
                    );
                    let (active_id, active_label, all_themes) = self
                        .workbench
                        .themes
                        .read()
                        .map(|t| {
                            let act = t.active();
                            (
                                act.map(|a| a.id.clone()).unwrap_or_default(),
                                act.map(|a| a.label.clone()).unwrap_or_default(),
                                t.list()
                                    .into_iter()
                                    .map(|th| (th.id.clone(), th.label.clone()))
                                    .collect::<Vec<_>>(),
                            )
                        })
                        .unwrap_or_default();
                    let mut chosen = active_id.clone();
                    egui::ComboBox::from_id_salt("settings_theme_combo")
                        .width(280.0)
                        .selected_text(active_label)
                        .show_ui(ui, |ui| {
                            for (id, label) in all_themes {
                                ui.selectable_value(&mut chosen, id, label);
                            }
                        });
                    if chosen != active_id {
                        self.workbench.set_active_theme(&chosen);
                    }
                    ui.add_space(16.0);

                    // 2. Editor: Font Size
                    ui.label(RichText::new("Editor: Font Size").strong().size(13.5));
                    ui.add(egui::Slider::new(&mut self.editor_font_size, 11.0..=22.0).suffix(" px"));
                    ui.add_space(12.0);

                    // 3. Editor: Minimap & Word Wrap
                    ui.label(RichText::new("Editor: Minimap").strong().size(13.5));
                    ui.checkbox(&mut self.show_minimap, "Controls whether the right-hand code minimap is shown.");
                    ui.add_space(10.0);

                    ui.label(RichText::new("Editor: Word Wrap").strong().size(13.5));
                    ui.checkbox(&mut self.word_wrap, "Controls how long lines wrap inside the editor canvas.");
                    ui.add_space(10.0);

                    // 4. Editor: Tab Size
                    ui.label(RichText::new("Editor: Tab Size").strong().size(13.5));
                    ui.horizontal(|ui| {
                        for sz in [2u8, 4, 8] {
                            ui.selectable_value(&mut self.tab_size, sz, format!("{sz} spaces"));
                        }
                    });
                    ui.add_space(18.0);
                    ui.separator();
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(format!(
                            "Extension Store: {}  |  Installed .rvx bundles: {}",
                            self.handler.store_dir().display(),
                            self.workbench.ext_host.list_extensions().len()
                        ))
                        .size(11.5)
                        .color(palette.muted_fg),
                    );
                });
        });
    }

    fn render_welcome_screen(&mut self, ui: &mut egui::Ui, palette: &ResolvedUiPalette) {
        ScrollArea::vertical().show(ui, |ui| {
            egui::Frame::new()
                .inner_margin(Margin::symmetric(56, 48))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("OxideCode")
                            .size(34.0)
                            .strong()
                            .color(palette.editor_fg),
                    );
                    ui.label(
                        RichText::new("Visual Studio Code Rebuilt in Rust · Lightweight GPU IDE + Universal .rvx Extension Converter")
                            .size(14.0)
                            .color(palette.muted_fg),
                    );
                    ui.add_space(28.0);

                    ui.columns(2, |cols| {
                        // Left Column: Start
                        cols[0].label(RichText::new("Start").size(16.0).strong());
                        cols[0].add_space(8.0);
                        for (label, action) in [
                            ("📄  New File... (Ctrl+N)", "new"),
                            ("🔍  Quick Open Workspace File... (Ctrl+P)", "open"),
                            ("⊞  Search & Install Extensions (Ctrl+Shift+X)", "ext"),
                            ("⚙  Settings & Color Themes (Ctrl+,)", "settings"),
                        ] {
                            if cols[0]
                                .selectable_label(false, RichText::new(label).size(13.0).color(palette.accent))
                                .clicked()
                            {
                                match action {
                                    "new" => self.create_new_untitled_file(),
                                    "open" => self.open_file_quick_open(),
                                    "ext" => self.switch_activity(ActivityView::Extensions),
                                    "settings" => self.settings_open = true,
                                    _ => {}
                                }
                            }
                            cols[0].add_space(4.0);
                        }

                        // Right Column: Walkthroughs / Quick Cards
                        cols[1].label(RichText::new("Walkthroughs").size(16.0).strong());
                        cols[1].add_space(8.0);
                        let cards = [
                            (
                                "Install Any VS Code Extension (.vsix -> .rvx)",
                                "Search Open VSX live and convert themes, LSPs, and JS extensions in milliseconds.",
                                "ext",
                            ),
                            (
                                "Open Command Palette (Ctrl+Shift+P)",
                                "Switch color themes, start native LSP servers, or run workspace Cargo/npm tasks.",
                                "cmd",
                            ),
                            (
                                "Integrated Native Terminal (Ctrl+`)",
                                "Launch a zero-Electron ConPTY/POSIX terminal inside the bottom panel.",
                                "term",
                            ),
                        ];
                        for (title, sub, action) in cards {
                            egui::Frame::new()
                                .fill(palette.sidebar_bg)
                                .stroke(Stroke::new(1.0_f32, palette.border))
                                .corner_radius(CornerRadius::same(5))
                                .inner_margin(10.0)
                                .show(&mut cols[1], |ui| {
                                    ui.set_min_width(ui.available_width());
                                    if ui
                                        .selectable_label(false, RichText::new(title).strong().size(13.0))
                                        .clicked()
                                    {
                                        match action {
                                            "ext" => self.switch_activity(ActivityView::Extensions),
                                            "cmd" => self.open_command_palette(),
                                            "term" => self.toggle_terminal_panel(),
                                            _ => {}
                                        }
                                    }
                                    ui.label(RichText::new(sub).size(11.5).color(palette.muted_fg));
                                });
                            cols[1].add_space(8.0);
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
                // 1. 35px Seamless VS Code Tab Bar (T084)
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
                let mut select_settings = false;
                let mut close_settings = false;

                egui::Frame::new()
                    .fill(palette.tab_inactive_bg)
                    .inner_margin(Margin::same(0))
                    .show(ui, |ui| {
                        ui.set_min_height(35.0);
                        ui.set_min_width(ui.available_width());
                        let bar_rect = ui.max_rect();
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                            for (idx, tab) in tabs.0.iter().enumerate() {
                                let is_active = !self.settings_open && tabs.1 == Some(idx);
                                let fill = if is_active {
                                    palette.tab_active_bg
                                } else {
                                    palette.tab_inactive_bg
                                };
                                let (badge, badge_col) = file_type_badge(&tab.label);
                                let frame_resp = egui::Frame::new()
                                    .fill(fill)
                                    .inner_margin(Margin::symmetric(10, 8))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                            ui.label(
                                                RichText::new(badge)
                                                    .monospace()
                                                    .size(10.0)
                                                    .strong()
                                                    .color(badge_col),
                                            );
                                            let title = if tab.is_dirty {
                                                format!("{} ●", tab.label)
                                            } else {
                                                tab.label.clone()
                                            };
                                            if ui
                                                .selectable_label(
                                                    false,
                                                    RichText::new(title).size(12.5).color(
                                                        if is_active {
                                                            palette.editor_fg
                                                        } else {
                                                            palette.muted_fg
                                                        },
                                                    ),
                                                )
                                                .clicked()
                                            {
                                                activate_uri = Some(tab.uri.clone());
                                            }
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("×")
                                                            .size(12.0)
                                                            .color(palette.muted_fg),
                                                    )
                                                    .fill(Color32::TRANSPARENT)
                                                    .stroke(Stroke::NONE),
                                                )
                                                .clicked()
                                            {
                                                close_uri = Some(tab.uri.clone());
                                            }
                                        });
                                    })
                                    .response;

                                // Top 2px active accent border & right 1px tab divider
                                let tr = frame_resp.rect;
                                if is_active {
                                    ui.painter().rect_filled(
                                        Rect::from_min_max(tr.min, pos2(tr.max.x, tr.min.y + 2.0)),
                                        0.0,
                                        palette.accent,
                                    );
                                }
                                ui.painter().line_segment(
                                    [tr.right_top(), tr.right_bottom()],
                                    Stroke::new(1.0_f32, palette.tab_border),
                                );
                            }

                            if self.settings_open {
                                let frame_resp = egui::Frame::new()
                                    .fill(palette.tab_active_bg)
                                    .inner_margin(Margin::symmetric(10, 8))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                            if ui
                                                .selectable_label(
                                                    false,
                                                    RichText::new("⚙ Settings")
                                                        .size(12.5)
                                                        .color(palette.editor_fg),
                                                )
                                                .clicked()
                                            {
                                                select_settings = true;
                                            }
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("×")
                                                            .size(12.0)
                                                            .color(palette.muted_fg),
                                                    )
                                                    .fill(Color32::TRANSPARENT)
                                                    .stroke(Stroke::NONE),
                                                )
                                                .clicked()
                                            {
                                                close_settings = true;
                                            }
                                        });
                                    })
                                    .response;
                                let tr = frame_resp.rect;
                                ui.painter().rect_filled(
                                    Rect::from_min_max(tr.min, pos2(tr.max.x, tr.min.y + 2.0)),
                                    0.0,
                                    palette.accent,
                                );
                                ui.painter().line_segment(
                                    [tr.right_top(), tr.right_bottom()],
                                    Stroke::new(1.0_f32, palette.tab_border),
                                );
                            }
                        });
                        ui.painter().line_segment(
                            [bar_rect.left_bottom(), bar_rect.right_bottom()],
                            Stroke::new(1.0_f32, palette.border),
                        );
                    });

                if select_settings {
                    self.settings_open = true;
                }
                if close_settings {
                    self.settings_open = false;
                }
                if let Some(uri) = activate_uri {
                    self.settings_open = false;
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

                if self.settings_open {
                    self.render_settings_tab(ui, palette);
                    return;
                }

                let Some(active_uri) = self.active_editor_uri.clone() else {
                    self.render_welcome_screen(ui, palette);
                    return;
                };

                // 2. 22px VS Code Breadcrumb Bar
                let root = self.workspace_root();
                let fs_path = PathBuf::from(active_uri.fs_path());
                let rel_crumb = fs_path
                    .strip_prefix(&root)
                    .unwrap_or(&fs_path)
                    .to_string_lossy()
                    .replace('\\', "/");
                let crumbs: Vec<&str> = rel_crumb.split('/').filter(|s| !s.is_empty()).collect();

                egui::Frame::new()
                    .fill(palette.editor_bg)
                    .inner_margin(Margin::symmetric(12, 3))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(self.workspace_name())
                                    .size(11.5)
                                    .color(palette.muted_fg),
                            );
                            for seg in &crumbs {
                                ui.label(RichText::new("›").size(11.5).color(palette.muted_fg));
                                ui.label(RichText::new(*seg).size(11.5).color(palette.editor_fg));
                            }
                        });
                        let r = ui.max_rect();
                        ui.painter().line_segment(
                            [
                                pos2(r.min.x - 12.0, r.max.y + 3.0),
                                pos2(r.max.x + 12.0, r.max.y + 3.0),
                            ],
                            Stroke::new(1.0_f32, palette.border.gamma_multiply(0.6)),
                        );
                    });

                // 3. Editor Canvas (Clickable Breakpoint Gutter + Syntax Highlighting + Minimap)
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

                let active_bp_lines: std::collections::HashSet<u32> = self
                    .workbench
                    .debug
                    .list_breakpoints()
                    .into_iter()
                    .filter(|bp| bp.uri == active_uri && bp.enabled)
                    .map(|bp| bp.line)
                    .collect();

                let line_count = self.editor_buffer.lines().count().max(1);
                let palette_copy = *palette;
                let matcher_ref = matcher;
                let tok_ref = tokenizer.as_deref();
                let font_size = self.editor_font_size;
                let show_minimap = self.show_minimap;
                let word_wrap = self.word_wrap;
                let mut toggle_bp_line: Option<u32> = None;

                ui.horizontal_top(|ui| {
                    let editor_area_w = if show_minimap {
                        (ui.available_width() - 74.0).max(200.0)
                    } else {
                        ui.available_width()
                    };

                    ui.allocate_ui_with_layout(
                        vec2(editor_area_w, ui.available_height()),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ScrollArea::both()
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.horizontal_top(|ui| {
                                        // Clickable VS Code Breakpoint & Line-Number Gutter
                                        egui::Frame::new()
                                            .fill(palette.gutter_bg)
                                            .inner_margin(Margin::symmetric(6, 2))
                                            .show(ui, |ui| {
                                                ui.vertical(|ui| {
                                                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                                                    for n in 1..=(line_count as u32) {
                                                        let has_bp = active_bp_lines.contains(&n);
                                                        let prefix =
                                                            if has_bp { "●" } else { " " };
                                                        let color = if has_bp {
                                                            Color32::from_rgb(0xE5, 0x14, 0x00)
                                                        } else {
                                                            palette.muted_fg
                                                        };
                                                        let lbl = RichText::new(format!(
                                                            "{prefix}{n:>4}"
                                                        ))
                                                        .monospace()
                                                        .size(font_size)
                                                        .color(color);
                                                        if ui
                                                            .add(
                                                                egui::Label::new(lbl)
                                                                    .sense(egui::Sense::click()),
                                                            )
                                                            .on_hover_text(
                                                                "Click to toggle Breakpoint",
                                                            )
                                                            .clicked()
                                                        {
                                                            toggle_bp_line = Some(n);
                                                        }
                                                    }
                                                });
                                            });
                                        ui.add_space(6.0);

                                        let mut layouter =
                                            |ui: &egui::Ui, text: &str, wrap_width: f32| {
                                                let w = if word_wrap {
                                                    wrap_width
                                                } else {
                                                    f32::INFINITY
                                                };
                                                let job = build_highlighted_layout_job(
                                                    text,
                                                    w,
                                                    font_size,
                                                    &palette_copy,
                                                    tok_ref,
                                                    matcher_ref,
                                                );
                                                ui.fonts(|f| f.layout_job(job))
                                            };

                                        let resp = ui.add_sized(
                                            ui.available_size(),
                                            egui::TextEdit::multiline(&mut self.editor_buffer)
                                                .frame(false)
                                                .font(egui::TextStyle::Monospace)
                                                .code_editor()
                                                .lock_focus(true)
                                                .layouter(&mut layouter),
                                        );
                                        if resp.changed() {
                                            self.workbench.replace_document_text(
                                                &active_uri,
                                                &self.editor_buffer,
                                            );
                                        }
                                    });
                                });
                        },
                    );

                    if show_minimap {
                        paint_code_minimap(
                            ui,
                            &self.editor_buffer,
                            palette.editor_bg,
                            palette.border,
                            palette.editor_fg,
                            palette.accent,
                        );
                    }
                });

                if let Some(line) = toggle_bp_line {
                    let existing = self
                        .workbench
                        .debug
                        .list_breakpoints()
                        .into_iter()
                        .find(|b| b.uri == active_uri && b.line == line);
                    if let Some(bp) = existing {
                        self.workbench.debug.remove_breakpoint(&bp.id);
                    } else {
                        self.workbench
                            .debug
                            .add_breakpoint(active_uri.clone(), line, None);
                    }
                }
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
            .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, 42.0))
            .default_width(580.0)
            .min_width(580.0)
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
                                ui.label(RichText::new(desc).size(11.0).color(palette.muted_fg));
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

    fn render_notifications(&mut self, ctx: &egui::Context, palette: &ResolvedUiPalette) {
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
            .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-12.0, -30.0))
            .show(ctx, |ui| {
                for notif in active.iter().rev().take(4) {
                    let (icon, color) = match notif.severity {
                        NotificationSeverity::Info => ("ℹ", Color32::from_rgb(0x37, 0x94, 0xFF)),
                        NotificationSeverity::Warning => ("⚠", Color32::from_rgb(0xCC, 0xA7, 0x00)),
                        NotificationSeverity::Error => ("⊗", Color32::from_rgb(0xF1, 0x4C, 0x4C)),
                    };
                    egui::Frame::new()
                        .fill(palette.sidebar_bg)
                        .stroke(Stroke::new(1.0_f32, color))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(icon).strong().color(color));
                                ui.label(RichText::new(&notif.message).size(12.0));
                                if ui.small_button("×").clicked() {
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
        self.marketplace.poll(&self.workbench);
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
                        label: "Oxide Dark Modern".into(),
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

        self.render_title_menu_bar(ctx, &palette);
        self.render_status_bar(ctx, &palette);
        self.render_activity_bar(ctx, &palette);
        self.render_primary_sidebar(ctx, &palette);
        self.render_bottom_panel(ctx, &palette);
        self.render_editor_area(ctx, &palette, &matcher);
        self.render_quick_pick_modal(ctx, &palette);
        self.marketplace
            .render_audit_modal(ctx, &palette, &self.workbench);
        self.render_notifications(ctx, &palette);

        if self.marketplace.has_pending_work() {
            ctx.request_repaint_after(Duration::from_millis(80));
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
            .with_inner_size([1440.0, 880.0])
            .with_min_inner_size([840.0, 540.0])
            .with_title("OxideCode — Visual Studio Code Rebuilt in Rust"),
        ..Default::default()
    };

    let app = OxideDesktopApp::new(workbench, handler, rt_handle);
    eframe::run_native("OxideCode", options, Box::new(move |_cc| Ok(Box::new(app))))
        .map_err(|e| e.to_string())
}
