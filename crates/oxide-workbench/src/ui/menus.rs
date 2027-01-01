//! Authentic VS Code 8-Menu Title Bar Menubar & Text Editor Right-Click Context Menu (`T133`).
//!
//! Modeled directly on:
//! - `microsoft/vscode/src/vs/workbench/browser/parts/titlebar/menubar.contribution.ts`
//! - `microsoft/vscode/src/vs/workbench/contrib/files/browser/fileActions.contribution.ts`
//! - `microsoft/vscode/src/vs/workbench/browser/actions/layoutActions.ts`
//! - `microsoft/vscode/src/vs/editor/contrib/contextmenu/browser/contextmenu.ts`

use crate::ui::extension_sidebar::{
    discover_extension_editor_context_menus, ActivityBarPosition, ExtensionEditorContextEntry,
};
use crate::ui::theme_bridge::ResolvedUiPalette;
use crate::OxideWorkbench;
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Margin, Order, Pos2, Rect, Response, Sense,
    Stroke, Ui,
};
use std::path::PathBuf;

/// The 8 canonical top-level VS Code header menus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopMenuKind {
    File,
    Edit,
    Selection,
    View,
    Go,
    Run,
    Terminal,
    Help,
}

impl TopMenuKind {
    pub const ALL: [Self; 8] = [
        Self::File,
        Self::Edit,
        Self::Selection,
        Self::View,
        Self::Go,
        Self::Run,
        Self::Terminal,
        Self::Help,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::File => "File",
            Self::Edit => "Edit",
            Self::Selection => "Selection",
            Self::View => "View",
            Self::Go => "Go",
            Self::Run => "Run",
            Self::Terminal => "Terminal",
            Self::Help => "Help",
        }
    }
}

/// Snapshot of live toggles rendered as checkmarks inside the Header Menu Bar.
#[derive(Debug, Clone)]
pub struct HeaderMenuContext {
    pub auto_save: bool,
    pub word_wrap: bool,
    pub minimap: bool,
    pub breadcrumbs: bool,
    pub status_bar_visible: bool,
    pub primary_sidebar_visible: bool,
    pub secondary_sidebar_visible: bool,
    pub panel_visible: bool,
    pub primary_sidebar_on_right: bool,
    pub activity_bar_position: ActivityBarPosition,
    pub is_fullscreen: bool,
    pub zen_mode: bool,
    pub is_markdown_active: bool,
    pub recent_files: Vec<PathBuf>,
}

/// High-level action emitted by either the Header Menu Bar or Text Editor Context Menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuAction {
    Command(String),
    OpenRecentFile(PathBuf),
    ToggleAutoSave,
    ToggleBreadcrumbs,
    ToggleNotifications,
    SetActivityBarPosition(ActivityBarPosition),
    ToggleSidebarSide,
    EditorCut,
    EditorCopy,
    EditorPaste,
    EditorSelectAll,
    EditorCopyLine,
    EditorCopyAsMarkdown,
    EditorChangeAllOccurrences,
    RunAccessibilityAudit,
    ShowAbout,
    ExitApp,
}

/// Interactive state for the custom VS Code dark Header Menu Bar.
#[derive(Debug, Default)]
pub struct HeaderMenuBarState {
    pub active_menu: Option<TopMenuKind>,
    pub anchor_x: f32,
    pub anchor_y: f32,
    pub opened_frame: u64,
    pub submenu_id: Option<&'static str>,
    pub submenu_y: f32,
}

impl HeaderMenuBarState {
    pub fn close(&mut self) {
        self.active_menu = None;
        self.submenu_id = None;
    }

    pub fn is_open(&self) -> bool {
        self.active_menu.is_some()
    }

    /// Renders the 8 compact top-level menu buttons inside the 35px Title Bar with instant
    /// zero-latency hover switching when any menu dropdown is open (`T144`).
    pub fn render_buttons(&mut self, ui: &mut Ui, palette: &ResolvedUiPalette) {
        ui.spacing_mut().item_spacing = vec2(1.0, 0.0);
        let pointer_pos = ui.ctx().pointer_hover_pos();
        for kind in TopMenuKind::ALL {
            let is_active = self.active_menu == Some(kind);
            let label = kind.label();
            let text_w = label.len() as f32 * 6.4 + 14.0;
            let (rect, resp) = ui.allocate_exact_size(vec2(text_w, 24.0), Sense::click());
            let is_hovered = resp.hovered() || pointer_pos.is_some_and(|p| rect.contains(p));
            if is_active || is_hovered {
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(4),
                    if is_active {
                        palette.selection_bg
                    } else {
                        palette.hover_bg
                    },
                );
            }
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(12.5),
                if is_active || is_hovered {
                    Color32::WHITE
                } else {
                    palette.editor_fg
                },
            );

            if resp.clicked() {
                if is_active {
                    self.close();
                } else {
                    self.active_menu = Some(kind);
                    self.anchor_x = rect.min.x;
                    self.anchor_y = rect.max.y + 4.0;
                    self.opened_frame = u64::MAX;
                    self.submenu_id = None;
                    self.submenu_y = self.anchor_y;
                }
                ui.ctx().request_repaint();
            } else if is_hovered && self.active_menu.is_some() && !is_active {
                // Instant zero-stutter VS Code menubar hover-switching between File..Help
                self.active_menu = Some(kind);
                self.anchor_x = rect.min.x;
                self.anchor_y = rect.max.y + 4.0;
                self.submenu_id = None;
                self.submenu_y = self.anchor_y;
                ui.ctx().request_repaint();
            }
        }
    }

    /// Renders the currently open top-level menu dropdown + nested submenu overlay.
    pub fn render_dropdown(
        &mut self,
        ctx: &egui::Context,
        mctx: &HeaderMenuContext,
        palette: &ResolvedUiPalette,
    ) -> Option<MenuAction> {
        let active = self.active_menu?;
        let frame_nr = ctx.cumulative_pass_nr();
        if self.opened_frame == u64::MAX {
            self.opened_frame = frame_nr;
        }

        let screen = ctx.screen_rect();
        let menu_w = 274.0_f32;
        let x = self
            .anchor_x
            .clamp(6.0, (screen.max.x - menu_w - 8.0).max(6.0));
        let y = self.anchor_y.max(35.0);

        let mut chosen: Option<MenuAction> = None;
        let mut close_now = false;
        let mut hovered_submenu_parent = false;
        if self.submenu_y < 35.0 {
            self.submenu_y = y;
        }

        let main_resp = egui::Area::new(egui::Id::new("oxide_vscode_header_menu_dropdown"))
            .order(Order::Foreground)
            .fixed_pos(pos2(x, y))
            .show(ctx, |ui| {
                dark_menu_frame(palette).show(ui, |ui| {
                    ui.set_min_width(menu_w);
                    ui.set_max_width(menu_w);
                    ui.spacing_mut().item_spacing = vec2(0.0, 1.0);

                    match active {
                        TopMenuKind::File => {
                            if menu_row(ui, "New Text File", "Ctrl+N", false, palette).clicked() {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.files.newUntitledFile".into(),
                                ));
                            }
                            if menu_row(ui, "Open File...", "Ctrl+O", false, palette).clicked() {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.files.openFile".into(),
                                ));
                            }
                            let rec_r = menu_row(ui, "Open Recent", "", true, palette);
                            if rec_r.hovered() || rec_r.clicked() {
                                self.submenu_id = Some("file.recent");
                                self.submenu_y = rec_r.rect.min.y;
                                hovered_submenu_parent = true;
                            }
                            ui.separator();
                            if menu_row(ui, "Save", "Ctrl+S", false, palette).clicked() {
                                chosen =
                                    Some(MenuAction::Command("workbench.action.files.save".into()));
                            }
                            if menu_row(ui, "Save As...", "Ctrl+Shift+S", false, palette).clicked()
                            {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.files.saveAs".into(),
                                ));
                            }
                            if menu_row(ui, "Save All", "Ctrl+K S", false, palette).clicked() {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.files.saveAll".into(),
                                ));
                            }
                            ui.separator();
                            let auto_lbl = if mctx.auto_save {
                                "✓  Auto Save"
                            } else {
                                "    Auto Save"
                            };
                            if menu_row(ui, auto_lbl, "", false, palette).clicked() {
                                chosen = Some(MenuAction::ToggleAutoSave);
                            }
                            let pref_r = menu_row(ui, "Preferences", "", true, palette);
                            if pref_r.hovered() || pref_r.clicked() {
                                self.submenu_id = Some("file.prefs");
                                self.submenu_y = pref_r.rect.min.y;
                                hovered_submenu_parent = true;
                            }
                            ui.separator();
                            if menu_row(ui, "Revert File", "Ctrl+K Ctrl+R", false, palette)
                                .clicked()
                            {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.files.revert".into(),
                                ));
                            }
                            if menu_row(ui, "Close Editor", "Ctrl+W", false, palette).clicked() {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.closeActiveEditor".into(),
                                ));
                            }
                            if menu_row(ui, "Close All Editors", "Ctrl+K W", false, palette)
                                .clicked()
                            {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.closeAllEditors".into(),
                                ));
                            }
                            ui.separator();
                            if menu_row(ui, "Exit", "Alt+F4", false, palette).clicked() {
                                chosen = Some(MenuAction::ExitApp);
                            }
                        }
                        TopMenuKind::Edit => {
                            if menu_row(ui, "Undo", "Ctrl+Z", false, palette).clicked() {
                                chosen = Some(MenuAction::Command("undo".into()));
                            }
                            if menu_row(ui, "Redo", "Ctrl+Y", false, palette).clicked() {
                                chosen = Some(MenuAction::Command("redo".into()));
                            }
                            ui.separator();
                            if menu_row(ui, "Cut", "Ctrl+X", false, palette).clicked() {
                                chosen = Some(MenuAction::EditorCut);
                            }
                            if menu_row(ui, "Copy", "Ctrl+C", false, palette).clicked() {
                                chosen = Some(MenuAction::EditorCopy);
                            }
                            if menu_row(ui, "Paste", "Ctrl+V", false, palette).clicked() {
                                chosen = Some(MenuAction::EditorPaste);
                            }
                            ui.separator();
                            if menu_row(ui, "Find", "Ctrl+F", false, palette).clicked() {
                                chosen = Some(MenuAction::Command("actions.find".into()));
                            }
                            if menu_row(ui, "Replace", "Ctrl+H", false, palette).clicked() {
                                chosen = Some(MenuAction::Command(
                                    "editor.action.startFindReplaceAction".into(),
                                ));
                            }
                            ui.separator();
                            if menu_row(ui, "Find in Files", "Ctrl+Shift+F", false, palette)
                                .clicked()
                            {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.findInFiles".into(),
                                ));
                            }
                            if menu_row(ui, "Replace in Files", "Ctrl+Shift+H", false, palette)
                                .clicked()
                            {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.replaceInFiles".into(),
                                ));
                            }
                            ui.separator();
                            if menu_row(ui, "Toggle Line Comment", "Ctrl+/", false, palette)
                                .clicked()
                            {
                                chosen =
                                    Some(MenuAction::Command("editor.action.commentLine".into()));
                            }
                            if menu_row(ui, "Toggle Block Comment", "Shift+Alt+A", false, palette)
                                .clicked()
                            {
                                chosen =
                                    Some(MenuAction::Command("editor.action.blockComment".into()));
                            }
                            if menu_row(
                                ui,
                                "Trim Trailing Whitespace",
                                "Ctrl+K Ctrl+X",
                                false,
                                palette,
                            )
                            .clicked()
                            {
                                chosen = Some(MenuAction::Command(
                                    "editor.action.trimTrailingWhitespace".into(),
                                ));
                            }
                            if menu_row(ui, "Trigger Suggest", "Ctrl+Space", false, palette)
                                .clicked()
                            {
                                chosen = Some(MenuAction::Command(
                                    "editor.action.triggerSuggest".into(),
                                ));
                            }
                        }
                        TopMenuKind::Selection => {
                            if menu_row(ui, "Select All", "Ctrl+A", false, palette).clicked() {
                                chosen = Some(MenuAction::EditorSelectAll);
                            }
                            if menu_row(ui, "Change All Occurrences", "Ctrl+F2", false, palette)
                                .clicked()
                            {
                                chosen = Some(MenuAction::EditorChangeAllOccurrences);
                            }
                            ui.separator();
                            if menu_row(ui, "Copy Line Up", "Shift+Alt+Up", false, palette)
                                .clicked()
                            {
                                chosen = Some(MenuAction::Command(
                                    "editor.action.copyLinesUpAction".into(),
                                ));
                            }
                            if menu_row(ui, "Copy Line Down", "Shift+Alt+Down", false, palette)
                                .clicked()
                            {
                                chosen = Some(MenuAction::Command(
                                    "editor.action.copyLinesDownAction".into(),
                                ));
                            }
                            if menu_row(ui, "Move Line Up", "Alt+Up", false, palette).clicked() {
                                chosen = Some(MenuAction::Command(
                                    "editor.action.moveLinesUpAction".into(),
                                ));
                            }
                            if menu_row(ui, "Move Line Down", "Alt+Down", false, palette).clicked()
                            {
                                chosen = Some(MenuAction::Command(
                                    "editor.action.moveLinesDownAction".into(),
                                ));
                            }
                            if menu_row(ui, "Insert Line Below", "Ctrl+Enter", false, palette)
                                .clicked()
                            {
                                chosen = Some(MenuAction::Command(
                                    "editor.action.insertLineAfter".into(),
                                ));
                            }
                            if menu_row(ui, "Insert Line Above", "Ctrl+Shift+Enter", false, palette)
                                .clicked()
                            {
                                chosen = Some(MenuAction::Command(
                                    "editor.action.insertLineBefore".into(),
                                ));
                            }
                            if menu_row(ui, "Delete Line", "Ctrl+Shift+K", false, palette).clicked()
                            {
                                chosen =
                                    Some(MenuAction::Command("editor.action.deleteLines".into()));
                            }
                            ui.separator();
                            if menu_row(ui, "Indent Line", "Ctrl+]", false, palette).clicked() {
                                chosen =
                                    Some(MenuAction::Command("editor.action.indentLines".into()));
                            }
                            if menu_row(ui, "Outdent Line", "Ctrl+[", false, palette).clicked() {
                                chosen =
                                    Some(MenuAction::Command("editor.action.outdentLines".into()));
                            }
                        }
                        TopMenuKind::View => {
                            if menu_row(ui, "Command Palette...", "Ctrl+Shift+P", false, palette)
                                .clicked()
                            {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.showCommands".into(),
                                ));
                            }
                            if menu_row(ui, "Open View...", "Ctrl+Q", false, palette).clicked() {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.quickOpenView".into(),
                                ));
                            }
                            ui.separator();
                            let app_r = menu_row(ui, "Appearance", "", true, palette);
                            if app_r.hovered() || app_r.clicked() {
                                self.submenu_id = Some("view.appearance");
                                self.submenu_y = app_r.rect.min.y;
                                hovered_submenu_parent = true;
                            }
                            let lay_r = menu_row(ui, "Editor Layout", "", true, palette);
                            if lay_r.hovered() || lay_r.clicked() {
                                self.submenu_id = Some("view.layout");
                                self.submenu_y = lay_r.rect.min.y;
                                hovered_submenu_parent = true;
                            }
                            ui.separator();
                            if menu_row(ui, "Explorer", "Ctrl+Shift+E", false, palette).clicked() {
                                chosen =
                                    Some(MenuAction::Command("workbench.view.explorer".into()));
                            }
                            if menu_row(ui, "Search", "Ctrl+Shift+F", false, palette).clicked() {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.findInFiles".into(),
                                ));
                            }
                            if menu_row(ui, "Source Control", "Ctrl+Shift+G", false, palette)
                                .clicked()
                            {
                                chosen = Some(MenuAction::Command("workbench.view.scm".into()));
                            }
                            if menu_row(ui, "Run", "Ctrl+Shift+D", false, palette).clicked() {
                                chosen = Some(MenuAction::Command("workbench.view.debug".into()));
                            }
                            if menu_row(ui, "Extensions", "Ctrl+Shift+X", false, palette).clicked()
                            {
                                chosen =
                                    Some(MenuAction::Command("workbench.view.extensions".into()));
                            }
                            if menu_row(ui, "Git Graph", "Ctrl+Shift+I", false, palette).clicked() {
                                chosen =
                                    Some(MenuAction::Command("workbench.view.gitGraph".into()));
                            }
                            ui.separator();
                            if menu_row(ui, "Problems", "Ctrl+Shift+M", false, palette).clicked() {
                                chosen = Some(MenuAction::Command(
                                    "workbench.actions.view.problems".into(),
                                ));
                            }
                            if menu_row(ui, "Output", "Ctrl+Shift+U", false, palette).clicked() {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.output.toggleOutput".into(),
                                ));
                            }
                            if menu_row(ui, "Debug Console", "Ctrl+Shift+Y", false, palette)
                                .clicked()
                            {
                                chosen = Some(MenuAction::Command(
                                    "workbench.debug.action.toggleRepl".into(),
                                ));
                            }
                            if menu_row(ui, "Terminal", "Ctrl+`", false, palette).clicked() {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.terminal.toggleTerminal".into(),
                                ));
                            }
                            ui.separator();
                            let ww = if mctx.word_wrap {
                                "✓  Word Wrap"
                            } else {
                                "    Word Wrap"
                            };
                            if menu_row(ui, ww, "Alt+Z", false, palette).clicked() {
                                chosen = Some(MenuAction::Command(
                                    "editor.action.toggleWordWrap".into(),
                                ));
                            }
                            if mctx.is_markdown_active {
                                if menu_row(
                                    ui,
                                    "Markdown: Open Preview",
                                    "Ctrl+Shift+V",
                                    false,
                                    palette,
                                )
                                .clicked()
                                {
                                    chosen =
                                        Some(MenuAction::Command("markdown.showPreview".into()));
                                }
                                if menu_row(
                                    ui,
                                    "Markdown: Preview to Side",
                                    "Ctrl+K V",
                                    false,
                                    palette,
                                )
                                .clicked()
                                {
                                    chosen = Some(MenuAction::Command(
                                        "markdown.showPreviewToSide".into(),
                                    ));
                                }
                            }
                            if menu_row(ui, "Notifications Center", "", false, palette).clicked() {
                                chosen = Some(MenuAction::ToggleNotifications);
                            }
                        }
                        TopMenuKind::Go => {
                            if menu_row(ui, "Back", "Alt+Left", false, palette).clicked() {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.navigateBack".into(),
                                ));
                            }
                            if menu_row(ui, "Forward", "Alt+Right", false, palette).clicked() {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.navigateForward".into(),
                                ));
                            }
                            let sw_r = menu_row(ui, "Switch Editor", "", true, palette);
                            if sw_r.hovered() || sw_r.clicked() {
                                self.submenu_id = Some("go.switch");
                                self.submenu_y = sw_r.rect.min.y;
                                hovered_submenu_parent = true;
                            }
                            ui.separator();
                            if menu_row(ui, "Go to File...", "Ctrl+P", false, palette).clicked() {
                                chosen =
                                    Some(MenuAction::Command("workbench.action.quickOpen".into()));
                            }
                            if menu_row(
                                ui,
                                "Go to Symbol in Workspace...",
                                "Ctrl+T",
                                false,
                                palette,
                            )
                            .clicked()
                            {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.showAllSymbols".into(),
                                ));
                            }
                            if menu_row(
                                ui,
                                "Go to Symbol in Editor...",
                                "Ctrl+Shift+O",
                                false,
                                palette,
                            )
                            .clicked()
                            {
                                chosen =
                                    Some(MenuAction::Command("workbench.action.gotoSymbol".into()));
                            }
                            if menu_row(ui, "Go to Definition", "F12", false, palette).clicked() {
                                chosen = Some(MenuAction::Command(
                                    "editor.action.revealDefinition".into(),
                                ));
                            }
                            if menu_row(ui, "Go to Line/Column...", "Ctrl+G", false, palette)
                                .clicked()
                            {
                                chosen =
                                    Some(MenuAction::Command("workbench.action.gotoLine".into()));
                            }
                            ui.separator();
                            if menu_row(ui, "Next Problem", "F8", false, palette).clicked() {
                                chosen = Some(MenuAction::Command(
                                    "editor.action.marker.nextInFiles".into(),
                                ));
                            }
                            if menu_row(ui, "Previous Problem", "Shift+F8", false, palette)
                                .clicked()
                            {
                                chosen = Some(MenuAction::Command(
                                    "editor.action.marker.prevInFiles".into(),
                                ));
                            }
                        }
                        TopMenuKind::Run => {
                            if menu_row(ui, "Start Debugging", "F5", false, palette).clicked() {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.debug.start".into(),
                                ));
                            }
                            if menu_row(ui, "Stop Debugging", "Shift+F5", false, palette).clicked()
                            {
                                chosen =
                                    Some(MenuAction::Command("workbench.action.debug.stop".into()));
                            }
                            ui.separator();
                            if menu_row(ui, "Step Over", "F10", false, palette).clicked() {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.debug.stepOver".into(),
                                ));
                            }
                            if menu_row(ui, "Step Into", "F11", false, palette).clicked() {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.debug.stepInto".into(),
                                ));
                            }
                            if menu_row(ui, "Step Out", "Shift+F11", false, palette).clicked() {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.debug.stepOut".into(),
                                ));
                            }
                            if menu_row(ui, "Continue", "F6", false, palette).clicked() {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.debug.continue".into(),
                                ));
                            }
                            ui.separator();
                            if menu_row(ui, "Toggle Breakpoint", "F9", false, palette).clicked() {
                                chosen = Some(MenuAction::Command(
                                    "editor.debug.action.toggleBreakpoint".into(),
                                ));
                            }
                            if menu_row(ui, "Open Run & Debug", "Ctrl+Shift+D", false, palette)
                                .clicked()
                            {
                                chosen = Some(MenuAction::Command("workbench.view.debug".into()));
                            }
                            if menu_row(ui, "Start Native LSP Server", "Ctrl+K L", false, palette)
                                .clicked()
                            {
                                chosen = Some(MenuAction::Command("lsp.startActive".into()));
                            }
                        }
                        TopMenuKind::Terminal => {
                            if menu_row(ui, "New Terminal", "Ctrl+Shift+`", false, palette)
                                .clicked()
                            {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.terminal.new".into(),
                                ));
                            }
                            if menu_row(ui, "Toggle Terminal", "Ctrl+`", false, palette).clicked() {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.terminal.toggleTerminal".into(),
                                ));
                            }
                            ui.separator();
                            if menu_row(ui, "Clear Terminal", "Ctrl+K Ctrl+L", false, palette)
                                .clicked()
                            {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.terminal.clear".into(),
                                ));
                            }
                            if menu_row(
                                ui,
                                "Kill Active Terminal",
                                "Ctrl+K Ctrl+Delete",
                                false,
                                palette,
                            )
                            .clicked()
                            {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.terminal.kill".into(),
                                ));
                            }
                            ui.separator();
                            if menu_row(ui, "Run Task...", "", false, palette).clicked() {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.showCommands".into(),
                                ));
                            }
                        }
                        TopMenuKind::Help => {
                            if menu_row(ui, "Welcome", "Ctrl+K Ctrl+H", false, palette).clicked() {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.openWalkthrough".into(),
                                ));
                            }
                            if menu_row(ui, "Show All Commands", "Ctrl+Shift+P", false, palette)
                                .clicked()
                            {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.showCommands".into(),
                                ));
                            }
                            if menu_row(
                                ui,
                                "Keyboard Shortcuts Reference",
                                "Ctrl+K Ctrl+S",
                                false,
                                palette,
                            )
                            .clicked()
                            {
                                chosen = Some(MenuAction::Command(
                                    "workbench.action.openGlobalKeybindings".into(),
                                ));
                            }
                            ui.separator();
                            if menu_row(ui, "WCAG AA Accessibility Audit", "", false, palette)
                                .clicked()
                            {
                                chosen = Some(MenuAction::RunAccessibilityAudit);
                            }
                            if menu_row(ui, "About rCode (OxideCode)", "", false, palette).clicked()
                            {
                                chosen = Some(MenuAction::ShowAbout);
                            }
                        }
                    }
                });
            });

        let main_rect = main_resp.response.rect;
        let mut sub_rect: Option<Rect> = None;

        // If pointer moved onto a non-submenu item inside main_rect, dismiss stale submenu cleanly
        if self.submenu_id.is_some() && !hovered_submenu_parent {
            let over_main_only = ctx.pointer_hover_pos().is_some_and(|p| {
                main_rect.contains(p) && (p.y < self.submenu_y - 4.0 || p.y > self.submenu_y + 30.0)
            });
            if over_main_only {
                self.submenu_id = None;
            }
        }

        if let Some(sm) = self.submenu_id {
            let sub_w = 248.0_f32;
            let sub_x = if main_rect.max.x + sub_w + 8.0 < screen.max.x {
                main_rect.max.x + 2.0
            } else {
                (main_rect.min.x - sub_w - 2.0).max(6.0)
            };
            let sub_y = self.submenu_y.clamp(35.0, (screen.max.y - 260.0).max(35.0));
            let sr = egui::Area::new(egui::Id::new("oxide_vscode_header_menu_submenu"))
                .order(Order::Foreground)
                .fixed_pos(pos2(sub_x, sub_y))
                .show(ctx, |ui| {
                    dark_menu_frame(palette).show(ui, |ui| {
                        ui.set_min_width(sub_w);
                        ui.set_max_width(sub_w);
                        ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
                        match sm {
                            "file.recent" => {
                                if mctx.recent_files.is_empty() {
                                    menu_row(ui, "(No recent files)", "", false, palette);
                                } else {
                                    for p in mctx.recent_files.iter().take(10) {
                                        let name = p
                                            .file_name()
                                            .and_then(|s| s.to_str())
                                            .unwrap_or("file");
                                        if menu_row(ui, name, "", false, palette).clicked() {
                                            chosen = Some(MenuAction::OpenRecentFile(p.clone()));
                                        }
                                    }
                                }
                            }
                            "file.prefs" => {
                                if menu_row(ui, "Settings", "Ctrl+,", false, palette).clicked() {
                                    chosen = Some(MenuAction::Command(
                                        "workbench.action.openSettings".into(),
                                    ));
                                }
                                if menu_row(
                                    ui,
                                    "Open User Settings (JSON)",
                                    "Ctrl+Alt+,",
                                    false,
                                    palette,
                                )
                                .clicked()
                                {
                                    chosen = Some(MenuAction::Command(
                                        "workbench.action.openSettingsJson".into(),
                                    ));
                                }
                                if menu_row(
                                    ui,
                                    "Keyboard Shortcuts",
                                    "Ctrl+K Ctrl+S",
                                    false,
                                    palette,
                                )
                                .clicked()
                                {
                                    chosen = Some(MenuAction::Command(
                                        "workbench.action.openGlobalKeybindings".into(),
                                    ));
                                }
                                if menu_row(
                                    ui,
                                    "Open Keyboard Shortcuts (JSON)",
                                    "Ctrl+K Ctrl+Alt+S",
                                    false,
                                    palette,
                                )
                                .clicked()
                                {
                                    chosen = Some(MenuAction::Command(
                                        "workbench.action.openGlobalKeybindingsFile".into(),
                                    ));
                                }
                                ui.separator();
                                if menu_row(ui, "Color Theme", "Ctrl+K Ctrl+T", false, palette)
                                    .clicked()
                                {
                                    chosen = Some(MenuAction::Command(
                                        "workbench.action.selectTheme".into(),
                                    ));
                                }
                                if menu_row(ui, "File Icon Theme", "Ctrl+K Ctrl+N", false, palette)
                                    .clicked()
                                {
                                    chosen = Some(MenuAction::Command(
                                        "workbench.action.selectIconTheme".into(),
                                    ));
                                }
                            }
                            "view.appearance" => {
                                let fs = if mctx.is_fullscreen {
                                    "✓  Full Screen"
                                } else {
                                    "    Full Screen"
                                };
                                if menu_row(ui, fs, "F11", false, palette).clicked() {
                                    chosen = Some(MenuAction::Command(
                                        "workbench.action.toggleFullScreen".into(),
                                    ));
                                }
                                let zm = if mctx.zen_mode {
                                    "✓  Zen Mode"
                                } else {
                                    "    Zen Mode"
                                };
                                if menu_row(ui, zm, "Ctrl+K Z", false, palette).clicked() {
                                    chosen = Some(MenuAction::Command(
                                        "workbench.action.toggleZenMode".into(),
                                    ));
                                }
                                ui.separator();
                                for (checked, lbl, cmd, key) in [
                                    (
                                        mctx.primary_sidebar_visible,
                                        "Primary Side Bar",
                                        "workbench.action.toggleSidebarVisibility",
                                        "Ctrl+B",
                                    ),
                                    (
                                        mctx.secondary_sidebar_visible,
                                        "Secondary Side Bar",
                                        "workbench.action.toggleAuxiliaryBar",
                                        "Ctrl+Alt+B",
                                    ),
                                    (
                                        mctx.panel_visible,
                                        "Panel",
                                        "workbench.action.togglePanel",
                                        "Ctrl+J",
                                    ),
                                    (
                                        mctx.status_bar_visible,
                                        "Status Bar",
                                        "workbench.action.toggleStatusbarVisibility",
                                        "Ctrl+K Ctrl+B",
                                    ),
                                    (
                                        mctx.minimap,
                                        "Minimap",
                                        "editor.action.toggleMinimap",
                                        "Ctrl+K Ctrl+M",
                                    ),
                                ] {
                                    let pfx = if checked { "✓  " } else { "    " };
                                    if menu_row(ui, &format!("{pfx}{lbl}"), key, false, palette)
                                        .clicked()
                                    {
                                        chosen = Some(MenuAction::Command(cmd.into()));
                                    }
                                }
                                let bc = if mctx.breadcrumbs {
                                    "✓  Breadcrumbs"
                                } else {
                                    "    Breadcrumbs"
                                };
                                if menu_row(ui, bc, "Ctrl+Shift+.", false, palette).clicked() {
                                    chosen = Some(MenuAction::ToggleBreadcrumbs);
                                }
                                ui.separator();
                                let next_ab = match mctx.activity_bar_position {
                                    ActivityBarPosition::Side => {
                                        (ActivityBarPosition::Top, "    Activity Bar: Move to Top")
                                    }
                                    ActivityBarPosition::Top => {
                                        (ActivityBarPosition::Hidden, "    Activity Bar: Hide")
                                    }
                                    ActivityBarPosition::Hidden => (
                                        ActivityBarPosition::Side,
                                        "    Activity Bar: Show on Side",
                                    ),
                                };
                                if menu_row(ui, next_ab.1, "", false, palette).clicked() {
                                    chosen = Some(MenuAction::SetActivityBarPosition(next_ab.0));
                                }
                                let mv_sb = if mctx.primary_sidebar_on_right {
                                    "    Move Primary Side Bar Left"
                                } else {
                                    "    Move Primary Side Bar Right"
                                };
                                if menu_row(ui, mv_sb, "", false, palette).clicked() {
                                    chosen = Some(MenuAction::ToggleSidebarSide);
                                }
                                ui.separator();
                                if menu_row(ui, "    Zoom In", "Ctrl+=", false, palette).clicked() {
                                    chosen =
                                        Some(MenuAction::Command("workbench.action.zoomIn".into()));
                                }
                                if menu_row(ui, "    Zoom Out", "Ctrl+-", false, palette).clicked()
                                {
                                    chosen = Some(MenuAction::Command(
                                        "workbench.action.zoomOut".into(),
                                    ));
                                }
                                if menu_row(ui, "    Reset Zoom", "Ctrl+0", false, palette)
                                    .clicked()
                                {
                                    chosen = Some(MenuAction::Command(
                                        "workbench.action.zoomReset".into(),
                                    ));
                                }
                            }
                            "view.layout" => {
                                if menu_row(ui, "Split Right", "Ctrl+\\", false, palette).clicked()
                                {
                                    chosen = Some(MenuAction::Command(
                                        "workbench.action.splitEditor".into(),
                                    ));
                                }
                                if menu_row(
                                    ui,
                                    "Pin / Unpin Active Editor",
                                    "Ctrl+K Shift+Enter",
                                    false,
                                    palette,
                                )
                                .clicked()
                                {
                                    chosen = Some(MenuAction::Command(
                                        "workbench.action.pinEditor".into(),
                                    ));
                                }
                                if menu_row(
                                    ui,
                                    "Close Other Editors",
                                    "Ctrl+K Ctrl+O",
                                    false,
                                    palette,
                                )
                                .clicked()
                                {
                                    chosen = Some(MenuAction::Command(
                                        "workbench.action.closeOtherEditors".into(),
                                    ));
                                }
                                if menu_row(ui, "Close Saved Editors", "Ctrl+K U", false, palette)
                                    .clicked()
                                {
                                    chosen = Some(MenuAction::Command(
                                        "workbench.action.closeUnmodifiedEditors".into(),
                                    ));
                                }
                            }
                            "go.switch" => {
                                if menu_row(ui, "Next Editor", "Ctrl+PageDown", false, palette)
                                    .clicked()
                                {
                                    chosen = Some(MenuAction::Command(
                                        "workbench.action.nextEditor".into(),
                                    ));
                                }
                                if menu_row(ui, "Previous Editor", "Ctrl+PageUp", false, palette)
                                    .clicked()
                                {
                                    chosen = Some(MenuAction::Command(
                                        "workbench.action.previousEditor".into(),
                                    ));
                                }
                                if menu_row(
                                    ui,
                                    "Reopen Closed Editor",
                                    "Ctrl+Shift+T",
                                    false,
                                    palette,
                                )
                                .clicked()
                                {
                                    chosen = Some(MenuAction::Command(
                                        "workbench.action.reopenClosedEditor".into(),
                                    ));
                                }
                            }
                            _ => {}
                        }
                    });
                });
            sub_rect = Some(sr.response.rect);
        }

        if chosen.is_some() {
            close_now = true;
        } else if self.opened_frame != u64::MAX && frame_nr > self.opened_frame {
            let clicked_outside = ctx.input(|i| {
                (i.pointer.primary_pressed() || i.pointer.secondary_pressed())
                    && i.pointer.interact_pos().is_some_and(|p| {
                        p.y > 35.0
                            && !main_rect.contains(p)
                            && !sub_rect.is_some_and(|sr| sr.contains(p))
                    })
            });
            if clicked_outside {
                close_now = true;
            }
        }

        if close_now {
            self.close();
        }
        chosen
    }
}

/// Interactive state for the VS Code Text Editor Right-Click Context Menu (Screenshot 3).
#[derive(Debug, Default)]
pub struct EditorContextMenuState {
    pub anchor: Option<Pos2>,
    pub opened_frame: u64,
    pub submenu: Option<String>,
    cached_ext_rev: u64,
    cached_ext_entries: Vec<ExtensionEditorContextEntry>,
}

impl EditorContextMenuState {
    pub fn open(&mut self, pos: Pos2) {
        self.anchor = Some(pos);
        self.opened_frame = u64::MAX;
        self.submenu = None;
    }

    pub fn close(&mut self) {
        self.anchor = None;
        self.submenu = None;
    }

    pub fn is_open(&self) -> bool {
        self.anchor.is_some()
    }

    /// Renders the authentic VS Code Text Editor right-click context menu + cached dynamic
    /// extension `menus["editor/context"]` items (zero per-frame disk I/O).
    pub fn render(
        &mut self,
        ctx: &egui::Context,
        workbench: &OxideWorkbench,
        is_markdown: bool,
        palette: &ResolvedUiPalette,
    ) -> Option<MenuAction> {
        let anchor = self.anchor?;
        let frame_nr = ctx.cumulative_pass_nr();
        if self.opened_frame == u64::MAX {
            self.opened_frame = frame_nr;
        }

        let ext_rev = workbench.ext_host.extensions_revision();
        if self.cached_ext_rev != ext_rev {
            self.cached_ext_entries = discover_extension_editor_context_menus(workbench);
            self.cached_ext_rev = ext_rev;
        }
        let ext_entries = self.cached_ext_entries.clone();

        let screen = ctx.screen_rect();
        let menu_w = 258.0_f32;
        let est_h = (360.0 + (ext_entries.len() as f32) * 24.0).min(screen.height() - 44.0);
        let pos = pos2(
            anchor.x.clamp(8.0, (screen.max.x - menu_w - 8.0).max(8.0)),
            anchor
                .y
                .clamp(38.0, (screen.max.y - est_h - 26.0).max(38.0)),
        );

        let mut chosen: Option<MenuAction> = None;
        let mut sub_y = pos.y;

        let main_resp = egui::Area::new(egui::Id::new("oxide_editor_right_click_menu"))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                dark_menu_frame(palette).show(ui, |ui| {
                    ui.set_min_width(menu_w);
                    ui.set_max_width(menu_w);
                    ui.spacing_mut().item_spacing = vec2(0.0, 1.0);

                    if menu_row(ui, "Go to Definition", "F12", false, palette).clicked() {
                        chosen = Some(MenuAction::Command("editor.action.revealDefinition".into()));
                    }
                    let peek_r = menu_row(ui, "Peek", "", true, palette);
                    if peek_r.hovered() || peek_r.clicked() {
                        self.submenu = Some("peek".into());
                        sub_y = peek_r.rect.min.y;
                    }
                    ui.separator();

                    if menu_row(ui, "Rename Symbol", "F2", false, palette).clicked() {
                        chosen = Some(MenuAction::Command("editor.action.rename".into()));
                    }
                    if menu_row(ui, "Change All Occurrences", "Ctrl+F2", false, palette).clicked() {
                        chosen = Some(MenuAction::EditorChangeAllOccurrences);
                    }
                    if menu_row(ui, "Refactor...", "Ctrl+Shift+R", false, palette).clicked() {
                        chosen = Some(MenuAction::Command("editor.action.quickFix".into()));
                    }
                    if menu_row(ui, "Format Document", "Shift+Alt+F", false, palette).clicked() {
                        chosen = Some(MenuAction::Command("editor.action.formatDocument".into()));
                    }
                    ui.separator();

                    let chg_r = menu_row(ui, "Open Changes", "", true, palette);
                    if chg_r.hovered() || chg_r.clicked() {
                        self.submenu = Some("changes".into());
                        sub_y = chg_r.rect.min.y;
                    }
                    if is_markdown {
                        if menu_row(ui, "Open Markdown Preview", "Ctrl+Shift+V", false, palette)
                            .clicked()
                        {
                            chosen = Some(MenuAction::Command("markdown.showPreview".into()));
                        }
                        if menu_row(ui, "Open Preview to the Side", "Ctrl+K V", false, palette)
                            .clicked()
                        {
                            chosen = Some(MenuAction::Command("markdown.showPreviewToSide".into()));
                        }
                    }
                    ui.separator();

                    if menu_row(ui, "Cut", "Ctrl+X", false, palette).clicked() {
                        chosen = Some(MenuAction::EditorCut);
                    }
                    if menu_row(ui, "Copy", "Ctrl+C", false, palette).clicked() {
                        chosen = Some(MenuAction::EditorCopy);
                    }
                    let copy_as_r = menu_row(ui, "Copy As", "", true, palette);
                    if copy_as_r.hovered() || copy_as_r.clicked() {
                        self.submenu = Some("copy_as".into());
                        sub_y = copy_as_r.rect.min.y;
                    }
                    if menu_row(ui, "Paste", "Ctrl+V", false, palette).clicked() {
                        chosen = Some(MenuAction::EditorPaste);
                    }

                    // Dynamic extension `menus["editor/context"]` contributions (e.g., Antigravity >)
                    if !ext_entries.is_empty() {
                        ui.separator();
                        for (idx, ext_item) in ext_entries.iter().enumerate() {
                            if let Some(cmd) = &ext_item.command_id {
                                if menu_row(ui, &ext_item.label, "", false, palette).clicked() {
                                    chosen = Some(MenuAction::Command(cmd.clone()));
                                }
                            } else {
                                let r = menu_row(ui, &ext_item.label, "", true, palette);
                                if r.hovered() || r.clicked() {
                                    self.submenu = Some(format!("ext:{idx}"));
                                    sub_y = r.rect.min.y;
                                }
                            }
                        }
                    }

                    ui.separator();
                    if menu_row(ui, "Command Palette...", "Ctrl+Shift+P", false, palette).clicked()
                    {
                        chosen = Some(MenuAction::Command("workbench.action.showCommands".into()));
                    }
                });
            });

        let main_rect = main_resp.response.rect;
        let mut sub_rect: Option<Rect> = None;

        if let Some(sub) = self.submenu.clone() {
            let sub_w = 238.0_f32;
            let sub_x = if main_rect.max.x + sub_w + 8.0 < screen.max.x {
                main_rect.max.x + 2.0
            } else {
                (main_rect.min.x - sub_w - 2.0).max(8.0)
            };
            let sr = egui::Area::new(egui::Id::new("oxide_editor_right_click_submenu"))
                .order(Order::Foreground)
                .fixed_pos(pos2(
                    sub_x,
                    sub_y.clamp(38.0, (screen.max.y - 160.0).max(38.0)),
                ))
                .show(ctx, |ui| {
                    dark_menu_frame(palette).show(ui, |ui| {
                        ui.set_min_width(sub_w);
                        ui.set_max_width(sub_w);
                        ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
                        match sub.as_str() {
                            "peek" => {
                                if menu_row(ui, "Peek Definition", "Alt+F12", false, palette)
                                    .clicked()
                                {
                                    chosen = Some(MenuAction::Command(
                                        "editor.action.peekDefinition".into(),
                                    ));
                                }
                                if menu_row(ui, "Go to References", "Shift+F12", false, palette)
                                    .clicked()
                                {
                                    chosen = Some(MenuAction::Command(
                                        "editor.action.goToReferences".into(),
                                    ));
                                }
                            }
                            "changes" => {
                                if menu_row(
                                    ui,
                                    "Open Diff Against HEAD",
                                    "Ctrl+K D",
                                    false,
                                    palette,
                                )
                                .clicked()
                                {
                                    chosen = Some(MenuAction::Command("git.openChange".into()));
                                }
                                if menu_row(ui, "Toggle Line Blame", "Alt+B", false, palette)
                                    .clicked()
                                {
                                    chosen =
                                        Some(MenuAction::Command("gitgraph.toggleBlame".into()));
                                }
                                if menu_row(ui, "Toggle Blame Heatmap", "Alt+H", false, palette)
                                    .clicked()
                                {
                                    chosen =
                                        Some(MenuAction::Command("gitgraph.toggleHeatmap".into()));
                                }
                                if menu_row(ui, "Open Git Graph", "Ctrl+Alt+G", false, palette)
                                    .clicked()
                                {
                                    chosen = Some(MenuAction::Command("gitgraph.openGraph".into()));
                                }
                            }
                            "copy_as" => {
                                if menu_row(ui, "Copy Path", "Ctrl+K P", false, palette).clicked() {
                                    chosen = Some(MenuAction::Command("copyFilePath".into()));
                                }
                                if menu_row(
                                    ui,
                                    "Copy Relative Path",
                                    "Ctrl+K Ctrl+Shift+C",
                                    false,
                                    palette,
                                )
                                .clicked()
                                {
                                    chosen =
                                        Some(MenuAction::Command("copyRelativeFilePath".into()));
                                }
                                if menu_row(ui, "Copy Current Line", "", false, palette).clicked() {
                                    chosen = Some(MenuAction::EditorCopyLine);
                                }
                                if menu_row(ui, "Copy as Markdown Code Block", "", false, palette)
                                    .clicked()
                                {
                                    chosen = Some(MenuAction::EditorCopyAsMarkdown);
                                }
                            }
                            other => {
                                if let Some(idx_str) = other.strip_prefix("ext:") {
                                    if let Ok(idx) = idx_str.parse::<usize>() {
                                        if let Some(entry) = ext_entries.get(idx) {
                                            for (clbl, cid) in &entry.children {
                                                if menu_row(ui, clbl, "", false, palette).clicked()
                                                {
                                                    chosen = Some(MenuAction::Command(cid.clone()));
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    });
                });
            sub_rect = Some(sr.response.rect);
        }

        if chosen.is_some() {
            self.close();
        } else if self.opened_frame != u64::MAX && frame_nr > self.opened_frame {
            let clicked_outside = ctx.input(|i| {
                (i.pointer.primary_pressed() || i.pointer.secondary_pressed())
                    && i.pointer.interact_pos().is_some_and(|p| {
                        !main_rect.contains(p) && !sub_rect.is_some_and(|sr| sr.contains(p))
                    })
            });
            if clicked_outside {
                self.close();
            }
        }

        chosen
    }
}

/// Extracts the identifier word located at 1-based `(line, col)` inside `text`.
pub fn word_at_line_col(text: &str, line: u32, col: u32) -> Option<String> {
    let target_line = text.lines().nth(line.saturating_sub(1) as usize)?;
    let chars: Vec<char> = target_line.chars().collect();
    if chars.is_empty() {
        return None;
    }
    let mut idx = (col.saturating_sub(1) as usize).min(chars.len().saturating_sub(1));
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    if !is_word(chars[idx]) {
        if idx > 0 && is_word(chars[idx - 1]) {
            idx -= 1;
        } else {
            return None;
        }
    }
    let mut start = idx;
    while start > 0 && is_word(chars[start - 1]) {
        start -= 1;
    }
    let mut end = idx + 1;
    while end < chars.len() && is_word(chars[end]) {
        end += 1;
    }
    Some(chars[start..end].iter().collect())
}

fn dark_menu_frame(palette: &ResolvedUiPalette) -> egui::Frame {
    egui::Frame::new()
        .fill(palette.quick_input_bg)
        .stroke(Stroke::new(1.0_f32, palette.input_border))
        .corner_radius(CornerRadius::same(5))
        .shadow(egui::Shadow {
            offset: [0, 4],
            blur: 14,
            spread: 0,
            color: Color32::from_black_alpha(140),
        })
        .inner_margin(Margin::symmetric(4, 4))
}

fn menu_row(
    ui: &mut Ui,
    label: &str,
    shortcut: &str,
    has_submenu: bool,
    palette: &ResolvedUiPalette,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(3), palette.selection_bg);
    }
    let text_col = if resp.hovered() {
        Color32::WHITE
    } else {
        palette.editor_fg
    };
    let right_col = if resp.hovered() {
        Color32::from_rgb(0xDE, 0xEC, 0xFF)
    } else {
        palette.muted_fg
    };
    ui.painter().text(
        pos2(rect.min.x + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.0),
        text_col,
    );
    if has_submenu {
        ui.painter().text(
            pos2(rect.max.x - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
            ">",
            FontId::proportional(11.5),
            right_col,
        );
    } else if !shortcut.is_empty() {
        ui.painter().text(
            pos2(rect.max.x - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
            shortcut,
            FontId::proportional(11.0),
            right_col,
        );
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_at_line_col_extracts_identifier_under_cursor() {
        let code = "fn compute_metrics(val: usize) {\n    let total_sum = val + 1;\n}";
        assert_eq!(
            word_at_line_col(code, 1, 6).as_deref(),
            Some("compute_metrics")
        );
        assert_eq!(word_at_line_col(code, 2, 12).as_deref(), Some("total_sum"));
        assert_eq!(word_at_line_col(code, 2, 23).as_deref(), Some("val"));
        assert!(word_at_line_col(code, 1, 32).is_none());
    }
}
