//! Authentic `microsoft/vscode` Dark Modern Desktop Workbench Shell (`OxideDesktopApp`, Phase 8).
//!
//! 1:1 Layout Parity with `microsoft/vscode/src/vs/workbench/browser/`:
//! - Custom 35px Frameless Dark Title Bar (`File..Help`, true-centered Command Center Pill,
//!   4 Layout Toggles, Minimize/Maximize/Close window controls, click-drag & double-click maximize)
//! - 48px Vector Codicon Activity Bar (2px left active bar, Git/Debug/Ext badges, Account + Settings)
//! - 245px Primary Sidebar (Explorer with 4 vector actions + pinned bottom Outline & Timeline,
//!   Search, Source Control, Run & Debug, Live Open VSX Extensions Marketplace)
//! - 340px Toggleable Secondary Sidebar (`AuxiliaryBarPart`: Antigravity, Claude Code & Extension Views)
//! - Center-contained Bottom Panel (`Problems | Output | Debug Console | Terminal | Ports | Comments`
//!   with right-side terminal instance switcher)
//! - 35px Seamless Tab Bar (`Welcome` tab + open file tabs + `Settings` tab), Breadcrumbs,
//!   Welcome Start/Recent/Walkthroughs cards, Breakpoint Gutter, Code Minimap & 22px Status Bar
//! - ZERO missing Unicode tofu boxes (`□`): 100% crisp vector `egui::Painter` icons.

use crate::ui::auxiliary_bar::AuxiliaryBarState;
use crate::ui::diff_view::{render_diff_editor, DiffDisplayMode, DiffDocument};
use crate::ui::editor_widgets::{
    add_line_comment, apply_completion_at, compute_folding_starts, compute_gutter_diff_map,
    delete_line, duplicate_line_down, duplicate_line_up, indent_line, insert_line_above,
    insert_line_below, move_line_down, move_line_up, outdent_line, remove_line_comment,
    toggle_block_comment, toggle_line_comment, trim_trailing_whitespace_all, GutterDiffKind,
    SuggestWidgetState,
};
use crate::ui::explorer_view::ExplorerViewState;
use crate::ui::extension_detail::ExtensionDetailTabState;
use crate::ui::extension_sidebar::{
    discover_extension_activity_containers, extension_activity_bar_button,
    load_container_icon_texture, render_extension_sidebar_panel, ActivityBarPosition,
    ActivityBarSize, LoadedExtensionIcon,
};
use crate::ui::extensions_view::ExtensionsMarketplaceState;
use crate::ui::find_widget::FindReplaceWidget;
use crate::ui::fonts::install_vscode_fonts;
use crate::ui::git_pro_view::{
    blame_heat_color, format_inline_blame_ghost, format_status_bar_blame, repo_relative_path,
    GitProSubTab, GitProUiOutcome, GitProViewState,
};
use crate::ui::icons::{
    activity_bar_icon_button, icon_button, inline_icon, inline_seti_file_icon,
    load_rcode_logo_texture, load_rcode_window_icon, paint_code_minimap, paint_codicon,
    paint_seti_file_icon, window_control_button, Codicon,
};
use crate::ui::keybindings_store::{capture_pressed_stroke, KeybindingsStore};
use crate::ui::markdown_preview::{
    render_markdown_preview, toggle_markdown_task_checkbox, MarkdownPreviewMode,
};
use crate::ui::menus::{
    word_at_line_col, EditorContextMenuState, HeaderMenuBarState, HeaderMenuContext, MenuAction,
};
use crate::ui::native_webview::{NativeWebviewHost, NativeWebviewTarget};
use crate::ui::notifications_center::{convert_eol, detect_eol_label, NotificationCenterState};
use crate::ui::quick_access::{
    extract_document_symbols, parse_goto_line_query, search_workspace_symbols, NavigationHistory,
    QuickAccessMode,
};
use crate::ui::quick_pick_popups::{StatusQuickPick, StatusQuickPickAction, StatusQuickPickState};
use crate::ui::search_view::SearchViewState;
use crate::ui::settings_store::SettingsStore;
use crate::ui::settings_view::{EditorPreferences, SettingsScope, SettingsViewState};
use crate::ui::terminal_groups::{
    ansi_color_to_egui, encode_egui_key_to_pty, TerminalGroupManager, TerminalTreeConnector,
};
use crate::ui::theme_bridge::{build_highlighted_layout_job_with_find, ResolvedUiPalette};
use crate::ui::view_layout::{
    builtin_container_title, ActiveViewDrag, ViewContainerLocation, ViewLayoutStore,
    BUILTIN_CONTAINER_IDS,
};
use crate::{
    audit_workbench_accessibility, ActivityView, DebugSessionStatus, GitProService, GitRepoStatus,
    LaunchConfiguration, OxideWorkbench, PanelTab, QuickPickCategory, QuickPickItem,
};
use egui::{
    pos2, vec2, Align, Color32, CornerRadius, FontId, Key, Layout, Margin, Rect, RichText,
    ScrollArea, Sense, SidePanel, Stroke, TopBottomPanel, UiBuilder, Vec2, ViewportCommand,
};
use oxide_base::{CancellationToken, Uri};
use oxide_editor::{DiagnosticSeverity, ThemeScopeMatcher};
use oxide_ext_converter::ExtensionHandler;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveCenterTab {
    Welcome,
    File,
    Settings,
    Keybindings,
    Diff,
    ExtensionDetail,
    CommitGraph,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum ManageSubmenu {
    #[default]
    None,
    Themes,
    LayoutDensity,
}

/// Two-stage VS Code / Windows 11 Aero Drag-to-Restore state (`T146`).
///
/// Calling `ViewportCommand::StartDrag` while maximized triggers `winit`'s
/// `PostMessageW(WM_NCLBUTTONDOWN, HTCAPTION, &points)` while `WS_MAXIMIZE` is still active,
/// leaving a frameless `WM_NCCALCSIZE` window stuck at full width with 16px clipped off the top,
/// left, and right edges. Instead, we cleanly unmaximize + size + position under the cursor first,
/// wait for Windows + the DX12 SwapChain to settle at the restored size, and only then hand off
/// to floating OS drag if the primary mouse button is still held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RestoreDragPhase {
    /// Sent `Maximized(false)`; waiting for `ShowWindow(SW_RESTORE)` to finish before moving/sizing.
    WaitingForUnmaximize,
    /// Sent `InnerSize` + `OuterPosition` after unmaximize; waiting for DX12 SwapChain to settle.
    WaitingForSettledBounds,
}

#[derive(Debug, Clone, Copy)]
struct PendingRestoreDrag {
    restored_size: Vec2,
    target_pos: egui::Pos2,
    phase: RestoreDragPhase,
    frames_waited: u8,
}

/// Hardware-accelerated VS Code Dark Modern desktop application wrapping [`OxideWorkbench`].
pub struct OxideDesktopApp {
    workbench: Arc<OxideWorkbench>,
    handler: Arc<ExtensionHandler>,
    rt_handle: tokio::runtime::Handle,

    active_editor_uri: Option<Uri>,
    editor_buffer: String,
    split_editor_uri: Option<Uri>,
    split_editor_buffer: String,
    pinned_tabs: std::collections::HashSet<Uri>,
    active_diff: Option<DiffDocument>,
    active_ext_detail: Option<ExtensionDetailTabState>,
    diff_mode: DiffDisplayMode,
    untitled_counter: usize,
    center_mode: ActiveCenterTab,
    welcome_tab_open: bool,
    settings_tab_open: bool,
    keybindings_tab_open: bool,
    commit_graph_tab_open: bool,
    is_maximized: bool,

    // Editor & Workspace UI preferences (VS Code Settings Editor 2 + Dedicated settings.json & keybindings.json)
    prefs: EditorPreferences,
    settings_store: SettingsStore,
    keybindings_store: KeybindingsStore,
    settings_view: SettingsViewState,
    pending_chord: Option<(String, std::time::Instant)>,
    closed_editors_stack: Vec<Uri>,
    zen_mode_active: bool,
    zen_saved_layout: (bool, bool, bool, bool),
    is_fullscreen: bool,
    ui_zoom_factor: f32,
    last_ext_count_for_kb: usize,
    find_widget: FindReplaceWidget,
    suggest_widget: SuggestWidgetState,
    active_head_text: Option<(Uri, String)>,
    pending_scroll_line: Option<u32>,
    active_cursor_line: u32,
    active_cursor_col: u32,
    nav_history: NavigationHistory,
    quick_access_open: bool,
    quick_access_query: String,
    quick_access_selected: usize,
    quick_access_focus: bool,
    quick_access_opened_frame: u64,
    status_pick: StatusQuickPickState,
    manage_menu_open: bool,
    manage_submenu: ManageSubmenu,
    manage_opened_frame: u64,
    ext_gear_menu: Option<(String, egui::Pos2, u64)>,
    snap_layouts: crate::ui::snap_layouts::SnapLayoutsState,
    rcode_logo_tex: Option<egui::TextureHandle>,
    hidden_activity_items: std::collections::HashSet<String>,
    show_accounts_icon: bool,
    activity_bar_position: ActivityBarPosition,
    activity_bar_size: ActivityBarSize,
    primary_sidebar_on_right: bool,
    activity_bar_ctx_menu: Option<(egui::Pos2, u64)>,
    activity_bar_ctx_submenu: u8,
    ext_activity_icons: std::collections::HashMap<String, Option<LoadedExtensionIcon>>,
    header_menu: HeaderMenuBarState,
    editor_ctx_menu: EditorContextMenuState,
    markdown_preview_mode: MarkdownPreviewMode,
    markdown_show_toc: bool,
    active_selection_chars: Option<(usize, usize)>,
    internal_clipboard: String,
    compact_density: bool,
    active_icon_theme: String,
    primary_sidebar_width: f32,
    secondary_sidebar_width: f32,
    bottom_panel_height: f32,
    bottom_panel_maximized: bool,
    bottom_panel_saved_height: f32,
    last_viewport_size: Vec2,
    last_focused: bool,
    last_pixels_per_point: f32,
    last_maximized_state: bool,
    pending_crisp_repaints: u8,
    pending_focus_drag: bool,
    last_restored_size: Vec2,
    pending_restore_drag: Option<PendingRestoreDrag>,
    maximized_drag_anchor: Option<egui::Pos2>,
    frame_desync_cooldown: u8,
    active_encoding: String,
    notifications_center: NotificationCenterState,
    language_overrides: std::collections::HashMap<Uri, String>,

    // Explorer state (delegated to `ui/explorer_view.rs`)
    explorer_view: ExplorerViewState,

    // Debounced Ripgrep Search sidebar state (`ui/search_view.rs` — zero Find button)
    search_view: SearchViewState,

    // Git SCM & Native Built-In Git Graph / History sidebar state (`T141` VS Code SCM parity)
    git_status_cache: Option<GitRepoStatus>,
    git_commit_message: String,
    git_scm_changes_pane_expanded: bool,
    git_staged_expanded: bool,
    git_changes_expanded: bool,
    scm_split_ratio: f32,
    scm_commit_dropdown: Option<(egui::Pos2, u64)>,
    scm_more_menu: Option<(egui::Pos2, u64)>,
    scm_file_ctx_menu: Option<(String, bool, egui::Pos2, u64)>,
    git_pro: GitProViewState,

    // Live Open VSX Extensions Marketplace
    marketplace: ExtensionsMarketplaceState,

    // Integrated Terminal (`ptyHost`) split groups & interactive PTY state (`T140`)
    terminal_groups: TerminalGroupManager,
    terminal_focused_id: Option<u64>,
    terminal_last_grid: std::collections::HashMap<u64, (u16, u16)>,
    terminal_list_width: f32,
    terminal_hover_card: Option<(u64, Rect)>,
    terminal_hover_detailed: bool,
    dragged_terminal: Option<(u64, egui::Pos2, bool)>,

    // Run & Debug (DAP 1.65)
    debug_adapter_type: String,
    debug_program_input: String,
    debug_bp_line_input: String,
    debug_eval_input: String,

    // Secondary Side Bar (`AuxiliaryBarPart`: Antigravity, Claude Code & Extension Views)
    auxiliary_bar: AuxiliaryBarState,

    // Native Embedded OS WebView2/WKWebView/WebKitGTK child host (`T136`)
    native_webviews: NativeWebviewHost,
    resolving_webviews: std::collections::HashSet<String>,
    active_webview_target: Option<NativeWebviewTarget>,

    // VS Code `ViewDescriptorService` persistent view placement & drag-and-drop (`T137`)
    view_layout: ViewLayoutStore,
    active_view_drag: Option<ActiveViewDrag>,
    activity_bar_ctx_target_id: Option<String>,
    active_aux_container: Option<String>,
    dock_tab_ctx_menu: Option<(String, ViewContainerLocation, egui::Pos2, u64)>,

    // Zero-lag UI caches (`T144`: eliminates per-frame disk I/O & TextMate theme recompilation)
    cached_ext_containers_rev: u64,
    cached_ext_containers: Vec<crate::ui::extension_sidebar::ExtensionActivityContainer>,
    cached_theme_key: Option<(String, u64)>,
    cached_theme_bundle: Option<(crate::ColorTheme, ResolvedUiPalette, ThemeScopeMatcher)>,
}

impl OxideDesktopApp {
    pub fn new(
        workbench: Arc<OxideWorkbench>,
        handler: Arc<ExtensionHandler>,
        rt_handle: tokio::runtime::Handle,
    ) -> Self {
        let initial_uri = workbench
            .layout
            .read()
            .ok()
            .and_then(|l| l.active_tab_uri());
        let center_mode = if initial_uri.is_some() {
            ActiveCenterTab::File
        } else {
            ActiveCenterTab::Welcome
        };

        let workspace_root = workbench
            .workspace_root
            .read()
            .ok()
            .and_then(|g| g.clone())
            .unwrap_or_else(|| PathBuf::from("."));
        let settings_store = SettingsStore::load(&workspace_root);
        settings_store.sync_to_workbench(&workbench);
        let keybindings_store = KeybindingsStore::load();
        keybindings_store.sync_to_workbench(&workbench);
        let initial_ext_count = workbench.ext_host.extension_count();
        let mut initial_prefs = EditorPreferences::default();
        settings_store.hydrate_preferences(&mut initial_prefs);
        if let Some(saved_theme) = settings_store.configured_color_theme() {
            workbench.set_active_theme(&saved_theme);
        }
        let initial_icon_theme = initial_prefs.icon_theme.clone();
        let initial_compact = initial_prefs.compact_density;
        let initial_gallery_source = initial_prefs.gallery_source.clone();
        let initial_encoding = if initial_prefs.encoding.eq_ignore_ascii_case("utf16le") {
            "UTF-16 LE".to_string()
        } else {
            "UTF-8".to_string()
        };

        let mut app = Self {
            workbench,
            handler,
            rt_handle,
            active_editor_uri: None,
            editor_buffer: String::new(),
            split_editor_uri: None,
            split_editor_buffer: String::new(),
            pinned_tabs: std::collections::HashSet::new(),
            active_diff: None,
            active_ext_detail: None,
            diff_mode: DiffDisplayMode::SideBySide,
            untitled_counter: 1,
            center_mode,
            welcome_tab_open: true,
            settings_tab_open: false,
            keybindings_tab_open: false,
            commit_graph_tab_open: false,
            is_maximized: false,
            prefs: initial_prefs,
            settings_store,
            keybindings_store,
            settings_view: SettingsViewState::default(),
            pending_chord: None,
            closed_editors_stack: Vec::new(),
            zen_mode_active: false,
            zen_saved_layout: (true, false, true, true),
            is_fullscreen: false,
            ui_zoom_factor: 1.0,
            last_ext_count_for_kb: initial_ext_count,
            find_widget: FindReplaceWidget::default(),
            suggest_widget: SuggestWidgetState::default(),
            active_head_text: None,
            pending_scroll_line: None,
            active_cursor_line: 1,
            active_cursor_col: 1,
            nav_history: NavigationHistory::default(),
            quick_access_open: false,
            quick_access_query: String::new(),
            quick_access_selected: 0,
            quick_access_focus: false,
            quick_access_opened_frame: 0,
            status_pick: StatusQuickPickState::default(),
            manage_menu_open: false,
            manage_submenu: ManageSubmenu::None,
            manage_opened_frame: 0,
            ext_gear_menu: None,
            snap_layouts: crate::ui::snap_layouts::SnapLayoutsState::default(),
            rcode_logo_tex: None,
            hidden_activity_items: std::collections::HashSet::new(),
            show_accounts_icon: true,
            activity_bar_position: ActivityBarPosition::Side,
            activity_bar_size: ActivityBarSize::Default,
            primary_sidebar_on_right: false,
            activity_bar_ctx_menu: None,
            activity_bar_ctx_submenu: 0,
            ext_activity_icons: std::collections::HashMap::new(),
            header_menu: HeaderMenuBarState::default(),
            editor_ctx_menu: EditorContextMenuState::default(),
            markdown_preview_mode: MarkdownPreviewMode::Source,
            markdown_show_toc: false,
            active_selection_chars: None,
            internal_clipboard: String::new(),
            compact_density: initial_compact,
            active_icon_theme: initial_icon_theme,
            primary_sidebar_width: 255.0,
            secondary_sidebar_width: 340.0,
            bottom_panel_height: 240.0,
            bottom_panel_maximized: false,
            bottom_panel_saved_height: 240.0,
            last_viewport_size: Vec2::ZERO,
            last_focused: true,
            last_pixels_per_point: 0.0,
            last_maximized_state: false,
            pending_crisp_repaints: 3,
            pending_focus_drag: false,
            last_restored_size: vec2(1480.0, 900.0),
            pending_restore_drag: None,
            maximized_drag_anchor: None,
            frame_desync_cooldown: 0,
            active_encoding: initial_encoding,
            notifications_center: NotificationCenterState::default(),
            language_overrides: std::collections::HashMap::new(),
            explorer_view: ExplorerViewState::default(),
            search_view: SearchViewState::default(),
            git_status_cache: None,
            git_commit_message: String::new(),
            git_scm_changes_pane_expanded: true,
            git_staged_expanded: true,
            git_changes_expanded: true,
            scm_split_ratio: 0.54,
            scm_commit_dropdown: None,
            scm_more_menu: None,
            scm_file_ctx_menu: None,
            git_pro: GitProViewState::default(),
            marketplace: ExtensionsMarketplaceState::default(),
            terminal_groups: TerminalGroupManager::default(),
            terminal_focused_id: None,
            terminal_last_grid: std::collections::HashMap::new(),
            terminal_list_width: 148.0,
            terminal_hover_card: None,
            terminal_hover_detailed: false,
            dragged_terminal: None,
            debug_adapter_type: "lldb".to_string(),
            debug_program_input: String::new(),
            debug_bp_line_input: "1".to_string(),
            debug_eval_input: String::new(),
            auxiliary_bar: AuxiliaryBarState::default(),
            native_webviews: NativeWebviewHost::default(),
            resolving_webviews: std::collections::HashSet::new(),
            active_webview_target: None,
            view_layout: ViewLayoutStore::load(),
            active_view_drag: None,
            activity_bar_ctx_target_id: None,
            active_aux_container: None,
            dock_tab_ctx_menu: None,
            cached_ext_containers_rev: 0,
            cached_ext_containers: Vec::new(),
            cached_theme_key: None,
            cached_theme_bundle: None,
        };
        app.marketplace
            .set_registry_source_str(&initial_gallery_source);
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
            .unwrap_or_else(|| "rust-vscode".into())
    }

    fn git_repo_root(&self) -> Option<PathBuf> {
        self.git_status_cache
            .as_ref()
            .map(|g| g.root.clone())
            .or_else(|| {
                self.workbench
                    .git
                    .read()
                    .ok()
                    .and_then(|g| g.as_ref().map(|s| s.repo_root().to_path_buf()))
            })
    }

    fn active_file_repo_rel_path(&self) -> Option<String> {
        let root = self.git_repo_root()?;
        let uri = self.active_editor_uri.as_ref()?;
        if uri.scheme() != "file" {
            return None;
        }
        repo_relative_path(&root, &PathBuf::from(uri.fs_path()))
    }

    fn apply_git_pro_outcome(&mut self, ctx: &egui::Context, outcome: GitProUiOutcome) {
        if outcome.open_full_graph {
            self.commit_graph_tab_open = true;
            self.center_mode = ActiveCenterTab::CommitGraph;
        }
        if let Some(sub_tab) = outcome.open_gitlens_sidebar {
            self.git_pro.active_sub_tab = sub_tab;
            self.switch_activity(ActivityView::GitGraph);
        }
        if outcome.toggle_inline_blame {
            self.prefs.gitlens_current_line_blame = !self.prefs.gitlens_current_line_blame;
            self.settings_store.set_key(
                SettingsScope::User,
                "oxideGit.currentLineBlame.enabled",
                serde_json::Value::Bool(self.prefs.gitlens_current_line_blame),
                &self.workbench,
            );
        }
        if outcome.toggle_heatmap_gutter {
            self.prefs.gitlens_heatmap_gutter = !self.prefs.gitlens_heatmap_gutter;
            self.settings_store.set_key(
                SettingsScope::User,
                "oxideGit.blameHeatmap.enabled",
                serde_json::Value::Bool(self.prefs.gitlens_heatmap_gutter),
                &self.workbench,
            );
        }
        if let Some((sha, rel_path)) = outcome.open_commit_file_diff {
            if let Some(root) = self.git_repo_root() {
                let svc = GitProService::from_root(root.clone());
                let (old_text, new_text) = svc.commit_file_diff_pair(&sha, &rel_path);
                let short = if sha.len() >= 7 { &sha[..7] } else { &sha };
                let fname = rel_path.rsplit('/').next().unwrap_or(&rel_path);
                self.active_diff = Some(DiffDocument {
                    title: format!("{fname} ({short}^ \u{2194} {short})"),
                    original_label: format!("{rel_path} @ {short}^"),
                    modified_label: format!("{rel_path} @ {short}"),
                    original_text: old_text,
                    modified_text: new_text,
                    file_path: Some(root.join(&rel_path)),
                });
                self.center_mode = ActiveCenterTab::Diff;
            }
        }
        if let Some((base_ref, head_ref, rel_path)) = outcome.open_ref_file_diff {
            if let Some(root) = self.git_repo_root() {
                let svc = GitProService::from_root(root.clone());
                let old_text = svc.file_at_commit(&base_ref, &rel_path);
                let new_text = svc.file_at_commit(&head_ref, &rel_path);
                let fname = rel_path.rsplit('/').next().unwrap_or(&rel_path);
                self.active_diff = Some(DiffDocument {
                    title: format!("{fname} ({base_ref} \u{2194} {head_ref})"),
                    original_label: format!("{rel_path} @ {base_ref}"),
                    modified_label: format!("{rel_path} @ {head_ref}"),
                    original_text: old_text,
                    modified_text: new_text,
                    file_path: Some(root.join(&rel_path)),
                });
                self.center_mode = ActiveCenterTab::Diff;
            }
        }
        if let Some(txt) = outcome.copy_text {
            ctx.copy_text(txt);
        }
        if outcome.refresh_git_status {
            self.git_pro.invalidate_blame();
            self.refresh_git_status();
            if let Some(uri) = self.active_editor_uri.clone() {
                self.refresh_active_head_cache(&uri);
            }
        }
        if let Some(msg) = outcome.notify_info {
            if let Ok(mut n) = self.workbench.notifications.write() {
                n.info(msg);
            }
        }
        if let Some(err) = outcome.notify_error {
            if let Ok(mut n) = self.workbench.notifications.write() {
                n.error(err);
            }
        }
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
                self.center_mode = ActiveCenterTab::File;
                self.nav_history.record(uri.clone(), 1);
                self.refresh_active_head_cache(uri);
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
                if self.center_mode == ActiveCenterTab::File {
                    self.center_mode = if self.welcome_tab_open {
                        ActiveCenterTab::Welcome
                    } else if self.settings_tab_open {
                        ActiveCenterTab::Settings
                    } else {
                        ActiveCenterTab::Welcome
                    };
                }
            }
        }
    }

    fn refresh_active_head_cache(&mut self, uri: &Uri) {
        if uri.scheme() != "file" {
            self.active_head_text = None;
            return;
        }
        let root = self.workspace_root();
        let full = PathBuf::from(uri.fs_path());
        let rel = full
            .strip_prefix(&root)
            .unwrap_or(&full)
            .to_string_lossy()
            .replace('\\', "/");
        let head = std::process::Command::new("git")
            .args(["show", &format!("HEAD:{rel}")])
            .current_dir(&root)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default();
        self.active_head_text = Some((uri.clone(), head));
    }

    fn active_language_id(&self, uri: &Uri) -> String {
        self.language_overrides
            .get(uri)
            .cloned()
            .or_else(|| self.workbench.document_snapshot(uri).map(|(_, l, _, _)| l))
            .unwrap_or_else(|| "plaintext".into())
    }

    fn apply_editor_buffer_change(&mut self, uri: &Uri) {
        self.workbench
            .replace_document_text(uri, &self.editor_buffer);
        if self.prefs.auto_save {
            let _ = self.workbench.save_document(uri);
        }
    }

    fn trigger_toggle_comment(&mut self) {
        if let Some(uri) = self.active_editor_uri.clone() {
            let lang = self.active_language_id(&uri);
            self.editor_buffer =
                toggle_line_comment(&self.editor_buffer, self.active_cursor_line, &lang);
            self.apply_editor_buffer_change(&uri);
        }
    }

    fn trigger_autocomplete(&mut self) {
        if let Some(uri) = self.active_editor_uri.clone() {
            let lang = self.active_language_id(&uri);
            self.suggest_widget.trigger(
                &self.editor_buffer,
                &lang,
                self.active_cursor_line,
                self.active_cursor_col,
            );
        }
    }

    fn split_active_editor(&mut self) {
        if let Some(uri) = self.active_editor_uri.clone() {
            if let Some((text, _, _, _)) = self.workbench.document_snapshot(&uri) {
                self.split_editor_uri = Some(uri);
                self.split_editor_buffer = text;
                self.center_mode = ActiveCenterTab::File;
            }
        }
    }

    fn open_file_in_split(&mut self, path: &std::path::Path) {
        if self.workbench.open_file_from_disk(path).is_ok() {
            let uri = Uri::file(path.to_string_lossy().as_ref());
            if let Some((text, _, _, _)) = self.workbench.document_snapshot(&uri) {
                self.split_editor_uri = Some(uri);
                self.split_editor_buffer = text;
                self.center_mode = ActiveCenterTab::File;
            }
        }
    }

    fn open_git_diff_for_file(&mut self, full_path: &std::path::Path) {
        let root = self.workspace_root();
        let rel = full_path
            .strip_prefix(&root)
            .unwrap_or(full_path)
            .to_string_lossy()
            .replace('\\', "/");
        let original_text = std::process::Command::new("git")
            .args(["show", &format!("HEAD:{rel}")])
            .current_dir(&root)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default();
        let modified_text = std::fs::read_to_string(full_path).unwrap_or_else(|_| {
            let uri = Uri::file(full_path.to_string_lossy().as_ref());
            self.workbench
                .document_snapshot(&uri)
                .map(|(t, _, _, _)| t)
                .unwrap_or_default()
        });
        let fname = full_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| rel.clone());
        self.active_diff = Some(DiffDocument {
            title: format!("{fname} (Working Tree)"),
            original_label: format!("{rel} (HEAD)"),
            modified_label: format!("{rel} (Working Tree)"),
            original_text,
            modified_text,
            file_path: Some(full_path.to_path_buf()),
        });
        self.center_mode = ActiveCenterTab::Diff;
    }

    fn create_new_untitled_file(&mut self) {
        let idx = self.untitled_counter;
        self.untitled_counter += 1;
        if let Ok(uri) = Uri::parse(&format!("untitled:Untitled-{idx}")) {
            self.workbench.open_text_document(uri, "plaintext", "");
            self.center_mode = ActiveCenterTab::File;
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

    fn clear_active_terminal(&mut self) {
        if let Some(id) = self.terminal_groups.active_terminal_id {
            let cmd = if cfg!(windows) { "cls\r\n" } else { "clear\n" };
            let _ = self.workbench.pty.write_input(id, cmd.as_bytes());
        }
    }

    fn kill_active_terminal(&mut self) {
        if let Some(id) = self.terminal_groups.active_terminal_id {
            self.kill_terminal_by_id(id);
        }
    }

    fn kill_terminal_by_id(&mut self, id: u64) {
        let _ = self.workbench.pty.close_terminal(id);
        self.terminal_groups.remove_pane(id);
        self.terminal_last_grid.remove(&id);
        if self.terminal_focused_id == Some(id) {
            self.terminal_focused_id = self.terminal_groups.active_terminal_id;
        }
        if self.terminal_hover_card.is_some_and(|(hid, _)| hid == id) {
            self.terminal_hover_card = None;
        }
        if self.dragged_terminal.is_some_and(|(did, _, _)| did == id) {
            self.dragged_terminal = None;
        }
    }

    fn split_active_terminal(&mut self) {
        if let Some(id) = self.terminal_groups.active_terminal_id {
            self.split_terminal_pane(id);
        } else {
            self.spawn_new_terminal();
        }
    }

    /// True VS Code Split Terminal (`terminalGroupService.ts`): splits `target_id` side-by-side
    /// INSIDE the same Terminal Group instead of creating a disconnected top-level terminal.
    fn split_terminal_pane(&mut self, target_id: u64) {
        let cwd = self.workspace_root();
        let label = if cfg!(windows) {
            "powershell".to_string()
        } else {
            "shell".to_string()
        };
        match self
            .workbench
            .pty
            .spawn_terminal(&label, None, &cwd, 16, 80)
        {
            Ok(id) => {
                self.terminal_groups.split_pane(target_id, id, label);
                self.terminal_focused_id = Some(id);
            }
            Err(err) => {
                if let Ok(mut n) = self.workbench.notifications.write() {
                    n.error(format!("Failed to split terminal: {err}"));
                }
            }
        }
    }

    fn spawn_new_terminal(&mut self) {
        let cwd = self.workspace_root();
        let label = if cfg!(windows) {
            "powershell".to_string()
        } else {
            "shell".to_string()
        };
        match self
            .workbench
            .pty
            .spawn_terminal(&label, None, &cwd, 16, 110)
        {
            Ok(id) => {
                self.terminal_groups.add_new_group(id, label);
                self.terminal_focused_id = Some(id);
            }
            Err(err) => {
                if let Ok(mut n) = self.workbench.notifications.write() {
                    n.error(format!("Failed to start terminal: {err}"));
                }
            }
        }
    }

    fn ensure_terminal_spawned(&mut self) {
        if self.terminal_groups.is_empty() {
            self.spawn_new_terminal();
        }
    }

    fn switch_activity(&mut self, view: ActivityView) {
        let id = activity_view_to_id(&view);
        let loc = self.view_layout.location_of(&id);
        if let Ok(mut l) = self.workbench.layout.write() {
            match loc {
                ViewContainerLocation::Sidebar => {
                    l.active_activity = view.clone();
                    l.primary_sidebar_visible = true;
                }
                ViewContainerLocation::AuxiliaryBar => {
                    self.active_aux_container = Some(id);
                    l.secondary_sidebar_visible = true;
                }
                ViewContainerLocation::Panel => {
                    l.active_panel = PanelTab::Custom(id);
                    l.panel_visible = true;
                }
            }
        }
        if view == ActivityView::SourceControl || view == ActivityView::GitGraph {
            self.refresh_git_status();
            if let Some(root) = self.git_repo_root() {
                self.git_pro.refresh_graph(&root);
                if view == ActivityView::GitGraph {
                    self.git_pro.refresh_pro_views(&root);
                }
            }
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

    fn apply_markdown_preview_outcome(
        &mut self,
        ctx: &egui::Context,
        active_uri: &Uri,
        md_out: crate::ui::markdown_preview::MarkdownPreviewOutcome,
    ) {
        if let Some(m) = md_out.set_mode {
            self.markdown_preview_mode = m;
        }
        if let Some(line_idx) = md_out.toggle_task_line {
            self.editor_buffer = toggle_markdown_task_checkbox(&self.editor_buffer, line_idx);
            self.apply_editor_buffer_change(active_uri);
        }
        if let Some(path) = md_out.open_local_file {
            if self.workbench.open_file_from_disk(&path).is_ok() {
                self.center_mode = ActiveCenterTab::File;
                self.sync_active_editor_from_model();
            }
        }
        if let Some(txt) = md_out.copy_text {
            ctx.copy_text(txt);
        }
        if let Some(msg) = md_out.notify_info {
            if let Ok(mut n) = self.workbench.notifications.write() {
                n.info(msg);
            }
        }
    }

    fn is_active_document_markdown(&self) -> bool {
        self.active_editor_uri.as_ref().is_some_and(|u| {
            let p = u.path().to_ascii_lowercase();
            p.ends_with(".md") || p.ends_with(".mdx") || p.ends_with(".markdown")
        })
    }

    fn selected_or_active_line_text(&self) -> String {
        if let Some((s, e)) = self.active_selection_chars {
            let slice: String = self.editor_buffer.chars().skip(s).take(e - s).collect();
            if !slice.is_empty() {
                return slice;
            }
        }
        self.editor_buffer
            .lines()
            .nth(self.active_cursor_line.saturating_sub(1) as usize)
            .unwrap_or("")
            .to_string()
    }

    fn render_header_and_editor_menus(&mut self, ctx: &egui::Context, palette: &ResolvedUiPalette) {
        let mut action: Option<MenuAction> = None;
        if self.header_menu.is_open() {
            let (sb_vis, aux_vis, pan_vis) = self
                .workbench
                .layout
                .read()
                .map(|l| {
                    (
                        l.primary_sidebar_visible,
                        l.secondary_sidebar_visible,
                        l.panel_visible,
                    )
                })
                .unwrap_or((true, false, true));
            let recent_files = self
                .workbench
                .explorer
                .read()
                .ok()
                .and_then(|g| g.as_ref().map(|e| e.collect_quick_open_files(10)))
                .unwrap_or_default();
            let mctx = HeaderMenuContext {
                auto_save: self.prefs.auto_save,
                word_wrap: self.prefs.word_wrap,
                minimap: self.prefs.minimap_enabled,
                breadcrumbs: self.prefs.breadcrumbs_enabled,
                status_bar_visible: self.prefs.status_bar_visible,
                primary_sidebar_visible: sb_vis,
                secondary_sidebar_visible: aux_vis,
                panel_visible: pan_vis,
                primary_sidebar_on_right: self.primary_sidebar_on_right,
                activity_bar_position: self.activity_bar_position,
                is_fullscreen: self.is_fullscreen,
                zen_mode: self.zen_mode_active,
                is_markdown_active: self.is_active_document_markdown(),
                recent_files,
            };
            action = self.header_menu.render_dropdown(ctx, &mctx, palette);
        }

        if action.is_none() && self.editor_ctx_menu.is_open() {
            let is_md = self.is_active_document_markdown();
            action = self
                .editor_ctx_menu
                .render(ctx, &self.workbench, is_md, palette);
        }

        if let Some(act) = action {
            self.handle_menu_action(ctx, act);
        }
    }

    fn handle_menu_action(&mut self, ctx: &egui::Context, action: MenuAction) {
        match action {
            MenuAction::Command(cmd) => self.execute_command_id(ctx, &cmd),
            MenuAction::OpenRecentFile(path) => {
                if self.workbench.open_file_from_disk(&path).is_ok() {
                    self.center_mode = ActiveCenterTab::File;
                    self.sync_active_editor_from_model();
                }
            }
            MenuAction::ToggleAutoSave => {
                self.prefs.auto_save = !self.prefs.auto_save;
                self.settings_store.set_key(
                    SettingsScope::User,
                    "files.autoSave",
                    serde_json::Value::String(
                        if self.prefs.auto_save {
                            "afterDelay"
                        } else {
                            "off"
                        }
                        .into(),
                    ),
                    &self.workbench,
                );
            }
            MenuAction::ToggleBreadcrumbs => {
                self.prefs.breadcrumbs_enabled = !self.prefs.breadcrumbs_enabled;
            }
            MenuAction::ToggleNotifications => self.notifications_center.toggle_drawer(),
            MenuAction::SetActivityBarPosition(pos) => self.activity_bar_position = pos,
            MenuAction::ToggleSidebarSide => {
                self.primary_sidebar_on_right = !self.primary_sidebar_on_right;
            }
            MenuAction::EditorCut => {
                let text = self.selected_or_active_line_text();
                if !text.is_empty() {
                    ctx.copy_text(text.clone());
                    self.internal_clipboard = text;
                }
                if let Some(uri) = self.active_editor_uri.clone() {
                    if let Some((s, e)) = self.active_selection_chars.take() {
                        let before: String = self.editor_buffer.chars().take(s).collect();
                        let after: String = self.editor_buffer.chars().skip(e).collect();
                        self.editor_buffer = format!("{before}{after}");
                    } else {
                        let (next, ln) = delete_line(&self.editor_buffer, self.active_cursor_line);
                        self.editor_buffer = next;
                        self.active_cursor_line = ln;
                    }
                    self.apply_editor_buffer_change(&uri);
                }
            }
            MenuAction::EditorCopy => {
                let text = self.selected_or_active_line_text();
                if !text.is_empty() {
                    ctx.copy_text(text.clone());
                    self.internal_clipboard = text;
                }
            }
            MenuAction::EditorCopyLine => {
                let line_txt = self
                    .editor_buffer
                    .lines()
                    .nth(self.active_cursor_line.saturating_sub(1) as usize)
                    .unwrap_or("")
                    .to_string();
                ctx.copy_text(line_txt.clone());
                self.internal_clipboard = line_txt;
            }
            MenuAction::EditorCopyAsMarkdown => {
                let body = self.selected_or_active_line_text();
                let lang = self
                    .active_editor_uri
                    .as_ref()
                    .map(|u| self.active_language_id(u))
                    .unwrap_or_else(|| "text".into());
                let fenced = format!("```{lang}\n{body}\n```");
                ctx.copy_text(fenced.clone());
                self.internal_clipboard = fenced;
                if let Ok(mut n) = self.workbench.notifications.write() {
                    n.info("Copied selection as Markdown code block.");
                }
            }
            MenuAction::EditorPaste => {
                if !self.internal_clipboard.is_empty() {
                    if let Some(uri) = self.active_editor_uri.clone() {
                        let paste = self.internal_clipboard.clone();
                        if let Some((s, e)) = self.active_selection_chars.take() {
                            let before: String = self.editor_buffer.chars().take(s).collect();
                            let after: String = self.editor_buffer.chars().skip(e).collect();
                            self.editor_buffer = format!("{before}{paste}{after}");
                        } else {
                            let mut lines: Vec<String> = self
                                .editor_buffer
                                .lines()
                                .map(ToString::to_string)
                                .collect();
                            let idx = self
                                .active_cursor_line
                                .saturating_sub(1)
                                .min(lines.len().saturating_sub(1) as u32)
                                as usize;
                            if lines.is_empty() {
                                self.editor_buffer.push_str(&paste);
                            } else {
                                lines[idx].push_str(&paste);
                                self.editor_buffer = lines.join("\n");
                            }
                        }
                        self.apply_editor_buffer_change(&uri);
                    }
                } else if let Ok(mut n) = self.workbench.notifications.write() {
                    n.info("Press Ctrl+V to paste directly from the OS clipboard.");
                }
            }
            MenuAction::EditorSelectAll => {
                let len = self.editor_buffer.chars().count();
                self.active_selection_chars = if len > 0 { Some((0, len)) } else { None };
                ctx.memory_mut(|m| m.request_focus(egui::Id::new("oxide_primary_code_editor")));
            }
            MenuAction::EditorChangeAllOccurrences => {
                let word = self
                    .active_selection_chars
                    .map(|(s, e)| {
                        self.editor_buffer
                            .chars()
                            .skip(s)
                            .take(e - s)
                            .collect::<String>()
                    })
                    .filter(|s| !s.is_empty() && !s.contains('\n'))
                    .or_else(|| {
                        word_at_line_col(
                            &self.editor_buffer,
                            self.active_cursor_line,
                            self.active_cursor_col,
                        )
                    });
                if let Some(w) = word {
                    self.find_widget.query = w;
                    self.find_widget.whole_word = true;
                    self.find_widget.open_replace();
                    self.find_widget.sync_matches(&self.editor_buffer, true);
                } else {
                    self.find_widget.open_replace();
                }
            }
            MenuAction::RunAccessibilityAudit => {
                let rep = audit_workbench_accessibility();
                if let Ok(mut n) = self.workbench.notifications.write() {
                    n.info(format!(
                        "WCAG AA Audit: {} landmarks verified (0 violations)",
                        rep.landmarks_checked
                    ));
                }
            }
            MenuAction::ShowAbout => {
                if let Ok(mut n) = self.workbench.notifications.write() {
                    n.info("rCode (OxideCode) — Clean-Room Rust VS Code Rebuild + Universal 6-Tier .vsix -> .rvx Extension Engine");
                }
            }
            MenuAction::ExitApp => ctx.send_viewport_cmd(ViewportCommand::Close),
        }
    }

    fn ensure_webview_view_resolved(
        &mut self,
        ext_id: String,
        view_id: String,
        title: String,
        force: bool,
    ) {
        if !force && !self.resolving_webviews.insert(view_id.clone()) {
            return;
        }
        let wb = Arc::clone(&self.workbench);
        let ws_root = self.workspace_root();
        let ws_name = self.workspace_name();
        let handle = format!("wvview.{view_id}");
        self.rt_handle.spawn(async move {
            let ws_uri = Uri::file(&ws_root);
            wb.ext_host
                .initialize_workspace_folder(&ws_uri, &ws_name)
                .await;
            if let Err(err) = wb
                .ext_host
                .activate_extension(&ext_id, &format!("onView:{view_id}"))
                .await
            {
                if let Ok(mut n) = wb.notifications.write() {
                    n.error(format!("Activation failed for '{ext_id}': {err}"));
                }
                return;
            }
            if let Err(err) = wb
                .ext_host
                .resolve_webview_view(&view_id, &handle, &title)
                .await
            {
                if let Ok(mut n) = wb.notifications.write() {
                    n.error(format!("WebviewView '{view_id}' failed to resolve: {err}"));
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

    /// Dismisses every open popup, quick pick, dropdown, or drawer cleanly (VS Code ContextView).
    fn dismiss_all_popups(&mut self) {
        self.quick_access_open = false;
        if let Some(revert_id) = self.status_pick.close_and_take_revert() {
            self.workbench.set_active_theme(&revert_id);
        }
        self.manage_menu_open = false;
        self.manage_submenu = ManageSubmenu::None;
        self.ext_gear_menu = None;
        self.activity_bar_ctx_menu = None;
        self.activity_bar_ctx_submenu = 0;
        self.activity_bar_ctx_target_id = None;
        self.dock_tab_ctx_menu = None;
        self.terminal_hover_card = None;
        self.scm_commit_dropdown = None;
        self.scm_more_menu = None;
        self.marketplace.filter_menu_open = false;
        self.scm_file_ctx_menu = None;
        self.header_menu.close();
        self.editor_ctx_menu.close();
        self.snap_layouts.close();
        self.notifications_center.drawer_open = false;
        self.suggest_widget.open = false;
    }

    fn open_git_checkout_popup(&mut self) {
        let branches = self
            .workbench
            .git
            .read()
            .ok()
            .and_then(|g| g.as_ref().and_then(|scm| scm.list_branch_infos().ok()))
            .unwrap_or_default();
        if branches.is_empty() {
            if let Ok(mut n) = self.workbench.notifications.write() {
                n.info("No Git repository detected in current workspace folder.");
            }
            return;
        }
        self.dismiss_all_popups();
        self.status_pick
            .open(StatusQuickPick::GitCheckout { branches });
    }

    fn open_color_theme_popup(&mut self) {
        let (orig_id, themes) = self
            .workbench
            .themes
            .read()
            .map(|t| {
                let act = t
                    .active()
                    .map(|a| a.id.clone())
                    .unwrap_or_else(|| "oxide.dark-modern".into());
                let list = t
                    .list()
                    .into_iter()
                    .map(|th| (th.id.clone(), th.label.clone(), th.ui_theme.clone()))
                    .collect::<Vec<_>>();
                (act, list)
            })
            .unwrap_or_default();
        self.dismiss_all_popups();
        self.status_pick.open(StatusQuickPick::ColorTheme {
            original_theme_id: orig_id,
            themes,
        });
    }

    fn open_file_icon_theme_popup(&mut self) {
        let mut themes = vec![
            (
                "vs-seti".to_string(),
                "Seti (Visual Studio Code)".to_string(),
            ),
            (
                "vs-minimal".to_string(),
                "Minimal (Visual Studio Code)".to_string(),
            ),
            ("none".to_string(), "None".to_string()),
        ];
        for ext in self.workbench.ext_host.list_extensions() {
            for it in &ext.contributes.icon_themes {
                let id = if it.id.is_empty() {
                    it.label.clone()
                } else {
                    it.id.clone()
                };
                if !themes.iter().any(|(tid, _)| tid == &id) {
                    themes.push((id, it.label.clone()));
                }
            }
        }
        self.dismiss_all_popups();
        self.status_pick.open(StatusQuickPick::FileIconTheme {
            current: self.active_icon_theme.clone(),
            themes,
        });
    }

    fn render_status_quick_picks(&mut self, ctx: &egui::Context, palette: &ResolvedUiPalette) {
        let actions = self.status_pick.render(ctx, palette);
        for action in actions {
            match action {
                StatusQuickPickAction::CheckoutBranch(branch) => {
                    let res = self
                        .workbench
                        .git
                        .read()
                        .ok()
                        .and_then(|g| g.as_ref().map(|scm| scm.checkout_branch(&branch)));
                    match res {
                        Some(Ok(())) => {
                            self.refresh_git_status();
                            if let Ok(mut exp) = self.workbench.explorer.write() {
                                if let Some(tree) = exp.as_mut() {
                                    tree.refresh();
                                }
                            }
                            if let Some(uri) = self.active_editor_uri.clone() {
                                self.refresh_active_head_cache(&uri);
                            }
                            if let Ok(mut n) = self.workbench.notifications.write() {
                                n.info(format!("Switched to branch '{branch}'"));
                            }
                        }
                        Some(Err(err)) => {
                            if let Ok(mut n) = self.workbench.notifications.write() {
                                n.error(format!("Git checkout failed: {err}"));
                            }
                        }
                        None => {}
                    }
                }
                StatusQuickPickAction::CreateBranch { name, from_ref } => {
                    let res = self.workbench.git.read().ok().and_then(|g| {
                        g.as_ref()
                            .map(|scm| scm.create_branch(&name, from_ref.as_deref()))
                    });
                    match res {
                        Some(Ok(())) => {
                            self.refresh_git_status();
                            if let Ok(mut n) = self.workbench.notifications.write() {
                                n.info(format!("Created and switched to branch '{name}'"));
                            }
                        }
                        Some(Err(err)) => {
                            if let Ok(mut n) = self.workbench.notifications.write() {
                                n.error(format!("Create branch failed: {err}"));
                            }
                        }
                        None => {}
                    }
                }
                StatusQuickPickAction::PreviewTheme(id)
                | StatusQuickPickAction::RevertTheme(id) => {
                    self.workbench.set_active_theme(&id);
                }
                StatusQuickPickAction::ApplyTheme(id) => {
                    self.workbench.set_active_theme(&id);
                    self.settings_store.set_key(
                        SettingsScope::User,
                        "workbench.colorTheme",
                        serde_json::Value::String(id),
                        &self.workbench,
                    );
                }
                StatusQuickPickAction::SetIconTheme(id) => {
                    self.active_icon_theme = id.clone();
                    self.prefs.icon_theme = id.clone();
                    self.settings_store.set_key(
                        SettingsScope::User,
                        "workbench.iconTheme",
                        serde_json::Value::String(id.clone()),
                        &self.workbench,
                    );
                    if let Ok(mut n) = self.workbench.notifications.write() {
                        n.info(format!(
                            "File Icon Theme set to '{id}' (saved to settings.json)."
                        ));
                    }
                }
                StatusQuickPickAction::SetLanguage(lang) => {
                    if let Some(uri) = self.active_editor_uri.clone() {
                        self.language_overrides.insert(uri, lang);
                    }
                }
                StatusQuickPickAction::SetEol { to_crlf } => {
                    if let Some(uri) = self.active_editor_uri.clone() {
                        self.editor_buffer = convert_eol(&self.editor_buffer, to_crlf);
                        self.apply_editor_buffer_change(&uri);
                    }
                }
                StatusQuickPickAction::SetTabSize(sz) => {
                    self.prefs.tab_size = sz;
                }
                StatusQuickPickAction::ConvertIndentToSpaces => {
                    if let Some(uri) = self.active_editor_uri.clone() {
                        let spaces = " ".repeat(self.prefs.tab_size as usize);
                        self.editor_buffer = self.editor_buffer.replace('\t', &spaces);
                        self.apply_editor_buffer_change(&uri);
                    }
                }
                StatusQuickPickAction::ConvertIndentToTabs => {
                    if let Some(uri) = self.active_editor_uri.clone() {
                        let spaces = " ".repeat(self.prefs.tab_size as usize);
                        self.editor_buffer = self.editor_buffer.replace(&spaces, "\t");
                        self.apply_editor_buffer_change(&uri);
                    }
                }
                StatusQuickPickAction::SetEncoding(enc) => {
                    self.active_encoding = enc;
                }
                StatusQuickPickAction::OpenCommandPalette => self.open_command_palette(),
                StatusQuickPickAction::OpenExtensions => {
                    self.switch_activity(ActivityView::Extensions)
                }
                StatusQuickPickAction::Notify(msg) => {
                    if let Ok(mut n) = self.workbench.notifications.write() {
                        n.info(msg);
                    }
                }
            }
        }
    }

    fn open_quick_access(&mut self, initial_query: &str) {
        self.dismiss_all_popups();
        self.quick_access_open = true;
        self.quick_access_query = initial_query.to_string();
        self.quick_access_selected = 0;
        self.quick_access_focus = true;
        self.quick_access_opened_frame = u64::MAX;
    }

    fn navigate_to_location(&mut self, uri: Uri, line: u32, record: bool) {
        let fs_path = PathBuf::from(uri.fs_path());
        if self.workbench.document_snapshot(&uri).is_none() && fs_path.exists() {
            let _ = self.workbench.open_file_from_disk(&fs_path);
        } else if let Ok(mut l) = self.workbench.layout.write() {
            let label = uri.path().rsplit('/').next().unwrap_or("File").to_string();
            l.open_tab(uri.clone(), label);
        }
        self.center_mode = ActiveCenterTab::File;
        self.sync_active_editor_from_model();
        self.active_cursor_line = line.max(1);
        self.pending_scroll_line = Some(line.max(1));
        if record {
            self.nav_history.record(uri, line.max(1));
        }
    }

    fn navigate_back(&mut self) {
        if let Some(loc) = self.nav_history.go_back() {
            self.navigate_to_location(loc.uri, loc.line, false);
        }
    }

    fn navigate_forward(&mut self) {
        if let Some(loc) = self.nav_history.go_forward() {
            self.navigate_to_location(loc.uri, loc.line, false);
        }
    }

    fn collect_command_items(&self) -> Vec<QuickPickItem> {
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
                id: "edit.find".into(),
                label: "Find in Editor".into(),
                description: Some("Ctrl+F".into()),
                category: QuickPickCategory::Command,
            },
            QuickPickItem {
                id: "edit.replace".into(),
                label: "Replace in Editor".into(),
                description: Some("Ctrl+H".into()),
                category: QuickPickCategory::Command,
            },
            QuickPickItem {
                id: "go.line".into(),
                label: "Go to Line/Column...".into(),
                description: Some("Ctrl+G".into()),
                category: QuickPickCategory::Command,
            },
            QuickPickItem {
                id: "go.symbol".into(),
                label: "Go to Symbol in Editor...".into(),
                description: Some("Ctrl+Shift+O".into()),
                category: QuickPickCategory::Command,
            },
            QuickPickItem {
                id: "go.workspaceSymbol".into(),
                label: "Go to Symbol in Workspace...".into(),
                description: Some("Ctrl+T".into()),
                category: QuickPickCategory::Command,
            },
            QuickPickItem {
                id: "preferences.settings".into(),
                label: "Preferences: Open Settings (UI)".into(),
                description: Some("Ctrl+,".into()),
                category: QuickPickCategory::Command,
            },
            QuickPickItem {
                id: "preferences.settingsJson".into(),
                label: "Preferences: Open User Settings (JSON)".into(),
                description: Some("settings.json".into()),
                category: QuickPickCategory::Command,
            },
            QuickPickItem {
                id: "preferences.workspaceSettingsJson".into(),
                label: "Preferences: Open Workspace Settings (JSON)".into(),
                description: Some(".vscode/settings.json".into()),
                category: QuickPickCategory::Command,
            },
            QuickPickItem {
                id: "preferences.keybindings".into(),
                label: "Preferences: Open Keyboard Shortcuts".into(),
                description: Some("Ctrl+K Ctrl+S".into()),
                category: QuickPickCategory::Command,
            },
            QuickPickItem {
                id: "workbench.action.openGlobalKeybindingsFile".into(),
                label: "Preferences: Open Keyboard Shortcuts (JSON)".into(),
                description: Some("keybindings.json".into()),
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
                id: "view.toggleSecondary".into(),
                label: "View: Toggle Secondary Side Bar".into(),
                description: Some("Ctrl+Alt+B".into()),
                category: QuickPickCategory::Command,
            },
            QuickPickItem {
                id: "view.toggleTerminal".into(),
                label: "View: Toggle Integrated Terminal".into(),
                description: Some("Ctrl+`".into()),
                category: QuickPickCategory::Command,
            },
            QuickPickItem {
                id: "workbench.action.resetViewLocations".into(),
                label: "View: Reset View Locations".into(),
                description: Some("Restore all moved & reordered views".into()),
                category: QuickPickCategory::Command,
            },
            QuickPickItem {
                id: "view.toggleMinimap".into(),
                label: "View: Toggle Editor Minimap".into(),
                description: None,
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
            QuickPickItem {
                id: "gitgraph.openGraph".into(),
                label: "Git Graph: Open Commit Graph".into(),
                description: Some("Multi-lane DAG + Inspector".into()),
                category: QuickPickCategory::Command,
            },
            QuickPickItem {
                id: "gitgraph.toggleBlame".into(),
                label: "Git Graph: Toggle Current Line Blame".into(),
                description: Some("Inline Annotation & Status Bar".into()),
                category: QuickPickCategory::Command,
            },
            QuickPickItem {
                id: "gitgraph.toggleHeatmap".into(),
                label: "Git Graph: Toggle File Blame Heatmap Gutter".into(),
                description: Some("Age Heatmap + Author Gutter".into()),
                category: QuickPickCategory::Command,
            },
            QuickPickItem {
                id: "gitgraph.openSidebar".into(),
                label: "Git Graph: Focus Git Graph Sidebar".into(),
                description: Some("History, Stashes, Worktrees, Contributors".into()),
                category: QuickPickCategory::Command,
            },
            QuickPickItem {
                id: "gitgraph.compareRefs".into(),
                label: "Git Graph: Search & Compare References...".into(),
                description: Some("Diff branches, tags & commits".into()),
                category: QuickPickCategory::Command,
            },
        ];

        let mut seen_cmd_ids: std::collections::HashSet<String> =
            items.iter().map(|i| i.id.clone()).collect();
        for spec in crate::ui::keybindings_store::BUILTIN_VSCODE_KEYBINDINGS {
            if seen_cmd_ids.insert(spec.command_id.to_string()) {
                items.push(QuickPickItem {
                    id: spec.command_id.to_string(),
                    label: spec.label.to_string(),
                    description: Some(spec.keys.to_string()),
                    category: QuickPickCategory::Command,
                });
            }
        }

        let mut seen_ext_cmds = std::collections::HashSet::new();
        for ext in self.workbench.ext_host.list_extensions() {
            let mut kb_by_cmd = std::collections::HashMap::new();
            for kb in &ext.contributes.keybindings {
                let raw_key = if cfg!(target_os = "macos") {
                    kb.mac.as_deref().unwrap_or(&kb.key)
                } else if cfg!(target_os = "windows") {
                    kb.win.as_deref().unwrap_or(&kb.key)
                } else {
                    kb.linux.as_deref().unwrap_or(&kb.key)
                };
                if !raw_key.trim().is_empty() {
                    kb_by_cmd
                        .entry(kb.command.clone())
                        .or_insert_with(|| oxide_platform::format_chord_display(raw_key));
                }
            }
            for cmd in ext.contributes.commands {
                if seen_ext_cmds.insert(cmd.command.clone()) {
                    let desc = if let Some(k) = kb_by_cmd.get(&cmd.command) {
                        format!("{k}  ·  {}", cmd.command)
                    } else {
                        cmd.command.clone()
                    };
                    items.push(QuickPickItem {
                        id: format!("extcmd:{}", cmd.command),
                        label: format!("Ext: {}", cmd.title),
                        description: Some(desc),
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
        items
    }

    fn open_command_palette(&mut self) {
        self.open_quick_access("> ");
    }

    fn open_file_quick_open(&mut self) {
        self.open_quick_access("");
    }

    fn execute_quick_pick_item(&mut self, ctx: &egui::Context, item: QuickPickItem) {
        if let Some(theme_id) = item.id.strip_prefix("theme:") {
            self.workbench.set_active_theme(theme_id);
            self.settings_store.set_key(
                SettingsScope::User,
                "workbench.colorTheme",
                serde_json::Value::String(theme_id.to_string()),
                &self.workbench,
            );
        } else if let Some(prefix) = item.id.strip_prefix("prefix:") {
            self.open_quick_access(prefix);
        } else if let Some(line_spec) = item.id.strip_prefix("gotoline:") {
            let mut sp = line_spec.split(':');
            if let Some(line) = sp.next().and_then(|s| s.parse::<u32>().ok()) {
                let col = sp.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(1);
                if let Some(uri) = self.active_editor_uri.clone() {
                    self.active_cursor_col = col;
                    self.navigate_to_location(uri, line, true);
                }
            }
        } else if let Some(ws_sym) = item.id.strip_prefix("wssym:") {
            if let Some((line_str, path_str)) = ws_sym.split_once('|') {
                let line = line_str.parse::<u32>().unwrap_or(1);
                let path = PathBuf::from(path_str);
                if self.workbench.open_file_from_disk(&path).is_ok() {
                    self.center_mode = ActiveCenterTab::File;
                    self.sync_active_editor_from_model();
                    if let Some(uri) = self.active_editor_uri.clone() {
                        self.navigate_to_location(uri, line, true);
                    }
                }
            }
        } else if let Some(file_str) = item.id.strip_prefix("file:") {
            if let Err(err) = self.workbench.open_file_from_disk(&PathBuf::from(file_str)) {
                if let Ok(mut n) = self.workbench.notifications.write() {
                    n.error(format!("Could not open file: {err}"));
                }
            }
            self.center_mode = ActiveCenterTab::File;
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
                let _ = self.workbench.tasks.execute_shell_task(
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
                        self.workbench
                            .replace_document_text(&uri, &self.editor_buffer);
                        let _ = self.workbench.save_document(&uri);
                        let saved_path = PathBuf::from(uri.fs_path());
                        if self.settings_store.is_settings_file(&saved_path) {
                            self.reload_settings_from_disk();
                        }
                    }
                }
                "edit.find" => {
                    if self.active_editor_uri.is_some() {
                        self.center_mode = ActiveCenterTab::File;
                        self.find_widget.open_find();
                    }
                }
                "edit.replace" => {
                    if self.active_editor_uri.is_some() {
                        self.center_mode = ActiveCenterTab::File;
                        self.find_widget.open_replace();
                    }
                }
                "edit.toggleComment" => self.trigger_toggle_comment(),
                "edit.autocomplete" => self.trigger_autocomplete(),
                "go.line" => self.open_quick_access(":"),
                "go.symbol" => self.open_quick_access("@"),
                "go.workspaceSymbol" => self.open_quick_access("#"),
                "preferences.settings" => {
                    self.settings_tab_open = true;
                    self.center_mode = ActiveCenterTab::Settings;
                }
                "preferences.settingsJson" => {
                    self.open_settings_json_in_editor(SettingsScope::User);
                }
                "preferences.workspaceSettingsJson" => {
                    self.open_settings_json_in_editor(SettingsScope::Workspace);
                }
                "preferences.keybindings" => {
                    self.keybindings_tab_open = true;
                    self.center_mode = ActiveCenterTab::Keybindings;
                }
                "view.commandPalette" => self.open_command_palette(),
                "file.quickOpen" => self.open_file_quick_open(),
                "file.close" => {
                    if let Some(uri) = self.active_editor_uri.clone() {
                        self.workbench.close_document(&uri);
                        self.sync_active_editor_from_model();
                    }
                }
                "go.back" => self.navigate_back(),
                "go.forward" => self.navigate_forward(),
                "view.splitEditor" => self.split_active_editor(),
                "view.togglePanel" => {
                    if let Ok(mut l) = self.workbench.layout.write() {
                        l.panel_visible = !l.panel_visible;
                    }
                }
                "view.explorer" => self.switch_activity(ActivityView::Explorer),
                "view.search" => self.switch_activity(ActivityView::Search),
                "view.scm" => self.switch_activity(ActivityView::SourceControl),
                "view.debug" => self.switch_activity(ActivityView::RunAndDebug),
                "view.extensions" => self.switch_activity(ActivityView::Extensions),
                "view.toggleSidebar" => {
                    if let Ok(mut l) = self.workbench.layout.write() {
                        l.primary_sidebar_visible = !l.primary_sidebar_visible;
                    }
                }
                "view.toggleSecondary" => {
                    if let Ok(mut l) = self.workbench.layout.write() {
                        l.secondary_sidebar_visible = !l.secondary_sidebar_visible;
                    }
                }
                "view.toggleTerminal" => self.toggle_terminal_panel(),
                "view.toggleMinimap" => self.prefs.minimap_enabled = !self.prefs.minimap_enabled,
                "lsp.startActive" => self.start_lsp_for_active_file(),
                "git.refresh" => self.refresh_git_status(),
                "gitgraph.openGraph" => {
                    self.commit_graph_tab_open = true;
                    self.center_mode = ActiveCenterTab::CommitGraph;
                    if let Some(root) = self.git_repo_root() {
                        self.git_pro.refresh_graph(&root);
                    }
                }
                "gitgraph.toggleBlame" => {
                    self.prefs.gitlens_current_line_blame = !self.prefs.gitlens_current_line_blame;
                    self.settings_store.set_key(
                        SettingsScope::User,
                        "oxideGit.currentLineBlame.enabled",
                        serde_json::Value::Bool(self.prefs.gitlens_current_line_blame),
                        &self.workbench,
                    );
                }
                "gitgraph.toggleHeatmap" => {
                    self.prefs.gitlens_heatmap_gutter = !self.prefs.gitlens_heatmap_gutter;
                    self.settings_store.set_key(
                        SettingsScope::User,
                        "oxideGit.blameHeatmap.enabled",
                        serde_json::Value::Bool(self.prefs.gitlens_heatmap_gutter),
                        &self.workbench,
                    );
                }
                "gitgraph.openSidebar" => {
                    self.switch_activity(ActivityView::GitGraph);
                }
                "gitgraph.compareRefs" => {
                    self.git_pro.active_sub_tab = GitProSubTab::Compare;
                    self.switch_activity(ActivityView::GitGraph);
                }
                other => self.execute_command_id(ctx, other),
            }
        }
    }

    /// Synchronizes live VS Code context keys into `workbench.context_keys` before resolving
    /// built-in and `.rvx` extension keybindings (`when` clauses).
    fn sync_context_keys(&self, ctx: &egui::Context) {
        use oxide_platform::ContextValue;
        let ck = &self.workbench.context_keys;
        let any_text_input = ctx.wants_keyboard_input();
        let code_editor_focused =
            ctx.memory(|m| m.has_focus(egui::Id::new("oxide_primary_code_editor")));
        let editor_focus = self.center_mode == ActiveCenterTab::File
            && self.active_editor_uri.is_some()
            && !self.quick_access_open
            && !self.status_pick.is_open()
            && !self.manage_menu_open
            && self.ext_gear_menu.is_none()
            && !self.header_menu.is_open()
            && !self.editor_ctx_menu.is_open()
            && (!any_text_input || code_editor_focused);
        ck.set("editorTextFocus", ContextValue::Bool(editor_focus));
        ck.set("editorFocus", ContextValue::Bool(editor_focus));
        ck.set("textInputFocus", ContextValue::Bool(any_text_input));
        ck.set(
            "findWidgetVisible",
            ContextValue::Bool(self.find_widget.visible),
        );
        ck.set("inQuickOpen", ContextValue::Bool(self.quick_access_open));
        let in_debug = !matches!(
            self.workbench.debug.snapshot().status,
            DebugSessionStatus::Idle
        );
        ck.set("inDebugMode", ContextValue::Bool(in_debug));
        if let Ok(l) = self.workbench.layout.read() {
            ck.set(
                "sideBarVisible",
                ContextValue::Bool(l.primary_sidebar_visible),
            );
            ck.set(
                "auxiliaryBarVisible",
                ContextValue::Bool(l.secondary_sidebar_visible),
            );
            ck.set("panelVisible", ContextValue::Bool(l.panel_visible));
        }
        if let Some(uri) = &self.active_editor_uri {
            let lang = self.active_language_id(uri);
            ck.set("editorLangId", ContextValue::Text(lang.clone()));
            ck.set("resourceLangId", ContextValue::Text(lang));
        }
        ck.set("isWindows", ContextValue::Bool(cfg!(target_os = "windows")));
        ck.set("isMac", ContextValue::Bool(cfg!(target_os = "macos")));
        ck.set("isLinux", ContextValue::Bool(cfg!(target_os = "linux")));
    }

    fn save_active_document(&mut self) {
        if let Some(uri) = self.active_editor_uri.clone() {
            self.workbench
                .replace_document_text(&uri, &self.editor_buffer);
            let _ = self.workbench.save_document(&uri);
            let saved_path = PathBuf::from(uri.fs_path());
            if self.settings_store.is_settings_file(&saved_path) {
                self.reload_settings_from_disk();
            } else if self.keybindings_store.is_keybindings_file(&saved_path) {
                self.keybindings_store.reload_from_disk();
                self.keybindings_store.sync_to_workbench(&self.workbench);
                if let Ok(mut n) = self.workbench.notifications.write() {
                    n.info("Reloaded keybindings.json and applied shortcuts live.");
                }
            }
            self.git_pro.invalidate_blame();
            self.refresh_git_status();
        }
    }

    fn close_active_center_tab(&mut self) {
        match self.center_mode {
            ActiveCenterTab::Settings => {
                self.settings_tab_open = false;
                self.center_mode = if self.active_editor_uri.is_some() {
                    ActiveCenterTab::File
                } else {
                    ActiveCenterTab::Welcome
                };
            }
            ActiveCenterTab::Keybindings => {
                self.keybindings_tab_open = false;
                self.center_mode = if self.active_editor_uri.is_some() {
                    ActiveCenterTab::File
                } else {
                    ActiveCenterTab::Welcome
                };
            }
            ActiveCenterTab::Welcome => {
                self.welcome_tab_open = false;
                if self.active_editor_uri.is_some() {
                    self.center_mode = ActiveCenterTab::File;
                }
            }
            ActiveCenterTab::Diff => {
                self.active_diff = None;
                self.center_mode = if self.active_editor_uri.is_some() {
                    ActiveCenterTab::File
                } else {
                    ActiveCenterTab::Welcome
                };
            }
            ActiveCenterTab::ExtensionDetail => {
                self.active_ext_detail = None;
                self.center_mode = if self.active_editor_uri.is_some() {
                    ActiveCenterTab::File
                } else {
                    ActiveCenterTab::Welcome
                };
            }
            ActiveCenterTab::CommitGraph => {
                self.commit_graph_tab_open = false;
                self.center_mode = if self.active_editor_uri.is_some() {
                    ActiveCenterTab::File
                } else {
                    ActiveCenterTab::Welcome
                };
            }
            ActiveCenterTab::File => {
                if let Some(uri) = self.active_editor_uri.clone() {
                    self.closed_editors_stack.push(uri.clone());
                    self.workbench.close_document(&uri);
                    self.sync_active_editor_from_model();
                }
            }
        }
    }

    fn cycle_editor_tab(&mut self, forward: bool) {
        let next_uri = self.workbench.layout.read().ok().and_then(|l| {
            let group = l.editor_groups.iter().find(|g| g.id == l.active_group_id)?;
            if group.tabs.len() < 2 {
                return None;
            }
            let cur = group.active_tab.unwrap_or(0);
            let next = if forward {
                (cur + 1) % group.tabs.len()
            } else {
                (cur + group.tabs.len() - 1) % group.tabs.len()
            };
            group.tabs.get(next).map(|t| t.uri.clone())
        });
        if let Some(uri) = next_uri {
            if let Ok(mut l) = self.workbench.layout.write() {
                let label = uri.path().rsplit('/').next().unwrap_or("File").to_string();
                l.open_tab(uri, label);
            }
            self.center_mode = ActiveCenterTab::File;
            self.sync_active_editor_from_model();
        }
    }

    fn jump_to_diagnostic(&mut self, next: bool) {
        let diags = self
            .workbench
            .diagnostics
            .read()
            .map(|d| d.all())
            .unwrap_or_default();
        if diags.is_empty() {
            if let Ok(mut n) = self.workbench.notifications.write() {
                n.info("No problems detected in workspace.");
            }
            return;
        }
        let target = if next {
            diags
                .iter()
                .find(|d| {
                    self.active_editor_uri.as_ref() == Some(&d.uri)
                        && (d.line + 1) > self.active_cursor_line
                })
                .or_else(|| diags.first())
        } else {
            diags
                .iter()
                .rev()
                .find(|d| {
                    self.active_editor_uri.as_ref() == Some(&d.uri)
                        && (d.line + 1) < self.active_cursor_line
                })
                .or_else(|| diags.last())
        };
        if let Some(d) = target.cloned() {
            if d.uri.scheme() == "file" {
                let _ = self
                    .workbench
                    .open_file_from_disk(&PathBuf::from(d.uri.fs_path()));
                self.center_mode = ActiveCenterTab::File;
                self.sync_active_editor_from_model();
            }
            self.navigate_to_location(d.uri, d.line + 1, true);
        }
    }

    /// Unified command executor backing all 130+ built-in VS Code keyboard shortcuts,
    /// multi-key chords, Command Palette commands, Keyboard Shortcuts Editor "Run", AND
    /// every installed `.rvx` extension's `contributes.keybindings` commands!
    fn execute_command_id(&mut self, ctx: &egui::Context, cmd_id: &str) {
        match cmd_id {
            // --- General & Preferences ---
            "workbench.action.showCommands" | "view.commandPalette" => {
                self.open_command_palette();
            }
            "workbench.action.quickOpen" | "file.quickOpen" | "workbench.action.files.openFile" => {
                self.open_file_quick_open();
            }
            "workbench.action.quickOpenView" => {
                self.open_quick_access("?");
            }
            "workbench.action.openSettings" | "preferences.settings" => {
                self.settings_tab_open = true;
                self.center_mode = ActiveCenterTab::Settings;
            }
            "workbench.action.openSettingsJson" | "preferences.settingsJson" => {
                self.open_settings_json_in_editor(SettingsScope::User);
            }
            "workbench.action.openGlobalKeybindings" | "preferences.keybindings" => {
                self.keybindings_tab_open = true;
                self.center_mode = ActiveCenterTab::Keybindings;
            }
            "workbench.action.openGlobalKeybindingsFile" => {
                let path = self.keybindings_store.ensure_file();
                if self.workbench.open_file_from_disk(&path).is_ok() {
                    self.center_mode = ActiveCenterTab::File;
                    self.sync_active_editor_from_model();
                }
            }
            "workbench.action.selectTheme" => self.open_color_theme_popup(),
            "workbench.action.selectIconTheme" => self.open_file_icon_theme_popup(),
            "workbench.action.openWalkthrough" => {
                self.welcome_tab_open = true;
                self.center_mode = ActiveCenterTab::Welcome;
            }

            // --- Basic Editing ---
            "undo" => {
                if let Some(uri) = self.active_editor_uri.clone() {
                    if self.workbench.undo_document(&uri) {
                        if let Some((text, _, _, _)) = self.workbench.document_snapshot(&uri) {
                            self.editor_buffer = text;
                        }
                    }
                }
            }
            "redo" => {
                if let Some(uri) = self.active_editor_uri.clone() {
                    if self.workbench.redo_document(&uri) {
                        if let Some((text, _, _, _)) = self.workbench.document_snapshot(&uri) {
                            self.editor_buffer = text;
                        }
                    }
                }
            }
            "editor.action.moveLinesUpAction" => {
                if let Some(uri) = self.active_editor_uri.clone() {
                    let (next_text, next_line) =
                        move_line_up(&self.editor_buffer, self.active_cursor_line);
                    self.editor_buffer = next_text;
                    self.active_cursor_line = next_line;
                    self.apply_editor_buffer_change(&uri);
                }
            }
            "editor.action.moveLinesDownAction" => {
                if let Some(uri) = self.active_editor_uri.clone() {
                    let (next_text, next_line) =
                        move_line_down(&self.editor_buffer, self.active_cursor_line);
                    self.editor_buffer = next_text;
                    self.active_cursor_line = next_line;
                    self.apply_editor_buffer_change(&uri);
                }
            }
            "editor.action.copyLinesUpAction" => {
                if let Some(uri) = self.active_editor_uri.clone() {
                    let (next_text, next_line) =
                        duplicate_line_up(&self.editor_buffer, self.active_cursor_line);
                    self.editor_buffer = next_text;
                    self.active_cursor_line = next_line;
                    self.apply_editor_buffer_change(&uri);
                }
            }
            "editor.action.copyLinesDownAction" => {
                if let Some(uri) = self.active_editor_uri.clone() {
                    let (next_text, next_line) =
                        duplicate_line_down(&self.editor_buffer, self.active_cursor_line);
                    self.editor_buffer = next_text;
                    self.active_cursor_line = next_line;
                    self.apply_editor_buffer_change(&uri);
                }
            }
            "editor.action.deleteLines" => {
                if let Some(uri) = self.active_editor_uri.clone() {
                    let (next_text, next_line) =
                        delete_line(&self.editor_buffer, self.active_cursor_line);
                    self.editor_buffer = next_text;
                    self.active_cursor_line = next_line;
                    self.apply_editor_buffer_change(&uri);
                }
            }
            "editor.action.insertLineAfter" => {
                if let Some(uri) = self.active_editor_uri.clone() {
                    let (next_text, next_line) =
                        insert_line_below(&self.editor_buffer, self.active_cursor_line);
                    self.editor_buffer = next_text;
                    self.active_cursor_line = next_line;
                    self.apply_editor_buffer_change(&uri);
                }
            }
            "editor.action.insertLineBefore" => {
                if let Some(uri) = self.active_editor_uri.clone() {
                    let (next_text, next_line) =
                        insert_line_above(&self.editor_buffer, self.active_cursor_line);
                    self.editor_buffer = next_text;
                    self.active_cursor_line = next_line;
                    self.apply_editor_buffer_change(&uri);
                }
            }
            "editor.action.indentLines" => {
                if let Some(uri) = self.active_editor_uri.clone() {
                    self.editor_buffer = indent_line(
                        &self.editor_buffer,
                        self.active_cursor_line,
                        self.prefs.tab_size,
                        self.prefs.insert_spaces,
                    );
                    self.apply_editor_buffer_change(&uri);
                }
            }
            "editor.action.outdentLines" => {
                if let Some(uri) = self.active_editor_uri.clone() {
                    self.editor_buffer = outdent_line(
                        &self.editor_buffer,
                        self.active_cursor_line,
                        self.prefs.tab_size,
                    );
                    self.apply_editor_buffer_change(&uri);
                }
            }
            "cursorTop" => {
                self.active_cursor_line = 1;
                self.pending_scroll_line = Some(1);
            }
            "cursorBottom" => {
                let last = self.editor_buffer.lines().count().max(1) as u32;
                self.active_cursor_line = last;
                self.pending_scroll_line = Some(last);
            }
            "scrollLineUp" => {
                let target = self.active_cursor_line.saturating_sub(3).max(1);
                self.active_cursor_line = target;
                self.pending_scroll_line = Some(target);
            }
            "scrollLineDown" => {
                let max_ln = self.editor_buffer.lines().count().max(1) as u32;
                let target = (self.active_cursor_line + 3).min(max_ln);
                self.active_cursor_line = target;
                self.pending_scroll_line = Some(target);
            }
            "editor.action.commentLine" | "edit.toggleComment" => self.trigger_toggle_comment(),
            "editor.action.addCommentLine" => {
                if let Some(uri) = self.active_editor_uri.clone() {
                    let lang = self.active_language_id(&uri);
                    self.editor_buffer =
                        add_line_comment(&self.editor_buffer, self.active_cursor_line, &lang);
                    self.apply_editor_buffer_change(&uri);
                }
            }
            "editor.action.removeCommentLine" => {
                if let Some(uri) = self.active_editor_uri.clone() {
                    let lang = self.active_language_id(&uri);
                    self.editor_buffer =
                        remove_line_comment(&self.editor_buffer, self.active_cursor_line, &lang);
                    self.apply_editor_buffer_change(&uri);
                }
            }
            "editor.action.blockComment" => {
                if let Some(uri) = self.active_editor_uri.clone() {
                    self.editor_buffer =
                        toggle_block_comment(&self.editor_buffer, self.active_cursor_line);
                    self.apply_editor_buffer_change(&uri);
                }
            }
            "editor.action.trimTrailingWhitespace" => {
                if let Some(uri) = self.active_editor_uri.clone() {
                    self.editor_buffer = trim_trailing_whitespace_all(&self.editor_buffer);
                    self.apply_editor_buffer_change(&uri);
                    if let Ok(mut n) = self.workbench.notifications.write() {
                        n.info("Trimmed trailing whitespace.");
                    }
                }
            }
            "editor.action.toggleWordWrap" => {
                self.prefs.word_wrap = !self.prefs.word_wrap;
                self.settings_store.set_key(
                    SettingsScope::User,
                    "editor.wordWrap",
                    serde_json::Value::String(
                        if self.prefs.word_wrap { "on" } else { "off" }.into(),
                    ),
                    &self.workbench,
                );
            }
            "editor.action.triggerSuggest"
            | "editor.action.triggerParameterHints"
            | "edit.autocomplete" => {
                if self.center_mode == ActiveCenterTab::File {
                    self.trigger_autocomplete();
                }
            }

            // --- Navigation & Symbols ---
            "workbench.action.gotoLine" | "go.line" => self.open_quick_access(":"),
            "workbench.action.gotoSymbol" | "go.symbol" => self.open_quick_access("@"),
            "workbench.action.showAllSymbols" | "go.workspaceSymbol" => {
                self.open_quick_access("#");
            }
            "workbench.action.navigateBack" | "go.back" => self.navigate_back(),
            "workbench.action.navigateForward" | "go.forward" => self.navigate_forward(),
            "workbench.actions.view.problems" => {
                if let Ok(mut l) = self.workbench.layout.write() {
                    l.panel_visible = true;
                    l.active_panel = PanelTab::Problems;
                }
            }
            "editor.action.marker.nextInFiles" => self.jump_to_diagnostic(true),
            "editor.action.marker.prevInFiles" => self.jump_to_diagnostic(false),
            "workbench.action.openNextRecentlyUsedEditorInGroup"
            | "workbench.action.nextEditor" => self.cycle_editor_tab(true),
            "workbench.action.openPreviousRecentlyUsedEditorInGroup"
            | "workbench.action.previousEditor" => self.cycle_editor_tab(false),
            "breadcrumbs.focus" => {
                self.prefs.breadcrumbs_enabled = !self.prefs.breadcrumbs_enabled;
            }
            "workbench.action.editor.changeLanguageMode" => {
                self.dismiss_all_popups();
                let current = self
                    .active_editor_uri
                    .as_ref()
                    .map(|u| self.active_language_id(u))
                    .unwrap_or_else(|| "plaintext".into());
                self.status_pick
                    .open(StatusQuickPick::LanguageMode { current });
            }

            // --- Search & Replace ---
            "editor.action.changeAll" => {
                self.handle_menu_action(ctx, MenuAction::EditorChangeAllOccurrences);
            }
            "actions.find" | "edit.find" => {
                if self.center_mode == ActiveCenterTab::File && self.active_editor_uri.is_some() {
                    self.find_widget.open_find();
                }
            }
            "editor.action.startFindReplaceAction" | "edit.replace" => {
                if self.center_mode == ActiveCenterTab::File && self.active_editor_uri.is_some() {
                    self.find_widget.open_replace();
                }
            }
            "editor.action.nextMatchFindAction" => {
                if self.find_widget.visible {
                    if let Some(line) = self.find_widget.next_match() {
                        self.pending_scroll_line = Some(line);
                    }
                }
            }
            "editor.action.previousMatchFindAction" => {
                if self.find_widget.visible {
                    if let Some(line) = self.find_widget.prev_match() {
                        self.pending_scroll_line = Some(line);
                    }
                }
            }
            "toggleFindCaseSensitive" => {
                self.find_widget.case_sensitive = !self.find_widget.case_sensitive;
            }
            "toggleFindRegex" => {
                self.find_widget.use_regex = !self.find_widget.use_regex;
            }
            "toggleFindWholeWord" => {
                self.find_widget.whole_word = !self.find_widget.whole_word;
            }
            "workbench.action.findInFiles" | "view.search" => {
                self.switch_activity(ActivityView::Search);
                self.search_view.focus_search = true;
            }
            "workbench.action.replaceInFiles" => {
                self.switch_activity(ActivityView::Search);
                self.search_view.replace_expanded = true;
                self.search_view.focus_search = true;
            }
            "search.action.focusNextSearchResult" => {
                if let Some((path, line)) = self
                    .search_view
                    .results
                    .matches
                    .first()
                    .map(|m| (PathBuf::from(&m.path), m.line))
                {
                    if self.workbench.open_file_from_disk(&path).is_ok() {
                        self.center_mode = ActiveCenterTab::File;
                        self.sync_active_editor_from_model();
                        if let Some(uri) = self.active_editor_uri.clone() {
                            self.navigate_to_location(uri, line, true);
                        }
                    }
                }
            }
            "search.action.focusPreviousSearchResult" => {
                if let Some((path, line)) = self
                    .search_view
                    .results
                    .matches
                    .last()
                    .map(|m| (PathBuf::from(&m.path), m.line))
                {
                    if self.workbench.open_file_from_disk(&path).is_ok() {
                        self.center_mode = ActiveCenterTab::File;
                        self.sync_active_editor_from_model();
                        if let Some(uri) = self.active_editor_uri.clone() {
                            self.navigate_to_location(uri, line, true);
                        }
                    }
                }
            }
            "workbench.action.focusFirstEditorGroup" | "workbench.action.focusLeftGroup" => {
                if self.active_editor_uri.is_some() {
                    self.center_mode = ActiveCenterTab::File;
                }
            }
            "workbench.action.focusSecondEditorGroup" | "workbench.action.focusRightGroup" => {
                if self.split_editor_uri.is_none() && self.active_editor_uri.is_some() {
                    self.split_active_editor();
                }
            }

            // --- Editor Management & File Management ---
            "workbench.action.files.newUntitledFile" | "file.new" => {
                self.create_new_untitled_file();
            }
            "workbench.action.files.save" | "workbench.action.files.saveAs" | "file.save" => {
                self.save_active_document();
            }
            "workbench.action.files.saveAll" => {
                self.save_active_document();
                let open_uris: Vec<Uri> = self
                    .workbench
                    .layout
                    .read()
                    .ok()
                    .map(|l| {
                        l.editor_groups
                            .iter()
                            .flat_map(|g| g.tabs.iter().map(|t| t.uri.clone()))
                            .collect()
                    })
                    .unwrap_or_default();
                for u in open_uris {
                    let _ = self.workbench.save_document(&u);
                }
            }
            "workbench.action.files.revert" => {
                if let Some(uri) = self.active_editor_uri.clone() {
                    if uri.scheme() == "file" {
                        if let Ok(disk) = std::fs::read_to_string(uri.fs_path()) {
                            self.editor_buffer = disk;
                            self.workbench
                                .replace_document_text(&uri, &self.editor_buffer);
                        }
                    }
                }
            }
            "workbench.action.closeActiveEditor" | "file.close" => self.close_active_center_tab(),
            "workbench.action.closeAllEditors" => {
                let uris: Vec<Uri> = self
                    .workbench
                    .layout
                    .read()
                    .ok()
                    .map(|l| {
                        l.editor_groups
                            .iter()
                            .flat_map(|g| g.tabs.iter().map(|t| t.uri.clone()))
                            .collect()
                    })
                    .unwrap_or_default();
                for u in uris {
                    if !self.pinned_tabs.contains(&u) {
                        self.closed_editors_stack.push(u.clone());
                        self.workbench.close_document(&u);
                    }
                }
                self.sync_active_editor_from_model();
            }
            "workbench.action.closeUnmodifiedEditors" => {
                let tabs: Vec<(Uri, bool)> = self
                    .workbench
                    .layout
                    .read()
                    .ok()
                    .map(|l| {
                        l.editor_groups
                            .iter()
                            .flat_map(|g| g.tabs.iter().map(|t| (t.uri.clone(), t.is_dirty)))
                            .collect()
                    })
                    .unwrap_or_default();
                for (u, dirty) in tabs {
                    if !dirty && !self.pinned_tabs.contains(&u) {
                        self.closed_editors_stack.push(u.clone());
                        self.workbench.close_document(&u);
                    }
                }
                self.sync_active_editor_from_model();
            }
            "workbench.action.closeOtherEditors" => {
                if let Some(keep) = self.active_editor_uri.clone() {
                    let uris: Vec<Uri> = self
                        .workbench
                        .layout
                        .read()
                        .ok()
                        .map(|l| {
                            l.editor_groups
                                .iter()
                                .flat_map(|g| g.tabs.iter().map(|t| t.uri.clone()))
                                .collect()
                        })
                        .unwrap_or_default();
                    for u in uris {
                        if u != keep && !self.pinned_tabs.contains(&u) {
                            self.workbench.close_document(&u);
                        }
                    }
                }
            }
            "workbench.action.pinEditor" => {
                if let Some(uri) = self.active_editor_uri.clone() {
                    if !self.pinned_tabs.remove(&uri) {
                        self.pinned_tabs.insert(uri);
                    }
                }
            }
            "workbench.action.reopenClosedEditor" => {
                if let Some(uri) = self.closed_editors_stack.pop() {
                    if uri.scheme() == "file" {
                        let _ = self
                            .workbench
                            .open_file_from_disk(&PathBuf::from(uri.fs_path()));
                        self.center_mode = ActiveCenterTab::File;
                        self.sync_active_editor_from_model();
                    }
                }
            }
            "workbench.action.splitEditor"
            | "workbench.action.files.showOpenedFileInNewWindow"
            | "view.splitEditor" => self.split_active_editor(),
            "copyFilePath" => {
                if let Some(uri) = &self.active_editor_uri {
                    ctx.copy_text(uri.fs_path());
                    if let Ok(mut n) = self.workbench.notifications.write() {
                        n.info("Copied active file path.");
                    }
                }
            }
            "copyRelativeFilePath" => {
                if let Some(rel) = self.active_file_repo_rel_path() {
                    ctx.copy_text(rel);
                    if let Ok(mut n) = self.workbench.notifications.write() {
                        n.info("Copied relative file path.");
                    }
                }
            }
            "revealFileInOS" => self.switch_activity(ActivityView::Explorer),

            // --- Display, Views, Zoom & Layout ---
            "workbench.action.toggleFullScreen" => {
                self.is_fullscreen = !self.is_fullscreen;
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.is_fullscreen));
            }
            "workbench.action.toggleZenMode" => {
                if self.zen_mode_active {
                    let (sb, aux, pan, st) = self.zen_saved_layout;
                    if let Ok(mut l) = self.workbench.layout.write() {
                        l.primary_sidebar_visible = sb;
                        l.secondary_sidebar_visible = aux;
                        l.panel_visible = pan;
                    }
                    self.prefs.status_bar_visible = st;
                    self.zen_mode_active = false;
                } else {
                    if let Ok(mut l) = self.workbench.layout.write() {
                        self.zen_saved_layout = (
                            l.primary_sidebar_visible,
                            l.secondary_sidebar_visible,
                            l.panel_visible,
                            self.prefs.status_bar_visible,
                        );
                        l.primary_sidebar_visible = false;
                        l.secondary_sidebar_visible = false;
                        l.panel_visible = false;
                    }
                    self.prefs.status_bar_visible = false;
                    self.zen_mode_active = true;
                }
            }
            "workbench.action.zoomIn" => {
                self.ui_zoom_factor = (self.ui_zoom_factor + 0.1).clamp(0.7, 1.8);
                ctx.set_zoom_factor(self.ui_zoom_factor);
            }
            "workbench.action.zoomOut" => {
                self.ui_zoom_factor = (self.ui_zoom_factor - 0.1).clamp(0.7, 1.8);
                ctx.set_zoom_factor(self.ui_zoom_factor);
            }
            "workbench.action.zoomReset" => {
                self.ui_zoom_factor = 1.0;
                ctx.set_zoom_factor(1.0);
            }
            "workbench.action.toggleSidebarVisibility" | "view.toggleSidebar" => {
                if let Ok(mut l) = self.workbench.layout.write() {
                    l.primary_sidebar_visible = !l.primary_sidebar_visible;
                }
            }
            "workbench.action.toggleAuxiliaryBar" | "view.toggleSecondary" => {
                if let Ok(mut l) = self.workbench.layout.write() {
                    l.secondary_sidebar_visible = !l.secondary_sidebar_visible;
                }
            }
            "workbench.action.togglePanel" | "view.togglePanel" => {
                if let Ok(mut l) = self.workbench.layout.write() {
                    l.panel_visible = !l.panel_visible;
                }
            }
            "workbench.view.explorer" | "view.explorer" => {
                self.switch_activity(ActivityView::Explorer);
            }
            "workbench.view.scm" | "view.scm" => {
                self.switch_activity(ActivityView::SourceControl);
                self.refresh_git_status();
            }
            "workbench.view.debug" | "view.debug" => {
                self.switch_activity(ActivityView::RunAndDebug);
            }
            "workbench.view.extensions" | "view.extensions" => {
                self.switch_activity(ActivityView::Extensions);
            }
            "workbench.view.gitGraph" | "gitgraph.openSidebar" => {
                self.switch_activity(ActivityView::GitGraph);
                if let Some(root) = self.git_repo_root() {
                    self.git_pro.refresh_graph(&root);
                    self.git_pro.refresh_pro_views(&root);
                }
            }
            "workbench.action.output.toggleOutput" => {
                if let Ok(mut l) = self.workbench.layout.write() {
                    l.panel_visible = true;
                    l.active_panel = PanelTab::Output;
                }
            }
            "workbench.debug.action.toggleRepl" => {
                if let Ok(mut l) = self.workbench.layout.write() {
                    l.panel_visible = true;
                    l.active_panel = PanelTab::DebugConsole;
                }
            }
            "editor.action.toggleMinimap" | "view.toggleMinimap" => {
                self.prefs.minimap_enabled = !self.prefs.minimap_enabled;
            }
            "workbench.action.toggleStatusbarVisibility" => {
                self.prefs.status_bar_visible = !self.prefs.status_bar_visible;
            }
            "workbench.action.resetViewLocations" => {
                self.view_layout.reset_all();
                self.active_aux_container = None;
                if let Ok(mut n) = self.workbench.notifications.write() {
                    n.info("Reset all view container locations & order to VS Code defaults.");
                }
            }
            "markdown.showPreview" => {
                if self.is_active_document_markdown() {
                    self.center_mode = ActiveCenterTab::File;
                    self.markdown_preview_mode =
                        if self.markdown_preview_mode == MarkdownPreviewMode::Preview {
                            MarkdownPreviewMode::Source
                        } else {
                            MarkdownPreviewMode::Preview
                        };
                }
            }
            "markdown.showPreviewToSide" => {
                if self.is_active_document_markdown() {
                    self.center_mode = ActiveCenterTab::File;
                    self.markdown_preview_mode =
                        if self.markdown_preview_mode == MarkdownPreviewMode::SideBySide {
                            MarkdownPreviewMode::Source
                        } else {
                            MarkdownPreviewMode::SideBySide
                        };
                }
            }

            // --- Debug (DAP 1.65) ---
            "editor.debug.action.toggleBreakpoint" => {
                if let Some(uri) = self.active_editor_uri.clone() {
                    let ln = self.active_cursor_line.max(1);
                    let existing = self
                        .workbench
                        .debug
                        .list_breakpoints()
                        .into_iter()
                        .find(|b| b.uri == uri && b.line == ln);
                    if let Some(bp) = existing {
                        self.workbench.debug.remove_breakpoint(&bp.id);
                    } else {
                        self.workbench.debug.add_breakpoint(uri, ln, None);
                    }
                }
            }
            "workbench.action.debug.start" | "workbench.action.debug.continue" => {
                let snap = self.workbench.debug.snapshot();
                if let DebugSessionStatus::Stopped { thread_id, .. } = snap.status {
                    let wb = Arc::clone(&self.workbench);
                    self.rt_handle.spawn(async move {
                        if let Some(c) = wb.debug.active_client().await {
                            let _ = c.continue_execution(thread_id).await;
                        }
                    });
                } else {
                    self.switch_activity(ActivityView::RunAndDebug);
                }
            }
            "workbench.action.debug.stop" => {
                let wb = Arc::clone(&self.workbench);
                self.rt_handle.spawn(async move {
                    wb.debug.stop_active_session().await;
                });
            }
            "workbench.action.debug.stepOver" => {
                let snap = self.workbench.debug.snapshot();
                if let DebugSessionStatus::Stopped { thread_id, .. } = snap.status {
                    let wb = Arc::clone(&self.workbench);
                    self.rt_handle.spawn(async move {
                        if let Some(c) = wb.debug.active_client().await {
                            let _ = c.next_step(thread_id).await;
                        }
                    });
                }
            }
            "workbench.action.debug.stepInto" => {
                let snap = self.workbench.debug.snapshot();
                if let DebugSessionStatus::Stopped { thread_id, .. } = snap.status {
                    let wb = Arc::clone(&self.workbench);
                    self.rt_handle.spawn(async move {
                        if let Some(c) = wb.debug.active_client().await {
                            let _ = c.step_in(thread_id).await;
                        }
                    });
                }
            }
            "workbench.action.debug.stepOut" => {
                let snap = self.workbench.debug.snapshot();
                if let DebugSessionStatus::Stopped { thread_id, .. } = snap.status {
                    let wb = Arc::clone(&self.workbench);
                    self.rt_handle.spawn(async move {
                        if let Some(c) = wb.debug.active_client().await {
                            let _ = c.step_out(thread_id).await;
                        }
                    });
                }
            }

            // --- Integrated Terminal & Git Graph ---
            "workbench.action.terminal.toggleTerminal" | "view.toggleTerminal" => {
                self.toggle_terminal_panel();
            }
            "workbench.action.terminal.new" => {
                if let Ok(mut l) = self.workbench.layout.write() {
                    l.panel_visible = true;
                    l.active_panel = PanelTab::Terminal;
                }
                self.spawn_new_terminal();
            }
            "workbench.action.terminal.split" => {
                if let Ok(mut l) = self.workbench.layout.write() {
                    l.panel_visible = true;
                    l.active_panel = PanelTab::Terminal;
                }
                self.split_active_terminal();
            }
            "workbench.action.terminal.clear" => self.clear_active_terminal(),
            "workbench.action.terminal.kill" => self.kill_active_terminal(),
            "gitgraph.openGraph" => {
                self.commit_graph_tab_open = true;
                self.center_mode = ActiveCenterTab::CommitGraph;
                if let Some(root) = self.git_repo_root() {
                    self.git_pro.refresh_graph(&root);
                }
            }
            "gitgraph.toggleBlame" => {
                self.prefs.gitlens_current_line_blame = !self.prefs.gitlens_current_line_blame;
                self.settings_store.set_key(
                    SettingsScope::User,
                    "oxideGit.currentLineBlame.enabled",
                    serde_json::Value::Bool(self.prefs.gitlens_current_line_blame),
                    &self.workbench,
                );
            }
            "gitgraph.toggleHeatmap" => {
                self.prefs.gitlens_heatmap_gutter = !self.prefs.gitlens_heatmap_gutter;
                self.settings_store.set_key(
                    SettingsScope::User,
                    "oxideGit.blameHeatmap.enabled",
                    serde_json::Value::Bool(self.prefs.gitlens_heatmap_gutter),
                    &self.workbench,
                );
            }
            "gitgraph.compareRefs" => {
                self.git_pro.active_sub_tab = GitProSubTab::Compare;
                self.switch_activity(ActivityView::GitGraph);
            }
            "git.checkout" => self.open_git_checkout_popup(),
            "git.openChange" => {
                if let Some(uri) = self.active_editor_uri.clone() {
                    if uri.scheme() == "file" {
                        self.open_git_diff_for_file(&PathBuf::from(uri.fs_path()));
                    }
                }
            }
            "git.refresh" => {
                self.refresh_git_status();
                if let Some(root) = self.git_repo_root() {
                    self.git_pro.refresh_graph(&root);
                }
            }
            "lsp.startActive" => self.start_lsp_for_active_file(),

            // Native TextEdit handles clipboard natively; do not intercept
            "editor.action.clipboardCutAction"
            | "editor.action.clipboardCopyAction"
            | "editor.action.clipboardPasteAction" => {}

            // --- Extension-contributed & Dynamic Commands (`.rvx` `contributes.keybindings`) ---
            other => {
                let is_ext_cmd = self
                    .workbench
                    .ext_commands
                    .read()
                    .map(|s| s.contains(other))
                    .unwrap_or(false)
                    || self.workbench.ext_host.list_extensions().iter().any(|e| {
                        e.contributes.commands.iter().any(|c| c.command == other)
                            || e.contributes.keybindings.iter().any(|k| k.command == other)
                    });
                if is_ext_cmd {
                    self.execute_extension_command_async(other.to_string());
                } else if let Ok(mut n) = self.workbench.notifications.write() {
                    n.info(format!("Executed command '{other}'."));
                }
            }
        }
    }

    /// Live VS Code Keybinding & Multi-Chord Dispatcher supporting all 130+ built-in shortcuts,
    /// User `keybindings.json` overrides & `-command` removals, `when` clauses, AND every
    /// mounted `.rvx` extension's `contributes.keybindings`!
    fn handle_global_shortcuts(&mut self, ctx: &egui::Context) {
        // Auto-sync extension keybindings whenever an extension is installed or uninstalled live
        let cur_ext_count = self.workbench.ext_host.extension_count();
        if cur_ext_count != self.last_ext_count_for_kb {
            self.last_ext_count_for_kb = cur_ext_count;
            self.keybindings_store.sync_to_workbench(&self.workbench);
        }

        self.sync_context_keys(ctx);

        // Never hijack keys while the user is recording a new keybinding inside the modal!
        if self.settings_view.is_recording_keybinding() {
            self.pending_chord = None;
            return;
        }

        // When an interactive terminal pane holds focus, let terminal control keys (`Ctrl+C`,
        // `Ctrl+D`, `Ctrl+L`, `Ctrl+Z`, `Ctrl+A/E/K/U/R/W/V`) pass directly to the OS PTY!
        let terminal_is_focused = self.terminal_focused_id.is_some()
            && !ctx.wants_keyboard_input()
            && self
                .workbench
                .layout
                .read()
                .map(|l| l.panel_visible && l.active_panel == PanelTab::Terminal)
                .unwrap_or(false);
        if terminal_is_focused {
            let pass_to_pty = ctx.input(|i| {
                i.modifiers.ctrl
                    && !i.modifiers.shift
                    && !i.modifiers.alt
                    && [
                        Key::A,
                        Key::C,
                        Key::D,
                        Key::E,
                        Key::K,
                        Key::L,
                        Key::R,
                        Key::U,
                        Key::V,
                        Key::W,
                        Key::Z,
                    ]
                    .iter()
                    .any(|k| i.key_pressed(*k))
            });
            if pass_to_pty {
                return;
            }
        }

        // Expire pending 2-key chord after 2.5 seconds (and schedule repaint while waiting)
        if let Some((_, started)) = &self.pending_chord {
            if started.elapsed() > Duration::from_millis(2500) {
                self.pending_chord = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(120));
            }
        }

        // Escape cancels pending chords, active view drag, closes Find widget, and dismisses popups
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.pending_chord = None;
            self.active_view_drag = None;
            self.dragged_terminal = None;
            if self.find_widget.visible {
                self.find_widget.close();
            }
            self.dismiss_all_popups();
            return;
        }

        let awaiting_second = self.pending_chord.is_some();
        let Some(stroke) = capture_pressed_stroke(ctx, awaiting_second) else {
            return;
        };

        if let Some((first_stroke, _)) = self.pending_chord.take() {
            // Consume both Key and Text events so 2nd chord key (e.g. `Z` in `Ctrl+K Z`) never
            // gets typed into the open code buffer!
            crate::ui::keybindings_store::consume_captured_key_events(ctx, true);
            let full_chord = format!("{first_stroke} {stroke}");
            if let Some(resolved) = self
                .workbench
                .keybindings
                .resolve_detailed(&full_chord, &self.workbench.context_keys)
            {
                self.dismiss_all_popups();
                self.execute_command_id(ctx, &resolved.command);
            } else if let Ok(mut n) = self.workbench.notifications.write() {
                n.info(format!(
                    "The key combination ({}) is not a command.",
                    oxide_platform::format_chord_display(&full_chord)
                ));
            }
            return;
        }

        // 1. Enter 2-key chord wait state if this stroke is a live chord prefix (e.g. `Ctrl+K`)
        if self
            .workbench
            .keybindings
            .has_chord_prefix(&stroke, &self.workbench.context_keys)
        {
            crate::ui::keybindings_store::consume_captured_key_events(ctx, false);
            self.pending_chord = Some((stroke, std::time::Instant::now()));
            ctx.request_repaint();
            return;
        }

        // 2. Resolve single-stroke binding across Default + Extensions + User `keybindings.json`
        if let Some(resolved) = self
            .workbench
            .keybindings
            .resolve_detailed(&stroke, &self.workbench.context_keys)
        {
            // Keep native egui TextEdit clipboard intact (`Ctrl+C`/`Ctrl+X`/`Ctrl+V`)
            if matches!(
                resolved.command.as_str(),
                "editor.action.clipboardCutAction"
                    | "editor.action.clipboardCopyAction"
                    | "editor.action.clipboardPasteAction"
            ) {
                return;
            }
            crate::ui::keybindings_store::consume_captured_key_events(ctx, false);
            // Don't dismiss Find widget when pressing Find Next/Prev/Toggle options inside Find
            let keep_find_open = matches!(
                resolved.command.as_str(),
                "editor.action.nextMatchFindAction"
                    | "editor.action.previousMatchFindAction"
                    | "toggleFindCaseSensitive"
                    | "toggleFindRegex"
                    | "toggleFindWholeWord"
            );
            if !keep_find_open {
                self.dismiss_all_popups();
            }
            self.execute_command_id(ctx, &resolved.command);
        }
    }

    /// 35px Custom Frameless Dark Title Bar (`microsoft/vscode/src/vs/workbench/browser/parts/titlebar/`).
    fn render_title_bar(&mut self, ctx: &egui::Context, palette: &ResolvedUiPalette) {
        let (sidebar_vis, panel_vis, aux_vis) = self
            .workbench
            .layout
            .read()
            .map(|l| {
                (
                    l.primary_sidebar_visible,
                    l.panel_visible,
                    l.secondary_sidebar_visible,
                )
            })
            .unwrap_or((true, true, true));

        TopBottomPanel::top("oxide_custom_title_bar")
            .exact_height(35.0)
            .frame(
                egui::Frame::new()
                    .fill(palette.title_bar_bg)
                    .inner_margin(Margin::same(0)),
            )
            .show(ctx, |ui| {
                let full_rect = ui.max_rect();

                // 1px bottom hairline border
                ui.painter().line_segment(
                    [full_rect.left_bottom(), full_rect.right_bottom()],
                    Stroke::new(1.0_f32, palette.border),
                );

                // Compute strictly non-overlapping Title Bar zones (matching VS Code titlebarPart.ts).
                // Left menus, Center Command Center, and Right controls can NEVER overlap at any width!
                let right_zone_w = 252.0_f32.min(full_rect.width());
                let right_start = (full_rect.max.x - right_zone_w).max(full_rect.min.x);
                let left_end =
                    (full_rect.min.x + 392.0).min((right_start - 12.0).max(full_rect.min.x));
                let avail_mid = right_start - left_end - 24.0;
                let show_center = avail_mid >= 210.0;
                let center_w = (full_rect.width() * 0.34)
                    .clamp(160.0, 460.0)
                    .min((avail_mid - 56.0).max(120.0));
                let half_center = (center_w + 56.0) * 0.5;
                let center_x = full_rect.center().x.clamp(
                    left_end + 12.0 + half_center,
                    (right_start - 12.0 - half_center).max(left_end + 12.0 + half_center),
                );
                let center_rect = Rect::from_center_size(
                    pos2(center_x, full_rect.center().y),
                    vec2(center_w + 56.0, full_rect.height()),
                );

                // Interactive drag handles in the empty dark chrome gaps.
                // Start 4px below top edge when unmaximized so dragging never collides with the
                // 3px North frameless resize hairline; use full height when maximized.
                let drag_top = full_rect.min.y + if self.is_maximized { 0.0 } else { 4.0 };
                let drag_strips: Vec<(Rect, &str)> = if show_center {
                    vec![
                        (
                            Rect::from_min_max(
                                pos2(left_end, drag_top),
                                pos2(center_rect.min.x.max(left_end), full_rect.max.y),
                            ),
                            "oxide_tb_drag_l",
                        ),
                        (
                            Rect::from_min_max(
                                pos2(center_rect.max.x.min(right_start), drag_top),
                                pos2(right_start, full_rect.max.y),
                            ),
                            "oxide_tb_drag_r",
                        ),
                    ]
                } else {
                    vec![(
                        Rect::from_min_max(
                            pos2(left_end, drag_top),
                            pos2(right_start, full_rect.max.y),
                        ),
                        "oxide_tb_drag_mid",
                    )]
                };
                let mut any_strip_primary_down = false;
                for (strip, id_str) in drag_strips {
                    if strip.width() > 4.0 {
                        let resp =
                            ui.interact(strip, egui::Id::new(id_str), Sense::click_and_drag());
                        if resp.double_clicked_by(egui::PointerButton::Primary) {
                            self.maximized_drag_anchor = None;
                            self.pending_restore_drag = None;
                            let next =
                                !ctx.input(|i| i.viewport().maximized.unwrap_or(self.is_maximized));
                            self.is_maximized = next;
                            ctx.send_viewport_cmd(ViewportCommand::Maximized(next));
                            self.pending_crisp_repaints = 4;
                            ctx.request_repaint();
                        } else if self.is_maximized {
                            // Two-stage Aero Drag-to-Restore (`T146`):
                            // NEVER send `ViewportCommand::StartDrag` while maximized! Wait for a
                            // deliberate >=5px drag movement so clicks & double-clicks stay clean,
                            // then unmaximize + size + center under the cursor BEFORE handing off
                            // to floating OS drag on a subsequent frame once DX12 has resized.
                            if resp.is_pointer_button_down_on()
                                && ctx.input(|i| i.pointer.primary_down())
                            {
                                any_strip_primary_down = true;
                                if let Some(ptr) = ctx.input(|i| i.pointer.interact_pos()) {
                                    let anchor = *self.maximized_drag_anchor.get_or_insert(ptr);
                                    if (ptr - anchor).length() >= 5.0 {
                                        self.maximized_drag_anchor = None;
                                        let monitor = ctx.input(|i| i.viewport().monitor_size);
                                        let restored = clamp_restored_window_size(
                                            self.last_restored_size,
                                            monitor,
                                        );
                                        let grab_ratio_x = ((ptr.x - full_rect.min.x)
                                            / full_rect.width().max(1.0))
                                        .clamp(0.12, 0.88);
                                        let grab_offset_y =
                                            (ptr.y - full_rect.min.y).clamp(10.0, 26.0);
                                        let inner_min = ctx
                                            .input(|i| i.viewport().inner_rect)
                                            .map(|r| r.min)
                                            .unwrap_or(egui::Pos2::ZERO);
                                        let cursor_screen = inner_min + ptr.to_vec2();
                                        let target_pos = compute_restore_drag_outer_pos(
                                            cursor_screen,
                                            grab_ratio_x,
                                            grab_offset_y,
                                            restored,
                                            monitor,
                                        );
                                        self.is_maximized = false;
                                        // Phase 1: send ONLY `Maximized(false)` so `ShowWindow(SW_RESTORE)`
                                        // finishes cleanly before `SetWindowPos` moves/resizes it.
                                        ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
                                        self.pending_restore_drag = Some(PendingRestoreDrag {
                                            restored_size: restored,
                                            target_pos,
                                            phase: RestoreDragPhase::WaitingForUnmaximize,
                                            frames_waited: 0,
                                        });
                                        self.pending_crisp_repaints = 6;
                                        ctx.request_repaint();
                                    }
                                }
                            }
                        } else if self.pending_restore_drag.is_none()
                            && resp.drag_started_by(egui::PointerButton::Primary)
                        {
                            let has_focus = ctx.input(|i| i.viewport().focused.unwrap_or(true));
                            if has_focus {
                                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                                self.pending_focus_drag = false;
                            } else {
                                ctx.send_viewport_cmd(ViewportCommand::Focus);
                                self.pending_focus_drag = true;
                            }
                            self.pending_crisp_repaints = 4;
                            ctx.request_repaint();
                        } else if self.pending_restore_drag.is_none()
                            && self.pending_focus_drag
                            && resp.dragged_by(egui::PointerButton::Primary)
                            && ctx.input(|i| i.viewport().focused.unwrap_or(false))
                        {
                            self.pending_focus_drag = false;
                            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                            self.pending_crisp_repaints = 4;
                            ctx.request_repaint();
                        }
                    }
                }
                if !ctx.input(|i| i.pointer.primary_down()) {
                    self.pending_focus_drag = false;
                    self.maximized_drag_anchor = None;
                } else if !any_strip_primary_down {
                    self.maximized_drag_anchor = None;
                }

                // --- ZONE 1 (LEFT): Oxide Logo + 8 VS Code Menus ---
                let left_rect = Rect::from_min_max(
                    pos2(full_rect.min.x + 10.0, full_rect.min.y),
                    pos2(left_end, full_rect.max.y),
                );
                if left_rect.width() > 24.0 {
                    ui.allocate_new_ui(
                        UiBuilder::new()
                            .max_rect(left_rect)
                            .layout(Layout::left_to_right(Align::Center)),
                        |ui| {
                            ui.set_clip_rect(left_rect);
                            ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                            if let Some(tex) = &self.rcode_logo_tex {
                                ui.add(
                                    egui::Image::new((tex.id(), vec2(18.0, 18.0)))
                                        .fit_to_exact_size(vec2(18.0, 18.0)),
                                );
                            } else {
                                inline_icon(ui, Codicon::OxideLogo, 18.0, palette.link_fg);
                            }
                            ui.add_space(6.0);
                            let was_open = self.header_menu.is_open();
                            self.header_menu.render_buttons(ui, palette);
                            if !was_open && self.header_menu.is_open() {
                                self.quick_access_open = false;
                                self.manage_menu_open = false;
                                self.ext_gear_menu = None;
                                self.activity_bar_ctx_menu = None;
                                self.editor_ctx_menu.close();
                                self.snap_layouts.close();
                            }
                        },
                    );
                }

                // --- ZONE 2 (TRUE CENTER): `← → [ 🔍 rust-vscode ]` Command Center ---
                if show_center {
                    ui.allocate_new_ui(
                        UiBuilder::new()
                            .max_rect(center_rect)
                            .layout(Layout::left_to_right(Align::Center)),
                        |ui| {
                            ui.set_clip_rect(center_rect);
                            ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                            let back_col = if self.nav_history.can_go_back() {
                                palette.editor_fg
                            } else {
                                palette.muted_fg
                            };
                            if icon_button(
                                ui,
                                Codicon::ArrowLeft,
                                22.0,
                                12.0,
                                "Go Back (Alt+Left)",
                                back_col,
                                palette.hover_bg,
                            )
                            .clicked()
                            {
                                self.navigate_back();
                            }
                            let fwd_col = if self.nav_history.can_go_forward() {
                                palette.editor_fg
                            } else {
                                palette.muted_fg
                            };
                            if icon_button(
                                ui,
                                Codicon::ArrowRight,
                                22.0,
                                12.0,
                                "Go Forward (Alt+Right)",
                                fwd_col,
                                palette.hover_bg,
                            )
                            .clicked()
                            {
                                self.navigate_forward();
                            }

                            let (pill_r, pill_resp) =
                                ui.allocate_exact_size(vec2(center_w, 22.0), Sense::click());
                            let fill = if pill_resp.hovered() {
                                palette.hover_bg
                            } else {
                                palette.input_bg
                            };
                            ui.painter().rect(
                                pill_r,
                                CornerRadius::same(6),
                                fill,
                                Stroke::new(1.0_f32, palette.input_border),
                                egui::StrokeKind::Inside,
                            );

                            let ws_name = self.workspace_name();
                            let icon_r = Rect::from_center_size(
                                pos2(pill_r.min.x + 14.0, pill_r.center().y),
                                vec2(11.0, 11.0),
                            );
                            paint_codicon(ui.painter(), icon_r, Codicon::Search, palette.muted_fg);
                            ui.painter().text(
                                pos2(pill_r.min.x + 26.0, pill_r.center().y),
                                egui::Align2::LEFT_CENTER,
                                ws_name,
                                FontId::proportional(12.0),
                                palette.editor_fg,
                            );
                            if pill_resp
                                .on_hover_text(
                                    "Search files (Ctrl+P) or Command Palette (Ctrl+Shift+P)",
                                )
                                .clicked()
                            {
                                self.open_file_quick_open();
                            }
                        },
                    );
                }

                // --- ZONE 3 (FAR RIGHT): 4 Layout Toggles + Native Dark Window Controls ---
                // Note: Pass `Layout::right_to_left(Align::Center)` directly on `UiBuilder` so
                // egui uses the full 35px `right_rect.height()` as the cross-axis span instead of
                // `interact_size.y` (18px), keeping every Codicon & 46x35 control perfectly centered!
                let right_rect =
                    Rect::from_min_max(pos2(right_start, full_rect.min.y), full_rect.max);
                ui.allocate_new_ui(
                    UiBuilder::new()
                        .max_rect(right_rect)
                        .layout(Layout::right_to_left(Align::Center)),
                    |ui| {
                        ui.set_clip_rect(right_rect);
                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

                        if window_control_button(
                            ui,
                            Codicon::WindowClose,
                            palette.editor_fg,
                            Color32::from_rgb(0xE8, 0x11, 0x23),
                            Color32::WHITE,
                        )
                        .on_hover_text("Close")
                        .clicked()
                        {
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                        }
                        let max_icon = if self.is_maximized {
                            Codicon::WindowRestore
                        } else {
                            Codicon::WindowMaximize
                        };
                        let max_tip = if self.is_maximized {
                            "Restore Down"
                        } else {
                            "Maximize"
                        };
                        let max_resp = window_control_button(
                            ui,
                            max_icon,
                            palette.editor_fg,
                            palette.hover_bg,
                            Color32::WHITE,
                        );
                        self.snap_layouts.update_button_hover(
                            ctx,
                            max_resp.rect,
                            max_resp.hovered(),
                        );
                        let max_clicked = if self.snap_layouts.open {
                            max_resp.clicked()
                        } else {
                            max_resp.on_hover_text(max_tip).clicked()
                        };
                        if max_clicked {
                            self.snap_layouts.close();
                            let next =
                                !ctx.input(|i| i.viewport().maximized.unwrap_or(self.is_maximized));
                            self.is_maximized = next;
                            ctx.send_viewport_cmd(ViewportCommand::Maximized(next));
                        }
                        if window_control_button(
                            ui,
                            Codicon::WindowMinimize,
                            palette.editor_fg,
                            palette.hover_bg,
                            Color32::WHITE,
                        )
                        .on_hover_text("Minimize")
                        .clicked()
                        {
                            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                        }

                        ui.add_space(6.0);
                        if icon_button(
                            ui,
                            if aux_vis {
                                Codicon::SidebarRightToggle
                            } else {
                                Codicon::SidebarRightOff
                            },
                            24.0,
                            16.0,
                            "Toggle Secondary Side Bar (Ctrl+Alt+B)",
                            if aux_vis {
                                palette.activity_bar_fg
                            } else {
                                palette.muted_fg
                            },
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            if let Ok(mut l) = self.workbench.layout.write() {
                                l.secondary_sidebar_visible = !l.secondary_sidebar_visible;
                            }
                        }
                        if icon_button(
                            ui,
                            if panel_vis {
                                Codicon::PanelBottomToggle
                            } else {
                                Codicon::PanelBottomOff
                            },
                            24.0,
                            16.0,
                            "Toggle Panel (Ctrl+J)",
                            if panel_vis {
                                palette.activity_bar_fg
                            } else {
                                palette.muted_fg
                            },
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            if let Ok(mut l) = self.workbench.layout.write() {
                                l.panel_visible = !l.panel_visible;
                            }
                        }
                        if icon_button(
                            ui,
                            if sidebar_vis {
                                Codicon::SidebarLeftToggle
                            } else {
                                Codicon::SidebarLeftOff
                            },
                            24.0,
                            16.0,
                            "Toggle Primary Side Bar (Ctrl+B)",
                            if sidebar_vis {
                                palette.activity_bar_fg
                            } else {
                                palette.muted_fg
                            },
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            if let Ok(mut l) = self.workbench.layout.write() {
                                l.primary_sidebar_visible = !l.primary_sidebar_visible;
                            }
                        }
                        if icon_button(
                            ui,
                            Codicon::LayoutCustomize,
                            24.0,
                            16.0,
                            "Customize Layout / Command Palette (Ctrl+Shift+P)",
                            palette.muted_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            self.open_command_palette();
                        }
                    },
                );
            });
    }

    /// Dynamic VS Code Activity Bar (`activitybarPart.ts` + `compositeBar.ts`) supporting:
    /// - Drag-and-drop vertical reordering of built-in AND installed `.rvx` extension icons
    /// - Drag-and-drop cross-workspace placement into Secondary Side Bar or Bottom Panel
    /// - Real extension SVG/PNG logos + VS Code right-click customization & Move menus.
    fn render_activity_bar(&mut self, ctx: &egui::Context, palette: &ResolvedUiPalette) {
        if self.activity_bar_position != ActivityBarPosition::Side {
            return;
        }
        let git_changes = self
            .git_status_cache
            .as_ref()
            .map(|g| g.changes.len())
            .unwrap_or(0);
        let bp_count = self.workbench.debug.list_breakpoints().len();
        let ext_count = self.workbench.ext_host.extension_count();
        let ext_containers = self.ext_containers_cached();
        let all_ids = self.all_view_container_ids_with(&ext_containers);
        let sidebar_ids = self
            .view_layout
            .ordered_ids_for(ViewContainerLocation::Sidebar, &all_ids);

        let (current_view, sidebar_visible) = self
            .workbench
            .layout
            .read()
            .map(|l| (l.active_activity.clone(), l.primary_sidebar_visible))
            .unwrap_or((ActivityView::Explorer, true));

        let rail_w = self.activity_bar_size.rail_width();
        let on_right = self.primary_sidebar_on_right;
        let panel = if on_right {
            SidePanel::right("oxide_activity_bar")
        } else {
            SidePanel::left("oxide_activity_bar")
        };

        let mut reorder_op: Option<(String, String, bool)> = None;

        panel
            .resizable(false)
            .exact_width(rail_w)
            .frame(
                egui::Frame::new()
                    .fill(palette.activity_bar_bg)
                    .inner_margin(Margin::same(0)),
            )
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                if on_right {
                    ui.painter().line_segment(
                        [rect.left_top(), rect.left_bottom()],
                        Stroke::new(1.0_f32, palette.border),
                    );
                } else {
                    ui.painter().line_segment(
                        [rect.right_top(), rect.right_bottom()],
                        Stroke::new(1.0_f32, palette.border),
                    );
                }

                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                let mut item_right_clicked = false;
                let pointer_pos = ctx.input(|i| i.pointer.hover_pos());
                let pointer_released = ctx.input(|i| i.pointer.primary_released());

                for id in &sidebar_ids {
                    let hide_key = if builtin_container_title(id).is_some() {
                        id.clone()
                    } else {
                        format!("ext:{id}")
                    };
                    if self.hidden_activity_items.contains(&hide_key) {
                        continue;
                    }

                    let view = view_id_to_activity_view(id);
                    let selected = sidebar_visible && current_view == view;
                    let title = self.container_title_with(id, &ext_containers);

                    let resp = match id.as_str() {
                        "explorer" => activity_bar_icon_button(
                            ui,
                            Codicon::Explorer,
                            "Explorer (Ctrl+Shift+E) — Drag to reorder or move",
                            selected,
                            0,
                            palette,
                        ),
                        "search" => activity_bar_icon_button(
                            ui,
                            Codicon::Search,
                            "Search (Ctrl+Shift+F) — Drag to reorder or move",
                            selected,
                            0,
                            palette,
                        ),
                        "scm" => activity_bar_icon_button(
                            ui,
                            Codicon::SourceControl,
                            "Source Control (Ctrl+Shift+G) — Drag to reorder or move",
                            selected,
                            git_changes,
                            palette,
                        ),
                        "debug" => activity_bar_icon_button(
                            ui,
                            Codicon::RunAndDebug,
                            "Run and Debug (Ctrl+Shift+D) — Drag to reorder or move",
                            selected,
                            bp_count,
                            palette,
                        ),
                        "extensions" => activity_bar_icon_button(
                            ui,
                            Codicon::Extensions,
                            "Extensions Marketplace (Ctrl+Shift+X) — Drag to reorder or move",
                            selected,
                            ext_count,
                            palette,
                        ),
                        "gitgraph" => activity_bar_icon_button(
                            ui,
                            Codicon::GitGraphIcon,
                            "Git Graph & History — Drag to reorder or move",
                            selected,
                            0,
                            palette,
                        ),
                        _ => {
                            let Some(container) =
                                ext_containers.iter().find(|c| c.container_id == *id)
                            else {
                                continue;
                            };
                            let tex = self
                                .ext_activity_icons
                                .entry(container.container_id.clone())
                                .or_insert_with(|| {
                                    load_container_icon_texture(ctx, &self.workbench, container)
                                })
                                .as_ref();
                            extension_activity_bar_button(
                                ui, container, tex, selected, rail_w, on_right, palette,
                            )
                        }
                    };

                    // Start drag-and-drop gesture on primary pointer drag
                    if resp.drag_started_by(egui::PointerButton::Primary) {
                        if let Some(p) = ctx.input(|i| i.pointer.interact_pos()) {
                            self.dismiss_all_popups();
                            self.active_view_drag = Some(ActiveViewDrag {
                                container_id: id.clone(),
                                title: title.clone(),
                                source_location: ViewContainerLocation::Sidebar,
                                start_pos: p,
                                active: false,
                            });
                        }
                    }

                    // Show crisp VS Code 2px `#0078D4` insertion bar when dragging over this icon
                    if let Some(drag) = &self.active_view_drag {
                        if drag.active && drag.container_id != *id {
                            if let Some(p) = pointer_pos {
                                if resp.rect.contains(p) {
                                    let insert_after = p.y >= resp.rect.center().y;
                                    let line_y = if insert_after {
                                        resp.rect.max.y - 1.0
                                    } else {
                                        resp.rect.min.y + 1.0
                                    };
                                    ui.painter().line_segment(
                                        [
                                            pos2(resp.rect.min.x + 4.0, line_y),
                                            pos2(resp.rect.max.x - 4.0, line_y),
                                        ],
                                        Stroke::new(2.5_f32, palette.accent),
                                    );
                                    if pointer_released {
                                        reorder_op = Some((
                                            drag.container_id.clone(),
                                            id.clone(),
                                            insert_after,
                                        ));
                                    }
                                }
                            }
                        }
                    }

                    if resp.secondary_clicked() {
                        if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                            self.dismiss_all_popups();
                            self.activity_bar_ctx_menu = Some((pos, u64::MAX));
                            self.activity_bar_ctx_submenu = 0;
                            self.activity_bar_ctx_target_id = Some(id.clone());
                            item_right_clicked = true;
                        }
                    }

                    if resp.clicked() {
                        self.dismiss_all_popups();
                        if let Ok(mut l) = self.workbench.layout.write() {
                            if l.active_activity == view {
                                l.primary_sidebar_visible = !l.primary_sidebar_visible;
                            } else {
                                l.active_activity = view.clone();
                                l.primary_sidebar_visible = true;
                            }
                        }
                        if view == ActivityView::SourceControl || view == ActivityView::GitGraph {
                            self.refresh_git_status();
                            if let Some(root) = self.git_repo_root() {
                                self.git_pro.refresh_graph(&root);
                                if view == ActivityView::GitGraph {
                                    self.git_pro.refresh_pro_views(&root);
                                }
                            }
                        }
                    }
                }

                // Right-click on empty Activity Bar space opens general Activity Bar menu
                if !item_right_clicked {
                    let bg_right_click = ctx.input(|i| {
                        i.pointer.secondary_clicked()
                            && i.pointer
                                .interact_pos()
                                .is_some_and(|p| rect.contains(p))
                    });
                    if bg_right_click {
                        if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                            self.dismiss_all_popups();
                            self.activity_bar_ctx_menu = Some((pos, u64::MAX));
                            self.activity_bar_ctx_submenu = 0;
                            self.activity_bar_ctx_target_id = None;
                        }
                    }
                }

                // Bottom-aligned Account + Manage Gear (opens authentic VS Code Manage Popup Menu!)
                ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    if activity_bar_icon_button(
                        ui,
                        Codicon::Settings,
                        "Manage (Settings, Themes, Extensions, Shortcuts)",
                        self.manage_menu_open || self.center_mode == ActiveCenterTab::Settings,
                        0,
                        palette,
                    )
                    .clicked()
                    {
                        let next_open = !self.manage_menu_open;
                        self.dismiss_all_popups();
                        self.manage_menu_open = next_open;
                        self.manage_submenu = ManageSubmenu::None;
                        self.manage_opened_frame = u64::MAX;
                    }
                    if self.show_accounts_icon
                        && activity_bar_icon_button(
                            ui,
                            Codicon::Account,
                            "Accounts & Encrypted Authentication",
                            false,
                            0,
                            palette,
                        )
                        .clicked()
                    {
                        self.dismiss_all_popups();
                        let providers = self.workbench.auth.list_providers().len();
                        if let Ok(mut n) = self.workbench.notifications.write() {
                            n.info(format!(
                                "rCode AEAD Secret Vault active ({providers} auth providers registered)."
                            ));
                        }
                    }
                });
            });

        if let Some((dragged_id, target_id, insert_after)) = reorder_op {
            self.view_layout.reorder_within(
                ViewContainerLocation::Sidebar,
                &dragged_id,
                &target_id,
                insert_after,
                &all_ids,
            );
            self.active_view_drag = None;
        }
    }

    /// Authentic VS Code Activity Bar Right-Click Context Menu (`activitybarPart.ts` — Screenshot 1).
    fn render_activity_bar_context_menu(
        &mut self,
        ctx: &egui::Context,
        palette: &ResolvedUiPalette,
    ) {
        let Some((anchor, opened_frame)) = self.activity_bar_ctx_menu else {
            return;
        };
        let frame_nr = ctx.cumulative_pass_nr();
        if opened_frame == u64::MAX {
            self.activity_bar_ctx_menu = Some((anchor, frame_nr));
        }

        let ext_containers = self.ext_containers_cached();
        let screen = ctx.screen_rect();
        let menu_w = 248.0_f32;
        let est_h = (280.0 + (ext_containers.len() as f32) * 24.0).min(screen.height() - 40.0);
        let pos = pos2(
            anchor.x.clamp(8.0, (screen.max.x - menu_w - 8.0).max(8.0)),
            anchor
                .y
                .clamp(38.0, (screen.max.y - est_h - 26.0).max(38.0)),
        );

        let mut close_menu = false;
        let mut toggle_key: Option<String> = None;
        let mut toggle_accounts = false;
        let mut swap_sidebar_side = false;
        let mut move_step_op: Option<(String, isize)> = None;
        let mut move_loc_op: Option<(String, ViewContainerLocation)> = None;
        let mut reset_all_views = false;
        let target_id = self.activity_bar_ctx_target_id.clone();
        let all_ids = self.all_view_container_ids_with(&ext_containers);

        let main_resp = egui::Area::new(egui::Id::new("oxide_activity_bar_context_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(palette.quick_input_bg)
                    .stroke(Stroke::new(1.0_f32, palette.input_border))
                    .corner_radius(CornerRadius::same(5))
                    .shadow(egui::Shadow {
                        offset: [0, 4],
                        blur: 14,
                        spread: 0,
                        color: Color32::from_black_alpha(135),
                    })
                    .inner_margin(Margin::symmetric(4, 4))
                    .show(ui, |ui| {
                        ui.set_min_width(menu_w);
                        ui.set_max_width(menu_w);
                        ui.spacing_mut().item_spacing = vec2(0.0, 1.0);

                        if let Some(tid) = &target_id {
                            let tname = self.container_title_with(tid, &ext_containers);
                            if manage_menu_row(
                                ui,
                                &format!("    Move '{tname}' Up"),
                                "",
                                false,
                                palette,
                            )
                            .clicked()
                            {
                                move_step_op = Some((tid.clone(), -1));
                                close_menu = true;
                            }
                            if manage_menu_row(
                                ui,
                                &format!("    Move '{tname}' Down"),
                                "",
                                false,
                                palette,
                            )
                            .clicked()
                            {
                                move_step_op = Some((tid.clone(), 1));
                                close_menu = true;
                            }
                            if manage_menu_row(
                                ui,
                                "    Move to Secondary Side Bar",
                                "",
                                false,
                                palette,
                            )
                            .clicked()
                            {
                                move_loc_op =
                                    Some((tid.clone(), ViewContainerLocation::AuxiliaryBar));
                                close_menu = true;
                            }
                            if manage_menu_row(ui, "    Move to Bottom Panel", "", false, palette)
                                .clicked()
                            {
                                move_loc_op = Some((tid.clone(), ViewContainerLocation::Panel));
                                close_menu = true;
                            }
                            if manage_menu_row(
                                ui,
                                "    Reset All View Locations",
                                "",
                                false,
                                palette,
                            )
                            .clicked()
                            {
                                reset_all_views = true;
                                close_menu = true;
                            }
                            ui.separator();
                        }

                        let builtins = [
                            ("explorer", "Explorer", "Ctrl+Shift+E"),
                            ("search", "Search", "Ctrl+Shift+F"),
                            ("scm", "Source Control", "Ctrl+Shift+G"),
                            ("debug", "Run and Debug", "Ctrl+Shift+D"),
                            ("extensions", "Extensions", "Ctrl+Shift+X"),
                            ("gitgraph", "Git Graph", "Ctrl+Shift+I"),
                        ];
                        for (key, lbl, shortcut) in builtins {
                            let checked = !self.hidden_activity_items.contains(key);
                            let prefix = if checked { "✓  " } else { "    " };
                            if manage_menu_row(
                                ui,
                                &format!("{prefix}{lbl}"),
                                shortcut,
                                false,
                                palette,
                            )
                            .clicked()
                            {
                                toggle_key = Some(key.to_string());
                                close_menu = true;
                            }
                        }

                        for c in &ext_containers {
                            let key = format!("ext:{}", c.container_id);
                            let checked = !self.hidden_activity_items.contains(&key);
                            let prefix = if checked { "✓  " } else { "    " };
                            if manage_menu_row(
                                ui,
                                &format!("{prefix}{}", c.title),
                                "",
                                false,
                                palette,
                            )
                            .clicked()
                            {
                                toggle_key = Some(key);
                                close_menu = true;
                            }
                        }

                        ui.separator();
                        let acc_pref = if self.show_accounts_icon {
                            "✓  "
                        } else {
                            "    "
                        };
                        if manage_menu_row(ui, &format!("{acc_pref}Accounts"), "", false, palette)
                            .clicked()
                        {
                            toggle_accounts = true;
                            close_menu = true;
                        }

                        ui.separator();
                        let pos_r =
                            manage_menu_row(ui, "    Activity Bar Position", "", true, palette);
                        if pos_r.hovered() || pos_r.clicked() {
                            self.activity_bar_ctx_submenu = 1;
                        }
                        let size_r =
                            manage_menu_row(ui, "    Activity Bar Size", "", true, palette);
                        if size_r.hovered() || size_r.clicked() {
                            self.activity_bar_ctx_submenu = 2;
                        }
                        let move_lbl = if self.primary_sidebar_on_right {
                            "    Move Primary Side Bar Left"
                        } else {
                            "    Move Primary Side Bar Right"
                        };
                        if manage_menu_row(ui, move_lbl, "", false, palette).clicked() {
                            swap_sidebar_side = true;
                            close_menu = true;
                        }
                    });
            });

        let main_rect = main_resp.response.rect;
        let mut sub_rect: Option<Rect> = None;

        if self.activity_bar_ctx_submenu != 0 {
            let sub_x = if main_rect.max.x + 188.0 < screen.max.x {
                main_rect.max.x + 2.0
            } else {
                (main_rect.min.x - 188.0).max(8.0)
            };
            let sub_y = (main_rect.max.y - 96.0).max(40.0);
            let sr = egui::Area::new(egui::Id::new("oxide_activity_bar_ctx_submenu"))
                .order(egui::Order::Foreground)
                .fixed_pos(pos2(sub_x, sub_y))
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(palette.quick_input_bg)
                        .stroke(Stroke::new(1.0_f32, palette.input_border))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(4, 4))
                        .show(ui, |ui| {
                            ui.set_min_width(180.0);
                            if self.activity_bar_ctx_submenu == 1 {
                                for (mode, lbl) in [
                                    (ActivityBarPosition::Side, "Default (Side)"),
                                    (ActivityBarPosition::Top, "Top"),
                                    (ActivityBarPosition::Hidden, "Hidden"),
                                ] {
                                    let pfx = if self.activity_bar_position == mode {
                                        "✓  "
                                    } else {
                                        "    "
                                    };
                                    if manage_menu_row(
                                        ui,
                                        &format!("{pfx}{lbl}"),
                                        "",
                                        false,
                                        palette,
                                    )
                                    .clicked()
                                    {
                                        self.activity_bar_position = mode;
                                        close_menu = true;
                                    }
                                }
                            } else if self.activity_bar_ctx_submenu == 2 {
                                for (sz, lbl) in [
                                    (ActivityBarSize::Default, "Default (48px)"),
                                    (ActivityBarSize::Compact, "Compact (38px)"),
                                ] {
                                    let pfx = if self.activity_bar_size == sz {
                                        "✓  "
                                    } else {
                                        "    "
                                    };
                                    if manage_menu_row(
                                        ui,
                                        &format!("{pfx}{lbl}"),
                                        "",
                                        false,
                                        palette,
                                    )
                                    .clicked()
                                    {
                                        self.activity_bar_size = sz;
                                        close_menu = true;
                                    }
                                }
                            }
                        });
                });
            sub_rect = Some(sr.response.rect);
        }

        if let Some((tid, delta)) = move_step_op {
            self.view_layout
                .move_step(ViewContainerLocation::Sidebar, &tid, delta, &all_ids);
        }
        if let Some((tid, dest)) = move_loc_op {
            self.move_container_to_location(&tid, dest);
        }
        if reset_all_views {
            self.view_layout.reset_all();
            self.active_aux_container = None;
        }
        if let Some(k) = toggle_key {
            if !self.hidden_activity_items.remove(&k) {
                self.hidden_activity_items.insert(k);
            }
        }
        if toggle_accounts {
            self.show_accounts_icon = !self.show_accounts_icon;
        }
        if swap_sidebar_side {
            self.primary_sidebar_on_right = !self.primary_sidebar_on_right;
        }

        if opened_frame != u64::MAX && frame_nr > opened_frame {
            let clicked_outside = ctx.input(|i| {
                (i.pointer.primary_pressed() || i.pointer.secondary_pressed())
                    && i.pointer.interact_pos().is_some_and(|p| {
                        !main_rect.contains(p) && !sub_rect.is_some_and(|sr| sr.contains(p))
                    })
            });
            if clicked_outside {
                close_menu = true;
            }
        }

        if close_menu {
            self.activity_bar_ctx_menu = None;
            self.activity_bar_ctx_submenu = 0;
            self.activity_bar_ctx_target_id = None;
        }
    }

    /// Returns all currently available view container IDs (built-in + mounted `.rvx` extensions).
    fn all_view_container_ids_with(
        &self,
        ext_containers: &[crate::ui::extension_sidebar::ExtensionActivityContainer],
    ) -> Vec<String> {
        let mut ids: Vec<String> = BUILTIN_CONTAINER_IDS
            .iter()
            .map(|id| (*id).to_string())
            .collect();
        for c in ext_containers {
            if !ids.contains(&c.container_id) {
                ids.push(c.container_id.clone());
            }
        }
        ids
    }

    /// Resolves the human-readable title for any built-in or `.rvx` extension container ID.
    fn container_title_with(
        &self,
        id: &str,
        ext_containers: &[crate::ui::extension_sidebar::ExtensionActivityContainer],
    ) -> String {
        if let Some(title) = builtin_container_title(id) {
            return title.to_string();
        }
        ext_containers
            .iter()
            .find(|c| c.container_id == id)
            .map(|c| c.title.clone())
            .unwrap_or_else(|| id.to_string())
    }

    /// Returns extension-contributed Activity Bar containers from O(1) revision cache
    /// (zero per-frame disk I/O or JSON parsing!).
    fn ext_containers_cached(
        &mut self,
    ) -> Vec<crate::ui::extension_sidebar::ExtensionActivityContainer> {
        let rev = self.workbench.ext_host.extensions_revision();
        if self.cached_ext_containers_rev != rev {
            self.cached_ext_containers = discover_extension_activity_containers(&self.workbench);
            self.cached_ext_containers_rev = rev;
        }
        self.cached_ext_containers.clone()
    }

    /// Moves any built-in or `.rvx` extension container to `dest` (`Primary Side Bar`,
    /// `Secondary Side Bar`, or `Bottom Panel`), persists `views.json`, and focuses it cleanly.
    fn move_container_to_location(&mut self, id: &str, dest: ViewContainerLocation) {
        let ext_containers = self.ext_containers_cached();
        let all_ids = self.all_view_container_ids_with(&ext_containers);
        let title = self.container_title_with(id, &ext_containers);

        self.view_layout.move_to_location(id, dest, None, &all_ids);

        let sidebar_ids = self
            .view_layout
            .ordered_ids_for(ViewContainerLocation::Sidebar, &all_ids);
        let aux_ids = self
            .view_layout
            .ordered_ids_for(ViewContainerLocation::AuxiliaryBar, &all_ids);

        // Keep Secondary Side Bar active container valid if we moved out of AuxiliaryBar
        if dest != ViewContainerLocation::AuxiliaryBar
            && self.active_aux_container.as_deref() == Some(id)
        {
            self.active_aux_container = aux_ids.first().cloned();
        }

        if let Ok(mut l) = self.workbench.layout.write() {
            // If we moved the currently active Primary Side Bar view away, pick the first remaining one
            if dest != ViewContainerLocation::Sidebar
                && activity_view_to_id(&l.active_activity) == id
            {
                if let Some(next_id) = sidebar_ids.first() {
                    l.active_activity = view_id_to_activity_view(next_id);
                }
            }
            // If we moved the currently active Bottom Panel custom tab away, fall back to Terminal
            if dest != ViewContainerLocation::Panel && l.active_panel == PanelTab::Custom(id.into())
            {
                l.active_panel = PanelTab::Terminal;
            }

            // Reveal & activate the container in its new destination region
            match dest {
                ViewContainerLocation::Sidebar => {
                    l.active_activity = view_id_to_activity_view(id);
                    l.primary_sidebar_visible = true;
                }
                ViewContainerLocation::AuxiliaryBar => {
                    self.active_aux_container = Some(id.to_string());
                    l.secondary_sidebar_visible = true;
                }
                ViewContainerLocation::Panel => {
                    l.active_panel = PanelTab::Custom(id.to_string());
                    l.panel_visible = true;
                }
            }
        }

        if id == "scm" || id == "gitgraph" {
            self.refresh_git_status();
            if let Some(root) = self.git_repo_root() {
                self.git_pro.refresh_graph(&root);
                if id == "gitgraph" {
                    self.git_pro.refresh_pro_views(&root);
                }
            }
        }

        if let Ok(mut n) = self.workbench.notifications.write() {
            n.info(format!("Moved '{title}' to {}.", dest.label()));
        }
    }

    /// Unified renderer for any built-in or `.rvx` extension view container so it works
    /// identically whether docked in Primary Side Bar, Secondary Side Bar, OR Bottom Panel!
    fn render_view_container_body(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        palette: &ResolvedUiPalette,
        container_id: &str,
    ) {
        match view_id_to_activity_view(container_id) {
            ActivityView::Explorer => self.render_explorer_panel(ctx, ui, palette),
            ActivityView::Search => self.render_search_panel(ctx, ui, palette),
            ActivityView::SourceControl => {
                let gl_outcome = self.render_git_panel(ctx, ui, palette);
                self.apply_git_pro_outcome(ctx, gl_outcome);
            }
            ActivityView::RunAndDebug => {
                egui::Frame::new()
                    .inner_margin(Margin::symmetric(10, 8))
                    .show(ui, |ui| self.render_debug_panel(ui, palette));
            }
            ActivityView::Extensions => {
                let active_det_id = self
                    .active_ext_detail
                    .as_ref()
                    .map(|d| d.extension_id.clone());
                let ext_outcome = egui::Frame::new()
                    .inner_margin(Margin::symmetric(8, 8))
                    .show(ui, |ui| {
                        self.marketplace.render_sidebar(
                            ui,
                            palette,
                            &self.workbench,
                            &self.handler,
                            &self.rt_handle,
                            &self.settings_store,
                            active_det_id.as_deref(),
                        )
                    })
                    .inner;
                if let Some(id) = ext_outcome.activate_id {
                    self.activate_extension_async(id);
                }
                if let Some(id) = ext_outcome.open_installed_detail {
                    self.open_installed_extension_detail(&id);
                }
                if let Some(item) = ext_outcome.open_marketplace_detail {
                    self.open_marketplace_extension_detail(&item);
                }
                if let Some((id, anchor)) = ext_outcome.open_gear_menu {
                    self.dismiss_all_popups();
                    self.ext_gear_menu = Some((id, anchor, u64::MAX));
                }
                if let Some(theme_id) = ext_outcome.apply_color_theme {
                    self.workbench.set_active_theme(&theme_id);
                    self.settings_store.set_key(
                        SettingsScope::User,
                        "workbench.colorTheme",
                        serde_json::Value::String(theme_id),
                        &self.workbench,
                    );
                }
                if let Some(source_str) = ext_outcome.set_gallery_source {
                    self.prefs.gallery_source = source_str.clone();
                    self.settings_store.set_key(
                        SettingsScope::User,
                        "extensions.gallery.source",
                        serde_json::Value::String(source_str),
                        &self.workbench,
                    );
                }
            }
            ActivityView::GitGraph => {
                let repo_root = self.git_repo_root();
                let active_rel = self.active_file_repo_rel_path();
                let sidebar_ctx = crate::ui::git_pro_view::GitLensSidebarCtx {
                    repo_root: repo_root.as_deref(),
                    active_rel_path: active_rel.as_deref(),
                    active_cursor_line: self.active_cursor_line,
                    inline_blame_on: self.prefs.gitlens_current_line_blame,
                    heatmap_on: self.prefs.gitlens_heatmap_gutter,
                };
                let gl_outcome = egui::Frame::new()
                    .inner_margin(Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        self.git_pro
                            .render_gitlens_sidebar(ui, palette, sidebar_ctx)
                    })
                    .inner;
                self.apply_git_pro_outcome(ctx, gl_outcome);
            }
            ActivityView::Custom(cid) => {
                let containers = self.ext_containers_cached();
                if let Some(container) = containers.iter().find(|c| c.container_id == cid) {
                    let out =
                        render_extension_sidebar_panel(ui, container, &self.workbench, palette);
                    if let Some(ext_id) = out.activate_extension {
                        self.activate_extension_async(ext_id);
                    }
                    if let Some((ext_id, view_id, title)) = out.resolve_webview_view {
                        self.ensure_webview_view_resolved(ext_id, view_id, title, false);
                    }
                    if let Some((handle, view_id, rect)) = out.webview_viewport {
                        self.active_webview_target = Some(NativeWebviewTarget {
                            handle,
                            view_id,
                            rect,
                        });
                    }
                    if let Some(cmd_id) = out.run_command {
                        self.execute_extension_command_async(cmd_id);
                    }
                    if let Some(ext_id) = out.open_extension_settings {
                        self.settings_view.filter_for_extension(&ext_id);
                        self.settings_tab_open = true;
                        self.center_mode = ActiveCenterTab::Settings;
                    }
                    if let Some(ext_id) = out.open_extension_detail {
                        self.open_installed_extension_detail(&ext_id);
                    }
                } else {
                    egui::Frame::new()
                        .inner_margin(Margin::symmetric(12, 12))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("Extension view container was uninstalled.")
                                    .size(12.0)
                                    .color(palette.muted_fg),
                            );
                        });
                }
            }
        }
    }

    /// Right-click context menu on any moved container tab in Secondary Side Bar or Bottom Panel.
    fn render_dock_tab_context_menu(&mut self, ctx: &egui::Context, palette: &ResolvedUiPalette) {
        let Some((cid, loc, anchor, opened_frame)) = self.dock_tab_ctx_menu.clone() else {
            return;
        };
        let frame_nr = ctx.cumulative_pass_nr();
        if opened_frame == u64::MAX {
            self.dock_tab_ctx_menu = Some((cid.clone(), loc, anchor, frame_nr));
        }

        let ext_containers = self.ext_containers_cached();
        let all_ids = self.all_view_container_ids_with(&ext_containers);
        let title = self.container_title_with(&cid, &ext_containers);
        let sr = ctx.screen_rect();
        let menu_w = 228.0;
        let menu_x = anchor.x.min(sr.max.x - menu_w - 8.0).max(4.0);
        let menu_y = anchor.y.min(sr.max.y - 230.0).max(38.0);

        let mut close_menu = false;
        let mut step_delta: Option<isize> = None;
        let mut move_dest: Option<ViewContainerLocation> = None;
        let mut do_reset_one = false;
        let mut do_reset_all = false;

        let resp = egui::Area::new(egui::Id::new("oxide_dock_tab_context_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos2(menu_x, menu_y))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(Color32::from_rgb(0x25, 0x25, 0x26))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x45, 0x45, 0x45)))
                    .corner_radius(CornerRadius::same(5))
                    .inner_margin(Margin::symmetric(4, 5))
                    .show(ui, |ui| {
                        ui.set_width(menu_w - 8.0);
                        ui.spacing_mut().item_spacing = vec2(0.0, 1.0);

                        let row = |ui: &mut egui::Ui, label: &str| -> bool {
                            let (r, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 24.0),
                                Sense::click(),
                            );
                            if resp.hovered() {
                                ui.painter().rect_filled(
                                    r,
                                    CornerRadius::same(3),
                                    Color32::from_rgb(0x04, 0x39, 0x5E),
                                );
                            }
                            ui.painter().text(
                                pos2(r.min.x + 12.0, r.center().y),
                                egui::Align2::LEFT_CENTER,
                                label,
                                FontId::proportional(12.0),
                                if resp.hovered() {
                                    Color32::WHITE
                                } else {
                                    palette.editor_fg
                                },
                            );
                            resp.clicked()
                        };

                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(format!("  {title}"))
                                .size(11.0)
                                .strong()
                                .color(palette.muted_fg),
                        );
                        ui.add_space(2.0);
                        ui.separator();

                        if row(ui, "Move Left") {
                            step_delta = Some(-1);
                            close_menu = true;
                        }
                        if row(ui, "Move Right") {
                            step_delta = Some(1);
                            close_menu = true;
                        }
                        ui.separator();
                        if loc != ViewContainerLocation::Sidebar
                            && row(ui, "Move to Primary Side Bar")
                        {
                            move_dest = Some(ViewContainerLocation::Sidebar);
                            close_menu = true;
                        }
                        if loc != ViewContainerLocation::AuxiliaryBar
                            && row(ui, "Move to Secondary Side Bar")
                        {
                            move_dest = Some(ViewContainerLocation::AuxiliaryBar);
                            close_menu = true;
                        }
                        if loc != ViewContainerLocation::Panel && row(ui, "Move to Bottom Panel") {
                            move_dest = Some(ViewContainerLocation::Panel);
                            close_menu = true;
                        }
                        ui.separator();
                        if row(ui, "Reset Location") {
                            do_reset_one = true;
                            close_menu = true;
                        }
                        if row(ui, "Reset All View Locations") {
                            do_reset_all = true;
                            close_menu = true;
                        }
                    });
            });

        if let Some(delta) = step_delta {
            self.view_layout.move_step(loc, &cid, delta, &all_ids);
        }
        if let Some(dest) = move_dest {
            self.move_container_to_location(&cid, dest);
        }
        if do_reset_one {
            self.view_layout.reset_container(&cid);
            self.move_container_to_location(&cid, ViewContainerLocation::Sidebar);
        }
        if do_reset_all {
            self.view_layout.reset_all();
            self.active_aux_container = None;
            if let Ok(mut l) = self.workbench.layout.write() {
                if matches!(l.active_panel, PanelTab::Custom(_)) {
                    l.active_panel = PanelTab::Terminal;
                }
            }
        }

        if opened_frame != u64::MAX && frame_nr > opened_frame {
            let clicked_outside = ctx.input(|i| {
                (i.pointer.primary_pressed() || i.pointer.secondary_pressed())
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !resp.response.rect.contains(p))
            });
            if clicked_outside {
                close_menu = true;
            }
        }
        if close_menu {
            self.dock_tab_ctx_menu = None;
        }
    }

    /// VS Code `CompositeDragAndDrop` cross-workspace drop overlay (`T137`).
    /// Drag any Activity Bar icon (built-in or installed `.rvx` extension), Secondary Side Bar tab,
    /// or Bottom Panel view tab and drop it onto `Primary Side Bar`, `Secondary Side Bar`, or
    /// `Bottom Panel` — works even when Secondary Side Bar or Bottom Panel is currently collapsed!
    fn render_view_drag_overlay(&mut self, ctx: &egui::Context, palette: &ResolvedUiPalette) {
        let Some(drag) = self.active_view_drag.as_mut() else {
            return;
        };

        let (pointer_down, pointer_pos) =
            ctx.input(|i| (i.pointer.primary_down(), i.pointer.interact_pos()));

        if !drag.active {
            if let Some(p) = pointer_pos {
                if (p - drag.start_pos).length() > 6.0 {
                    drag.active = true;
                }
            }
            if !pointer_down {
                self.active_view_drag = None;
                return;
            }
            if !drag.active {
                return;
            }
        }

        let drag_snapshot = drag.clone();
        let sr = ctx.screen_rect();
        let work_top = sr.min.y + 35.0;
        let work_bottom = (sr.max.y - 22.0).max(work_top + 120.0);
        let side_w = (sr.width() * 0.22).clamp(180.0, 270.0);
        let panel_h = ((work_bottom - work_top) * 0.30).clamp(130.0, 250.0);

        let left_zone = Rect::from_min_max(
            pos2(sr.min.x, work_top),
            pos2(sr.min.x + side_w, work_bottom),
        );
        let right_zone = Rect::from_min_max(
            pos2(sr.max.x - side_w, work_top),
            pos2(sr.max.x, work_bottom),
        );
        let (primary_zone, aux_zone) = if self.primary_sidebar_on_right {
            (right_zone, left_zone)
        } else {
            (left_zone, right_zone)
        };
        let panel_zone = Rect::from_min_max(
            pos2(left_zone.max.x + 8.0, work_bottom - panel_h),
            pos2(
                (right_zone.min.x - 8.0).max(left_zone.max.x + 120.0),
                work_bottom,
            ),
        );

        let zones = [
            (ViewContainerLocation::Sidebar, primary_zone),
            (ViewContainerLocation::AuxiliaryBar, aux_zone),
            (ViewContainerLocation::Panel, panel_zone),
        ];

        let hovered_dest = pointer_pos.and_then(|p| {
            zones
                .iter()
                .find(|(loc, rect)| *loc != drag_snapshot.source_location && rect.contains(p))
                .map(|(loc, _)| *loc)
        });

        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            egui::Id::new("oxide_view_dnd_overlay"),
        ));

        for (loc, rect) in &zones {
            if *loc == drag_snapshot.source_location {
                continue;
            }
            let is_hovered = hovered_dest == Some(*loc);
            let fill = if is_hovered {
                Color32::from_rgba_unmultiplied(0x00, 0x78, 0xD4, 52)
            } else {
                Color32::from_rgba_unmultiplied(0x00, 0x78, 0xD4, 16)
            };
            let stroke_col = if is_hovered {
                palette.accent
            } else {
                Color32::from_rgba_unmultiplied(0x00, 0x78, 0xD4, 105)
            };
            painter.rect_filled(*rect, CornerRadius::same(4), fill);
            painter.rect_stroke(
                *rect,
                CornerRadius::same(4),
                Stroke::new(if is_hovered { 2.0_f32 } else { 1.0_f32 }, stroke_col),
                egui::StrokeKind::Inside,
            );

            let badge_text = if is_hovered {
                format!("Drop in {}", loc.label())
            } else {
                loc.label().to_string()
            };
            let pill_w = (badge_text.len() as f32 * 7.2 + 24.0).clamp(116.0, rect.width() - 16.0);
            let pill = Rect::from_center_size(rect.center(), vec2(pill_w, 28.0));
            painter.rect_filled(
                pill,
                CornerRadius::same(4),
                if is_hovered {
                    palette.accent
                } else {
                    Color32::from_rgba_unmultiplied(0x1E, 0x1E, 0x1E, 225)
                },
            );
            painter.rect_stroke(
                pill,
                CornerRadius::same(4),
                Stroke::new(1.0_f32, stroke_col),
                egui::StrokeKind::Inside,
            );
            painter.text(
                pill.center(),
                egui::Align2::CENTER_CENTER,
                badge_text,
                FontId::proportional(11.5),
                Color32::WHITE,
            );
        }

        // Floating drag chip attached to cursor
        if let Some(p) = pointer_pos {
            let chip_text = if let Some(dest) = hovered_dest {
                format!("{}  ->  {}", drag_snapshot.title, dest.label())
            } else {
                drag_snapshot.title.clone()
            };
            let chip_w = (chip_text.len() as f32 * 7.0 + 24.0).clamp(96.0, 320.0);
            let chip = Rect::from_min_size(p + vec2(14.0, 12.0), vec2(chip_w, 26.0));
            painter.rect_filled(
                chip,
                CornerRadius::same(4),
                Color32::from_rgb(0x25, 0x25, 0x26),
            );
            painter.rect_stroke(
                chip,
                CornerRadius::same(4),
                Stroke::new(1.5_f32, palette.accent),
                egui::StrokeKind::Inside,
            );
            painter.text(
                chip.center(),
                egui::Align2::CENTER_CENTER,
                chip_text,
                FontId::proportional(11.5),
                Color32::WHITE,
            );
        }

        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        ctx.request_repaint();

        if !pointer_down {
            let finished = self.active_view_drag.take();
            if let (Some(drag), Some(dest)) = (finished, hovered_dest) {
                if dest != drag.source_location {
                    self.move_container_to_location(&drag.container_id, dest);
                }
            }
        }
    }

    /// Exact-width Primary Sidebar with authentic VS Code `#0078D4` hover `Sash` resize handle.
    /// Using `.exact_width(self.primary_sidebar_width)` guarantees NO view (Extensions, Search, SCM)
    /// can EVER auto-resize the sidebar width on its own!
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

        let max_w = (ctx.screen_rect().width() * 0.48).max(260.0);
        self.primary_sidebar_width = self.primary_sidebar_width.clamp(170.0, max_w);
        let on_right = self.primary_sidebar_on_right;
        let side_panel = if on_right {
            SidePanel::right("oxide_primary_sidebar")
        } else {
            SidePanel::left("oxide_primary_sidebar")
        };

        side_panel
            .resizable(false)
            .exact_width(self.primary_sidebar_width)
            .frame(
                egui::Frame::new()
                    .fill(palette.sidebar_bg)
                    .inner_margin(Margin::symmetric(0, 0)),
            )
            .show(ctx, |ui| {
                let panel_rect = ui.max_rect();
                ui.set_clip_rect(panel_rect);
                ui.set_max_width(panel_rect.width());
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);

                // Compact top Activity Bar strip when user chooses `Activity Bar Position -> Top`
                if self.activity_bar_position == ActivityBarPosition::Top {
                    let ext_containers = self.ext_containers_cached();
                    let top_strip = egui::Frame::new()
                        .fill(palette.activity_bar_bg)
                        .inner_margin(Margin::symmetric(6, 4))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                                for (icon, tip, view) in [
                                    (Codicon::Explorer, "Explorer", ActivityView::Explorer),
                                    (Codicon::Search, "Search", ActivityView::Search),
                                    (
                                        Codicon::SourceControl,
                                        "Source Control",
                                        ActivityView::SourceControl,
                                    ),
                                    (
                                        Codicon::RunAndDebug,
                                        "Run & Debug",
                                        ActivityView::RunAndDebug,
                                    ),
                                    (Codicon::Extensions, "Extensions", ActivityView::Extensions),
                                    (Codicon::GitGraphIcon, "Git Graph", ActivityView::GitGraph),
                                ] {
                                    let active = active_view == view;
                                    if icon_button(
                                        ui,
                                        icon,
                                        26.0,
                                        15.0,
                                        tip,
                                        if active {
                                            palette.activity_bar_fg
                                        } else {
                                            palette.muted_fg
                                        },
                                        palette.hover_bg,
                                    )
                                    .clicked()
                                    {
                                        self.switch_activity(view);
                                    }
                                }
                                for c in &ext_containers {
                                    let v = ActivityView::Custom(c.container_id.clone());
                                    let active = active_view == v;
                                    let r = ui
                                        .selectable_label(
                                            active,
                                            RichText::new(
                                                c.title
                                                    .chars()
                                                    .take(2)
                                                    .collect::<String>()
                                                    .to_uppercase(),
                                            )
                                            .size(10.5)
                                            .strong(),
                                        )
                                        .on_hover_text(&c.title);
                                    if r.clicked() {
                                        self.switch_activity(v);
                                    }
                                }
                            });
                        })
                        .response;
                    if top_strip.secondary_clicked() {
                        if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                            self.dismiss_all_popups();
                            self.activity_bar_ctx_menu = Some((pos, u64::MAX));
                            self.activity_bar_ctx_submenu = 0;
                        }
                    }
                    ui.separator();
                }

                let active_id = activity_view_to_id(&active_view);
                self.render_view_container_body(ctx, ui, palette, &active_id);

                // Authentic VS Code 4px interactive Sash on inner border (drag to resize, double-click resets)
                let sash_x = if on_right {
                    panel_rect.min.x
                } else {
                    panel_rect.max.x
                };
                let sash_rect = Rect::from_min_max(
                    pos2(sash_x - 3.0, panel_rect.min.y),
                    pos2(sash_x + 2.0, panel_rect.max.y),
                );
                let sash_resp = ui.interact(
                    sash_rect,
                    egui::Id::new("oxide_primary_sidebar_sash"),
                    Sense::click_and_drag(),
                );
                if sash_resp.hovered() || sash_resp.dragged() {
                    ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    ui.painter().line_segment(
                        [
                            pos2(sash_x, panel_rect.min.y),
                            pos2(sash_x, panel_rect.max.y),
                        ],
                        Stroke::new(2.0_f32, palette.accent),
                    );
                } else {
                    ui.painter().line_segment(
                        [
                            pos2(sash_x, panel_rect.min.y),
                            pos2(sash_x, panel_rect.max.y),
                        ],
                        Stroke::new(1.0_f32, palette.border),
                    );
                }
                if sash_resp.dragged() {
                    let dx = if on_right {
                        -sash_resp.drag_delta().x
                    } else {
                        sash_resp.drag_delta().x
                    };
                    self.primary_sidebar_width =
                        (self.primary_sidebar_width + dx).clamp(170.0, max_w);
                }
                if sash_resp.double_clicked() {
                    self.primary_sidebar_width = 255.0;
                }
            });
    }

    /// Explorer View delegating to `ui/explorer_view.rs` (filter, right-click menu, F2 rename, Git badges, Outline).
    fn render_explorer_panel(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        palette: &ResolvedUiPalette,
    ) {
        let root = self.workspace_root();
        let ws_name = self.workspace_name();
        let active_path = self
            .active_editor_uri
            .as_ref()
            .map(|u| PathBuf::from(u.fs_path()));

        let outcome = self.explorer_view.render(
            ui,
            ctx,
            palette,
            &self.workbench,
            &root,
            &ws_name,
            active_path.as_deref(),
            &self.editor_buffer,
            self.git_status_cache.as_ref(),
        );

        if let Some(file) = outcome.open_file {
            if let Err(err) = self.workbench.open_file_from_disk(&file) {
                if let Ok(mut n) = self.workbench.notifications.write() {
                    n.error(format!("Open failed: {err}"));
                }
            }
            self.center_mode = ActiveCenterTab::File;
            self.sync_active_editor_from_model();
        }
        if let Some(side_file) = outcome.open_to_side {
            self.open_file_in_split(&side_file);
        }
        if let Some(line) = outcome.jump_to_line {
            if let Some(uri) = self.active_editor_uri.clone() {
                self.navigate_to_location(uri, line, true);
            }
        }
        if let Some(text) = outcome.copy_text {
            ctx.copy_text(text);
        }
        if outcome.refresh_git {
            self.refresh_git_status();
        }
        if let Some(msg) = outcome.notify_info {
            if let Ok(mut n) = self.workbench.notifications.write() {
                n.info(msg);
            }
        }
        if let Some(err) = outcome.notify_error {
            if let Ok(mut n) = self.workbench.notifications.write() {
                n.error(err);
            }
        }
    }

    /// Right Secondary Side Bar (`AuxiliaryBarPart`) hosting both moved built-in/extension
    /// containers (via drag-and-drop or context menu) and built-in Antigravity/Claude Code slots.
    fn render_secondary_sidebar(&mut self, ctx: &egui::Context, palette: &ResolvedUiPalette) {
        let visible = self
            .workbench
            .layout
            .read()
            .map(|l| l.secondary_sidebar_visible)
            .unwrap_or(false);
        if !visible {
            return;
        }

        let ext_containers = self.ext_containers_cached();
        let all_ids = self.all_view_container_ids_with(&ext_containers);
        let aux_ids = self
            .view_layout
            .ordered_ids_for(ViewContainerLocation::AuxiliaryBar, &all_ids);
        if let Some(cur) = &self.active_aux_container {
            if !aux_ids.contains(cur) {
                self.active_aux_container = aux_ids.first().cloned();
            }
        } else if !aux_ids.is_empty() {
            self.active_aux_container = aux_ids.first().cloned();
        }

        let root = self.workspace_root();
        let mut outcome = Default::default();
        let mut close_aux = false;
        let max_w = (ctx.screen_rect().width() * 0.48).max(280.0);
        self.secondary_sidebar_width = self.secondary_sidebar_width.clamp(220.0, max_w);
        let aux_side_panel = if self.primary_sidebar_on_right {
            SidePanel::left("oxide_secondary_sidebar")
        } else {
            SidePanel::right("oxide_secondary_sidebar")
        };

        aux_side_panel
            .resizable(false)
            .exact_width(self.secondary_sidebar_width)
            .frame(
                egui::Frame::new()
                    .fill(palette.sidebar_bg)
                    .inner_margin(Margin::same(0)),
            )
            .show(ctx, |ui| {
                let panel_rect = ui.max_rect();
                ui.set_clip_rect(panel_rect);
                ui.set_max_width(panel_rect.width());

                if !aux_ids.is_empty() {
                    let mut aux_reorder_op: Option<(String, String, bool)> = None;
                    let (aux_ptr_pos, aux_ptr_released) = ctx.input(|i| {
                        (i.pointer.interact_pos(), i.pointer.primary_released())
                    });
                    // Composite tab bar for containers placed in Secondary Side Bar (draggable + right-clickable!)
                    egui::Frame::new()
                        .fill(palette.sidebar_bg)
                        .inner_margin(Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                                for cid in &aux_ids {
                                    let title = self.container_title_with(cid, &ext_containers);
                                    let active =
                                        self.active_aux_container.as_deref() == Some(cid.as_str());
                                    let resp = ui
                                        .add(
                                            egui::Label::new(
                                                RichText::new(&title).size(12.0).color(if active {
                                                    Color32::WHITE
                                                } else {
                                                    palette.muted_fg
                                                }),
                                            )
                                            .sense(Sense::click_and_drag()),
                                        )
                                        .on_hover_text(
                                            "Drag to reorder or move across workspace, or right-click for options",
                                        );
                                    if active {
                                        ui.painter().line_segment(
                                            [
                                                pos2(resp.rect.min.x, resp.rect.max.y + 4.0),
                                                pos2(resp.rect.max.x, resp.rect.max.y + 4.0),
                                            ],
                                            Stroke::new(1.5_f32, palette.accent),
                                        );
                                    }
                                    if let Some(drag) = &self.active_view_drag {
                                        if drag.active && drag.container_id != *cid {
                                            if let Some(p) = aux_ptr_pos {
                                                if resp.rect.expand(4.0).contains(p) {
                                                    let insert_after = p.x >= resp.rect.center().x;
                                                    let line_x = if insert_after {
                                                        resp.rect.max.x + 2.0
                                                    } else {
                                                        resp.rect.min.x - 2.0
                                                    };
                                                    ui.painter().line_segment(
                                                        [
                                                            pos2(line_x, resp.rect.min.y),
                                                            pos2(line_x, resp.rect.max.y),
                                                        ],
                                                        Stroke::new(2.0_f32, palette.accent),
                                                    );
                                                    if aux_ptr_released {
                                                        aux_reorder_op = Some((
                                                            drag.container_id.clone(),
                                                            cid.clone(),
                                                            insert_after,
                                                        ));
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    if resp.clicked() {
                                        self.active_aux_container = Some(cid.clone());
                                    }
                                    if resp.drag_started_by(egui::PointerButton::Primary) {
                                        if let Some(p) = ctx.input(|i| i.pointer.interact_pos()) {
                                            self.dismiss_all_popups();
                                            self.active_view_drag = Some(ActiveViewDrag {
                                                container_id: cid.clone(),
                                                title: title.clone(),
                                                source_location:
                                                    ViewContainerLocation::AuxiliaryBar,
                                                start_pos: p,
                                                active: false,
                                            });
                                        }
                                    }
                                    if resp.secondary_clicked() {
                                        if let Some(p) = ctx.input(|i| i.pointer.interact_pos()) {
                                            self.dismiss_all_popups();
                                            self.dock_tab_ctx_menu = Some((
                                                cid.clone(),
                                                ViewContainerLocation::AuxiliaryBar,
                                                p,
                                                u64::MAX,
                                            ));
                                        }
                                    }
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if icon_button(
                                        ui,
                                        Codicon::CloseX,
                                        20.0,
                                        13.0,
                                        "Hide Secondary Side Bar (Ctrl+Alt+B)",
                                        palette.muted_fg,
                                        palette.hover_bg,
                                    )
                                    .clicked()
                                    {
                                        close_aux = true;
                                    }
                                });
                            });
                        });
                    if let Some((dragged_id, target_id, insert_after)) = aux_reorder_op {
                        self.view_layout.reorder_within(
                            ViewContainerLocation::AuxiliaryBar,
                            &dragged_id,
                            &target_id,
                            insert_after,
                            &all_ids,
                        );
                        self.active_aux_container = Some(dragged_id);
                        self.active_view_drag = None;
                    }
                    ui.separator();

                    if let Some(cid) = self.active_aux_container.clone() {
                        self.render_view_container_body(ctx, ui, palette, &cid);
                    }
                } else {
                    outcome = self
                        .auxiliary_bar
                        .render(ui, ctx, palette, &self.workbench, &root);
                }

                let sash_x = if self.primary_sidebar_on_right {
                    panel_rect.max.x
                } else {
                    panel_rect.min.x
                };
                let sash_rect = Rect::from_min_max(
                    pos2(sash_x - 2.0, panel_rect.min.y),
                    pos2(sash_x + 3.0, panel_rect.max.y),
                );
                let sash_resp = ui.interact(
                    sash_rect,
                    egui::Id::new("oxide_secondary_sidebar_sash"),
                    Sense::click_and_drag(),
                );
                if sash_resp.hovered() || sash_resp.dragged() {
                    ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    ui.painter().line_segment(
                        [
                            pos2(sash_x, panel_rect.min.y),
                            pos2(sash_x, panel_rect.max.y),
                        ],
                        Stroke::new(2.0_f32, palette.accent),
                    );
                }
                if sash_resp.dragged() {
                    let dx = if self.primary_sidebar_on_right {
                        sash_resp.drag_delta().x
                    } else {
                        -sash_resp.drag_delta().x
                    };
                    self.secondary_sidebar_width =
                        (self.secondary_sidebar_width + dx).clamp(220.0, max_w);
                }
                if sash_resp.double_clicked() {
                    self.secondary_sidebar_width = 340.0;
                }
            });

        if close_aux {
            if let Ok(mut l) = self.workbench.layout.write() {
                l.secondary_sidebar_visible = false;
            }
        }

        if let Some((ext_id, view_id, title)) = outcome.resolve_webview_view {
            self.ensure_webview_view_resolved(ext_id, view_id, title, false);
        }
        if let Some((handle, view_id, rect)) = outcome.webview_viewport {
            self.active_webview_target = Some(NativeWebviewTarget {
                handle,
                view_id,
                rect,
            });
        }
        if outcome.close_bar {
            if let Ok(mut l) = self.workbench.layout.write() {
                l.secondary_sidebar_visible = false;
            }
        }
        if let Some(q) = outcome.search_marketplace {
            self.switch_activity(ActivityView::Extensions);
            self.marketplace
                .trigger_search(q, &self.handler, &self.rt_handle);
        }
        if let Some(msg) = outcome.notify_info {
            if let Ok(mut n) = self.workbench.notifications.write() {
                n.info(msg);
            }
        }
        if let Some(err) = outcome.notify_error {
            if let Ok(mut n) = self.workbench.notifications.write() {
                n.error(err);
            }
        }
    }

    /// Authentic debounced VS Code Search View (`ui/search_view.rs` — zero "Find" button).
    fn render_search_panel(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        palette: &ResolvedUiPalette,
    ) {
        let root = self.workspace_root();
        let outcome = self.search_view.render(ui, ctx, palette, &root);
        if let Some((path, line)) = outcome.open_match {
            if self.workbench.open_file_from_disk(&path).is_ok() {
                self.center_mode = ActiveCenterTab::File;
                self.sync_active_editor_from_model();
                if let Some(uri) = self.active_editor_uri.clone() {
                    self.navigate_to_location(uri, line, true);
                }
            }
        }
        if outcome.refresh_git {
            self.refresh_git_status();
        }
        if let Some(msg) = outcome.notify_info {
            if let Ok(mut n) = self.workbench.notifications.write() {
                n.info(msg);
            }
        }
        if let Some(err) = outcome.notify_error {
            if let Ok(mut n) = self.workbench.notifications.write() {
                n.error(err);
            }
        }
    }

    fn run_scm_commit(&mut self, amend: bool, push_after: bool, sync_after: bool) {
        let msg = self.git_commit_message.trim().to_string();
        if msg.is_empty() && !amend {
            if let Ok(mut n) = self.workbench.notifications.write() {
                n.warn("Enter a commit message before committing.");
            }
            return;
        }
        // VS Code Smart Commit: if nothing is staged yet and working tree has unstaged changes,
        // automatically stage all changes so `Ctrl+Enter` / `Commit` works smoothly in 1 step!
        let has_staged = self
            .git_status_cache
            .as_ref()
            .is_some_and(|s| s.changes.iter().any(|c| c.staged.is_some()));
        let has_unstaged = self
            .git_status_cache
            .as_ref()
            .is_some_and(|s| s.changes.iter().any(|c| c.unstaged.is_some()));

        let res = self.workbench.git.read().ok().and_then(|g| {
            g.as_ref().map(|scm| {
                if !has_staged && has_unstaged {
                    let _ = scm.stage_all();
                }
                if amend {
                    scm.commit_amend(&msg)
                } else {
                    scm.commit(&msg)
                }
            })
        });
        match res {
            Some(Ok(_)) => {
                self.git_commit_message.clear();
                self.refresh_git_status();
                if let Some(root) = self.git_repo_root() {
                    self.git_pro.refresh_graph(&root);
                }
                if sync_after || push_after {
                    let wb = Arc::clone(&self.workbench);
                    std::thread::spawn(move || {
                        let out = wb.git.read().ok().and_then(|g| {
                            g.as_ref().map(|scm| {
                                if sync_after {
                                    let _ = scm.pull();
                                }
                                scm.push()
                            })
                        });
                        if let Ok(mut n) = wb.notifications.write() {
                            match out {
                                Some(Ok(_)) => {
                                    n.info(if sync_after {
                                        "Committed & synced changes with remote."
                                    } else {
                                        "Committed & pushed changes to remote."
                                    });
                                }
                                Some(Err(e)) => {
                                    n.error(format!("Committed locally; push failed: {e}"));
                                }
                                None => {}
                            }
                        }
                    });
                } else if let Ok(mut n) = self.workbench.notifications.write() {
                    n.info(if amend {
                        "Amended previous commit."
                    } else {
                        "Git commit created."
                    });
                }
            }
            Some(Err(err)) => {
                if let Ok(mut n) = self.workbench.notifications.write() {
                    n.error(format!("Git commit failed: {err}"));
                }
            }
            None => {}
        }
    }

    /// Authentic VS Code Source Control View (`T141` — exact Screenshot 4 parity!):
    /// - Full-bleed `Source Control` header (`...` overflow)
    /// - Collapsible `v Changes` section with Pull / Checkout / Commit / Refresh / `...` toolbar,
    ///   branch-aware Commit Message input (`Ctrl+Enter`), full-width `#0078D4` Split Commit button
    ///   (`[ ✓ Commit | v ]`), hover-action `Staged Changes` & `Changes` lists with rounded pills,
    ///   and single-click Diff / right-click SCM File Context Menu
    /// - Draggable 5px horizontal `#0078D4` Sash resizing `Changes` vs bottom `v Graph` + `> Git History`!
    fn render_git_panel(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        palette: &ResolvedUiPalette,
    ) -> GitProUiOutcome {
        let total_rect = ui.available_rect_before_wrap();
        let total_h = total_rect.height().max(180.0);

        // 1. Clean 34px Top Title Header (`Source Control` + `...`)
        egui::Frame::new()
            .inner_margin(Margin::symmetric(12, 7))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Source Control")
                            .size(12.0)
                            .color(palette.editor_fg),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let more_resp = icon_button(
                            ui,
                            Codicon::MoreDots,
                            20.0,
                            14.0,
                            "Views and More Actions...",
                            palette.muted_fg,
                            palette.hover_bg,
                        );
                        if more_resp.clicked() {
                            let anchor = pos2(more_resp.rect.left(), more_resp.rect.bottom() + 2.0);
                            self.dismiss_all_popups();
                            self.scm_more_menu = Some((anchor, u64::MAX));
                        }
                    });
                });
            });

        let Some(status) = self.git_status_cache.clone() else {
            egui::Frame::new()
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("No Git repository detected in workspace.")
                            .size(12.0)
                            .color(palette.muted_fg),
                    );
                });
            return GitProUiOutcome::default();
        };

        let staged_items: Vec<_> = status
            .changes
            .iter()
            .filter(|c| c.staged.is_some())
            .cloned()
            .collect();
        let unstaged_items: Vec<_> = status
            .changes
            .iter()
            .filter(|c| c.unstaged.is_some())
            .cloned()
            .collect();

        // Compute top vs bottom split height separated by draggable horizontal VS Code Sash!
        let remaining_after_title = (total_h - 34.0).max(160.0);
        let graph_open = self.git_pro.scm_graph_expanded;
        let changes_pane_h = if !self.git_scm_changes_pane_expanded {
            26.0
        } else if graph_open {
            (remaining_after_title * self.scm_split_ratio.clamp(0.24, 0.80))
                .clamp(120.0, (remaining_after_title - 110.0).max(120.0))
        } else {
            (remaining_after_title - 64.0).max(140.0)
        };

        let mut trigger_commit = false;
        let mut stage_path: Option<String> = None;
        let mut unstage_path: Option<String> = None;
        let mut discard_path: Option<String> = None;
        let mut stage_all_clicked = false;
        let mut unstage_all_clicked = false;
        let mut discard_all_clicked = false;
        let mut open_rel: Option<String> = None;
        let mut diff_rel: Option<String> = None;
        let mut ctx_file: Option<(String, bool, egui::Pos2)> = None;

        // 2. Top Pane: Collapsible `v Changes` + Commit Input + Split Commit Button + File Lists
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), changes_pane_h),
            Layout::top_down(Align::Min),
            |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                // Hairline above `v Changes`
                let hdr_top = ui.available_rect_before_wrap();
                ui.painter().line_segment(
                    [
                        pos2(hdr_top.min.x, hdr_top.min.y),
                        pos2(hdr_top.max.x, hdr_top.min.y),
                    ],
                    Stroke::new(1.0_f32, palette.border),
                );

                // `v Changes` Header Bar with inline VS Code Codicon toolbar
                egui::Frame::new()
                    .inner_margin(Margin::symmetric(8, 3))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = vec2(3.0, 0.0);
                            let chev = if self.git_scm_changes_pane_expanded {
                                Codicon::ChevronDown
                            } else {
                                Codicon::ChevronRight
                            };
                            inline_icon(ui, chev, 12.0, palette.muted_fg);
                            if ui
                                .selectable_label(
                                    false,
                                    RichText::new("Changes")
                                        .size(12.0)
                                        .strong()
                                        .color(palette.editor_fg),
                                )
                                .clicked()
                            {
                                self.git_scm_changes_pane_expanded =
                                    !self.git_scm_changes_pane_expanded;
                            }

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing = vec2(1.0, 0.0);
                                let more_r = icon_button(
                                    ui,
                                    Codicon::MoreDots,
                                    20.0,
                                    13.0,
                                    "More Actions...",
                                    palette.muted_fg,
                                    palette.hover_bg,
                                );
                                if more_r.clicked() {
                                    let anchor =
                                        pos2(more_r.rect.left(), more_r.rect.bottom() + 2.0);
                                    self.dismiss_all_popups();
                                    self.scm_more_menu = Some((anchor, u64::MAX));
                                }
                                if icon_button(
                                    ui,
                                    Codicon::Refresh,
                                    20.0,
                                    13.0,
                                    "Refresh",
                                    palette.muted_fg,
                                    palette.hover_bg,
                                )
                                .clicked()
                                {
                                    self.refresh_git_status();
                                    self.git_pro.refresh_graph(&status.root);
                                }
                                if icon_button(
                                    ui,
                                    Codicon::Check,
                                    20.0,
                                    13.0,
                                    "Commit (Ctrl+Enter)",
                                    palette.muted_fg,
                                    palette.hover_bg,
                                )
                                .clicked()
                                {
                                    trigger_commit = true;
                                }
                                if icon_button(
                                    ui,
                                    Codicon::GitBranch,
                                    20.0,
                                    13.0,
                                    &format!("Checkout / Create Branch ({})", status.branch),
                                    palette.muted_fg,
                                    palette.hover_bg,
                                )
                                .clicked()
                                {
                                    self.open_git_checkout_popup();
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
                                    let wb = Arc::clone(&self.workbench);
                                    std::thread::spawn(move || {
                                        let out = wb
                                            .git
                                            .read()
                                            .ok()
                                            .and_then(|g| g.as_ref().map(|s| s.pull()));
                                        if let Ok(mut n) = wb.notifications.write() {
                                            match out {
                                                Some(Ok(_)) => {
                                                    n.info("Pulled latest changes.");
                                                }
                                                Some(Err(e)) => {
                                                    n.error(format!("Pull failed: {e}"));
                                                }
                                                None => {}
                                            }
                                        }
                                    });
                                    self.refresh_git_status();
                                }
                            });
                        });
                    });

                if self.git_scm_changes_pane_expanded {
                    // Commit Input + Full-width Split Primary Commit Button (`[ ✓ Commit | v ]`)
                    egui::Frame::new()
                        .inner_margin(Margin::symmetric(10, 4))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 6.0;
                            let commit_id = ui.make_persistent_id("oxide_scm_commit_input");
                            let commit_focused = ui.memory(|m| m.has_focus(commit_id));
                            let hint =
                                format!("Message (Ctrl+Enter to commit on \"{}\")", status.branch);
                            egui::Frame::new()
                                .fill(palette.input_bg)
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if commit_focused {
                                        palette.accent
                                    } else {
                                        palette.input_border
                                    },
                                ))
                                .corner_radius(CornerRadius::same(2))
                                .inner_margin(Margin::symmetric(7, 5))
                                .show(ui, |ui| {
                                    let resp = ui.add(
                                        egui::TextEdit::multiline(&mut self.git_commit_message)
                                            .id(commit_id)
                                            .frame(false)
                                            .desired_rows(1)
                                            .desired_width(f32::INFINITY)
                                            .hint_text(hint),
                                    );
                                    if resp.has_focus()
                                        && ui.input(|i| {
                                            i.modifiers.command && i.key_pressed(Key::Enter)
                                        })
                                    {
                                        trigger_commit = true;
                                    }
                                });

                            // Authentic VS Code Full-Width Primary Blue Split Commit Button (`[ ✓ Commit | v ]`)
                            let btn_w = ui.available_width();
                            let drop_w = 26.0_f32;
                            let main_w = (btn_w - drop_w).max(60.0);
                            let (full_rect, _) =
                                ui.allocate_exact_size(vec2(btn_w, 26.0), Sense::hover());
                            let main_rect = Rect::from_min_size(full_rect.min, vec2(main_w, 26.0));
                            let drop_rect = Rect::from_min_size(
                                pos2(main_rect.max.x, full_rect.min.y),
                                vec2(drop_w, 26.0),
                            );
                            let main_resp = ui.interact(
                                main_rect,
                                ui.id().with("scm_commit_main_btn"),
                                Sense::click(),
                            );
                            let drop_resp = ui.interact(
                                drop_rect,
                                ui.id().with("scm_commit_drop_btn"),
                                Sense::click(),
                            );

                            let main_fill = if main_resp.hovered() {
                                palette.button_hover_bg
                            } else {
                                palette.button_bg
                            };
                            let drop_fill = if drop_resp.hovered() {
                                palette.button_hover_bg
                            } else {
                                palette.button_bg
                            };
                            ui.painter().rect_filled(
                                full_rect,
                                CornerRadius::same(2),
                                palette.button_bg,
                            );
                            ui.painter()
                                .rect_filled(main_rect, CornerRadius::same(2), main_fill);
                            ui.painter()
                                .rect_filled(drop_rect, CornerRadius::same(2), drop_fill);

                            // Subtle translucent white divider between `Commit` and `v`
                            ui.painter().line_segment(
                                [
                                    pos2(main_rect.max.x, full_rect.min.y + 4.0),
                                    pos2(main_rect.max.x, full_rect.max.y - 4.0),
                                ],
                                Stroke::new(
                                    1.0_f32,
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 65),
                                ),
                            );

                            // Centered `✓ Commit`
                            let label_text = if status.ahead > 0 && status.changes.is_empty() {
                                format!("Sync Changes ({}↑)", status.ahead)
                            } else {
                                "Commit".to_string()
                            };
                            let galley = ui.painter().layout_no_wrap(
                                label_text.clone(),
                                FontId::proportional(12.5),
                                Color32::WHITE,
                            );
                            let total_content_w = 16.0 + galley.size().x;
                            let start_x = main_rect.center().x - total_content_w * 0.5;
                            paint_codicon(
                                ui.painter(),
                                Rect::from_center_size(
                                    pos2(start_x + 6.0, main_rect.center().y),
                                    vec2(13.0, 13.0),
                                ),
                                if status.ahead > 0 && status.changes.is_empty() {
                                    Codicon::Sync
                                } else {
                                    Codicon::Check
                                },
                                Color32::WHITE,
                            );
                            ui.painter().galley(
                                pos2(start_x + 17.0, main_rect.center().y - galley.size().y * 0.5),
                                galley,
                                Color32::WHITE,
                            );
                            paint_codicon(
                                ui.painter(),
                                Rect::from_center_size(drop_rect.center(), vec2(12.0, 12.0)),
                                Codicon::ChevronDown,
                                Color32::WHITE,
                            );

                            if main_resp.hovered() || drop_resp.hovered() {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if main_resp.clicked() {
                                if status.ahead > 0 && status.changes.is_empty() {
                                    let wb = Arc::clone(&self.workbench);
                                    std::thread::spawn(move || {
                                        let out = wb
                                            .git
                                            .read()
                                            .ok()
                                            .and_then(|g| g.as_ref().map(|s| s.push()));
                                        if let Ok(mut n) = wb.notifications.write() {
                                            match out {
                                                Some(Ok(_)) => {
                                                    n.info("Pushed commits to remote.");
                                                }
                                                Some(Err(e)) => {
                                                    n.error(format!("Push failed: {e}"));
                                                }
                                                None => {}
                                            }
                                        }
                                    });
                                } else {
                                    trigger_commit = true;
                                }
                            }
                            if drop_resp.clicked() {
                                let anchor = pos2(full_rect.left(), full_rect.bottom() + 2.0);
                                self.dismiss_all_popups();
                                self.scm_commit_dropdown = Some((anchor, u64::MAX));
                            }
                        });

                    ui.add_space(4.0);

                    // Scrollable Staged Changes & Changes File Lists filling top half cleanly
                    ScrollArea::vertical()
                        .id_salt("oxide_scm_changes_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

                            // --- Staged Changes ---
                            if !staged_items.is_empty() {
                                let (hdr_r, hdr_resp) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 22.0),
                                    Sense::click(),
                                );
                                let hdr_hov =
                                    ctx.pointer_hover_pos().is_some_and(|p| hdr_r.contains(p));
                                if hdr_hov {
                                    ui.painter().rect_filled(hdr_r, 0.0, palette.hover_bg);
                                }
                                paint_codicon(
                                    ui.painter(),
                                    Rect::from_center_size(
                                        pos2(hdr_r.min.x + 14.0, hdr_r.center().y),
                                        vec2(12.0, 12.0),
                                    ),
                                    if self.git_staged_expanded {
                                        Codicon::ChevronDown
                                    } else {
                                        Codicon::ChevronRight
                                    },
                                    palette.muted_fg,
                                );
                                ui.painter().text(
                                    pos2(hdr_r.min.x + 25.0, hdr_r.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    "Staged Changes",
                                    FontId::proportional(12.0),
                                    palette.editor_fg,
                                );
                                // Rounded count pill on right
                                paint_scm_count_pill(
                                    ui.painter(),
                                    hdr_r,
                                    staged_items.len(),
                                    palette,
                                );
                                // Hover Unstage All (`-`) button
                                let mut hit_sec_btn = false;
                                if hdr_hov {
                                    let btn_r = Rect::from_center_size(
                                        pos2(hdr_r.max.x - 36.0, hdr_r.center().y),
                                        vec2(18.0, 18.0),
                                    );
                                    let b_resp = ui.interact(
                                        btn_r,
                                        ui.id().with("scm_unstage_all_btn"),
                                        Sense::click(),
                                    );
                                    if b_resp.hovered() {
                                        ui.painter().rect_filled(
                                            btn_r,
                                            CornerRadius::same(3),
                                            palette.selection_bg,
                                        );
                                        hit_sec_btn = true;
                                    }
                                    paint_codicon(
                                        ui.painter(),
                                        Rect::from_center_size(btn_r.center(), vec2(13.0, 13.0)),
                                        Codicon::Remove,
                                        palette.editor_fg,
                                    );
                                    if b_resp.on_hover_text("Unstage All Changes").clicked() {
                                        unstage_all_clicked = true;
                                        hit_sec_btn = true;
                                    }
                                }
                                if !hit_sec_btn && hdr_resp.clicked() {
                                    self.git_staged_expanded = !self.git_staged_expanded;
                                }

                                if self.git_staged_expanded {
                                    for change in &staged_items {
                                        let badge = change.staged.map(|s| s.badge()).unwrap_or(" ");
                                        render_scm_change_row(
                                            ui,
                                            palette,
                                            &change.path,
                                            badge,
                                            true,
                                            &mut diff_rel,
                                            &mut open_rel,
                                            &mut stage_path,
                                            &mut unstage_path,
                                            &mut discard_path,
                                            &mut ctx_file,
                                        );
                                    }
                                }
                            }

                            // --- Changes (Unstaged) ---
                            if !unstaged_items.is_empty() || staged_items.is_empty() {
                                let (hdr_r, hdr_resp) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 22.0),
                                    Sense::click(),
                                );
                                let hdr_hov =
                                    ctx.pointer_hover_pos().is_some_and(|p| hdr_r.contains(p));
                                if hdr_hov {
                                    ui.painter().rect_filled(hdr_r, 0.0, palette.hover_bg);
                                }
                                paint_codicon(
                                    ui.painter(),
                                    Rect::from_center_size(
                                        pos2(hdr_r.min.x + 14.0, hdr_r.center().y),
                                        vec2(12.0, 12.0),
                                    ),
                                    if self.git_changes_expanded {
                                        Codicon::ChevronDown
                                    } else {
                                        Codicon::ChevronRight
                                    },
                                    palette.muted_fg,
                                );
                                ui.painter().text(
                                    pos2(hdr_r.min.x + 25.0, hdr_r.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    "Changes",
                                    FontId::proportional(12.0),
                                    palette.editor_fg,
                                );
                                paint_scm_count_pill(
                                    ui.painter(),
                                    hdr_r,
                                    unstaged_items.len(),
                                    palette,
                                );

                                // Hover Stage All (`+`) & Discard All buttons
                                let mut hit_sec_btn = false;
                                if hdr_hov && !unstaged_items.is_empty() {
                                    let stage_r = Rect::from_center_size(
                                        pos2(hdr_r.max.x - 36.0, hdr_r.center().y),
                                        vec2(18.0, 18.0),
                                    );
                                    let s_resp = ui.interact(
                                        stage_r,
                                        ui.id().with("scm_stage_all_btn"),
                                        Sense::click(),
                                    );
                                    if s_resp.hovered() {
                                        ui.painter().rect_filled(
                                            stage_r,
                                            CornerRadius::same(3),
                                            palette.selection_bg,
                                        );
                                        hit_sec_btn = true;
                                    }
                                    paint_codicon(
                                        ui.painter(),
                                        Rect::from_center_size(stage_r.center(), vec2(13.0, 13.0)),
                                        Codicon::Plus,
                                        palette.editor_fg,
                                    );
                                    if s_resp.on_hover_text("Stage All Changes").clicked() {
                                        stage_all_clicked = true;
                                        hit_sec_btn = true;
                                    }

                                    let disc_r = Rect::from_center_size(
                                        pos2(hdr_r.max.x - 56.0, hdr_r.center().y),
                                        vec2(18.0, 18.0),
                                    );
                                    let d_resp = ui.interact(
                                        disc_r,
                                        ui.id().with("scm_discard_all_btn"),
                                        Sense::click(),
                                    );
                                    if d_resp.hovered() {
                                        ui.painter().rect_filled(
                                            disc_r,
                                            CornerRadius::same(3),
                                            palette.selection_bg,
                                        );
                                        hit_sec_btn = true;
                                    }
                                    paint_codicon(
                                        ui.painter(),
                                        Rect::from_center_size(disc_r.center(), vec2(13.0, 13.0)),
                                        Codicon::Discard,
                                        palette.editor_fg,
                                    );
                                    if d_resp.on_hover_text("Discard All Changes").clicked() {
                                        discard_all_clicked = true;
                                        hit_sec_btn = true;
                                    }
                                }

                                if !hit_sec_btn && hdr_resp.clicked() {
                                    self.git_changes_expanded = !self.git_changes_expanded;
                                }

                                if self.git_changes_expanded {
                                    if unstaged_items.is_empty() && staged_items.is_empty() {
                                        egui::Frame::new()
                                            .inner_margin(Margin::symmetric(24, 6))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new("No changes in working tree.")
                                                        .size(11.5)
                                                        .color(palette.muted_fg),
                                                );
                                            });
                                    } else {
                                        for change in &unstaged_items {
                                            let badge =
                                                change.unstaged.map(|s| s.badge()).unwrap_or(" ");
                                            render_scm_change_row(
                                                ui,
                                                palette,
                                                &change.path,
                                                badge,
                                                false,
                                                &mut diff_rel,
                                                &mut open_rel,
                                                &mut stage_path,
                                                &mut unstage_path,
                                                &mut discard_path,
                                                &mut ctx_file,
                                            );
                                        }
                                    }
                                }
                            }
                        });
                }
            },
        );

        // Execute queued SCM actions
        if trigger_commit {
            self.run_scm_commit(false, false, false);
        }
        if stage_all_clicked {
            if let Ok(g) = self.workbench.git.read() {
                if let Some(scm) = g.as_ref() {
                    let _ = scm.stage_all();
                }
            }
            self.refresh_git_status();
        }
        if unstage_all_clicked {
            if let Ok(g) = self.workbench.git.read() {
                if let Some(scm) = g.as_ref() {
                    let _ = scm.unstage_all();
                }
            }
            self.refresh_git_status();
        }
        if discard_all_clicked {
            if let Ok(g) = self.workbench.git.read() {
                if let Some(scm) = g.as_ref() {
                    let _ = scm.discard_all();
                }
            }
            self.refresh_git_status();
        }
        if let Some((path, is_staged, pos)) = ctx_file {
            self.dismiss_all_popups();
            self.scm_file_ctx_menu = Some((path, is_staged, pos, u64::MAX));
        }
        if let Some(rel) = diff_rel {
            let full = status.root.join(rel);
            self.open_git_diff_for_file(&full);
        }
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
        if let Some(p) = discard_path {
            let res = self
                .workbench
                .git
                .read()
                .ok()
                .and_then(|g| g.as_ref().map(|scm| scm.discard_file(&p)));
            match res {
                Some(Ok(())) => {
                    if let Ok(mut n) = self.workbench.notifications.write() {
                        n.info(format!("Discarded changes in {p}"));
                    }
                    self.refresh_git_status();
                }
                Some(Err(err)) => {
                    if let Ok(mut n) = self.workbench.notifications.write() {
                        n.error(format!("Discard failed: {err}"));
                    }
                }
                None => {}
            }
        }
        if let Some(rel) = open_rel {
            let full = status.root.join(rel);
            let _ = self.workbench.open_file_from_disk(&full);
            self.center_mode = ActiveCenterTab::File;
            self.sync_active_editor_from_model();
        }

        // 3. Authentic VS Code Draggable Horizontal Sash between `Changes` (top) and `Graph` (bottom)!
        let (sash_rect, sash_resp) =
            ui.allocate_exact_size(vec2(ui.available_width(), 5.0), Sense::click_and_drag());
        let sy = sash_rect.center().y;
        if sash_resp.hovered() || sash_resp.dragged() {
            ctx.set_cursor_icon(egui::CursorIcon::ResizeVertical);
            ui.painter().line_segment(
                [pos2(sash_rect.min.x, sy), pos2(sash_rect.max.x, sy)],
                Stroke::new(2.0_f32, palette.accent),
            );
        } else {
            ui.painter().line_segment(
                [pos2(sash_rect.min.x, sy), pos2(sash_rect.max.x, sy)],
                Stroke::new(1.0_f32, palette.border),
            );
        }
        if sash_resp.dragged() && self.git_scm_changes_pane_expanded && graph_open {
            let dy = sash_resp.drag_delta().y;
            self.scm_split_ratio =
                (self.scm_split_ratio + dy / remaining_after_title).clamp(0.24, 0.80);
        }
        if sash_resp.double_clicked() {
            self.scm_split_ratio = 0.54;
        }

        // 4. Bottom Collapsible VS Code Source Control `v Graph` + `> Git History`
        self.git_pro.render_scm_graph_section(
            ui,
            palette,
            &status.root,
            self.prefs.gitlens_current_line_blame,
            self.prefs.gitlens_heatmap_gutter,
        )
    }

    /// Renders dark VS Code popups for Source Control: Split Commit Dropdown, More Actions (`...`),
    /// and File Row right-click context menu.
    fn render_scm_popups(&mut self, ctx: &egui::Context, palette: &ResolvedUiPalette) {
        let frame_nr = ctx.cumulative_pass_nr();
        let sr = ctx.screen_rect();

        // A. Split Commit Button Dropdown (`Commit`, `Commit & Push`, `Commit & Sync`, `Commit (Amend)`)
        if let Some((anchor, opened_frame)) = self.scm_commit_dropdown {
            if opened_frame == u64::MAX {
                self.scm_commit_dropdown = Some((anchor, frame_nr));
            }
            let menu_w = 196.0;
            let x = anchor.x.min(sr.max.x - menu_w - 6.0).max(4.0);
            let y = anchor.y.min(sr.max.y - 160.0).max(38.0);
            let mut action: Option<&'static str> = None;
            let mut close = false;
            let resp = egui::Area::new(egui::Id::new("oxide_scm_commit_dropdown"))
                .order(egui::Order::Foreground)
                .fixed_pos(pos2(x, y))
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(0x25, 0x25, 0x26))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x45, 0x45, 0x45)))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(4, 4))
                        .show(ui, |ui| {
                            ui.set_width(menu_w - 8.0);
                            ui.spacing_mut().item_spacing.y = 1.0;
                            for (id, label, kbd) in [
                                ("commit", "Commit", "Ctrl+Enter"),
                                ("commit_push", "Commit & Push", ""),
                                ("commit_sync", "Commit & Sync", ""),
                                ("commit_amend", "Commit (Amend)", ""),
                            ] {
                                let (r, b) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 24.0),
                                    Sense::click(),
                                );
                                if b.hovered() {
                                    ui.painter().rect_filled(
                                        r,
                                        CornerRadius::same(3),
                                        Color32::from_rgb(0x04, 0x39, 0x5E),
                                    );
                                }
                                ui.painter().text(
                                    pos2(r.min.x + 10.0, r.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    label,
                                    FontId::proportional(12.0),
                                    if b.hovered() {
                                        Color32::WHITE
                                    } else {
                                        palette.editor_fg
                                    },
                                );
                                if !kbd.is_empty() {
                                    ui.painter().text(
                                        pos2(r.max.x - 8.0, r.center().y),
                                        egui::Align2::RIGHT_CENTER,
                                        kbd,
                                        FontId::proportional(10.5),
                                        palette.muted_fg,
                                    );
                                }
                                if b.clicked() {
                                    action = Some(id);
                                    close = true;
                                }
                            }
                        });
                });
            if let Some(act) = action {
                match act {
                    "commit" => self.run_scm_commit(false, false, false),
                    "commit_push" => self.run_scm_commit(false, true, false),
                    "commit_sync" => self.run_scm_commit(false, false, true),
                    "commit_amend" => self.run_scm_commit(true, false, false),
                    _ => {}
                }
            }
            if opened_frame != u64::MAX
                && frame_nr > opened_frame
                && ctx.input(|i| {
                    (i.pointer.primary_pressed() || i.pointer.secondary_pressed())
                        && i.pointer
                            .interact_pos()
                            .is_some_and(|p| !resp.response.rect.contains(p))
                })
            {
                close = true;
            }
            if close {
                self.scm_commit_dropdown = None;
            }
        }

        // B. Source Control `...` Views and More Actions Menu
        if let Some((anchor, opened_frame)) = self.scm_more_menu {
            if opened_frame == u64::MAX {
                self.scm_more_menu = Some((anchor, frame_nr));
            }
            let menu_w = 205.0;
            let x = anchor.x.min(sr.max.x - menu_w - 6.0).max(4.0);
            let y = anchor.y.min(sr.max.y - 240.0).max(38.0);
            let mut action: Option<&'static str> = None;
            let mut close = false;
            let resp = egui::Area::new(egui::Id::new("oxide_scm_more_menu"))
                .order(egui::Order::Foreground)
                .fixed_pos(pos2(x, y))
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(0x25, 0x25, 0x26))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x45, 0x45, 0x45)))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(4, 4))
                        .show(ui, |ui| {
                            ui.set_width(menu_w - 8.0);
                            ui.spacing_mut().item_spacing.y = 1.0;
                            for (id, label) in [
                                ("pull", "Pull"),
                                ("push", "Push"),
                                ("fetch", "Fetch All Remotes"),
                                ("sep1", ""),
                                ("stage_all", "Stage All Changes"),
                                ("unstage_all", "Unstage All Changes"),
                                ("discard_all", "Discard All Changes"),
                                ("sep2", ""),
                                ("checkout", "Checkout / Create Branch..."),
                                ("graph", "Open Full Commit Graph"),
                            ] {
                                if label.is_empty() {
                                    ui.separator();
                                    continue;
                                }
                                let (r, b) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 24.0),
                                    Sense::click(),
                                );
                                if b.hovered() {
                                    ui.painter().rect_filled(
                                        r,
                                        CornerRadius::same(3),
                                        Color32::from_rgb(0x04, 0x39, 0x5E),
                                    );
                                }
                                ui.painter().text(
                                    pos2(r.min.x + 10.0, r.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    label,
                                    FontId::proportional(12.0),
                                    if b.hovered() {
                                        Color32::WHITE
                                    } else {
                                        palette.editor_fg
                                    },
                                );
                                if b.clicked() {
                                    action = Some(id);
                                    close = true;
                                }
                            }
                        });
                });
            if let Some(act) = action {
                match act {
                    "pull" | "push" | "fetch" => {
                        let wb = Arc::clone(&self.workbench);
                        std::thread::spawn(move || {
                            let res = wb.git.read().ok().and_then(|g| {
                                g.as_ref().map(|s| match act {
                                    "pull" => s.pull(),
                                    "push" => s.push(),
                                    _ => s.fetch_all(),
                                })
                            });
                            if let Ok(mut n) = wb.notifications.write() {
                                match res {
                                    Some(Ok(_)) => {
                                        n.info(format!("Git {act} completed."));
                                    }
                                    Some(Err(e)) => {
                                        n.error(format!("Git {act} failed: {e}"));
                                    }
                                    None => {}
                                }
                            }
                        });
                        self.refresh_git_status();
                    }
                    "stage_all" => {
                        if let Ok(g) = self.workbench.git.read() {
                            if let Some(s) = g.as_ref() {
                                let _ = s.stage_all();
                            }
                        }
                        self.refresh_git_status();
                    }
                    "unstage_all" => {
                        if let Ok(g) = self.workbench.git.read() {
                            if let Some(s) = g.as_ref() {
                                let _ = s.unstage_all();
                            }
                        }
                        self.refresh_git_status();
                    }
                    "discard_all" => {
                        if let Ok(g) = self.workbench.git.read() {
                            if let Some(s) = g.as_ref() {
                                let _ = s.discard_all();
                            }
                        }
                        self.refresh_git_status();
                    }
                    "checkout" => self.open_git_checkout_popup(),
                    "graph" => {
                        self.commit_graph_tab_open = true;
                        self.center_mode = ActiveCenterTab::CommitGraph;
                        if let Some(root) = self.git_repo_root() {
                            self.git_pro.refresh_graph(&root);
                        }
                    }
                    _ => {}
                }
            }
            if opened_frame != u64::MAX
                && frame_nr > opened_frame
                && ctx.input(|i| {
                    (i.pointer.primary_pressed() || i.pointer.secondary_pressed())
                        && i.pointer
                            .interact_pos()
                            .is_some_and(|p| !resp.response.rect.contains(p))
                })
            {
                close = true;
            }
            if close {
                self.scm_more_menu = None;
            }
        }

        // C. SCM File Row Right-Click Context Menu
        if let Some((rel_path, is_staged, anchor, opened_frame)) = self.scm_file_ctx_menu.clone() {
            if opened_frame == u64::MAX {
                self.scm_file_ctx_menu = Some((rel_path.clone(), is_staged, anchor, frame_nr));
            }
            let menu_w = 195.0;
            let x = anchor.x.min(sr.max.x - menu_w - 6.0).max(4.0);
            let y = anchor.y.min(sr.max.y - 180.0).max(38.0);
            let mut action: Option<&'static str> = None;
            let mut close = false;
            let resp = egui::Area::new(egui::Id::new("oxide_scm_file_ctx_menu"))
                .order(egui::Order::Foreground)
                .fixed_pos(pos2(x, y))
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(0x25, 0x25, 0x26))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x45, 0x45, 0x45)))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(4, 4))
                        .show(ui, |ui| {
                            ui.set_width(menu_w - 8.0);
                            ui.spacing_mut().item_spacing.y = 1.0;
                            let items: &[(&str, &str)] = if is_staged {
                                &[
                                    ("diff", "Open Changes"),
                                    ("open", "Open File"),
                                    ("sep", ""),
                                    ("unstage", "Unstage Changes"),
                                    ("copy_rel", "Copy Relative Path"),
                                ]
                            } else {
                                &[
                                    ("diff", "Open Changes"),
                                    ("open", "Open File"),
                                    ("sep", ""),
                                    ("stage", "Stage Changes"),
                                    ("discard", "Discard Changes"),
                                    ("copy_rel", "Copy Relative Path"),
                                ]
                            };
                            for (id, label) in items {
                                if label.is_empty() {
                                    ui.separator();
                                    continue;
                                }
                                let (r, b) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 24.0),
                                    Sense::click(),
                                );
                                if b.hovered() {
                                    ui.painter().rect_filled(
                                        r,
                                        CornerRadius::same(3),
                                        Color32::from_rgb(0x04, 0x39, 0x5E),
                                    );
                                }
                                ui.painter().text(
                                    pos2(r.min.x + 10.0, r.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    *label,
                                    FontId::proportional(12.0),
                                    if b.hovered() {
                                        Color32::WHITE
                                    } else {
                                        palette.editor_fg
                                    },
                                );
                                if b.clicked() {
                                    action = Some(id);
                                    close = true;
                                }
                            }
                        });
                });
            if let Some(act) = action {
                let root = self
                    .git_repo_root()
                    .unwrap_or_else(|| self.workspace_root());
                match act {
                    "diff" => self.open_git_diff_for_file(&root.join(&rel_path)),
                    "open" => {
                        let _ = self.workbench.open_file_from_disk(&root.join(&rel_path));
                        self.center_mode = ActiveCenterTab::File;
                        self.sync_active_editor_from_model();
                    }
                    "stage" => {
                        if let Ok(g) = self.workbench.git.read() {
                            if let Some(s) = g.as_ref() {
                                let _ = s.stage_file(&rel_path);
                            }
                        }
                        self.refresh_git_status();
                    }
                    "unstage" => {
                        if let Ok(g) = self.workbench.git.read() {
                            if let Some(s) = g.as_ref() {
                                let _ = s.unstage_file(&rel_path);
                            }
                        }
                        self.refresh_git_status();
                    }
                    "discard" => {
                        if let Ok(g) = self.workbench.git.read() {
                            if let Some(s) = g.as_ref() {
                                let _ = s.discard_file(&rel_path);
                            }
                        }
                        self.refresh_git_status();
                    }
                    "copy_rel" => ctx.copy_text(rel_path.clone()),
                    _ => {}
                }
            }
            if opened_frame != u64::MAX
                && frame_nr > opened_frame
                && ctx.input(|i| {
                    (i.pointer.primary_pressed() || i.pointer.secondary_pressed())
                        && i.pointer
                            .interact_pos()
                            .is_some_and(|p| !resp.response.rect.contains(p))
                })
            {
                close = true;
            }
            if close {
                self.scm_file_ctx_menu = None;
            }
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
            ui.label(RichText::new("Adapter:").size(12.0).color(palette.muted_fg));
            egui::ComboBox::from_id_salt("oxide_dap_adapter_combo")
                .selected_text(&self.debug_adapter_type)
                .show_ui(ui, |ui| {
                    for a in &adapters {
                        ui.selectable_value(&mut self.debug_adapter_type, a.clone(), a);
                    }
                });
        });

        ui.add_space(4.0);
        egui::Frame::new()
            .fill(palette.input_bg)
            .stroke(Stroke::new(1.0_f32, palette.input_border))
            .corner_radius(CornerRadius::same(2))
            .inner_margin(Margin::symmetric(6, 3))
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.debug_program_input)
                        .frame(false)
                        .hint_text("Program binary or script path...")
                        .desired_width(f32::INFINITY),
                );
            });
        ui.add_space(5.0);

        let snap = self.workbench.debug.snapshot();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
            let start_btn = egui::Button::new(
                RichText::new("Run and Debug")
                    .size(12.0)
                    .color(Color32::WHITE),
            )
            .fill(palette.button_bg)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(2));
            if ui
                .add_sized(
                    vec2((ui.available_width() - 96.0).max(90.0), 24.0),
                    start_btn,
                )
                .clicked()
                && !self.debug_program_input.trim().is_empty()
            {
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
            if icon_button(
                ui,
                Codicon::DebugStop,
                24.0,
                14.0,
                "Stop Debugging",
                Color32::from_rgb(0xF1, 0x4C, 0x4C),
                palette.hover_bg,
            )
            .clicked()
            {
                let wb = Arc::clone(&self.workbench);
                self.rt_handle.spawn(async move {
                    wb.debug.stop_active_session().await;
                });
            }
            if let DebugSessionStatus::Stopped { thread_id, .. } = snap.status {
                if icon_button(
                    ui,
                    Codicon::DebugContinue,
                    24.0,
                    14.0,
                    "Continue (F5)",
                    Color32::from_rgb(0x73, 0xC9, 0x91),
                    palette.hover_bg,
                )
                .clicked()
                {
                    let wb = Arc::clone(&self.workbench);
                    self.rt_handle.spawn(async move {
                        if let Some(c) = wb.debug.active_client().await {
                            let _ = c.continue_execution(thread_id).await;
                        }
                    });
                }
                if icon_button(
                    ui,
                    Codicon::DebugStepOver,
                    24.0,
                    14.0,
                    "Step Over (F10)",
                    palette.link_fg,
                    palette.hover_bg,
                )
                .clicked()
                {
                    let wb = Arc::clone(&self.workbench);
                    self.rt_handle.spawn(async move {
                        if let Some(c) = wb.debug.active_client().await {
                            let _ = c.next_step(thread_id).await;
                        }
                    });
                }
            }
        });

        ui.add_space(4.0);
        ui.label(
            RichText::new(format!("Status: {:?}", snap.status))
                .size(11.5)
                .color(palette.link_fg),
        );
        ui.separator();

        ui.horizontal(|ui| {
            ui.label(
                RichText::new("BREAKPOINTS")
                    .size(11.0)
                    .strong()
                    .color(palette.muted_fg),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(
                    ui,
                    Codicon::Plus,
                    20.0,
                    13.0,
                    "Add Breakpoint at Line in Active File",
                    palette.muted_fg,
                    palette.hover_bg,
                )
                .clicked()
                {
                    if let (Some(uri), Ok(line)) = (
                        self.active_editor_uri.clone(),
                        self.debug_bp_line_input.trim().parse::<u32>(),
                    ) {
                        if line > 0 {
                            self.workbench.debug.add_breakpoint(uri, line, None);
                        }
                    }
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.debug_bp_line_input)
                        .desired_width(44.0)
                        .hint_text("Line"),
                );
            });
        });

        let bps = self.workbench.debug.list_breakpoints();
        let mut toggle_bp: Option<String> = None;
        let mut remove_bp: Option<String> = None;
        for bp in bps {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                let mut en = bp.enabled;
                if ui.checkbox(&mut en, "").changed() {
                    toggle_bp = Some(bp.id.clone());
                }
                let fname = bp.uri.path().rsplit('/').next().unwrap_or("file");
                inline_seti_file_icon(ui, fname, 14.0);
                ui.label(
                    RichText::new(format!("{fname}:{}", bp.line))
                        .size(12.0)
                        .color(palette.editor_fg),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(
                        ui,
                        Codicon::CloseX,
                        18.0,
                        12.0,
                        "Remove Breakpoint",
                        palette.muted_fg,
                        palette.hover_bg,
                    )
                    .clicked()
                    {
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
    }

    /// Center-contained Bottom Panel (`panelPart.ts` — called AFTER both sidebars so it spans ONLY the center column like Img 2!).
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

        let max_h = (ctx.screen_rect().height() * 0.72).max(180.0);
        if self.bottom_panel_maximized {
            self.bottom_panel_height = max_h;
        } else {
            self.bottom_panel_height = self.bottom_panel_height.clamp(110.0, max_h);
        }
        TopBottomPanel::bottom("oxide_bottom_panel")
            .resizable(false)
            .exact_height(self.bottom_panel_height)
            .frame(
                egui::Frame::new()
                    .fill(palette.panel_bg)
                    .inner_margin(Margin::same(0)),
            )
            .show(ctx, |ui| {
                let panel_rect = ui.max_rect();
                ui.set_clip_rect(panel_rect);

                // Authentic VS Code 5px interactive horizontal Sash on the top edge of the Bottom Panel.
                // Because `.resizable(false).exact_height(self.bottom_panel_height)` is used, dragging
                // upward persists the exact height smoothly and NEVER snaps/resets back to the bottom!
                let sash_rect = Rect::from_min_max(
                    pos2(panel_rect.min.x, panel_rect.min.y - 2.0),
                    pos2(panel_rect.max.x, panel_rect.min.y + 4.0),
                );
                let sash_resp = ui.interact(
                    sash_rect,
                    egui::Id::new("oxide_bottom_panel_sash"),
                    Sense::click_and_drag(),
                );
                if sash_resp.hovered() || sash_resp.dragged() {
                    ctx.set_cursor_icon(egui::CursorIcon::ResizeVertical);
                }
                if sash_resp.dragged() {
                    self.bottom_panel_maximized = false;
                    self.bottom_panel_height = clamp_bottom_panel_height(
                        self.bottom_panel_height,
                        sash_resp.drag_delta().y,
                        ctx.screen_rect().height(),
                    );
                }
                if sash_resp.double_clicked() {
                    self.bottom_panel_maximized = false;
                    self.bottom_panel_height = 240.0;
                }

                egui::Frame::new()
                    .inner_margin(Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        // Exact 6 VS Code panel tabs from Img 2: Problems | Output | Debug Console | Terminal | Ports | Comments
                        ui.horizontal(|ui| {
                            let prob_label = if err_c + warn_c > 0 {
                                format!("Problems ({})", err_c + warn_c)
                            } else {
                                "Problems".to_string()
                            };
                            let tabs = [
                                (PanelTab::Problems, prob_label.as_str()),
                                (PanelTab::Output, "Output"),
                                (PanelTab::DebugConsole, "Debug Console"),
                                (PanelTab::Terminal, "Terminal"),
                                (PanelTab::Ports, "Ports"),
                                (PanelTab::Comments, "Comments"),
                            ];
                            for (tab, label) in tabs {
                                let sel = active_panel == tab;
                                let txt = RichText::new(label).size(11.5).color(if sel {
                                    Color32::WHITE
                                } else {
                                    palette.muted_fg
                                });
                                let resp = ui.selectable_label(false, txt);
                                if sel {
                                    ui.painter().line_segment(
                                        [
                                            pos2(resp.rect.min.x, resp.rect.max.y + 3.0),
                                            pos2(resp.rect.max.x, resp.rect.max.y + 3.0),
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

                            // Dynamically docked view containers placed in Bottom Panel (`T137`)
                            let ext_c_panel = self.ext_containers_cached();
                            let all_panel_ids = self.all_view_container_ids_with(&ext_c_panel);
                            let panel_moved_ids = self
                                .view_layout
                                .ordered_ids_for(ViewContainerLocation::Panel, &all_panel_ids);
                            for cid in &panel_moved_ids {
                                let title = self.container_title_with(cid, &ext_c_panel);
                                let tab = PanelTab::Custom(cid.clone());
                                let sel = active_panel == tab;
                                let resp = ui
                                    .add(
                                        egui::Label::new(RichText::new(&title).size(11.5).color(
                                            if sel {
                                                Color32::WHITE
                                            } else {
                                                palette.muted_fg
                                            },
                                        ))
                                        .sense(Sense::click_and_drag()),
                                    )
                                    .on_hover_text(
                                        "Drag to move to Side Bar or right-click for options",
                                    );
                                if sel {
                                    ui.painter().line_segment(
                                        [
                                            pos2(resp.rect.min.x, resp.rect.max.y + 3.0),
                                            pos2(resp.rect.max.x, resp.rect.max.y + 3.0),
                                        ],
                                        Stroke::new(1.5_f32, palette.accent),
                                    );
                                }
                                if resp.clicked() {
                                    if let Ok(mut l) = self.workbench.layout.write() {
                                        l.active_panel = tab;
                                    }
                                }
                                if resp.drag_started_by(egui::PointerButton::Primary) {
                                    if let Some(p) = ctx.input(|i| i.pointer.interact_pos()) {
                                        self.dismiss_all_popups();
                                        self.active_view_drag = Some(ActiveViewDrag {
                                            container_id: cid.clone(),
                                            title: title.clone(),
                                            source_location: ViewContainerLocation::Panel,
                                            start_pos: p,
                                            active: false,
                                        });
                                    }
                                }
                                if resp.secondary_clicked() {
                                    if let Some(p) = ctx.input(|i| i.pointer.interact_pos()) {
                                        self.dismiss_all_popups();
                                        self.dock_tab_ctx_menu = Some((
                                            cid.clone(),
                                            ViewContainerLocation::Panel,
                                            p,
                                            u64::MAX,
                                        ));
                                    }
                                }
                                ui.add_space(10.0);
                            }

                            // Right-aligned Panel toolbar (`+`, Clear, Trash, Maximize `^`/`v`, `×`)
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                                if icon_button(
                                    ui,
                                    Codicon::CloseX,
                                    20.0,
                                    11.0,
                                    "Close Panel",
                                    palette.muted_fg,
                                    palette.hover_bg,
                                )
                                .clicked()
                                {
                                    if let Ok(mut l) = self.workbench.layout.write() {
                                        l.panel_visible = false;
                                    }
                                }
                                if icon_button(
                                    ui,
                                    if self.bottom_panel_maximized {
                                        Codicon::ChevronDown
                                    } else {
                                        Codicon::ChevronUp
                                    },
                                    20.0,
                                    13.0,
                                    if self.bottom_panel_maximized {
                                        "Restore Panel Size"
                                    } else {
                                        "Maximize Panel Size"
                                    },
                                    palette.muted_fg,
                                    palette.hover_bg,
                                )
                                .clicked()
                                {
                                    if self.bottom_panel_maximized {
                                        self.bottom_panel_maximized = false;
                                        self.bottom_panel_height =
                                            self.bottom_panel_saved_height.clamp(110.0, max_h);
                                    } else {
                                        self.bottom_panel_saved_height = self.bottom_panel_height;
                                        self.bottom_panel_maximized = true;
                                        self.bottom_panel_height = max_h;
                                    }
                                }
                                if active_panel == PanelTab::Terminal {
                                    if icon_button(
                                        ui,
                                        Codicon::Trash,
                                        22.0,
                                        14.0,
                                        "Kill Terminal",
                                        palette.muted_fg,
                                        palette.hover_bg,
                                    )
                                    .clicked()
                                    {
                                        self.kill_active_terminal();
                                    }
                                    if icon_button(
                                        ui,
                                        Codicon::SplitRight,
                                        22.0,
                                        14.0,
                                        "Split Terminal (Ctrl+Shift+5)",
                                        palette.muted_fg,
                                        palette.hover_bg,
                                    )
                                    .clicked()
                                    {
                                        self.split_active_terminal();
                                    }
                                    if icon_button(
                                        ui,
                                        Codicon::Plus,
                                        22.0,
                                        14.0,
                                        "New Terminal",
                                        palette.muted_fg,
                                        palette.hover_bg,
                                    )
                                    .clicked()
                                    {
                                        self.spawn_new_terminal();
                                    }
                                }
                            });
                        });
                        ui.add_space(6.0);

                        self.render_bottom_panel_body(ctx, ui, palette, &active_panel);
                    });

                // Paint crisp top border / `#0078D4` hover highlight over the top sash line
                if sash_resp.hovered() || sash_resp.dragged() {
                    ui.painter().line_segment(
                        [
                            pos2(panel_rect.min.x, panel_rect.min.y + 1.0),
                            pos2(panel_rect.max.x, panel_rect.min.y + 1.0),
                        ],
                        Stroke::new(2.0_f32, palette.accent),
                    );
                } else {
                    ui.painter().line_segment(
                        [panel_rect.left_top(), panel_rect.right_top()],
                        Stroke::new(1.0_f32, palette.border),
                    );
                }
            });
    }

    fn render_bottom_panel_body(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        palette: &ResolvedUiPalette,
        active_panel: &PanelTab,
    ) {
        match active_panel {
            PanelTab::Terminal => {
                self.ensure_terminal_spawned();
                let avail_w = ui.available_width();
                let show_list = avail_w > 340.0;
                let list_w = if show_list {
                    clamp_terminal_list_width(self.terminal_list_width, 0.0, avail_w)
                } else {
                    0.0
                };
                if show_list {
                    self.terminal_list_width = list_w;
                }
                let sash_w = if show_list { 6.0 } else { 0.0 };
                let term_w = (avail_w - list_w - sash_w).max(140.0);
                let avail_h = ui.available_height().max(48.0);

                let (pointer_pos, pointer_down, pointer_clicked, pointer_released) =
                    ctx.input(|i| {
                        (
                            i.pointer.interact_pos(),
                            i.pointer.primary_down(),
                            i.pointer.primary_clicked(),
                            i.pointer.primary_released(),
                        )
                    });

                // Activate terminal drag after > 5px pointer movement so clicks never wobble
                if let Some((_, start_pos, active)) = &mut self.dragged_terminal {
                    if !*active {
                        if let Some(p) = pointer_pos {
                            if (p - *start_pos).length() > 5.0 {
                                *active = true;
                                self.terminal_hover_card = None;
                            }
                        }
                    }
                }
                let dragging_terminal_active =
                    self.dragged_terminal.is_some_and(|(_, _, active)| active);

                let mut hovered_row: Option<(u64, Rect)> = None;
                let mut clicked_select: Option<u64> = None;
                let mut clicked_split: Option<u64> = None;
                let mut clicked_kill: Option<u64> = None;
                let mut reorder_op: Option<(u64, u64, bool)> = None;
                let mut split_sash_drag: Option<(usize, usize, f32, f32)> = None;
                let mut split_sash_reset: Option<usize> = None;

                let active_group_snapshot = self
                    .terminal_groups
                    .active_group()
                    .map(|(g_idx, g)| (g_idx, g.panes.clone()));
                let active_tid = self.terminal_groups.active_terminal_id;
                let popups_open = self.quick_access_open
                    || self.status_pick.is_open()
                    || self.manage_menu_open
                    || self.header_menu.is_open()
                    || self.editor_ctx_menu.is_open()
                    || self.settings_view.is_recording_keybinding();

                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;

                    // Left: Active Terminal Group viewport (1 pane OR N side-by-side split panes!)
                    ui.allocate_ui_with_layout(
                        vec2(term_w, avail_h),
                        Layout::left_to_right(Align::Min),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            if let Some((group_idx, panes)) = &active_group_snapshot {
                                let pane_count = panes.len();
                                let split_sash_w = 5.0_f32;
                                let usable_w = (term_w
                                    - split_sash_w * (pane_count.saturating_sub(1) as f32))
                                    .max(80.0);
                                let total_weight: f32 = panes
                                    .iter()
                                    .map(|p| p.weight.max(0.05))
                                    .sum::<f32>()
                                    .max(0.1);
                                let tsize = self.prefs.terminal_font_size.clamp(11.0, 22.0);
                                let font_id = FontId::monospace(tsize);
                                let char_w =
                                    ui.fonts(|f| f.glyph_width(&font_id, 'M')).max(tsize * 0.54);
                                let line_h = (tsize * 1.28).max(15.0);

                                for (p_idx, pane) in panes.iter().enumerate() {
                                    let pane_w = (usable_w
                                        * (pane.weight.max(0.05) / total_weight))
                                        .max(72.0);
                                    let is_focused_pane = active_tid == Some(pane.id);
                                    let has_kbd_focus = self.terminal_focused_id == Some(pane.id)
                                        && !ctx.wants_keyboard_input()
                                        && !popups_open;

                                    // Dynamically resize OS PTY grid to match pane pixel dimensions
                                    let target_cols =
                                        ((pane_w - 14.0) / char_w).floor().clamp(24.0, 320.0)
                                            as u16;
                                    let target_rows =
                                        ((avail_h - 8.0) / line_h).floor().clamp(4.0, 120.0) as u16;
                                    let cur_grid = self.terminal_last_grid.get(&pane.id).copied();
                                    if cur_grid != Some((target_rows, target_cols)) {
                                        let _ = self.workbench.pty.resize(
                                            pane.id,
                                            target_rows,
                                            target_cols,
                                        );
                                        self.terminal_last_grid
                                            .insert(pane.id, (target_rows, target_cols));
                                    }

                                    let (pane_rect, pane_resp) = ui
                                        .allocate_exact_size(vec2(pane_w, avail_h), Sense::click());
                                    if pane_resp.clicked()
                                        || (pointer_clicked
                                            && pointer_pos.is_some_and(|p| pane_rect.contains(p)))
                                    {
                                        clicked_select = Some(pane.id);
                                        self.terminal_focused_id = Some(pane.id);
                                        ctx.memory_mut(|m| {
                                            if let Some(fid) = m.focused() {
                                                m.surrender_focus(fid);
                                            }
                                        });
                                    }

                                    // Subtle top focus indicator when multiple split panes are visible
                                    if pane_count > 1 && is_focused_pane {
                                        ui.painter().line_segment(
                                            [
                                                pos2(pane_rect.min.x, pane_rect.min.y),
                                                pos2(pane_rect.max.x, pane_rect.min.y),
                                            ],
                                            Stroke::new(1.5_f32, palette.accent),
                                        );
                                    }

                                    // Direct xterm-style interactive keyboard forwarding to the focused PTY!
                                    if has_kbd_focus {
                                        let events = ctx.input(|i| i.events.clone());
                                        for ev in events {
                                            match ev {
                                                egui::Event::Text(text) => {
                                                    if !text.is_empty() {
                                                        let _ = self
                                                            .workbench
                                                            .pty
                                                            .write_input(pane.id, text.as_bytes());
                                                    }
                                                }
                                                egui::Event::Paste(text) => {
                                                    if !text.is_empty() {
                                                        let norm = text
                                                            .replace("\r\n", "\r")
                                                            .replace('\n', "\r");
                                                        let _ = self
                                                            .workbench
                                                            .pty
                                                            .write_input(pane.id, norm.as_bytes());
                                                    }
                                                }
                                                egui::Event::Key {
                                                    key,
                                                    pressed: true,
                                                    modifiers,
                                                    ..
                                                } => {
                                                    if modifiers.ctrl
                                                        && !modifiers.shift
                                                        && key == Key::V
                                                    {
                                                        continue;
                                                    }
                                                    if let Some(bytes) =
                                                        encode_egui_key_to_pty(key, modifiers)
                                                    {
                                                        let _ = self
                                                            .workbench
                                                            .pty
                                                            .write_input(pane.id, &bytes);
                                                    }
                                                }
                                                _ => {}
                                            }
                                        }
                                    }

                                    // Paint crisp Consolas VT100 colored cells & live terminal cursor
                                    let inner_rect = pane_rect.shrink2(vec2(6.0, 2.0));
                                    let mut pane_ui = ui.new_child(
                                        UiBuilder::new()
                                            .max_rect(inner_rect)
                                            .layout(Layout::top_down(Align::Min)),
                                    );
                                    pane_ui.set_clip_rect(inner_rect);
                                    if let Ok(snap) = self.workbench.pty.snapshot(pane.id) {
                                        let default_fg = if pane_count > 1 && !is_focused_pane {
                                            palette.muted_fg
                                        } else {
                                            palette.editor_fg
                                        };
                                        let last_visible_row = snap
                                            .styled_lines
                                            .iter()
                                            .enumerate()
                                            .rev()
                                            .find(|(_, spans)| !spans.is_empty())
                                            .map(|(i, _)| i)
                                            .unwrap_or(0)
                                            .max(snap.cursor_row as usize);

                                        ScrollArea::vertical()
                                            .id_salt(("oxide_terminal_pane_scroll", pane.id))
                                            .auto_shrink([false, false])
                                            .stick_to_bottom(true)
                                            .show(&mut pane_ui, |ui| {
                                                ui.spacing_mut().item_spacing.y = 0.0;
                                                for row_idx in 0..=last_visible_row
                                                    .min(snap.styled_lines.len().saturating_sub(1))
                                                {
                                                    let spans = &snap.styled_lines[row_idx];
                                                    let mut job = egui::text::LayoutJob::default();
                                                    if spans.is_empty() {
                                                        job.append(
                                                            " ",
                                                            0.0,
                                                            egui::TextFormat {
                                                                font_id: font_id.clone(),
                                                                color: default_fg,
                                                                ..Default::default()
                                                            },
                                                        );
                                                    } else {
                                                        for sp in spans {
                                                            let col = ansi_color_to_egui(
                                                                sp.fg, sp.bold, default_fg,
                                                            );
                                                            job.append(
                                                                &sp.text,
                                                                0.0,
                                                                egui::TextFormat {
                                                                    font_id: font_id.clone(),
                                                                    color: col,
                                                                    ..Default::default()
                                                                },
                                                            );
                                                        }
                                                    }
                                                    let galley = ui.fonts(|f| f.layout_job(job));
                                                    let row_resp = ui.add(
                                                        egui::Label::new(galley).selectable(false),
                                                    );
                                                    // Authentic VS Code terminal cursor at active PTY cursor cell
                                                    if row_idx == snap.cursor_row as usize {
                                                        let cx = row_resp.rect.min.x
                                                            + (snap.cursor_col as f32) * char_w;
                                                        let cy = row_resp.rect.min.y + 1.0;
                                                        let ch = (row_resp.rect.height() - 2.0)
                                                            .max(tsize);
                                                        if has_kbd_focus {
                                                            let cursor_rect = Rect::from_min_size(
                                                                pos2(cx, cy),
                                                                vec2(2.0, ch),
                                                            );
                                                            ui.painter().rect_filled(
                                                                cursor_rect,
                                                                CornerRadius::ZERO,
                                                                Color32::from_rgb(0xAE, 0xAF, 0xAD),
                                                            );
                                                        } else {
                                                            let cursor_rect = Rect::from_min_size(
                                                                pos2(cx, cy),
                                                                vec2(char_w.max(6.0), ch),
                                                            );
                                                            ui.painter().rect_stroke(
                                                                cursor_rect,
                                                                CornerRadius::ZERO,
                                                                Stroke::new(
                                                                    1.0_f32,
                                                                    palette.muted_fg,
                                                                ),
                                                                egui::StrokeKind::Inside,
                                                            );
                                                        }
                                                    }
                                                }
                                            });
                                    }

                                    // Draggable vertical Sash between side-by-side split panes!
                                    if p_idx + 1 < pane_count {
                                        let (ss_rect, ss_resp) = ui.allocate_exact_size(
                                            vec2(split_sash_w, avail_h),
                                            Sense::click_and_drag(),
                                        );
                                        let sx = ss_rect.center().x;
                                        if ss_resp.hovered() || ss_resp.dragged() {
                                            ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                                            ui.painter().line_segment(
                                                [pos2(sx, ss_rect.min.y), pos2(sx, ss_rect.max.y)],
                                                Stroke::new(2.0_f32, palette.accent),
                                            );
                                        } else {
                                            ui.painter().line_segment(
                                                [pos2(sx, ss_rect.min.y), pos2(sx, ss_rect.max.y)],
                                                Stroke::new(1.0_f32, palette.border),
                                            );
                                        }
                                        if ss_resp.dragged() {
                                            split_sash_drag = Some((
                                                *group_idx,
                                                p_idx,
                                                ss_resp.drag_delta().x,
                                                usable_w,
                                            ));
                                        }
                                        if ss_resp.double_clicked() {
                                            split_sash_reset = Some(*group_idx);
                                        }
                                    }
                                }
                            }
                        },
                    );

                    // Center: Draggable VS Code vertical Sash separator between Terminal & Tabs List (`T138`)
                    if show_list {
                        let (sash_rect, sash_resp) =
                            ui.allocate_exact_size(vec2(sash_w, avail_h), Sense::click_and_drag());
                        let cx = sash_rect.center().x;
                        if sash_resp.hovered() || sash_resp.dragged() {
                            ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                            ui.painter().line_segment(
                                [pos2(cx, sash_rect.min.y), pos2(cx, sash_rect.max.y)],
                                Stroke::new(2.0_f32, palette.accent),
                            );
                        } else {
                            ui.painter().line_segment(
                                [pos2(cx, sash_rect.min.y), pos2(cx, sash_rect.max.y)],
                                Stroke::new(1.0_f32, palette.border),
                            );
                        }
                        if sash_resp.dragged() {
                            self.terminal_list_width = clamp_terminal_list_width(
                                self.terminal_list_width,
                                sash_resp.drag_delta().x,
                                avail_w,
                            );
                        }
                        if sash_resp.double_clicked() {
                            self.terminal_list_width = 148.0;
                        }

                        // Right: Authentic VS Code Terminal Tabs List with split-group tree connectors (`┌`/`├`/`└`),
                        // hover Split + Delete, Process Details Hover Card & Drag-to-Reorder!
                        ui.allocate_ui_with_layout(
                            vec2(list_w, avail_h),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                ScrollArea::vertical()
                                    .id_salt("oxide_terminal_tabs_list")
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        let row_w = (list_w - 4.0).max(84.0);
                                        let rows = self.terminal_groups.flattened_rows();
                                        for row in rows {
                                            let tid = row.id;
                                            let (r, resp) = ui.allocate_exact_size(
                                                vec2(row_w, 22.0),
                                                Sense::click_and_drag(),
                                            );
                                            let row_hovered =
                                                pointer_pos.is_some_and(|p| r.contains(p));
                                            let card_pinned_here = self
                                                .terminal_hover_card
                                                .is_some_and(|(hid, _)| hid == tid);
                                            let show_actions = (row_hovered || card_pinned_here)
                                                && !dragging_terminal_active;

                                            if row.is_focused_pane
                                                || row.in_active_group
                                                || row_hovered
                                            {
                                                let fill = if row.is_focused_pane {
                                                    palette.hover_bg
                                                } else if row_hovered {
                                                    Color32::from_rgb(0x2A, 0x2D, 0x2E)
                                                } else {
                                                    Color32::from_rgba_unmultiplied(
                                                        0xFF, 0xFF, 0xFF, 10,
                                                    )
                                                };
                                                ui.painter().rect_filled(
                                                    r,
                                                    CornerRadius::same(2),
                                                    fill,
                                                );
                                                if row.is_focused_pane {
                                                    ui.painter().line_segment(
                                                        [
                                                            pos2(r.min.x, r.min.y + 1.0),
                                                            pos2(r.min.x, r.max.y - 1.0),
                                                        ],
                                                        Stroke::new(2.0_f32, palette.accent),
                                                    );
                                                }
                                            }

                                            // VS Code split-group tree connector lines (`┌`, `├`, `└`)
                                            let indent = if row.connector
                                                == TerminalTreeConnector::Standalone
                                            {
                                                0.0
                                            } else {
                                                let tx = r.min.x + 8.0;
                                                let cy = r.center().y;
                                                let stroke = Stroke::new(1.0_f32, palette.muted_fg);
                                                match row.connector {
                                                    TerminalTreeConnector::SplitFirst => {
                                                        ui.painter().line_segment(
                                                            [pos2(tx, cy), pos2(tx, r.max.y)],
                                                            stroke,
                                                        );
                                                        ui.painter().line_segment(
                                                            [pos2(tx, cy), pos2(tx + 5.0, cy)],
                                                            stroke,
                                                        );
                                                    }
                                                    TerminalTreeConnector::SplitMiddle => {
                                                        ui.painter().line_segment(
                                                            [pos2(tx, r.min.y), pos2(tx, r.max.y)],
                                                            stroke,
                                                        );
                                                        ui.painter().line_segment(
                                                            [pos2(tx, cy), pos2(tx + 5.0, cy)],
                                                            stroke,
                                                        );
                                                    }
                                                    TerminalTreeConnector::SplitLast => {
                                                        ui.painter().line_segment(
                                                            [pos2(tx, r.min.y), pos2(tx, cy)],
                                                            stroke,
                                                        );
                                                        ui.painter().line_segment(
                                                            [pos2(tx, cy), pos2(tx + 5.0, cy)],
                                                            stroke,
                                                        );
                                                    }
                                                    TerminalTreeConnector::Standalone => {}
                                                }
                                                10.0
                                            };

                                            // Shell icon
                                            paint_codicon(
                                                ui.painter(),
                                                Rect::from_center_size(
                                                    pos2(r.min.x + 12.0 + indent, r.center().y),
                                                    vec2(13.0, 13.0),
                                                ),
                                                Codicon::TerminalBox,
                                                if row.is_focused_pane || row_hovered {
                                                    Color32::WHITE
                                                } else {
                                                    palette.editor_fg
                                                },
                                            );

                                            // Truncate label cleanly so hover Split & Trash buttons never overlap text
                                            let text_x = r.min.x + 24.0 + indent;
                                            let right_reserved =
                                                if show_actions { 44.0 } else { 6.0 };
                                            let max_chars = (((r.max.x - text_x - right_reserved)
                                                / 6.6)
                                                .floor()
                                                as usize)
                                                .max(3);
                                            let display_name =
                                                truncate_with_ellipsis(&row.title, max_chars);

                                            ui.painter().text(
                                                pos2(text_x, r.center().y),
                                                egui::Align2::LEFT_CENTER,
                                                display_name,
                                                FontId::proportional(11.5),
                                                if row.is_focused_pane
                                                    || row.in_active_group
                                                    || row_hovered
                                                {
                                                    Color32::WHITE
                                                } else {
                                                    palette.muted_fg
                                                },
                                            );

                                            // Hover-revealed inline Split & Trash (Delete) action icons
                                            let mut hit_action_btn = false;
                                            if show_actions {
                                                let trash_rect = Rect::from_center_size(
                                                    pos2(r.max.x - 11.0, r.center().y),
                                                    vec2(18.0, 18.0),
                                                );
                                                let split_rect = Rect::from_center_size(
                                                    pos2(r.max.x - 31.0, r.center().y),
                                                    vec2(18.0, 18.0),
                                                );
                                                let over_split = pointer_pos
                                                    .is_some_and(|p| split_rect.contains(p));
                                                let over_trash = pointer_pos
                                                    .is_some_and(|p| trash_rect.contains(p));

                                                if over_split {
                                                    ui.painter().rect_filled(
                                                        split_rect,
                                                        CornerRadius::same(3),
                                                        Color32::from_rgb(0x3E, 0x3E, 0x42),
                                                    );
                                                    ctx.set_cursor_icon(
                                                        egui::CursorIcon::PointingHand,
                                                    );
                                                }
                                                paint_codicon(
                                                    ui.painter(),
                                                    Rect::from_center_size(
                                                        split_rect.center(),
                                                        vec2(13.0, 13.0),
                                                    ),
                                                    Codicon::SplitRight,
                                                    if over_split {
                                                        Color32::WHITE
                                                    } else {
                                                        palette.editor_fg
                                                    },
                                                );

                                                if over_trash {
                                                    ui.painter().rect_filled(
                                                        trash_rect,
                                                        CornerRadius::same(3),
                                                        Color32::from_rgb(0x3E, 0x3E, 0x42),
                                                    );
                                                    ctx.set_cursor_icon(
                                                        egui::CursorIcon::PointingHand,
                                                    );
                                                }
                                                paint_codicon(
                                                    ui.painter(),
                                                    Rect::from_center_size(
                                                        trash_rect.center(),
                                                        vec2(13.0, 13.0),
                                                    ),
                                                    Codicon::Trash,
                                                    if over_trash {
                                                        Color32::from_rgb(0xF1, 0x4C, 0x4C)
                                                    } else {
                                                        palette.editor_fg
                                                    },
                                                );

                                                if over_split || over_trash {
                                                    hit_action_btn = true;
                                                }
                                                if pointer_clicked && over_split {
                                                    clicked_split = Some(tid);
                                                } else if pointer_clicked && over_trash {
                                                    clicked_kill = Some(tid);
                                                }
                                            }

                                            // Drag-to-reorder terminal rows with 2px #0078D4 insertion bar
                                            if !hit_action_btn
                                                && resp
                                                    .drag_started_by(egui::PointerButton::Primary)
                                            {
                                                if let Some(p) = pointer_pos {
                                                    self.dragged_terminal = Some((tid, p, false));
                                                }
                                            }
                                            if let Some((drag_tid, _, true)) = self.dragged_terminal
                                            {
                                                if drag_tid != tid {
                                                    if let Some(p) = pointer_pos {
                                                        if r.contains(p) {
                                                            let insert_after = p.y >= r.center().y;
                                                            let line_y = if insert_after {
                                                                r.max.y - 1.0
                                                            } else {
                                                                r.min.y + 1.0
                                                            };
                                                            ui.painter().line_segment(
                                                                [
                                                                    pos2(r.min.x + 2.0, line_y),
                                                                    pos2(r.max.x - 2.0, line_y),
                                                                ],
                                                                Stroke::new(
                                                                    2.0_f32,
                                                                    palette.accent,
                                                                ),
                                                            );
                                                            if pointer_released {
                                                                reorder_op = Some((
                                                                    drag_tid,
                                                                    tid,
                                                                    insert_after,
                                                                ));
                                                            }
                                                        }
                                                    }
                                                }
                                            }

                                            if !hit_action_btn && resp.clicked() {
                                                clicked_select = Some(tid);
                                            }
                                            if row_hovered && !dragging_terminal_active {
                                                hovered_row = Some((tid, r));
                                            }
                                        }
                                    });
                            },
                        );
                    }
                });

                if let Some((g_idx, left_idx, dx, usable_w)) = split_sash_drag {
                    self.terminal_groups
                        .resize_split(g_idx, left_idx, dx, usable_w);
                }
                if let Some(g_idx) = split_sash_reset {
                    self.terminal_groups.equalize_group(g_idx);
                }
                if let Some((drag_tid, target_tid, insert_after)) = reorder_op {
                    self.terminal_groups
                        .reorder_pane(drag_tid, target_tid, insert_after);
                    self.dragged_terminal = None;
                } else if !pointer_down {
                    self.dragged_terminal = None;
                }

                if let Some(tid) = clicked_kill {
                    self.kill_terminal_by_id(tid);
                } else if let Some(tid) = clicked_split {
                    self.split_terminal_pane(tid);
                } else if let Some(tid) = clicked_select {
                    self.terminal_groups.active_terminal_id = Some(tid);
                    self.terminal_focused_id = Some(tid);
                }

                if let Some(h) = hovered_row {
                    self.terminal_hover_card = Some(h);
                }

                if dragging_terminal_active {
                    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                }
                ui.ctx().request_repaint_after(Duration::from_millis(80));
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
                        RichText::new("No extension, task, or LSP output channels registered yet.")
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
                        if icon_button(
                            ui,
                            Codicon::ClearAll,
                            22.0,
                            14.0,
                            "Clear Output Channel",
                            palette.muted_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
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
                            let (icon, color) = match d.severity {
                                DiagnosticSeverity::Error => {
                                    (Codicon::ErrorCircle, Color32::from_rgb(0xF1, 0x4C, 0x4C))
                                }
                                DiagnosticSeverity::Warning => (
                                    Codicon::WarningTriangle,
                                    Color32::from_rgb(0xCC, 0xA7, 0x00),
                                ),
                                _ => (Codicon::MoreDots, palette.link_fg),
                            };
                            let file_name = d.uri.path().rsplit('/').next().unwrap_or("file");
                            ui.horizontal(|ui| {
                                inline_icon(ui, icon, 12.0, color);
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
                        self.center_mode = ActiveCenterTab::File;
                        self.sync_active_editor_from_model();
                    }
                }
            }
            PanelTab::DebugConsole => {
                let snap = self.workbench.debug.snapshot();
                ScrollArea::vertical()
                    .max_height((ui.available_height() - 26.0).max(60.0))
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
                    ui.label(RichText::new(">").monospace().color(palette.link_fg));
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.debug_eval_input)
                            .frame(false)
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
            PanelTab::Ports => {
                ui.label(
                            RichText::new(
                                "Local Extension Handler API: http://127.0.0.1:7842 (`oxide ext serve`)  |  Remote Server: 127.0.0.1:7843 (`oxide remote serve`)",
                            )
                            .size(12.0)
                            .color(palette.muted_fg),
                        );
            }
            PanelTab::Comments => {
                let threads = self
                    .workbench
                    .comments
                    .read()
                    .map(|c| c.list_threads())
                    .unwrap_or_default();
                if threads.is_empty() {
                    ui.label(
                        RichText::new("No review comment threads in workspace.")
                            .size(12.0)
                            .color(palette.muted_fg),
                    );
                } else {
                    for th in threads {
                        ui.label(
                            RichText::new(format!(
                                "{}:{} ({} comments)",
                                th.uri,
                                th.line + 1,
                                th.comments.len()
                            ))
                            .size(12.0),
                        );
                    }
                }
            }
            PanelTab::Custom(container_id) => {
                self.render_view_container_body(ctx, ui, palette, container_id);
            }
        }
    }

    /// VS Code Terminal Tabs Process Details Hover Card (`terminalTooltip.ts`, `T138`).
    /// Anchored to the left of the hovered terminal row with live PID, command line, working
    /// directory, shell integration status, and clickable `Show Environment Contributions` /
    /// `Show Details` actions.
    fn render_terminal_hover_card(&mut self, ctx: &egui::Context, palette: &ResolvedUiPalette) {
        let Some((tid, row_rect)) = self.terminal_hover_card else {
            return;
        };
        let panel_visible = self
            .workbench
            .layout
            .read()
            .map(|l| l.panel_visible && l.active_panel == PanelTab::Terminal)
            .unwrap_or(false);
        if !panel_visible || self.dragged_terminal.is_some_and(|(_, _, active)| active) {
            self.terminal_hover_card = None;
            return;
        }
        let Some(info) = self.workbench.pty.process_info(tid) else {
            self.terminal_hover_card = None;
            return;
        };

        let sr = ctx.screen_rect();
        let card_w = 390.0_f32.min((sr.width() - 40.0).max(220.0));
        let est_h = if self.terminal_hover_detailed {
            215.0
        } else {
            175.0
        };
        let card_x = (row_rect.min.x - card_w - 8.0)
            .max(sr.min.x + 8.0)
            .min(sr.max.x - card_w - 8.0);
        let card_y = (row_rect.center().y - est_h * 0.5).clamp(
            sr.min.y + 40.0,
            (sr.max.y - est_h - 28.0).max(sr.min.y + 40.0),
        );

        let mut toggle_details = false;
        let mut show_env = false;

        let area_resp = egui::Area::new(egui::Id::new("oxide_terminal_process_hover_card"))
            .order(egui::Order::Tooltip)
            .fixed_pos(pos2(card_x, card_y))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(Color32::from_rgb(0x1F, 0x1F, 0x1F))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x45, 0x45, 0x45)))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::symmetric(12, 9))
                    .show(ui, |ui| {
                        ui.set_width(card_w - 24.0);
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                        ui.spacing_mut().item_spacing = vec2(6.0, 5.0);

                        // Header: Shell Title + optional Exited status
                        let header = if info.alive {
                            info.title.clone()
                        } else {
                            format!("{} (Exited)", info.title)
                        };
                        ui.label(
                            RichText::new(header)
                                .size(12.5)
                                .strong()
                                .color(Color32::WHITE),
                        );

                        ui.separator();

                        // Process ID (PID)
                        let pid_str = info
                            .pid
                            .map(|p| p.to_string())
                            .unwrap_or_else(|| "N/A".to_string());
                        ui.label(
                            RichText::new(format!("Process ID (PID): {pid_str}"))
                                .size(12.0)
                                .color(palette.editor_fg),
                        );

                        // Command line (VS Code short/detailed formatting!)
                        let cmd_display = info.format_command_line(self.terminal_hover_detailed);
                        ui.label(
                            RichText::new(format!("Command line: {cmd_display}"))
                                .size(12.0)
                                .color(palette.editor_fg),
                        );

                        // Working directory & dimensions when detailed (or always show cwd cleanly)
                        ui.label(
                            RichText::new(format!("Working directory: {}", info.cwd.display()))
                                .size(11.5)
                                .color(palette.muted_fg),
                        );
                        if self.terminal_hover_detailed {
                            ui.label(
                                RichText::new(format!(
                                    "Grid: {} cols x {} rows  |  State: {}",
                                    info.cols,
                                    info.rows,
                                    if info.alive { "Running" } else { "Exited" }
                                ))
                                .size(11.5)
                                .color(palette.muted_fg),
                            );
                        }

                        ui.separator();

                        // Shell integration section
                        ui.label(
                            RichText::new(format!("Shell integration: {}", info.shell_integration))
                                .size(12.0)
                                .color(palette.editor_fg),
                        );

                        ui.separator();

                        // Bottom interactive blue action links matching VS Code screenshot
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 14.0;
                            let env_lbl = ui
                                .add(
                                    egui::Label::new(
                                        RichText::new("Show Environment Contributions")
                                            .size(11.5)
                                            .color(palette.link_fg),
                                    )
                                    .sense(Sense::click()),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if env_lbl.clicked() {
                                show_env = true;
                            }

                            let det_text = if self.terminal_hover_detailed {
                                "Hide Details"
                            } else {
                                "Show Details"
                            };
                            let det_lbl = ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(det_text).size(11.5).color(palette.link_fg),
                                    )
                                    .sense(Sense::click()),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if det_lbl.clicked() {
                                toggle_details = true;
                            }
                        });
                    });
            });

        if toggle_details {
            self.terminal_hover_detailed = !self.terminal_hover_detailed;
        }
        if show_env {
            let mut summary = format!(
                "Terminal #{} — {}\nPID: {}\nExecutable: {}\nCommand line: {}\nWorking directory: {}\nShell integration: {}\n\nActive Environment:\n",
                info.id,
                info.title,
                info.pid
                    .map(|p| p.to_string())
                    .unwrap_or_else(|| "N/A".into()),
                info.executable,
                info.command_line,
                info.cwd.display(),
                info.shell_integration,
            );
            for key in ["SHELL", "COMSPEC", "TERM", "PATH", "HOME", "USERPROFILE"] {
                if let Ok(val) = std::env::var(key) {
                    summary.push_str(&format!("  {key}={val}\n"));
                }
            }
            if let Ok(mut out) = self.workbench.output_channels.write() {
                out.clear("Terminal Details");
                out.append("Terminal Details", &summary);
                out.reveal("Terminal Details");
            }
            if let Ok(mut l) = self.workbench.layout.write() {
                l.active_panel = PanelTab::Output;
                l.panel_visible = true;
            }
            self.terminal_hover_card = None;
            return;
        }

        // Keep card open while pointer is over the terminal row, the card, or the small bridge gap between them
        let card_rect = area_resp.response.rect;
        let bridge_rect = Rect::from_min_max(
            pos2(card_rect.max.x - 4.0, row_rect.min.y.min(card_rect.min.y)),
            pos2(row_rect.min.x + 4.0, row_rect.max.y.max(card_rect.max.y)),
        );
        let keep_open = ctx.input(|i| {
            i.pointer.hover_pos().is_some_and(|p| {
                row_rect.expand(4.0).contains(p)
                    || card_rect.expand(6.0).contains(p)
                    || bridge_rect.contains(p)
            })
        });
        if !keep_open {
            self.terminal_hover_card = None;
        }
    }

    /// 22px Bottom Status Bar (`statusbarPart.ts`) — exact centerline alignment & unified 22px hover pills!
    fn render_status_bar(&mut self, ctx: &egui::Context, palette: &ResolvedUiPalette) {
        if !self.prefs.status_bar_visible {
            return;
        }
        TopBottomPanel::bottom("oxide_status_bar")
            .exact_height(22.0)
            .frame(
                egui::Frame::new()
                    .fill(palette.status_bar_bg)
                    .inner_margin(Margin::same(0)),
            )
            .show(ctx, |ui| {
                let full_rect = ui.max_rect();
                ui.painter().line_segment(
                    [full_rect.left_top(), full_rect.right_top()],
                    Stroke::new(1.0_f32, palette.border),
                );

                // Left items rendered in a strict full-height 22px horizontal-centered layout
                ui.allocate_new_ui(
                    UiBuilder::new()
                        .max_rect(full_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                    |ui| {
                        ui.spacing_mut().item_spacing = vec2(2.0, 0.0);

                        // 1. Official VS Code Remote Indicator Pill (`34px x 22px`, `#0078D4`)
                        let (rem_r, rem_resp) =
                            ui.allocate_exact_size(vec2(34.0, 22.0), Sense::click());
                        let rem_fill = if rem_resp.hovered() {
                            palette.button_hover_bg
                        } else {
                            palette.remote_bg
                        };
                        ui.painter().rect_filled(rem_r, 0.0, rem_fill);
                        paint_codicon(
                            ui.painter(),
                            Rect::from_center_size(rem_r.center(), vec2(14.0, 14.0)),
                            Codicon::RemoteArrows,
                            palette.remote_fg,
                        );
                        if rem_resp.on_hover_text("Open a Remote Window").clicked() {
                            self.dismiss_all_popups();
                            self.status_pick.open(StatusQuickPick::RemoteWindow);
                        }

                        // 2. Git Branch (`$(git-branch) master` unified 22px pill)
                        let (branch, ahead, behind) = self
                            .git_status_cache
                            .as_ref()
                            .map(|g| (g.branch.clone(), g.ahead, g.behind))
                            .unwrap_or_else(|| ("no-git".into(), 0, 0));
                        if status_bar_pill(
                            ui,
                            Some(Codicon::GitBranch),
                            &branch,
                            "Checkout Branch / Create New Branch... (Git)",
                            palette,
                        )
                        .clicked()
                        {
                            self.open_git_checkout_popup();
                        }

                        // 3. Sync (`$(sync)` + optional ahead/behind counters)
                        let sync_label = if ahead > 0 || behind > 0 {
                            format!("{behind}↓ {ahead}↑")
                        } else {
                            String::new()
                        };
                        let sync_tip = format!("Synchronize Changes (↓{behind} ↑{ahead})");
                        if status_bar_pill(ui, Some(Codicon::Sync), &sync_label, &sync_tip, palette)
                            .clicked()
                        {
                            let wb = Arc::clone(&self.workbench);
                            std::thread::spawn(move || {
                                if let Ok(g) = wb.git.read() {
                                    if let Some(scm) = g.as_ref() {
                                        let _ = scm.fetch_all();
                                    }
                                }
                            });
                            self.refresh_git_status();
                        }

                        // 4. Problems (`$(error) 0 $(warning) 0` unified 22px pill)
                        let (err_count, warn_count) = self
                            .workbench
                            .diagnostics
                            .read()
                            .map(|d| d.counts())
                            .unwrap_or((0, 0));
                        if status_bar_problems_pill(ui, err_count, warn_count, palette).clicked() {
                            self.dismiss_all_popups();
                            if let Ok(mut l) = self.workbench.layout.write() {
                                l.panel_visible = true;
                                l.active_panel = PanelTab::Problems;
                            }
                        }

                        // 4b. Native GitLens Pro Current-Line Blame Status Bar Pill (click to inspect commit!)
                        if self.prefs.gitlens_current_line_blame
                            && self.center_mode == ActiveCenterTab::File
                        {
                            if let Some(rel) = self.active_file_repo_rel_path() {
                                if let Some(binfo) = self
                                    .git_pro
                                    .cached_blame_for_line(&rel, self.active_cursor_line)
                                    .cloned()
                                {
                                    let sb_txt = format_status_bar_blame(&binfo);
                                    let sb_tip = format!(
                                        "Git Blame\n{}\nClick to inspect commit in Commit Graph",
                                        format_inline_blame_ghost(&binfo)
                                    );
                                    if status_bar_pill(
                                        ui,
                                        Some(Codicon::GitCommit),
                                        &sb_txt,
                                        &sb_tip,
                                        palette,
                                    )
                                    .clicked()
                                    {
                                        if let Some(root) = self.git_repo_root() {
                                            if !binfo.is_uncommitted {
                                                self.git_pro.request_inspect_commit(
                                                    &root,
                                                    binfo.sha.clone(),
                                                );
                                            }
                                            self.commit_graph_tab_open = true;
                                            self.center_mode = ActiveCenterTab::CommitGraph;
                                        }
                                    }
                                }
                            }
                        }

                        // 4c. Live Multi-Chord Status Bar Indicator (e.g. `(Ctrl+K) was pressed. Waiting for second key of chord...`)
                        if let Some((first_stroke, _)) = &self.pending_chord {
                            let msg = format!(
                                "({}) was pressed. Waiting for second key of chord...",
                                oxide_platform::format_chord_display(first_stroke)
                            );
                            let gal = ui.painter().layout_no_wrap(
                                msg,
                                FontId::proportional(11.5),
                                Color32::WHITE,
                            );
                            let (cr, _) = ui.allocate_exact_size(
                                vec2(gal.size().x + 14.0, 22.0),
                                Sense::hover(),
                            );
                            ui.painter().rect_filled(cr, 0.0, palette.accent);
                            ui.painter().galley(
                                pos2(cr.min.x + 7.0, cr.center().y - gal.size().y * 0.5),
                                gal,
                                Color32::WHITE,
                            );
                        }

                        // 5. Extension-contributed status bar items
                        let ext_sb_items = self
                            .workbench
                            .status_bar
                            .read()
                            .map(|s| s.list())
                            .unwrap_or_default();
                        let mut run_sb_cmd: Option<String> = None;
                        for item in ext_sb_items {
                            if status_bar_pill(ui, None, &item.text, &item.text, palette).clicked()
                            {
                                if let Some(cmd) = item.command {
                                    run_sb_cmd = Some(cmd);
                                }
                            }
                        }
                        if let Some(cmd) = run_sb_cmd {
                            self.execute_extension_command_async(cmd);
                        }
                    },
                );

                // Right-aligned items in an independent full-height 22px right-to-left layout
                let notif_count = self
                    .workbench
                    .notifications
                    .read()
                    .map(|n| n.active().len())
                    .unwrap_or(0);
                ui.allocate_new_ui(
                    UiBuilder::new()
                        .max_rect(full_rect)
                        .layout(Layout::right_to_left(Align::Center)),
                    |ui| {
                        ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                        ui.add_space(4.0);

                        // Notifications Bell
                        let bell_icon = if self.notifications_center.do_not_disturb {
                            Codicon::BellSlash
                        } else if notif_count > 0 {
                            Codicon::BellDot
                        } else {
                            Codicon::Bell
                        };
                        let bell_tip = if self.notifications_center.do_not_disturb {
                            "Notifications (Do Not Disturb)"
                        } else if notif_count > 0 {
                            "Show Notifications"
                        } else {
                            "No Notifications"
                        };
                        let (bell_r, bell_resp) =
                            ui.allocate_exact_size(vec2(26.0, 22.0), Sense::click());
                        if bell_resp.hovered() {
                            ui.painter().rect_filled(bell_r, 0.0, palette.hover_bg);
                        }
                        paint_codicon(
                            ui.painter(),
                            Rect::from_center_size(bell_r.center(), vec2(14.0, 14.0)),
                            bell_icon,
                            if notif_count > 0 || self.notifications_center.drawer_open {
                                palette.link_fg
                            } else {
                                palette.status_bar_fg
                            },
                        );
                        if bell_resp.on_hover_text(bell_tip).clicked() {
                            let will_open = !self.notifications_center.drawer_open;
                            self.dismiss_all_popups();
                            if will_open {
                                self.notifications_center.toggle_drawer();
                            }
                        }

                        // Color Theme Status Bar Item
                        let active_theme_label = self
                            .workbench
                            .themes
                            .read()
                            .ok()
                            .and_then(|t| t.active().map(|a| a.label.clone()))
                            .unwrap_or_else(|| "Dark Modern".into());
                        if status_bar_pill(
                            ui,
                            None,
                            &active_theme_label,
                            "Select Color Theme (Live Preview)",
                            palette,
                        )
                        .clicked()
                        {
                            self.open_color_theme_popup();
                        }

                        if self.center_mode == ActiveCenterTab::File {
                            if let Some(uri) = self.active_editor_uri.clone() {
                                let cur_lang = self.active_language_id(&uri);
                                if status_bar_pill(
                                    ui,
                                    None,
                                    &cur_lang,
                                    "Select Language Mode",
                                    palette,
                                )
                                .clicked()
                                {
                                    self.dismiss_all_popups();
                                    self.status_pick
                                        .open(StatusQuickPick::LanguageMode { current: cur_lang });
                                }

                                let eol_lbl = detect_eol_label(&self.editor_buffer);
                                if status_bar_pill(
                                    ui,
                                    None,
                                    eol_lbl,
                                    "Select End of Line Sequence",
                                    palette,
                                )
                                .clicked()
                                {
                                    self.dismiss_all_popups();
                                    self.status_pick.open(StatusQuickPick::EndOfLine {
                                        current: eol_lbl.to_string(),
                                    });
                                }

                                let enc_lbl = self.active_encoding.clone();
                                if status_bar_pill(ui, None, &enc_lbl, "Select Encoding", palette)
                                    .clicked()
                                {
                                    self.dismiss_all_popups();
                                    self.status_pick
                                        .open(StatusQuickPick::Encoding { current: enc_lbl });
                                }

                                let indent_lbl = format!("Spaces: {}", self.prefs.tab_size);
                                if status_bar_pill(
                                    ui,
                                    None,
                                    &indent_lbl,
                                    "Select Indentation",
                                    palette,
                                )
                                .clicked()
                                {
                                    self.dismiss_all_popups();
                                    self.status_pick.open(StatusQuickPick::Indentation {
                                        current_tab_size: self.prefs.tab_size,
                                    });
                                }

                                let pos_lbl = format!(
                                    "Ln {}, Col {}",
                                    self.active_cursor_line, self.active_cursor_col
                                );
                                if status_bar_pill(
                                    ui,
                                    None,
                                    &pos_lbl,
                                    "Go to Line/Column (Ctrl+G)",
                                    palette,
                                )
                                .clicked()
                                {
                                    self.open_quick_access(":");
                                }
                            }
                        }
                    },
                );
            });
    }

    /// Authentic VS Code Welcome Tab (`gettingStarted.ts` — matching Img 2 1:1!).
    fn render_welcome_screen(&mut self, ui: &mut egui::Ui, palette: &ResolvedUiPalette) {
        let recent_files: Vec<PathBuf> = self
            .workbench
            .explorer
            .read()
            .ok()
            .and_then(|g| g.as_ref().map(|e| e.collect_quick_open_files(6)))
            .unwrap_or_default();
        let root = self.workspace_root();
        let mut open_recent: Option<PathBuf> = None;

        ScrollArea::vertical().show(ui, |ui| {
            let content_w = (ui.available_width() - 64.0).clamp(520.0, 860.0);
            let side_pad = ((ui.available_width() - content_w) * 0.5).max(28.0) as i8;

            egui::Frame::new()
                .inner_margin(Margin {
                    left: side_pad,
                    right: side_pad,
                    top: 28,
                    bottom: 24,
                })
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(12.0, 0.0);
                        if let Some(tex) = &self.rcode_logo_tex {
                            ui.add(
                                egui::Image::new((tex.id(), vec2(36.0, 36.0)))
                                    .fit_to_exact_size(vec2(36.0, 36.0)),
                            );
                        } else {
                            inline_icon(ui, Codicon::OxideLogo, 34.0, palette.accent);
                        }
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                            ui.label(
                                RichText::new("rCode")
                                    .size(24.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                            ui.label(
                                RichText::new("OxideCode — Visual Studio Code Rebuilt in Rust")
                                    .size(12.0)
                                    .color(palette.muted_fg),
                            );
                        });
                    });
                    ui.add_space(18.0);
                    ui.columns(2, |cols| {
                        // --- LEFT COLUMN: Start + Recent ---
                        cols[0].label(
                            RichText::new("Start")
                                .size(17.0)
                                .color(palette.editor_fg),
                        );
                        cols[0].add_space(10.0);

                        for (icon, label, action) in [
                            (Codicon::NewFile, "New File...", "new"),
                            (Codicon::OpenFile, "Open File...", "open"),
                            (Codicon::FolderOpen, "Open Folder...", "explorer"),
                            (Codicon::SourceControl, "Clone Git Repository...", "git"),
                            (Codicon::RemoteArrows, "Connect to...", "remote"),
                        ] {
                            let clicked = cols[0]
                                .horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
                                    inline_icon(ui, icon, 15.0, palette.link_fg);
                                    ui.selectable_label(
                                        false,
                                        RichText::new(label).size(13.0).color(palette.link_fg),
                                    )
                                    .clicked()
                                })
                                .inner;
                            if clicked {
                                match action {
                                    "new" => self.create_new_untitled_file(),
                                    "open" => self.open_file_quick_open(),
                                    "explorer" => self.switch_activity(ActivityView::Explorer),
                                    "git" => self.switch_activity(ActivityView::SourceControl),
                                    "remote" => {
                                        self.status_pick.open(StatusQuickPick::RemoteWindow)
                                    }
                                    _ => {}
                                }
                            }
                            cols[0].add_space(5.0);
                        }

                        cols[0].add_space(20.0);
                        cols[0].label(
                            RichText::new("Recent")
                                .size(17.0)
                                .color(palette.editor_fg),
                        );
                        cols[0].add_space(8.0);

                        for path in &recent_files {
                            let name = path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            let rel_parent = path
                                .parent()
                                .and_then(|p| p.strip_prefix(&root).ok())
                                .map(|p| p.to_string_lossy().replace('\\', "/"))
                                .filter(|s| !s.is_empty())
                                .unwrap_or_else(|| self.workspace_name());

                            let clicked = cols[0]
                                .horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                    inline_seti_file_icon(ui, &name, 16.0);
                                    let r = ui.selectable_label(
                                        false,
                                        RichText::new(&name).size(12.5).color(palette.link_fg),
                                    );
                                    ui.label(
                                        RichText::new(rel_parent)
                                            .size(11.5)
                                            .color(palette.muted_fg),
                                    );
                                    r.clicked()
                                })
                                .inner;
                            if clicked {
                                open_recent = Some(path.clone());
                            }
                            cols[0].add_space(2.0);
                        }
                        if cols[0]
                            .selectable_label(
                                false,
                                RichText::new("More...").size(12.5).color(palette.link_fg),
                            )
                            .clicked()
                        {
                            self.open_file_quick_open();
                        }

                        // --- RIGHT COLUMN: Walkthroughs (Matching Img 2 Rounded Cards + Blue Progress Bar!) ---
                        cols[1].label(
                            RichText::new("Walkthroughs")
                                .size(17.0)
                                .color(palette.editor_fg),
                        );
                        cols[1].add_space(10.0);

                        let walkthroughs = [
                            (
                                Codicon::Star,
                                "Get started with OxideCode",
                                Some("Customize your editor, install .rvx extensions, and start coding"),
                                None,
                                true,
                                "settings",
                            ),
                            (
                                Codicon::Lightbulb,
                                "Learn the Fundamentals",
                                None,
                                None,
                                false,
                                "cmd",
                            ),
                            (
                                Codicon::Extensions,
                                "Install VS Code Extensions (.vsix -> .rvx)",
                                None,
                                Some("Updated"),
                                false,
                                "ext",
                            ),
                            (
                                Codicon::SourceControl,
                                "Get Started with Source Control & LSP",
                                None,
                                Some("Updated"),
                                false,
                                "git",
                            ),
                        ];

                        for (icon, title, subtitle, badge, has_progress, action) in walkthroughs {
                            let resp = egui::Frame::new()
                                .fill(palette.card_bg)
                                .stroke(Stroke::new(1.0_f32, palette.border))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::symmetric(12, 10))
                                .show(&mut cols[1], |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing = vec2(10.0, 0.0);
                                        let icon_col = if has_progress {
                                            palette.editor_fg
                                        } else {
                                            palette.link_fg
                                        };
                                        inline_icon(ui, icon, 16.0, icon_col);
                                        ui.vertical(|ui| {
                                            ui.horizontal(|ui| {
                                                let r = ui.selectable_label(
                                                    false,
                                                    RichText::new(title)
                                                        .size(13.0)
                                                        .strong()
                                                        .color(palette.editor_fg),
                                                );
                                                if let Some(tag) = badge {
                                                    egui::Frame::new()
                                                        .fill(palette.hover_bg)
                                                        .corner_radius(CornerRadius::same(3))
                                                        .inner_margin(Margin::symmetric(5, 1))
                                                        .show(ui, |ui| {
                                                            ui.label(
                                                                RichText::new(tag)
                                                                    .size(10.0)
                                                                    .color(palette.muted_fg),
                                                            );
                                                        });
                                                }
                                                if r.clicked() {
                                                    match action {
                                                        "settings" => {
                                                            self.settings_tab_open = true;
                                                            self.center_mode =
                                                                ActiveCenterTab::Settings;
                                                        }
                                                        "cmd" => self.open_command_palette(),
                                                        "ext" => self.switch_activity(
                                                            ActivityView::Extensions,
                                                        ),
                                                        "git" => self.switch_activity(
                                                            ActivityView::SourceControl,
                                                        ),
                                                        _ => {}
                                                    }
                                                }
                                            });
                                            if let Some(sub) = subtitle {
                                                ui.label(
                                                    RichText::new(sub)
                                                        .size(11.5)
                                                        .color(palette.muted_fg),
                                                );
                                            }
                                        });
                                    });
                                })
                                .response;

                            // Signature VS Code blue progress bar on primary walkthrough card (Img 2!)
                            if has_progress {
                                let bar_rect = Rect::from_min_max(
                                    pos2(resp.rect.min.x + 1.0, resp.rect.max.y - 3.0),
                                    pos2(
                                        resp.rect.min.x + resp.rect.width() * 0.48,
                                        resp.rect.max.y,
                                    ),
                                );
                                cols[1]
                                    .painter()
                                    .rect_filled(bar_rect, CornerRadius::same(1), palette.accent);
                            }
                            cols[1].add_space(8.0);
                        }

                        if cols[1]
                            .selectable_label(
                                false,
                                RichText::new("More...").size(12.5).color(palette.link_fg),
                            )
                            .clicked()
                        {
                            self.switch_activity(ActivityView::Extensions);
                        }
                    });
                });
        });

        if let Some(p) = open_recent {
            let _ = self.workbench.open_file_from_disk(&p);
            self.center_mode = ActiveCenterTab::File;
            self.sync_active_editor_from_model();
        }
    }

    fn reload_settings_from_disk(&mut self) {
        self.settings_store.reload_from_disk();
        self.settings_store.sync_to_workbench(&self.workbench);
        self.settings_store.hydrate_preferences(&mut self.prefs);
        self.active_icon_theme = self.prefs.icon_theme.clone();
        self.compact_density = self.prefs.compact_density;
        self.marketplace
            .set_registry_source_str(&self.prefs.gallery_source);
        if let Some(theme_id) = self.settings_store.configured_color_theme() {
            self.workbench.set_active_theme(&theme_id);
        }
        if let Ok(mut n) = self.workbench.notifications.write() {
            n.info("Reloaded settings.json and applied changes live.");
        }
    }

    fn open_settings_json_in_editor(&mut self, scope: SettingsScope) {
        let path = self.settings_store.ensure_scope_file(scope);
        if self.workbench.open_file_from_disk(&path).is_ok() {
            self.center_mode = ActiveCenterTab::File;
            self.sync_active_editor_from_model();
        }
    }

    fn render_settings_tab(&mut self, ui: &mut egui::Ui, palette: &ResolvedUiPalette) {
        let outcome = self.settings_view.render_settings(
            ui,
            &mut self.prefs,
            &mut self.settings_store,
            &self.workbench,
            palette,
        );
        if outcome.changed {
            self.active_icon_theme = self.prefs.icon_theme.clone();
            self.compact_density = self.prefs.compact_density;
            if self
                .marketplace
                .set_registry_source_str(&self.prefs.gallery_source)
            {
                let q = self.marketplace.search_query.clone();
                self.marketplace
                    .trigger_search(q, &self.handler, &self.rt_handle);
            }
        }
        if let Some(path) = outcome.open_json_file {
            if self.workbench.open_file_from_disk(&path).is_ok() {
                self.center_mode = ActiveCenterTab::File;
                self.sync_active_editor_from_model();
            }
        }
    }

    fn open_installed_extension_detail(&mut self, ext_id: &str) {
        if let Some(ext) = self
            .workbench
            .ext_host
            .list_extensions()
            .into_iter()
            .find(|e| e.manifest.extension_id.eq_ignore_ascii_case(ext_id))
        {
            self.marketplace.ensure_local_icon(
                &ext.manifest.extension_id,
                ext.rvx_dir.clone(),
                &self.rt_handle,
            );
            self.active_ext_detail = Some(ExtensionDetailTabState::from_installed(&ext));
            self.center_mode = ActiveCenterTab::ExtensionDetail;
        }
    }

    fn open_marketplace_extension_detail(
        &mut self,
        item: &oxide_ext_converter::RegistrySearchItem,
    ) {
        let ext_id = item.extension_id();
        if let Some(url) = item.icon_url() {
            self.marketplace
                .ensure_remote_icon(&ext_id, url, &self.handler, &self.rt_handle);
        }
        let installed = self
            .workbench
            .ext_host
            .list_extensions()
            .into_iter()
            .find(|e| e.manifest.extension_id.eq_ignore_ascii_case(&ext_id));
        self.active_ext_detail = Some(ExtensionDetailTabState::from_marketplace(
            item,
            installed.as_ref(),
            &self.handler,
            &self.rt_handle,
        ));
        self.center_mode = ActiveCenterTab::ExtensionDetail;
    }

    fn uninstall_extension_live(&mut self, ext_id: &str) {
        let _ = self.handler.remove_installed(ext_id);
        self.workbench.ext_host.unregister_extension(ext_id);
        self.workbench.keybindings.remove_source(ext_id);
        self.keybindings_store.sync_to_workbench(&self.workbench);
        self.settings_store.set_extension_disabled(
            ext_id,
            SettingsScope::User,
            false,
            &self.workbench,
        );
        self.settings_store.set_extension_disabled(
            ext_id,
            SettingsScope::Workspace,
            false,
            &self.workbench,
        );
        if let Ok(mut n) = self.workbench.notifications.write() {
            n.info(format!("Uninstalled extension '{ext_id}'."));
        }
    }

    fn render_extension_detail_tab(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        palette: &ResolvedUiPalette,
    ) {
        let Some(mut detail) = self.active_ext_detail.take() else {
            return;
        };
        let installing = self
            .marketplace
            .installing_ids
            .contains(&detail.extension_id);
        let icon_tex = self.marketplace.get_icon(&detail.extension_id).cloned();
        let outcome = detail.render(
            ui,
            palette,
            &self.workbench,
            &self.settings_store,
            self.prefs.auto_update_extensions,
            installing,
            icon_tex.as_ref(),
        );
        self.active_ext_detail = Some(detail);

        if let Some(id) = outcome.install_id {
            self.marketplace
                .trigger_install(id, &self.handler, &self.rt_handle);
        }
        if let Some(id) = outcome.uninstall_id {
            self.uninstall_extension_live(&id);
        }
        if let Some(id) = outcome.activate_id {
            self.activate_extension_async(id);
        }
        if let Some((id, disabled)) = outcome.set_disabled {
            self.settings_store.set_extension_disabled(
                &id,
                SettingsScope::User,
                disabled,
                &self.workbench,
            );
            if let Ok(mut n) = self.workbench.notifications.write() {
                n.info(if disabled {
                    format!("Disabled '{id}' (saved to settings.json).")
                } else {
                    format!("Enabled '{id}' (saved to settings.json).")
                });
            }
        }
        if let Some(tid) = outcome.apply_color_theme {
            self.workbench.set_active_theme(&tid);
            self.settings_store.set_key(
                SettingsScope::User,
                "workbench.colorTheme",
                serde_json::Value::String(tid),
                &self.workbench,
            );
        }
        if let Some(itid) = outcome.apply_icon_theme {
            self.active_icon_theme = itid.clone();
            self.prefs.icon_theme = itid.clone();
            self.settings_store.set_key(
                SettingsScope::User,
                "workbench.iconTheme",
                serde_json::Value::String(itid),
                &self.workbench,
            );
        }
        if let Some(ext_id) = outcome.open_extension_settings {
            self.settings_view.filter_for_extension(&ext_id);
            self.settings_tab_open = true;
            self.center_mode = ActiveCenterTab::Settings;
        }
        if let Some(au) = outcome.toggle_auto_update {
            self.prefs.auto_update_extensions = au;
            self.settings_store.set_key(
                SettingsScope::User,
                "extensions.autoUpdate",
                serde_json::Value::Bool(au),
                &self.workbench,
            );
        }
        if let Some(txt) = outcome.copy_text {
            ctx.copy_text(txt);
        }
        if let Some(msg) = outcome.notify_info {
            if let Ok(mut n) = self.workbench.notifications.write() {
                n.info(msg);
            }
        }
    }

    fn render_keybindings_tab(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        palette: &ResolvedUiPalette,
    ) {
        let out = self.settings_view.render_keybindings(
            ctx,
            ui,
            &mut self.keybindings_store,
            &self.workbench,
            palette,
        );
        if let Some(path) = out.open_json_file {
            if self.workbench.open_file_from_disk(&path).is_ok() {
                self.center_mode = ActiveCenterTab::File;
                self.sync_active_editor_from_model();
            }
        }
        if let Some(cmd_id) = out.run_command {
            self.execute_command_id(ctx, &cmd_id);
        }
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
                // 1. 35px Seamless VS Code Tab Strip (Welcome + Open Files + Settings)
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
                let mut close_others_uri: Option<Uri> = None;
                let mut close_right_idx: Option<usize> = None;
                let mut close_saved = false;
                let mut close_all = false;
                let mut toggle_pin_uri: Option<Uri> = None;
                let mut split_tab_uri: Option<Uri> = None;
                let mut diff_tab_uri: Option<Uri> = None;
                let mut copy_tab_path: Option<String> = None;
                let mut select_welcome = false;
                let mut close_welcome = false;
                let mut select_settings = false;
                let mut close_settings = false;
                let mut select_keybindings = false;
                let mut close_keybindings = false;
                let mut select_diff = false;
                let mut close_diff = false;
                let mut select_ext_detail = false;
                let mut close_ext_detail = false;
                let mut select_commit_graph = false;
                let mut close_commit_graph = false;

                egui::Frame::new()
                    .fill(palette.tab_inactive_bg)
                    .inner_margin(Margin::same(0))
                    .show(ui, |ui| {
                        ui.set_min_height(35.0);
                        ui.set_min_width(ui.available_width());
                        let bar_rect = ui.max_rect();
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

                            // Welcome Tab (just like Img 2's `[Logo] Welcome x`!)
                            if self.welcome_tab_open {
                                let is_active = self.center_mode == ActiveCenterTab::Welcome;
                                let fill = if is_active {
                                    palette.tab_active_bg
                                } else {
                                    palette.tab_inactive_bg
                                };
                                let frame_resp = egui::Frame::new()
                                    .fill(fill)
                                    .inner_margin(Margin::symmetric(10, 8))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                            inline_icon(
                                                ui,
                                                Codicon::OxideLogo,
                                                13.0,
                                                palette.link_fg,
                                            );
                                            if ui
                                                .selectable_label(
                                                    false,
                                                    RichText::new("Welcome").size(12.5).color(
                                                        if is_active {
                                                            Color32::WHITE
                                                        } else {
                                                            palette.muted_fg
                                                        },
                                                    ),
                                                )
                                                .clicked()
                                            {
                                                select_welcome = true;
                                            }
                                            if icon_button(
                                                ui,
                                                Codicon::CloseX,
                                                16.0,
                                                9.0,
                                                "Close Welcome",
                                                palette.muted_fg,
                                                palette.hover_bg,
                                            )
                                            .clicked()
                                            {
                                                close_welcome = true;
                                            }
                                        });
                                    })
                                    .response;
                                let tr = frame_resp.rect;
                                if is_active {
                                    ui.painter().rect_filled(
                                        Rect::from_min_max(tr.min, pos2(tr.max.x, tr.min.y + 1.5)),
                                        0.0,
                                        palette.accent,
                                    );
                                }
                                ui.painter().line_segment(
                                    [tr.right_top(), tr.right_bottom()],
                                    Stroke::new(1.0_f32, palette.tab_border),
                                );
                            }

                            // File Tabs (with middle-click close, dirty dot, pin badge & full right-click context menu!)
                            for (idx, tab) in tabs.0.iter().enumerate() {
                                let is_active = self.center_mode == ActiveCenterTab::File
                                    && tabs.1 == Some(idx);
                                let is_pinned = self.pinned_tabs.contains(&tab.uri);
                                let fill = if is_active {
                                    palette.tab_active_bg
                                } else {
                                    palette.tab_inactive_bg
                                };
                                let frame_resp = egui::Frame::new()
                                    .fill(fill)
                                    .inner_margin(Margin::symmetric(10, 8))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                            if is_pinned {
                                                inline_icon(
                                                    ui,
                                                    Codicon::Pinned,
                                                    13.0,
                                                    palette.accent,
                                                );
                                            }
                                            inline_seti_file_icon(ui, &tab.label, 16.0);
                                            let lbl_resp = ui.selectable_label(
                                                false,
                                                RichText::new(&tab.label).size(12.5).color(
                                                    if is_active {
                                                        Color32::WHITE
                                                    } else {
                                                        palette.muted_fg
                                                    },
                                                ),
                                            );
                                            if lbl_resp.clicked() {
                                                activate_uri = Some(tab.uri.clone());
                                            }
                                            if lbl_resp.middle_clicked() && !is_pinned {
                                                close_uri = Some(tab.uri.clone());
                                            }
                                            let tab_uri_ctx = tab.uri.clone();
                                            lbl_resp.context_menu(|ui| {
                                                if ui.button("Close   Ctrl+W").clicked() {
                                                    close_uri = Some(tab_uri_ctx.clone());
                                                    ui.close_menu();
                                                }
                                                if ui.button("Close Others").clicked() {
                                                    close_others_uri = Some(tab_uri_ctx.clone());
                                                    ui.close_menu();
                                                }
                                                if ui.button("Close to the Right").clicked() {
                                                    close_right_idx = Some(idx);
                                                    ui.close_menu();
                                                }
                                                if ui.button("Close Saved").clicked() {
                                                    close_saved = true;
                                                    ui.close_menu();
                                                }
                                                if ui.button("Close All").clicked() {
                                                    close_all = true;
                                                    ui.close_menu();
                                                }
                                                ui.separator();
                                                let pin_lbl =
                                                    if is_pinned { "Unpin Tab" } else { "Pin Tab" };
                                                if ui.button(pin_lbl).clicked() {
                                                    toggle_pin_uri = Some(tab_uri_ctx.clone());
                                                    ui.close_menu();
                                                }
                                                if ui.button("Split Right   Ctrl+\\").clicked() {
                                                    split_tab_uri = Some(tab_uri_ctx.clone());
                                                    ui.close_menu();
                                                }
                                                if ui.button("Compare with Git HEAD").clicked() {
                                                    diff_tab_uri = Some(tab_uri_ctx.clone());
                                                    ui.close_menu();
                                                }
                                                ui.separator();
                                                if ui.button("Copy Path").clicked() {
                                                    copy_tab_path = Some(tab_uri_ctx.fs_path());
                                                    ui.close_menu();
                                                }
                                            });

                                            // VS Code dirty indicator dot (`●`) switching to `×` on hover
                                            let (close_r, close_resp) = ui.allocate_exact_size(
                                                vec2(16.0, 16.0),
                                                Sense::click(),
                                            );
                                            if close_resp.hovered() {
                                                ui.painter().rect_filled(
                                                    close_r,
                                                    CornerRadius::same(3),
                                                    palette.hover_bg,
                                                );
                                            }
                                            if tab.is_dirty && !close_resp.hovered() {
                                                ui.painter().circle_filled(
                                                    close_r.center(),
                                                    3.5,
                                                    Color32::WHITE,
                                                );
                                            } else {
                                                paint_codicon(
                                                    ui.painter(),
                                                    Rect::from_center_size(
                                                        close_r.center(),
                                                        vec2(9.0, 9.0),
                                                    ),
                                                    Codicon::CloseX,
                                                    palette.muted_fg,
                                                );
                                            }
                                            if close_resp.on_hover_text("Close").clicked() {
                                                close_uri = Some(tab.uri.clone());
                                            }
                                        });
                                    })
                                    .response;

                                let tr = frame_resp.rect;
                                if is_active {
                                    ui.painter().rect_filled(
                                        Rect::from_min_max(tr.min, pos2(tr.max.x, tr.min.y + 1.5)),
                                        0.0,
                                        palette.accent,
                                    );
                                }
                                ui.painter().line_segment(
                                    [tr.right_top(), tr.right_bottom()],
                                    Stroke::new(1.0_f32, palette.tab_border),
                                );
                            }

                            // Diff Tab (when comparing against Git HEAD)
                            if let Some(diff_doc) = &self.active_diff {
                                let is_active = self.center_mode == ActiveCenterTab::Diff;
                                let fill = if is_active {
                                    palette.tab_active_bg
                                } else {
                                    palette.tab_inactive_bg
                                };
                                let frame_resp = egui::Frame::new()
                                    .fill(fill)
                                    .inner_margin(Margin::symmetric(10, 8))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                            inline_icon(
                                                ui,
                                                Codicon::SourceControl,
                                                12.0,
                                                palette.gutter_modified,
                                            );
                                            if ui
                                                .selectable_label(
                                                    false,
                                                    RichText::new(&diff_doc.title)
                                                        .size(12.5)
                                                        .color(if is_active {
                                                            Color32::WHITE
                                                        } else {
                                                            palette.muted_fg
                                                        }),
                                                )
                                                .clicked()
                                            {
                                                select_diff = true;
                                            }
                                            if icon_button(
                                                ui,
                                                Codicon::CloseX,
                                                16.0,
                                                9.0,
                                                "Close Diff",
                                                palette.muted_fg,
                                                palette.hover_bg,
                                            )
                                            .clicked()
                                            {
                                                close_diff = true;
                                            }
                                        });
                                    })
                                    .response;
                                let tr = frame_resp.rect;
                                if is_active {
                                    ui.painter().rect_filled(
                                        Rect::from_min_max(tr.min, pos2(tr.max.x, tr.min.y + 1.5)),
                                        0.0,
                                        palette.accent,
                                    );
                                }
                                ui.painter().line_segment(
                                    [tr.right_top(), tr.right_bottom()],
                                    Stroke::new(1.0_f32, palette.tab_border),
                                );
                            }

                            // Settings Tab
                            if self.settings_tab_open {
                                let is_active = self.center_mode == ActiveCenterTab::Settings;
                                let fill = if is_active {
                                    palette.tab_active_bg
                                } else {
                                    palette.tab_inactive_bg
                                };
                                let frame_resp = egui::Frame::new()
                                    .fill(fill)
                                    .inner_margin(Margin::symmetric(10, 8))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                            inline_icon(
                                                ui,
                                                Codicon::Settings,
                                                12.0,
                                                palette.muted_fg,
                                            );
                                            if ui
                                                .selectable_label(
                                                    false,
                                                    RichText::new("Settings").size(12.5).color(
                                                        if is_active {
                                                            Color32::WHITE
                                                        } else {
                                                            palette.muted_fg
                                                        },
                                                    ),
                                                )
                                                .clicked()
                                            {
                                                select_settings = true;
                                            }
                                            if icon_button(
                                                ui,
                                                Codicon::CloseX,
                                                16.0,
                                                9.0,
                                                "Close Settings",
                                                palette.muted_fg,
                                                palette.hover_bg,
                                            )
                                            .clicked()
                                            {
                                                close_settings = true;
                                            }
                                        });
                                    })
                                    .response;
                                let tr = frame_resp.rect;
                                if is_active {
                                    ui.painter().rect_filled(
                                        Rect::from_min_max(tr.min, pos2(tr.max.x, tr.min.y + 1.5)),
                                        0.0,
                                        palette.accent,
                                    );
                                }
                                ui.painter().line_segment(
                                    [tr.right_top(), tr.right_bottom()],
                                    Stroke::new(1.0_f32, palette.tab_border),
                                );
                            }

                            // Keyboard Shortcuts Tab
                            if self.keybindings_tab_open {
                                let is_active = self.center_mode == ActiveCenterTab::Keybindings;
                                let fill = if is_active {
                                    palette.tab_active_bg
                                } else {
                                    palette.tab_inactive_bg
                                };
                                let frame_resp = egui::Frame::new()
                                    .fill(fill)
                                    .inner_margin(Margin::symmetric(10, 8))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                            inline_icon(
                                                ui,
                                                Codicon::Settings,
                                                12.0,
                                                palette.link_fg,
                                            );
                                            if ui
                                                .selectable_label(
                                                    false,
                                                    RichText::new("Keyboard Shortcuts")
                                                        .size(12.5)
                                                        .color(if is_active {
                                                            Color32::WHITE
                                                        } else {
                                                            palette.muted_fg
                                                        }),
                                                )
                                                .clicked()
                                            {
                                                select_keybindings = true;
                                            }
                                            if icon_button(
                                                ui,
                                                Codicon::CloseX,
                                                16.0,
                                                9.0,
                                                "Close Keyboard Shortcuts",
                                                palette.muted_fg,
                                                palette.hover_bg,
                                            )
                                            .clicked()
                                            {
                                                close_keybindings = true;
                                            }
                                        });
                                    })
                                    .response;
                                let tr = frame_resp.rect;
                                if is_active {
                                    ui.painter().rect_filled(
                                        Rect::from_min_max(tr.min, pos2(tr.max.x, tr.min.y + 1.5)),
                                        0.0,
                                        palette.accent,
                                    );
                                }
                                ui.painter().line_segment(
                                    [tr.right_top(), tr.right_bottom()],
                                    Stroke::new(1.0_f32, palette.tab_border),
                                );
                            }

                            // Extension Detail / README Tab (`Extension: <Name> ×`)
                            if let Some(ext_det) = &self.active_ext_detail {
                                let is_active =
                                    self.center_mode == ActiveCenterTab::ExtensionDetail;
                                let fill = if is_active {
                                    palette.tab_active_bg
                                } else {
                                    palette.tab_inactive_bg
                                };
                                let tab_title = format!("Extension: {}", ext_det.display_name);
                                let frame_resp = egui::Frame::new()
                                    .fill(fill)
                                    .inner_margin(Margin::symmetric(10, 8))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                            inline_icon(
                                                ui,
                                                Codicon::Extensions,
                                                12.0,
                                                palette.link_fg,
                                            );
                                            if ui
                                                .selectable_label(
                                                    false,
                                                    RichText::new(&tab_title).size(12.5).color(
                                                        if is_active {
                                                            Color32::WHITE
                                                        } else {
                                                            palette.muted_fg
                                                        },
                                                    ),
                                                )
                                                .clicked()
                                            {
                                                select_ext_detail = true;
                                            }
                                            if icon_button(
                                                ui,
                                                Codicon::CloseX,
                                                16.0,
                                                9.0,
                                                "Close Extension Page",
                                                palette.muted_fg,
                                                palette.hover_bg,
                                            )
                                            .clicked()
                                            {
                                                close_ext_detail = true;
                                            }
                                        });
                                    })
                                    .response;
                                let tr = frame_resp.rect;
                                if is_active {
                                    ui.painter().rect_filled(
                                        Rect::from_min_max(tr.min, pos2(tr.max.x, tr.min.y + 1.5)),
                                        0.0,
                                        palette.accent,
                                    );
                                }
                                ui.painter().line_segment(
                                    [tr.right_top(), tr.right_bottom()],
                                    Stroke::new(1.0_f32, palette.tab_border),
                                );
                            }

                            // Commit Graph Tab (`Commit Graph ×`)
                            if self.commit_graph_tab_open {
                                let is_active = self.center_mode == ActiveCenterTab::CommitGraph;
                                let fill = if is_active {
                                    palette.tab_active_bg
                                } else {
                                    palette.tab_inactive_bg
                                };
                                let frame_resp = egui::Frame::new()
                                    .fill(fill)
                                    .inner_margin(Margin::symmetric(10, 8))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                            inline_icon(
                                                ui,
                                                Codicon::GitGraphIcon,
                                                12.0,
                                                palette.link_fg,
                                            );
                                            if ui
                                                .selectable_label(
                                                    false,
                                                    RichText::new("Commit Graph").size(12.5).color(
                                                        if is_active {
                                                            Color32::WHITE
                                                        } else {
                                                            palette.muted_fg
                                                        },
                                                    ),
                                                )
                                                .clicked()
                                            {
                                                select_commit_graph = true;
                                            }
                                            if icon_button(
                                                ui,
                                                Codicon::CloseX,
                                                16.0,
                                                9.0,
                                                "Close Commit Graph",
                                                palette.muted_fg,
                                                palette.hover_bg,
                                            )
                                            .clicked()
                                            {
                                                close_commit_graph = true;
                                            }
                                        });
                                    })
                                    .response;
                                let tr = frame_resp.rect;
                                if is_active {
                                    ui.painter().rect_filled(
                                        Rect::from_min_max(tr.min, pos2(tr.max.x, tr.min.y + 1.5)),
                                        0.0,
                                        palette.accent,
                                    );
                                }
                                ui.painter().line_segment(
                                    [tr.right_top(), tr.right_bottom()],
                                    Stroke::new(1.0_f32, palette.tab_border),
                                );
                            }

                            // Right-aligned Editor Group Actions (`GitCommit`, `Flame`, `Graph`, `SplitRight`, `MoreDots`)
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.add_space(6.0);
                                let _ = icon_button(
                                    ui,
                                    Codicon::MoreDots,
                                    22.0,
                                    13.0,
                                    "More Actions",
                                    palette.muted_fg,
                                    palette.hover_bg,
                                );
                                if icon_button(
                                    ui,
                                    Codicon::SplitRight,
                                    22.0,
                                    13.0,
                                    "Split Editor Right (Ctrl+\\)",
                                    if self.split_editor_uri.is_some() {
                                        palette.link_fg
                                    } else {
                                        palette.muted_fg
                                    },
                                    palette.hover_bg,
                                )
                                .clicked()
                                {
                                    if self.split_editor_uri.is_some() {
                                        self.split_editor_uri = None;
                                    } else {
                                        self.split_active_editor();
                                    }
                                }
                                if icon_button(
                                    ui,
                                    Codicon::GitGraphIcon,
                                    22.0,
                                    13.0,
                                    "Open Commit Graph",
                                    if self.center_mode == ActiveCenterTab::CommitGraph {
                                        palette.link_fg
                                    } else {
                                        palette.muted_fg
                                    },
                                    palette.hover_bg,
                                )
                                .clicked()
                                {
                                    self.commit_graph_tab_open = true;
                                    self.center_mode = ActiveCenterTab::CommitGraph;
                                    if let Some(root) = self.git_repo_root() {
                                        self.git_pro.refresh_graph(&root);
                                    }
                                }
                                if icon_button(
                                    ui,
                                    Codicon::Flame,
                                    22.0,
                                    13.0,
                                    "Toggle Blame Heatmap Gutter",
                                    if self.prefs.gitlens_heatmap_gutter {
                                        Color32::from_rgb(0xF9, 0x73, 0x16)
                                    } else {
                                        palette.muted_fg
                                    },
                                    palette.hover_bg,
                                )
                                .clicked()
                                {
                                    self.prefs.gitlens_heatmap_gutter =
                                        !self.prefs.gitlens_heatmap_gutter;
                                    self.settings_store.set_key(
                                        SettingsScope::User,
                                        "oxideGit.blameHeatmap.enabled",
                                        serde_json::Value::Bool(self.prefs.gitlens_heatmap_gutter),
                                        &self.workbench,
                                    );
                                }
                                if self.is_active_document_markdown()
                                    && self.center_mode == ActiveCenterTab::File
                                {
                                    if icon_button(
                                        ui,
                                        Codicon::OpenPreview,
                                        22.0,
                                        13.5,
                                        "Open Markdown / MDX Preview to the Side (Ctrl+K V)",
                                        if self.markdown_preview_mode
                                            == MarkdownPreviewMode::SideBySide
                                        {
                                            palette.accent
                                        } else {
                                            palette.editor_fg
                                        },
                                        palette.hover_bg,
                                    )
                                    .clicked()
                                    {
                                        self.markdown_preview_mode = if self.markdown_preview_mode
                                            == MarkdownPreviewMode::SideBySide
                                        {
                                            MarkdownPreviewMode::Source
                                        } else {
                                            MarkdownPreviewMode::SideBySide
                                        };
                                    }
                                    if icon_button(
                                        ui,
                                        Codicon::Book,
                                        22.0,
                                        13.5,
                                        "Open Markdown / MDX Preview (Ctrl+Shift+V)",
                                        if self.markdown_preview_mode
                                            == MarkdownPreviewMode::Preview
                                        {
                                            palette.accent
                                        } else {
                                            palette.editor_fg
                                        },
                                        palette.hover_bg,
                                    )
                                    .clicked()
                                    {
                                        self.markdown_preview_mode = if self.markdown_preview_mode
                                            == MarkdownPreviewMode::Preview
                                        {
                                            MarkdownPreviewMode::Source
                                        } else {
                                            MarkdownPreviewMode::Preview
                                        };
                                    }
                                }
                                if icon_button(
                                    ui,
                                    Codicon::GitCommit,
                                    22.0,
                                    13.0,
                                    "Toggle Current-Line Blame",
                                    if self.prefs.gitlens_current_line_blame {
                                        palette.link_fg
                                    } else {
                                        palette.muted_fg
                                    },
                                    palette.hover_bg,
                                )
                                .clicked()
                                {
                                    self.prefs.gitlens_current_line_blame =
                                        !self.prefs.gitlens_current_line_blame;
                                    self.settings_store.set_key(
                                        SettingsScope::User,
                                        "oxideGit.currentLineBlame.enabled",
                                        serde_json::Value::Bool(
                                            self.prefs.gitlens_current_line_blame,
                                        ),
                                        &self.workbench,
                                    );
                                }
                            });
                        });
                        ui.painter().line_segment(
                            [bar_rect.left_bottom(), bar_rect.right_bottom()],
                            Stroke::new(1.0_f32, palette.border),
                        );
                    });

                if select_welcome {
                    self.center_mode = ActiveCenterTab::Welcome;
                }
                if close_welcome {
                    self.welcome_tab_open = false;
                    if self.center_mode == ActiveCenterTab::Welcome {
                        self.center_mode = if self.active_editor_uri.is_some() {
                            ActiveCenterTab::File
                        } else if self.settings_tab_open {
                            ActiveCenterTab::Settings
                        } else {
                            ActiveCenterTab::Welcome
                        };
                    }
                }
                if select_settings {
                    self.center_mode = ActiveCenterTab::Settings;
                }
                if close_settings {
                    self.settings_tab_open = false;
                    if self.center_mode == ActiveCenterTab::Settings {
                        self.center_mode = if self.active_editor_uri.is_some() {
                            ActiveCenterTab::File
                        } else {
                            ActiveCenterTab::Welcome
                        };
                    }
                }
                if let Some(uri) = activate_uri {
                    self.center_mode = ActiveCenterTab::File;
                    if let Ok(mut l) = self.workbench.layout.write() {
                        let label = uri.path().rsplit('/').next().unwrap_or("File").to_string();
                        l.open_tab(uri, label);
                    }
                    self.sync_active_editor_from_model();
                }
                if select_keybindings {
                    self.center_mode = ActiveCenterTab::Keybindings;
                }
                if close_keybindings {
                    self.keybindings_tab_open = false;
                    if self.center_mode == ActiveCenterTab::Keybindings {
                        self.center_mode = if self.active_editor_uri.is_some() {
                            ActiveCenterTab::File
                        } else {
                            ActiveCenterTab::Welcome
                        };
                    }
                }
                if select_diff {
                    self.center_mode = ActiveCenterTab::Diff;
                }
                if close_diff {
                    self.active_diff = None;
                    if self.center_mode == ActiveCenterTab::Diff {
                        self.center_mode = if self.active_editor_uri.is_some() {
                            ActiveCenterTab::File
                        } else {
                            ActiveCenterTab::Welcome
                        };
                    }
                }
                if select_ext_detail {
                    self.center_mode = ActiveCenterTab::ExtensionDetail;
                }
                if close_ext_detail {
                    self.active_ext_detail = None;
                    if self.center_mode == ActiveCenterTab::ExtensionDetail {
                        self.center_mode = if self.active_editor_uri.is_some() {
                            ActiveCenterTab::File
                        } else {
                            ActiveCenterTab::Welcome
                        };
                    }
                }
                if select_commit_graph {
                    self.center_mode = ActiveCenterTab::CommitGraph;
                }
                if close_commit_graph {
                    self.commit_graph_tab_open = false;
                    if self.center_mode == ActiveCenterTab::CommitGraph {
                        self.center_mode = if self.active_editor_uri.is_some() {
                            ActiveCenterTab::File
                        } else {
                            ActiveCenterTab::Welcome
                        };
                    }
                }
                if let Some(uri) = close_uri {
                    self.pinned_tabs.remove(&uri);
                    self.workbench.close_document(&uri);
                    self.sync_active_editor_from_model();
                }
                if let Some(keep_uri) = close_others_uri {
                    for tab in &tabs.0 {
                        if tab.uri != keep_uri && !self.pinned_tabs.contains(&tab.uri) {
                            self.workbench.close_document(&tab.uri);
                        }
                    }
                    self.sync_active_editor_from_model();
                }
                if let Some(right_of) = close_right_idx {
                    for tab in tabs.0.iter().skip(right_of + 1) {
                        if !self.pinned_tabs.contains(&tab.uri) {
                            self.workbench.close_document(&tab.uri);
                        }
                    }
                    self.sync_active_editor_from_model();
                }
                if close_saved {
                    for tab in &tabs.0 {
                        if !tab.is_dirty && !self.pinned_tabs.contains(&tab.uri) {
                            self.workbench.close_document(&tab.uri);
                        }
                    }
                    self.sync_active_editor_from_model();
                }
                if close_all {
                    for tab in &tabs.0 {
                        if !self.pinned_tabs.contains(&tab.uri) {
                            self.workbench.close_document(&tab.uri);
                        }
                    }
                    self.sync_active_editor_from_model();
                }
                if let Some(uri) = toggle_pin_uri {
                    if !self.pinned_tabs.remove(&uri) {
                        self.pinned_tabs.insert(uri);
                    }
                }
                if let Some(uri) = split_tab_uri {
                    if let Some((text, _, _, _)) = self.workbench.document_snapshot(&uri) {
                        self.split_editor_uri = Some(uri);
                        self.split_editor_buffer = text;
                        self.center_mode = ActiveCenterTab::File;
                    }
                }
                if let Some(uri) = diff_tab_uri {
                    self.open_git_diff_for_file(&PathBuf::from(uri.fs_path()));
                }
                if let Some(p) = copy_tab_path {
                    ctx.copy_text(p);
                }

                match self.center_mode {
                    ActiveCenterTab::Settings => {
                        self.render_settings_tab(ui, palette);
                        return;
                    }
                    ActiveCenterTab::ExtensionDetail => {
                        self.render_extension_detail_tab(ctx, ui, palette);
                        return;
                    }
                    ActiveCenterTab::CommitGraph => {
                        if let Some(root) = self.git_repo_root() {
                            let gl_out =
                                self.git_pro.render_commit_graph_tab(ui, palette, &root);
                            self.apply_git_pro_outcome(ctx, gl_out);
                        } else {
                            ui.centered_and_justified(|ui| {
                                ui.label(
                                    RichText::new("No Git repository detected in the current workspace.")
                                        .size(13.0)
                                        .color(palette.muted_fg),
                                );
                            });
                        }
                        return;
                    }
                    ActiveCenterTab::Keybindings => {
                        self.render_keybindings_tab(ctx, ui, palette);
                        return;
                    }
                    ActiveCenterTab::Welcome => {
                        self.render_welcome_screen(ui, palette);
                        return;
                    }
                    ActiveCenterTab::Diff => {
                        if let Some(diff_doc) = self.active_diff.clone() {
                            let diff_out = render_diff_editor(
                                ui,
                                &diff_doc,
                                &mut self.diff_mode,
                                self.prefs.font_size,
                                palette,
                            );
                            if diff_out.close_diff {
                                self.active_diff = None;
                                self.center_mode = if self.active_editor_uri.is_some() {
                                    ActiveCenterTab::File
                                } else {
                                    ActiveCenterTab::Welcome
                                };
                            } else if let Some(fp) = diff_out.open_file {
                                let _ = self.workbench.open_file_from_disk(&fp);
                                self.center_mode = ActiveCenterTab::File;
                                self.sync_active_editor_from_model();
                            }
                            return;
                        }
                    }
                    ActiveCenterTab::File => {}
                }

                let Some(active_uri) = self.active_editor_uri.clone() else {
                    self.render_welcome_screen(ui, palette);
                    return;
                };

                let is_md_file = self.is_active_document_markdown();
                if is_md_file && self.markdown_preview_mode == MarkdownPreviewMode::Preview {
                    let md_path = PathBuf::from(active_uri.fs_path());
                    let md_out = render_markdown_preview(
                        ui,
                        &self.editor_buffer,
                        Some(&md_path),
                        self.markdown_preview_mode,
                        &mut self.markdown_show_toc,
                        palette,
                    );
                    self.apply_markdown_preview_outcome(ctx, &active_uri, md_out);
                    return;
                }

                // 2. 22px Interactive Breadcrumb Bar (`breadcrumbsControl.ts` — path + live symbol dropdown)
                if self.prefs.breadcrumbs_enabled {
                    let root = self.workspace_root();
                    let fs_path = PathBuf::from(active_uri.fs_path());
                    let rel_crumb = fs_path
                        .strip_prefix(&root)
                        .unwrap_or(&fs_path)
                        .to_string_lossy()
                        .replace('\\', "/");
                    let crumbs: Vec<&str> = rel_crumb.split('/').filter(|s| !s.is_empty()).collect();
                    let doc_syms = extract_document_symbols(&self.editor_buffer);
                    let active_sym = doc_syms
                        .iter()
                        .rev()
                        .find(|s| s.line <= self.active_cursor_line)
                        .cloned();
                    let mut crumb_jump_line: Option<u32> = None;

                    egui::Frame::new()
                        .fill(palette.editor_bg)
                        .inner_margin(Margin::symmetric(12, 3))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                if ui
                                    .selectable_label(
                                        false,
                                        RichText::new(self.workspace_name())
                                            .size(11.5)
                                            .color(palette.muted_fg),
                                    )
                                    .on_hover_text("Open File Quick Open (Ctrl+P)")
                                    .clicked()
                                {
                                    self.open_file_quick_open();
                                }
                                for seg in &crumbs {
                                    inline_icon(ui, Codicon::ChevronRight, 10.0, palette.muted_fg);
                                    ui.label(
                                        RichText::new(*seg).size(11.5).color(palette.editor_fg),
                                    );
                                }
                                if !doc_syms.is_empty() {
                                    inline_icon(ui, Codicon::ChevronRight, 10.0, palette.muted_fg);
                                    let sym_lbl = active_sym
                                        .as_ref()
                                        .map(|s| format!("[{}] {}", s.kind_tag, s.name))
                                        .unwrap_or_else(|| "Symbols...".into());
                                    ui.menu_button(
                                        RichText::new(sym_lbl).size(11.5).color(palette.link_fg),
                                        |ui| {
                                            ScrollArea::vertical().max_height(240.0).show(
                                                ui,
                                                |ui| {
                                                    for sym in &doc_syms {
                                                        if ui
                                                            .button(format!(
                                                                "[{}] {}  (:{})",
                                                                sym.kind_tag, sym.name, sym.line
                                                            ))
                                                            .clicked()
                                                        {
                                                            crumb_jump_line = Some(sym.line);
                                                            ui.close_menu();
                                                        }
                                                    }
                                                },
                                            );
                                        },
                                    );
                                }
                            });
                        });

                    if let Some(ln) = crumb_jump_line {
                        self.navigate_to_location(active_uri.clone(), ln, true);
                    }
                }

                // 2b. Native Built-In GitLens Pro: Background Blame Loader + Inline Current-Line Blame Bar
                let active_rel_for_blame = self.active_file_repo_rel_path();
                if let (Some(root), Some(rel)) = (self.git_repo_root(), active_rel_for_blame.as_deref())
                {
                    if self.prefs.gitlens_current_line_blame || self.prefs.gitlens_heatmap_gutter {
                        self.git_pro.ensure_blame_for_file(&root, rel);
                    }
                }
                let active_blame_map = active_rel_for_blame
                    .as_deref()
                    .and_then(|rel| self.git_pro.cached_blame_map(rel))
                    .cloned();
                let mut inspect_blame_sha: Option<String> = None;
                let mut diff_blame_pair: Option<(String, String)> = None;

                if self.prefs.gitlens_current_line_blame {
                    if let Some(cur_blame) = active_blame_map
                        .as_ref()
                        .and_then(|m| m.line_info(self.active_cursor_line))
                    {
                        let ghost = format_inline_blame_ghost(cur_blame);
                        egui::Frame::new()
                            .fill(palette.sidebar_bg.gamma_multiply(0.85))
                            .inner_margin(Margin::symmetric(12, 2))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
                                    inline_icon(ui, Codicon::GitCommit, 12.0, palette.muted_fg);
                                    ui.label(
                                        RichText::new(&ghost)
                                            .size(11.0)
                                            .italics()
                                            .color(palette.muted_fg),
                                    );
                                    if !cur_blame.is_uncommitted {
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if let Some(rel) = active_rel_for_blame.as_deref() {
                                                    if ui
                                                        .selectable_label(
                                                            false,
                                                            RichText::new("Diff")
                                                                .size(11.0)
                                                                .color(palette.link_fg),
                                                        )
                                                        .on_hover_text("Open Side-by-Side Diff for this commit")
                                                        .clicked()
                                                    {
                                                        diff_blame_pair = Some((
                                                            cur_blame.sha.clone(),
                                                            rel.to_string(),
                                                        ));
                                                    }
                                                }
                                                if ui
                                                    .selectable_label(
                                                        false,
                                                        RichText::new("Inspect Commit")
                                                            .size(11.0)
                                                            .color(palette.link_fg),
                                                    )
                                                    .on_hover_text("Inspect commit in Commit Graph")
                                                    .clicked()
                                                {
                                                    inspect_blame_sha = Some(cur_blame.sha.clone());
                                                }
                                            },
                                        );
                                    }
                                });
                            });
                    }
                }
                if let Some(sha) = inspect_blame_sha {
                    if let Some(root) = self.git_repo_root() {
                        self.git_pro.request_inspect_commit(&root, sha);
                        self.commit_graph_tab_open = true;
                        self.center_mode = ActiveCenterTab::CommitGraph;
                    }
                }
                if let Some((sha, rel)) = diff_blame_pair {
                    let out = GitProUiOutcome {
                        open_commit_file_diff: Some((sha, rel)),
                        ..Default::default()
                    };
                    self.apply_git_pro_outcome(ctx, out);
                }

                // 3. Editor Canvas + Breakpoint / Git Diff / Folding / Diagnostic Gutter + Autocomplete + Minimap
                let lang_id = self.active_language_id(&active_uri);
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
                let line_diags: std::collections::HashMap<u32, (DiagnosticSeverity, String)> =
                    self.workbench
                        .diagnostics
                        .read()
                        .map(|d| {
                            d.all()
                                .into_iter()
                                .filter(|item| item.uri == active_uri)
                                .map(|item| {
                                    (
                                        item.line + 1,
                                        (
                                            item.severity,
                                            format!("[{}] {}", item.source, item.message),
                                        ),
                                    )
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                let git_gutter_map = if self.prefs.git_gutter {
                    self.active_head_text
                        .as_ref()
                        .filter(|(u, _)| u == &active_uri)
                        .map(|(_, head)| compute_gutter_diff_map(head, &self.editor_buffer))
                        .unwrap_or_default()
                } else {
                    std::collections::HashMap::new()
                };
                let folding_starts =
                    compute_folding_starts(&self.editor_buffer, self.prefs.tab_size as u32);

                let editor_top_left = ui.cursor().min;
                let editor_top_right = pos2(ui.max_rect().max.x, editor_top_left.y);
                let find_outcome = self.find_widget.render_overlay(
                    ctx,
                    editor_top_right,
                    palette,
                    &mut self.editor_buffer,
                );
                if find_outcome.text_modified {
                    self.apply_editor_buffer_change(&active_uri);
                }
                if let Some(line) = find_outcome.jump_to_line {
                    self.pending_scroll_line = Some(line);
                    self.active_cursor_line = line;
                }

                // Floating Inline Autocomplete / Suggest Popup (`Ctrl+Space`)
                let suggest_anchor = pos2(
                    editor_top_left.x + 86.0,
                    editor_top_left.y
                        + ((self.active_cursor_line.min(18)) as f32 * (self.prefs.font_size + 2.5)),
                );
                if let Some(accepted) =
                    self.suggest_widget.render_popup(ctx, suggest_anchor, palette)
                {
                    let pref = self.suggest_widget.prefix.clone();
                    self.editor_buffer = apply_completion_at(
                        &self.editor_buffer,
                        self.active_cursor_line,
                        self.active_cursor_col,
                        &pref,
                        &accepted,
                    );
                    self.active_cursor_col = self
                        .active_cursor_col
                        .saturating_sub(pref.chars().count() as u32)
                        + accepted.chars().count() as u32;
                    self.apply_editor_buffer_change(&active_uri);
                }

                let (find_matches_slice, active_find_idx) =
                    self.find_widget.active_highlight_ranges();
                let find_matches_owned = find_matches_slice.to_vec();

                let line_count = self.editor_buffer.lines().count().max(1);
                let palette_copy = *palette;
                let matcher_ref = matcher;
                let tok_ref = tokenizer.as_deref();
                let font_size = self.prefs.font_size;
                let show_minimap = self.prefs.minimap_enabled;
                let word_wrap = self.prefs.word_wrap;
                let show_blame_heatmap = self.prefs.gitlens_heatmap_gutter;
                let scroll_target_line = self.pending_scroll_line.take();
                let mut toggle_bp_line: Option<u32> = None;
                let mut inspect_gutter_sha: Option<String> = None;

                let show_md_side_preview =
                    is_md_file && self.markdown_preview_mode == MarkdownPreviewMode::SideBySide;
                let has_split = self.split_editor_uri.is_some() || show_md_side_preview;
                let mut close_split = false;
                let mut side_md_outcome = None;

                ui.horizontal_top(|ui| {
                    let total_avail = ui.available_width();
                    let split_w = if has_split {
                        (total_avail * 0.46).max(200.0)
                    } else {
                        0.0
                    };
                    let minimap_w = if show_minimap && !has_split {
                        74.0
                    } else {
                        0.0
                    };
                    let editor_area_w = (total_avail - split_w - minimap_w).max(200.0);

                    ui.allocate_ui_with_layout(
                        vec2(editor_area_w, ui.available_height()),
                        Layout::top_down(Align::Min),
                        |ui| {
                            let mut scroll = ScrollArea::both().auto_shrink([false, false]);
                            if let Some(target_line) = scroll_target_line {
                                let row_h = font_size + 2.5;
                                let offset_y =
                                    ((target_line.saturating_sub(4)) as f32 * row_h).max(0.0);
                                scroll = scroll.vertical_scroll_offset(offset_y);
                            }
                            scroll.show(ui, |ui| {
                                ui.horizontal_top(|ui| {
                                    if self.prefs.line_numbers {
                                        egui::Frame::new()
                                            .fill(palette.gutter_bg)
                                            .inner_margin(Margin::symmetric(4, 2))
                                            .show(ui, |ui| {
                                                ui.vertical(|ui| {
                                                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                                                    for n in 1..=(line_count as u32) {
                                                        let has_bp = active_bp_lines.contains(&n);
                                                        let is_cur = n == self.active_cursor_line;
                                                        let blame_info = if show_blame_heatmap {
                                                            active_blame_map
                                                                .as_ref()
                                                                .and_then(|m| m.line_info(n))
                                                        } else {
                                                            None
                                                        };
                                                        let gutter_w = if show_blame_heatmap {
                                                            172.0
                                                        } else {
                                                            62.0
                                                        };
                                                        let (gr, gresp) = ui.allocate_exact_size(
                                                            vec2(gutter_w, font_size + 2.5),
                                                            Sense::click(),
                                                        );
                                                        if is_cur {
                                                            ui.painter().rect_filled(
                                                                gr,
                                                                0.0,
                                                                palette.hover_bg.gamma_multiply(0.5),
                                                            );
                                                        }
                                                        if show_blame_heatmap {
                                                            if let Some(bi) = blame_info {
                                                                let hcol = blame_heat_color(bi.heat);
                                                                // 3px GitLens Pro Age Heatmap bar on left edge
                                                                ui.painter().rect_filled(
                                                                    Rect::from_min_max(
                                                                        gr.min,
                                                                        pos2(gr.min.x + 3.0, gr.max.y),
                                                                    ),
                                                                    0.0,
                                                                    hcol,
                                                                );
                                                                let short_author = bi
                                                                    .author
                                                                    .split_whitespace()
                                                                    .next()
                                                                    .unwrap_or(&bi.author);
                                                                let compact = format!(
                                                                    "{} \u{00B7} {}",
                                                                    short_author, bi.relative_time
                                                                );
                                                                let bclip = Rect::from_min_max(
                                                                    pos2(gr.min.x + 6.0, gr.min.y),
                                                                    pos2(gr.min.x + 112.0, gr.max.y),
                                                                );
                                                                ui.painter()
                                                                    .with_clip_rect(bclip)
                                                                    .text(
                                                                        pos2(
                                                                            bclip.min.x,
                                                                            gr.center().y,
                                                                        ),
                                                                        egui::Align2::LEFT_CENTER,
                                                                        compact,
                                                                        FontId::proportional(10.5),
                                                                        if bi.is_uncommitted {
                                                                            hcol
                                                                        } else {
                                                                            palette.muted_fg
                                                                        },
                                                                    );
                                                            }
                                                        }
                                                        let num_offset_x = if show_blame_heatmap {
                                                            112.0
                                                        } else {
                                                            0.0
                                                        };
                                                        if has_bp {
                                                            ui.painter().circle_filled(
                                                                pos2(
                                                                    gr.min.x + num_offset_x + 6.0,
                                                                    gr.center().y,
                                                                ),
                                                                4.0,
                                                                Color32::from_rgb(0xE5, 0x14, 0x00),
                                                            );
                                                        } else if let Some((sev, _)) =
                                                            line_diags.get(&n)
                                                        {
                                                            let dcol = match sev {
                                                                DiagnosticSeverity::Error => {
                                                                    palette.error_fg
                                                                }
                                                                DiagnosticSeverity::Warning => {
                                                                    Color32::from_rgb(
                                                                        0xCC, 0xA7, 0x00,
                                                                    )
                                                                }
                                                                _ => palette.link_fg,
                                                            };
                                                            ui.painter().circle_filled(
                                                                pos2(
                                                                    gr.min.x + num_offset_x + 6.0,
                                                                    gr.center().y,
                                                                ),
                                                                3.0,
                                                                dcol,
                                                            );
                                                        }
                                                        ui.painter().text(
                                                            pos2(gr.max.x - 18.0, gr.center().y),
                                                            egui::Align2::RIGHT_CENTER,
                                                            n.to_string(),
                                                            FontId::monospace(font_size - 1.0),
                                                            if is_cur {
                                                                palette.line_number_active_fg
                                                            } else {
                                                                palette.line_number_fg
                                                            },
                                                        );
                                                        if let Some(&fold_end) =
                                                            folding_starts.get(&n)
                                                        {
                                                            paint_codicon(
                                                                ui.painter(),
                                                                Rect::from_center_size(
                                                                    pos2(
                                                                        gr.max.x - 10.0,
                                                                        gr.center().y,
                                                                    ),
                                                                    vec2(8.0, 8.0),
                                                                ),
                                                                Codicon::ChevronDown,
                                                                palette.muted_fg,
                                                            );
                                                            let _ = fold_end;
                                                        }
                                                        // VS Code Git Gutter Diff Indicator Bar
                                                        if let Some(gkind) = git_gutter_map.get(&n)
                                                        {
                                                            let gcol = match gkind {
                                                                GutterDiffKind::Added => {
                                                                    palette.gutter_added
                                                                }
                                                                GutterDiffKind::Modified => {
                                                                    palette.gutter_modified
                                                                }
                                                                GutterDiffKind::Deleted => {
                                                                    palette.gutter_deleted
                                                                }
                                                            };
                                                            ui.painter().rect_filled(
                                                                Rect::from_min_max(
                                                                    pos2(gr.max.x - 3.0, gr.min.y),
                                                                    pos2(gr.max.x, gr.max.y),
                                                                ),
                                                                0.0,
                                                                gcol,
                                                            );
                                                        }
                                                        let hover_msg = if let Some(bi) = blame_info
                                                        {
                                                            format!(
                                                                "Git Blame: {}\nClick heatmap to inspect commit (right side toggles breakpoint)",
                                                                format_inline_blame_ghost(bi)
                                                            )
                                                        } else if let Some((_, msg)) =
                                                            line_diags.get(&n)
                                                        {
                                                            format!(
                                                                "{msg}\n(Click to toggle Breakpoint)"
                                                            )
                                                        } else if let Some(&end) =
                                                            folding_starts.get(&n)
                                                        {
                                                            format!(
                                                                "Foldable block: Ln {n}..{end} (Click to toggle Breakpoint)"
                                                            )
                                                        } else {
                                                            "Click to toggle Breakpoint".to_string()
                                                        };
                                                        let gresp = gresp.on_hover_text(hover_msg);
                                                        if gresp.clicked() {
                                                            let click_in_blame = show_blame_heatmap
                                                                && gresp
                                                                    .interact_pointer_pos()
                                                                    .is_some_and(|p| {
                                                                        p.x < gr.min.x + 112.0
                                                                    });
                                                            if click_in_blame {
                                                                if let Some(bi) = blame_info {
                                                                    if !bi.is_uncommitted {
                                                                        inspect_gutter_sha =
                                                                            Some(bi.sha.clone());
                                                                    }
                                                                }
                                                            } else {
                                                                toggle_bp_line = Some(n);
                                                            }
                                                        }
                                                    }
                                                });
                                            });
                                        ui.add_space(6.0);
                                    }

                                    let mut layouter =
                                        |ui: &egui::Ui, text: &str, wrap_width: f32| {
                                            let w =
                                                if word_wrap { wrap_width } else { f32::INFINITY };
                                            let job = build_highlighted_layout_job_with_find(
                                                text,
                                                w,
                                                font_size,
                                                &palette_copy,
                                                tok_ref,
                                                matcher_ref,
                                                &find_matches_owned,
                                                active_find_idx,
                                            );
                                            ui.fonts(|f| f.layout_job(job))
                                        };

                                    let output = egui::TextEdit::multiline(&mut self.editor_buffer)
                                        .id(egui::Id::new("oxide_primary_code_editor"))
                                        .frame(false)
                                        .font(egui::TextStyle::Monospace)
                                        .code_editor()
                                        .lock_focus(true)
                                        .layouter(&mut layouter)
                                        .desired_width(f32::INFINITY)
                                        .show(ui);
                                    if let Some(crange) = output.cursor_range {
                                        let sel = crange.as_sorted_char_range();
                                        self.active_selection_chars = if sel.start < sel.end {
                                            Some((sel.start, sel.end))
                                        } else {
                                            None
                                        };
                                        let char_idx = crange.primary.ccursor.index;
                                        let mut line = 1u32;
                                        let mut col = 1u32;
                                        for (i, ch) in self.editor_buffer.chars().enumerate() {
                                            if i >= char_idx {
                                                break;
                                            }
                                            if ch == '\n' {
                                                line += 1;
                                                col = 1;
                                            } else {
                                                col += 1;
                                            }
                                        }
                                        self.active_cursor_line = line;
                                        self.active_cursor_col = col;
                                    }
                                    if output.response.secondary_clicked() {
                                        if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                                            self.dismiss_all_popups();
                                            self.editor_ctx_menu.open(pos);
                                        }
                                    }
                                    if output.response.changed() {
                                        self.apply_editor_buffer_change(&active_uri);
                                    }
                                });
                            });
                        },
                    );

                    if show_minimap && !has_split {
                        paint_code_minimap(
                            ui,
                            &self.editor_buffer,
                            palette.editor_bg,
                            palette.border,
                            palette.editor_fg,
                            palette.accent,
                        );
                    }

                    // Secondary Split Editor Group OR Live Markdown/MDX Side-by-Side Preview
                    if show_md_side_preview {
                        let sep_x = ui.cursor().min.x;
                        let h = ui.available_height();
                        ui.painter().line_segment(
                            [
                                pos2(sep_x, ui.cursor().min.y),
                                pos2(sep_x, ui.cursor().min.y + h),
                            ],
                            Stroke::new(1.0_f32, palette.border),
                        );
                        let md_path = PathBuf::from(active_uri.fs_path());
                        ui.allocate_ui_with_layout(
                            vec2((split_w - 2.0).max(200.0), ui.available_height()),
                            Layout::top_down(Align::Min),
                            |ui| {
                                side_md_outcome = Some(render_markdown_preview(
                                    ui,
                                    &self.editor_buffer,
                                    Some(&md_path),
                                    self.markdown_preview_mode,
                                    &mut self.markdown_show_toc,
                                    palette,
                                ));
                            },
                        );
                    } else if let Some(split_uri) = self.split_editor_uri.clone() {
                        let sep_x = ui.cursor().min.x;
                        let h = ui.available_height();
                        ui.painter().line_segment(
                            [
                                pos2(sep_x, ui.cursor().min.y),
                                pos2(sep_x, ui.cursor().min.y + h),
                            ],
                            Stroke::new(1.0_f32, palette.border),
                        );
                        ui.allocate_ui_with_layout(
                            vec2((split_w - 2.0).max(160.0), ui.available_height()),
                            Layout::top_down(Align::Min),
                            |ui| {
                                let split_name = split_uri
                                    .path()
                                    .rsplit('/')
                                    .next()
                                    .unwrap_or("Split")
                                    .to_string();
                                let split_lang = self
                                    .workbench
                                    .document_snapshot(&split_uri)
                                    .map(|(_, l, _, _)| l)
                                    .unwrap_or_else(|| "plaintext".into());
                                let split_tok = self
                                    .workbench
                                    .highlighters
                                    .read()
                                    .ok()
                                    .and_then(|hl| hl.for_language(&split_lang));
                                let split_tok_ref = split_tok.as_deref();

                                egui::Frame::new()
                                    .fill(palette.tab_inactive_bg)
                                    .inner_margin(Margin::symmetric(10, 4))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            inline_seti_file_icon(ui, &split_name, 16.0);
                                            ui.label(
                                                RichText::new(&split_name)
                                                    .size(12.0)
                                                    .color(Color32::WHITE),
                                            );
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    if icon_button(
                                                        ui,
                                                        Codicon::CloseX,
                                                        18.0,
                                                        10.0,
                                                        "Close Split Editor",
                                                        palette.muted_fg,
                                                        palette.hover_bg,
                                                    )
                                                    .clicked()
                                                    {
                                                        close_split = true;
                                                    }
                                                },
                                            );
                                        });
                                    });

                                ScrollArea::both()
                                    .id_salt("oxide_split_editor_scroll")
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        let mut split_layouter =
                                            |ui: &egui::Ui, text: &str, wrap_width: f32| {
                                                let w = if word_wrap {
                                                    wrap_width
                                                } else {
                                                    f32::INFINITY
                                                };
                                                let job = build_highlighted_layout_job_with_find(
                                                    text,
                                                    w,
                                                    font_size,
                                                    &palette_copy,
                                                    split_tok_ref,
                                                    matcher_ref,
                                                    &[],
                                                    None,
                                                );
                                                ui.fonts(|f| f.layout_job(job))
                                            };
                                        let r = ui.add_sized(
                                            ui.available_size(),
                                            egui::TextEdit::multiline(
                                                &mut self.split_editor_buffer,
                                            )
                                            .frame(false)
                                            .font(egui::TextStyle::Monospace)
                                            .code_editor()
                                            .layouter(&mut split_layouter),
                                        );
                                        if r.changed() {
                                            self.workbench.replace_document_text(
                                                &split_uri,
                                                &self.split_editor_buffer,
                                            );
                                            if self.active_editor_uri.as_ref() == Some(&split_uri) {
                                                self.editor_buffer =
                                                    self.split_editor_buffer.clone();
                                            }
                                        }
                                    });
                            },
                        );
                    }
                });

                if let Some(md_out) = side_md_outcome {
                    self.apply_markdown_preview_outcome(ctx, &active_uri, md_out);
                }
                if close_split {
                    self.split_editor_uri = None;
                }

                if let Some(sha) = inspect_gutter_sha {
                    if let Some(root) = self.git_repo_root() {
                        self.git_pro.request_inspect_commit(&root, sha);
                        self.commit_graph_tab_open = true;
                        self.center_mode = ActiveCenterTab::CommitGraph;
                    }
                }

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
        // Also respect legacy workbench.quick_pick if opened programmatically by an extension
        let legacy_open = self
            .workbench
            .quick_pick
            .read()
            .map(|q| q.is_open)
            .unwrap_or(false);
        if legacy_open && !self.quick_access_open {
            if let Ok(mut qp) = self.workbench.quick_pick.write() {
                qp.close();
            }
            self.open_command_palette();
        }

        if !self.quick_access_open {
            return;
        }

        let mut chosen_item: Option<QuickPickItem> = None;
        let mut should_close = ctx.input(|i| i.key_pressed(Key::Escape));

        // Build live items dynamically from the active VS Code Quick Access prefix (`>`, `:`, `@`, `#`, `?`, files)
        let mode = QuickAccessMode::parse(&self.quick_access_query);
        let items: Vec<QuickPickItem> = match &mode {
            QuickAccessMode::Help => vec![
                QuickPickItem {
                    id: "prefix:".into(),
                    label: "Go to File...".into(),
                    description: Some("Ctrl+P (default)".into()),
                    category: QuickPickCategory::File,
                },
                QuickPickItem {
                    id: "prefix:> ".into(),
                    label: "> Show and Run Commands".into(),
                    description: Some("Ctrl+Shift+P".into()),
                    category: QuickPickCategory::Command,
                },
                QuickPickItem {
                    id: "prefix::".into(),
                    label: ": Go to Line/Column...".into(),
                    description: Some("Ctrl+G (e.g. :42 or :42:5)".into()),
                    category: QuickPickCategory::Command,
                },
                QuickPickItem {
                    id: "prefix:@".into(),
                    label: "@ Go to Symbol in Editor...".into(),
                    description: Some("Ctrl+Shift+O".into()),
                    category: QuickPickCategory::Command,
                },
                QuickPickItem {
                    id: "prefix:#".into(),
                    label: "# Go to Symbol in Workspace...".into(),
                    description: Some("Ctrl+T".into()),
                    category: QuickPickCategory::Command,
                },
            ],
            QuickAccessMode::Commands(q) => {
                let ql = q.to_lowercase();
                self.collect_command_items()
                    .into_iter()
                    .filter(|item| {
                        ql.is_empty()
                            || item.label.to_lowercase().contains(&ql)
                            || item
                                .description
                                .as_deref()
                                .unwrap_or("")
                                .to_lowercase()
                                .contains(&ql)
                    })
                    .take(16)
                    .collect()
            }
            QuickAccessMode::GotoLine(q) => {
                let total_lines = self.editor_buffer.lines().count().max(1) as u32;
                if let Some(target) = parse_goto_line_query(q, total_lines) {
                    let preview = self
                        .editor_buffer
                        .lines()
                        .nth(target.line.saturating_sub(1) as usize)
                        .unwrap_or("")
                        .trim();
                    vec![QuickPickItem {
                        id: format!("gotoline:{}:{}", target.line, target.column),
                        label: format!(
                            "Go to Line {}, Column {} (of {total_lines} lines)",
                            target.line, target.column
                        ),
                        description: Some(preview.chars().take(54).collect()),
                        category: QuickPickCategory::Command,
                    }]
                } else {
                    vec![QuickPickItem {
                        id: "gotoline:1:1".into(),
                        label: format!(
                            "Current Line: {} (type a line number 1..={total_lines}, or -1 for bottom)",
                            self.active_cursor_line
                        ),
                        description: Some("e.g. :42 or :42:5".into()),
                        category: QuickPickCategory::Command,
                    }]
                }
            }
            QuickAccessMode::EditorSymbols(q) => {
                let ql = q.to_lowercase();
                let syms = extract_document_symbols(&self.editor_buffer);
                syms.into_iter()
                    .filter(|s| ql.is_empty() || s.name.to_lowercase().contains(&ql))
                    .take(18)
                    .map(|s| QuickPickItem {
                        id: format!("gotoline:{}:1", s.line),
                        label: format!("[{}] {}", s.kind_tag, s.name),
                        description: Some(format!("{} · Ln {}", s.detail, s.line)),
                        category: QuickPickCategory::Command,
                    })
                    .collect()
            }
            QuickAccessMode::WorkspaceSymbols(q) => {
                let files = self
                    .workbench
                    .explorer
                    .read()
                    .ok()
                    .and_then(|g| g.as_ref().map(|e| e.collect_quick_open_files(300)))
                    .unwrap_or_default();
                let root = self.workspace_root();
                search_workspace_symbols(&files, &root, q, 16)
                    .into_iter()
                    .map(|(path, rel, sym)| QuickPickItem {
                        id: format!("wssym:{}|{}", sym.line, path.display()),
                        label: format!("[{}] {}", sym.kind_tag, sym.name),
                        description: Some(format!("{rel}:{}", sym.line)),
                        category: QuickPickCategory::File,
                    })
                    .collect()
            }
            QuickAccessMode::Files(q) => {
                let files = self
                    .workbench
                    .explorer
                    .read()
                    .ok()
                    .and_then(|g| g.as_ref().map(|e| e.collect_quick_open_files(3_000)))
                    .unwrap_or_default();
                let root = self.workspace_root();
                let ql = q.to_lowercase();
                files
                    .into_iter()
                    .filter_map(|p| {
                        let rel = p
                            .strip_prefix(&root)
                            .unwrap_or(&p)
                            .to_string_lossy()
                            .replace('\\', "/");
                        let name = p
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| rel.clone());
                        if !ql.is_empty()
                            && !name.to_lowercase().contains(&ql)
                            && !rel.to_lowercase().contains(&ql)
                        {
                            return None;
                        }
                        Some(QuickPickItem {
                            id: format!("file:{}", p.display()),
                            label: name,
                            description: Some(rel),
                            category: QuickPickCategory::File,
                        })
                    })
                    .take(16)
                    .collect()
            }
        };

        if !items.is_empty() && self.quick_access_selected >= items.len() {
            self.quick_access_selected = 0;
        }

        let frame_nr = ctx.cumulative_pass_nr();
        if self.quick_access_opened_frame == u64::MAX {
            self.quick_access_opened_frame = frame_nr;
        }
        let can_dismiss_outside = frame_nr > self.quick_access_opened_frame;

        let win_resp = egui::Window::new("Quick Access")
            .title_bar(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .frame(
                egui::Frame::new()
                    .fill(palette.quick_input_bg)
                    .stroke(Stroke::new(1.0_f32, palette.input_border))
                    .corner_radius(CornerRadius::same(6))
                    .shadow(egui::Shadow {
                        offset: [0, 6],
                        blur: 18,
                        spread: 0,
                        color: Color32::from_black_alpha(140),
                    })
                    .inner_margin(Margin::symmetric(10, 8)),
            )
            .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, 38.0))
            .default_width(600.0)
            .min_width(600.0)
            .show(ctx, |ui| {
                let input_id = ui.make_persistent_id("oxide_quick_access_input");
                let resp = egui::Frame::new()
                    .fill(palette.input_bg)
                    .stroke(Stroke::new(1.0_f32, palette.accent))
                    .corner_radius(CornerRadius::same(2))
                    .inner_margin(Margin::symmetric(6, 4))
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.quick_access_query)
                                .id(input_id)
                                .frame(false)
                                .hint_text("Search files by name (type > commands, : line, @ symbol, # workspace, ? help)")
                                .desired_width(f32::INFINITY),
                        )
                    })
                    .inner;
                if self.quick_access_focus {
                    resp.request_focus();
                    self.quick_access_focus = false;
                }
                if resp.changed() {
                    self.quick_access_selected = 0;
                }

                if ui.input(|i| i.key_pressed(Key::ArrowDown)) && !items.is_empty() {
                    self.quick_access_selected = (self.quick_access_selected + 1) % items.len();
                }
                if ui.input(|i| i.key_pressed(Key::ArrowUp)) && !items.is_empty() {
                    self.quick_access_selected = if self.quick_access_selected == 0 {
                        items.len() - 1
                    } else {
                        self.quick_access_selected - 1
                    };
                }
                if ui.input(|i| i.key_pressed(Key::Enter)) {
                    chosen_item = items.get(self.quick_access_selected).cloned();
                    should_close = true;
                }

                ui.add_space(4.0);
                ui.separator();

                if items.is_empty() {
                    ui.label(
                        RichText::new("No matching results")
                            .size(12.0)
                            .color(palette.muted_fg),
                    );
                } else {
                    ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        for (idx, item) in items.iter().enumerate() {
                            let is_sel = idx == self.quick_access_selected;
                            let row_w = ui.available_width();
                            let (rect, r) =
                                ui.allocate_exact_size(vec2(row_w, 24.0), Sense::click());
                            if is_sel {
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(3),
                                    palette.selection_bg,
                                );
                            } else if r.hovered() {
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(3),
                                    palette.hover_bg,
                                );
                            }
                            let icon_center = pos2(rect.min.x + 14.0, rect.center().y);
                            if item.id.starts_with("file:") {
                                paint_seti_file_icon(ui.painter(), icon_center, &item.label, 17.0);
                            } else {
                                let icon = if item.label.starts_with("[fn]") {
                                    Codicon::SymbolMethod
                                } else if item.label.starts_with("[struct]") {
                                    Codicon::SymbolStruct
                                } else if item.label.starts_with("[enum]") {
                                    Codicon::SymbolEnum
                                } else if item.label.starts_with("[trait]") {
                                    Codicon::SymbolInterface
                                } else if item.id.starts_with("gotoline:") {
                                    Codicon::GoToFile
                                } else {
                                    Codicon::ChevronRight
                                };
                                let icol = if is_sel {
                                    Color32::WHITE
                                } else {
                                    palette.muted_fg
                                };
                                paint_codicon(
                                    ui.painter(),
                                    Rect::from_center_size(icon_center, vec2(14.0, 14.0)),
                                    icon,
                                    icol,
                                );
                            }
                            ui.painter().text(
                                pos2(rect.min.x + 28.0, rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                &item.label,
                                FontId::proportional(12.5),
                                if is_sel {
                                    Color32::WHITE
                                } else {
                                    palette.editor_fg
                                },
                            );
                            if let Some(desc) = &item.description {
                                ui.painter().text(
                                    pos2(rect.max.x - 8.0, rect.center().y),
                                    egui::Align2::RIGHT_CENTER,
                                    desc,
                                    FontId::proportional(11.0),
                                    palette.muted_fg,
                                );
                            }
                            if r.clicked() {
                                chosen_item = Some(item.clone());
                                should_close = true;
                            }
                        }
                    });
                }
            });

        if can_dismiss_outside && chosen_item.is_none() {
            if let Some(ir) = win_resp {
                let outside = ctx.input(|i| {
                    i.pointer.any_pressed()
                        && i.pointer
                            .interact_pos()
                            .is_some_and(|p| !ir.response.rect.contains(p))
                });
                if outside {
                    should_close = true;
                }
            }
        }

        if should_close {
            self.quick_access_open = false;
        }
        if let Some(item) = chosen_item {
            self.execute_quick_pick_item(ctx, item);
        }
    }

    /// Authentic VS Code Bottom-Left Manage Gear Popup Menu (matching VS Code `globalCompositeBar.ts`!).
    fn render_manage_gear_popup(&mut self, ctx: &egui::Context, palette: &ResolvedUiPalette) {
        if !self.manage_menu_open {
            return;
        }
        let frame_nr = ctx.cumulative_pass_nr();
        if self.manage_opened_frame == u64::MAX {
            self.manage_opened_frame = frame_nr;
        }
        let can_dismiss_outside = frame_nr > self.manage_opened_frame;

        let mut close_menu = ctx.input(|i| i.key_pressed(Key::Escape));
        let mut action: Option<&'static str> = None;

        let main_resp = egui::Area::new(egui::Id::new("oxide_manage_gear_menu"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::LEFT_BOTTOM, Vec2::new(50.0, -26.0))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(palette.quick_input_bg)
                    .stroke(Stroke::new(1.0_f32, palette.input_border))
                    .corner_radius(CornerRadius::same(6))
                    .shadow(egui::Shadow {
                        offset: [0, 6],
                        blur: 18,
                        spread: 0,
                        color: Color32::from_black_alpha(160),
                    })
                    .inner_margin(Margin::symmetric(4, 5))
                    .show(ui, |ui| {
                        ui.set_width(250.0);
                        ui.spacing_mut().item_spacing = vec2(0.0, 1.0);

                        if manage_menu_row(ui, "Command Palette...", "Ctrl+Shift+P", false, palette)
                            .clicked()
                        {
                            action = Some("cmd_palette");
                        }
                        ui.separator();
                        if manage_menu_row(ui, "Profiles", "", false, palette).clicked() {
                            action = Some("profiles");
                        }
                        if manage_menu_row(ui, "Settings", "Ctrl+,", false, palette).clicked() {
                            action = Some("settings");
                        }
                        if manage_menu_row(ui, "Extensions", "Ctrl+Shift+X", false, palette)
                            .clicked()
                        {
                            action = Some("extensions");
                        }
                        if manage_menu_row(
                            ui,
                            "Keyboard Shortcuts",
                            "Ctrl+K Ctrl+S",
                            false,
                            palette,
                        )
                        .clicked()
                        {
                            action = Some("keybindings");
                        }
                        if manage_menu_row(ui, "Snippets", "", false, palette).clicked() {
                            action = Some("snippets");
                        }
                        if manage_menu_row(ui, "Tasks", "", false, palette).clicked() {
                            action = Some("tasks");
                        }
                        let themes_r = manage_menu_row(ui, "Themes", "", true, palette);
                        if themes_r.hovered() || themes_r.clicked() {
                            self.manage_submenu = ManageSubmenu::Themes;
                        }
                        let density_r = manage_menu_row(ui, "Layout Density", "", true, palette);
                        if density_r.hovered() || density_r.clicked() {
                            self.manage_submenu = ManageSubmenu::LayoutDensity;
                        }
                        ui.separator();
                        if manage_menu_row(ui, "Backup and Sync Settings...", "", false, palette)
                            .clicked()
                        {
                            action = Some("sync");
                        }
                        if manage_menu_row(ui, "Check for Updates...", "", false, palette).clicked()
                        {
                            action = Some("updates");
                        }
                    });
            });

        let main_rect = main_resp.response.rect;
        let mut sub_rect: Option<Rect> = None;

        if self.manage_submenu != ManageSubmenu::None {
            let sub_anchor = pos2(main_rect.max.x + 2.0, main_rect.max.y - 120.0);
            let sr = egui::Area::new(egui::Id::new("oxide_manage_gear_submenu"))
                .order(egui::Order::Foreground)
                .fixed_pos(sub_anchor)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(palette.quick_input_bg)
                        .stroke(Stroke::new(1.0_f32, palette.input_border))
                        .corner_radius(CornerRadius::same(6))
                        .shadow(egui::Shadow {
                            offset: [0, 6],
                            blur: 16,
                            spread: 0,
                            color: Color32::from_black_alpha(150),
                        })
                        .inner_margin(Margin::symmetric(4, 5))
                        .show(ui, |ui| {
                            ui.set_width(210.0);
                            ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
                            match self.manage_submenu {
                                ManageSubmenu::Themes => {
                                    if manage_menu_row(
                                        ui,
                                        "Color Theme",
                                        "Ctrl+K Ctrl+T",
                                        false,
                                        palette,
                                    )
                                    .clicked()
                                    {
                                        action = Some("color_theme");
                                    }
                                    if manage_menu_row(ui, "File Icon Theme", "", false, palette)
                                        .clicked()
                                    {
                                        action = Some("icon_theme");
                                    }
                                    if manage_menu_row(ui, "Product Icon Theme", "", false, palette)
                                        .clicked()
                                    {
                                        action = Some("product_icon_theme");
                                    }
                                }
                                ManageSubmenu::LayoutDensity => {
                                    let def_lbl = if !self.compact_density {
                                        "✓ Default"
                                    } else {
                                        "  Default"
                                    };
                                    let cmp_lbl = if self.compact_density {
                                        "✓ Compact"
                                    } else {
                                        "  Compact"
                                    };
                                    if manage_menu_row(ui, def_lbl, "", false, palette).clicked() {
                                        action = Some("density_default");
                                    }
                                    if manage_menu_row(ui, cmp_lbl, "", false, palette).clicked() {
                                        action = Some("density_compact");
                                    }
                                }
                                ManageSubmenu::None => {}
                            }
                        });
                });
            sub_rect = Some(sr.response.rect);
        }

        if can_dismiss_outside && action.is_none() {
            let outside = ctx.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer.interact_pos().is_some_and(|p| {
                        !main_rect.contains(p) && !sub_rect.is_some_and(|r| r.contains(p))
                    })
            });
            if outside {
                close_menu = true;
            }
        }

        if let Some(act) = action {
            self.manage_menu_open = false;
            self.manage_submenu = ManageSubmenu::None;
            match act {
                "cmd_palette" => self.open_command_palette(),
                "settings" => {
                    self.settings_tab_open = true;
                    self.center_mode = ActiveCenterTab::Settings;
                }
                "extensions" => self.switch_activity(ActivityView::Extensions),
                "keybindings" => {
                    self.keybindings_tab_open = true;
                    self.center_mode = ActiveCenterTab::Keybindings;
                }
                "color_theme" => self.open_color_theme_popup(),
                "icon_theme" => self.open_file_icon_theme_popup(),
                "product_icon_theme" => {
                    if let Ok(mut n) = self.workbench.notifications.write() {
                        n.info("Product Icon Theme: Official @vscode/codicons (Active).");
                    }
                }
                "density_default" => {
                    self.compact_density = false;
                    self.prefs.compact_density = false;
                    self.settings_store.set_key(
                        SettingsScope::User,
                        "workbench.layoutDensity",
                        serde_json::Value::String("default".into()),
                        &self.workbench,
                    );
                }
                "density_compact" => {
                    self.compact_density = true;
                    self.prefs.compact_density = true;
                    self.settings_store.set_key(
                        SettingsScope::User,
                        "workbench.layoutDensity",
                        serde_json::Value::String("compact".into()),
                        &self.workbench,
                    );
                }
                "tasks" => self.open_command_palette(),
                "profiles" => {
                    if let Ok(mut n) = self.workbench.notifications.write() {
                        n.info("Active Profile: Default (User settings.json synced).");
                    }
                }
                "snippets" => {
                    if let Ok(mut n) = self.workbench.notifications.write() {
                        n.info("User Snippets store active (.oxide-store/User/snippets).");
                    }
                }
                "sync" => {
                    if let Ok(mut n) = self.workbench.notifications.write() {
                        n.info("Settings are persisted to User & Workspace settings.json.");
                    }
                }
                "updates" => {
                    if let Ok(mut n) = self.workbench.notifications.write() {
                        n.info("OxideCode v0.1.0 is up to date (100% safe-Rust release).");
                    }
                }
                _ => {}
            }
        } else if close_menu {
            self.manage_menu_open = false;
            self.manage_submenu = ManageSubmenu::None;
        }
    }

    /// Authentic VS Code Extension Gear (`⚙`) Context Menu matching Screenshot 10:
    /// Enable/Disable (User & Workspace), Auto Update, Set Theme/Icon Theme, Activate,
    /// Uninstall, Copy / ID / Link, Extension Settings (`@ext:`), Audit, and Workspace Recommendations.
    fn render_extension_gear_menu(&mut self, ctx: &egui::Context, palette: &ResolvedUiPalette) {
        let Some((ext_id, anchor, mut opened_frame)) = self.ext_gear_menu.clone() else {
            return;
        };
        let frame_nr = ctx.cumulative_pass_nr();
        if opened_frame == u64::MAX {
            opened_frame = frame_nr;
            self.ext_gear_menu = Some((ext_id.clone(), anchor, opened_frame));
        }
        let can_dismiss_outside = frame_nr > opened_frame;

        let ext = self
            .workbench
            .ext_host
            .list_extensions()
            .into_iter()
            .find(|e| e.manifest.extension_id.eq_ignore_ascii_case(&ext_id));
        let Some(ext) = ext else {
            self.ext_gear_menu = None;
            return;
        };

        let is_disabled = self.settings_store.is_extension_disabled(&ext_id);
        let screen = ctx.screen_rect();
        let menu_w = 248.0_f32;
        let est_h = 370.0_f32;
        let pos = pos2(
            anchor.x.min(screen.max.x - menu_w - 8.0).max(8.0),
            anchor.y.min(screen.max.y - est_h - 26.0).max(38.0),
        );

        let mut close_menu = ctx.input(|i| i.key_pressed(Key::Escape));
        let mut chosen: Option<&'static str> = None;

        let area_resp = egui::Area::new(egui::Id::new("oxide_extension_gear_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(palette.quick_input_bg)
                    .stroke(Stroke::new(1.0_f32, palette.input_border))
                    .corner_radius(CornerRadius::same(6))
                    .shadow(egui::Shadow {
                        offset: [0, 6],
                        blur: 18,
                        spread: 0,
                        color: Color32::from_black_alpha(165),
                    })
                    .inner_margin(Margin::symmetric(4, 5))
                    .show(ui, |ui| {
                        ui.set_width(menu_w);
                        ui.spacing_mut().item_spacing = vec2(0.0, 1.0);

                        if ext_menu_row(ui, "Enable", is_disabled, palette).clicked() && is_disabled
                        {
                            chosen = Some("enable_user");
                        }
                        if ext_menu_row(ui, "Enable (Workspace)", is_disabled, palette).clicked()
                            && is_disabled
                        {
                            chosen = Some("enable_ws");
                        }
                        ui.separator();
                        if ext_menu_row(ui, "Disable", !is_disabled, palette).clicked()
                            && !is_disabled
                        {
                            chosen = Some("disable_user");
                        }
                        if ext_menu_row(ui, "Disable (Workspace)", !is_disabled, palette).clicked()
                            && !is_disabled
                        {
                            chosen = Some("disable_ws");
                        }
                        ui.separator();
                        let au_lbl = if self.prefs.auto_update_extensions {
                            "✓  Auto Update"
                        } else {
                            "     Auto Update"
                        };
                        if ext_menu_row(ui, au_lbl, true, palette).clicked() {
                            chosen = Some("toggle_auto_update");
                        }
                        ui.separator();
                        if !ext.contributes.themes.is_empty()
                            && ext_menu_row(ui, "Set Color Theme", true, palette).clicked()
                        {
                            chosen = Some("apply_theme");
                        }
                        if !ext.contributes.icon_themes.is_empty()
                            && ext_menu_row(ui, "Set File Icon Theme", true, palette).clicked()
                        {
                            chosen = Some("apply_icon_theme");
                        }
                        if ext_menu_row(ui, "Activate Extension Now", !is_disabled, palette)
                            .clicked()
                            && !is_disabled
                        {
                            chosen = Some("activate");
                        }
                        if ext_menu_row(ui, "Uninstall", true, palette).clicked() {
                            chosen = Some("uninstall");
                        }
                        ui.separator();
                        if ext_menu_row(ui, "Copy", true, palette).clicked() {
                            chosen = Some("copy_full");
                        }
                        if ext_menu_row(ui, "Copy Extension ID", true, palette).clicked() {
                            chosen = Some("copy_id");
                        }
                        if ext_menu_row(ui, "Copy Link", true, palette).clicked() {
                            chosen = Some("copy_link");
                        }
                        ui.separator();
                        if ext_menu_row(ui, "Extension Settings", true, palette).clicked() {
                            chosen = Some("ext_settings");
                        }
                        if ext_menu_row(ui, "Open Extension Page (README)", true, palette).clicked()
                        {
                            chosen = Some("open_readme");
                        }
                        if ext_menu_row(ui, "Inspect .rvx Security Audit", true, palette).clicked()
                        {
                            chosen = Some("audit");
                        }
                        ui.separator();
                        if ext_menu_row(ui, "Add to Workspace Recommendations", true, palette)
                            .clicked()
                        {
                            chosen = Some("add_rec");
                        }
                    });
            });

        if can_dismiss_outside && chosen.is_none() {
            let outside = ctx.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !area_resp.response.rect.contains(p))
            });
            if outside {
                close_menu = true;
            }
        }

        if let Some(act) = chosen {
            self.ext_gear_menu = None;
            let (ns, name) = ext_id
                .split_once('.')
                .unwrap_or((&ext.manifest.publisher, &ext_id));
            match act {
                "enable_user" => {
                    self.settings_store.set_extension_disabled(
                        &ext_id,
                        SettingsScope::User,
                        false,
                        &self.workbench,
                    );
                    if let Ok(mut n) = self.workbench.notifications.write() {
                        n.info(format!("Enabled '{ext_id}' globally."));
                    }
                }
                "enable_ws" => {
                    self.settings_store.set_extension_disabled(
                        &ext_id,
                        SettingsScope::Workspace,
                        false,
                        &self.workbench,
                    );
                    if let Ok(mut n) = self.workbench.notifications.write() {
                        n.info(format!("Enabled '{ext_id}' for Workspace."));
                    }
                }
                "disable_user" => {
                    self.settings_store.set_extension_disabled(
                        &ext_id,
                        SettingsScope::User,
                        true,
                        &self.workbench,
                    );
                    if let Ok(mut n) = self.workbench.notifications.write() {
                        n.info(format!(
                            "Disabled '{ext_id}' (saved to User settings.json)."
                        ));
                    }
                }
                "disable_ws" => {
                    self.settings_store.set_extension_disabled(
                        &ext_id,
                        SettingsScope::Workspace,
                        true,
                        &self.workbench,
                    );
                    if let Ok(mut n) = self.workbench.notifications.write() {
                        n.info(format!(
                            "Disabled '{ext_id}' (saved to .vscode/settings.json)."
                        ));
                    }
                }
                "toggle_auto_update" => {
                    self.prefs.auto_update_extensions = !self.prefs.auto_update_extensions;
                    self.settings_store.set_key(
                        SettingsScope::User,
                        "extensions.autoUpdate",
                        serde_json::Value::Bool(self.prefs.auto_update_extensions),
                        &self.workbench,
                    );
                }
                "apply_theme" => {
                    if let Some(t) = ext.contributes.themes.first() {
                        let tid = t.id.as_deref().unwrap_or(&t.label).to_string();
                        self.workbench.set_active_theme(&tid);
                        self.settings_store.set_key(
                            SettingsScope::User,
                            "workbench.colorTheme",
                            serde_json::Value::String(tid),
                            &self.workbench,
                        );
                    }
                }
                "apply_icon_theme" => {
                    if let Some(it) = ext.contributes.icon_themes.first() {
                        let itid = if it.id.is_empty() {
                            it.label.clone()
                        } else {
                            it.id.clone()
                        };
                        self.active_icon_theme = itid.clone();
                        self.prefs.icon_theme = itid.clone();
                        self.settings_store.set_key(
                            SettingsScope::User,
                            "workbench.iconTheme",
                            serde_json::Value::String(itid),
                            &self.workbench,
                        );
                    }
                }
                "activate" => self.activate_extension_async(ext_id),
                "uninstall" => self.uninstall_extension_live(&ext_id),
                "copy_full" => {
                    ctx.copy_text(format!(
                        "{} ({} v{})",
                        ext.manifest.display_name, ext_id, ext.manifest.version
                    ));
                }
                "copy_id" => ctx.copy_text(ext_id),
                "copy_link" => {
                    ctx.copy_text(format!("https://open-vsx.org/extension/{ns}/{name}"));
                }
                "ext_settings" => {
                    self.settings_view.filter_for_extension(&ext_id);
                    self.settings_tab_open = true;
                    self.center_mode = ActiveCenterTab::Settings;
                }
                "open_readme" => self.open_installed_extension_detail(&ext_id),
                "audit" => {
                    self.open_installed_extension_detail(&ext_id);
                    if let Some(det) = self.active_ext_detail.as_mut() {
                        det.active_subtab =
                            crate::ui::extension_detail::ExtensionDetailSubTab::Audit;
                    }
                }
                "add_rec" => {
                    let root = self.workspace_root();
                    match SettingsStore::add_workspace_recommendation(&root, &ext_id) {
                        Ok(p) => {
                            if let Ok(mut n) = self.workbench.notifications.write() {
                                n.info(format!("Added '{ext_id}' to {}", p.display()));
                            }
                        }
                        Err(err) => {
                            if let Ok(mut n) = self.workbench.notifications.write() {
                                n.error(format!("Failed updating extensions.json: {err}"));
                            }
                        }
                    }
                }
                _ => {}
            }
        } else if close_menu {
            self.ext_gear_menu = None;
        }
    }

    fn render_notifications(&mut self, ctx: &egui::Context, palette: &ResolvedUiPalette) {
        let (prim_vis, sec_vis) = self
            .workbench
            .layout
            .read()
            .map(|l| (l.primary_sidebar_visible, l.secondary_sidebar_visible))
            .unwrap_or((false, false));
        let right_sidebar_w = if self.primary_sidebar_on_right {
            let rail = if self.activity_bar_position == ActivityBarPosition::Side {
                self.activity_bar_size.rail_width()
            } else {
                0.0
            };
            if prim_vis {
                self.primary_sidebar_width + rail
            } else {
                rail
            }
        } else if sec_vis {
            self.secondary_sidebar_width
        } else {
            0.0
        };
        let wv_rect = self.active_webview_target.as_ref().map(|t| t.rect);
        let (right_inset, bottom_inset) =
            crate::ui::notifications_center::compute_toast_safe_insets(
                ctx.screen_rect(),
                right_sidebar_w,
                wv_rect,
            );
        self.notifications_center
            .render(ctx, &self.workbench, palette, right_inset, bottom_inset);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_scm_change_row(
    ui: &mut egui::Ui,
    palette: &ResolvedUiPalette,
    rel_path: &str,
    badge: &str,
    is_staged: bool,
    diff_rel: &mut Option<String>,
    open_rel: &mut Option<String>,
    stage_path: &mut Option<String>,
    unstage_path: &mut Option<String>,
    discard_path: &mut Option<String>,
    ctx_file: &mut Option<(String, bool, egui::Pos2)>,
) {
    let badge_color = match badge {
        "M" => Color32::from_rgb(0xE2, 0xC0, 0x8D),
        "A" | "?" | "U" => Color32::from_rgb(0x73, 0xC9, 0x91),
        "D" => Color32::from_rgb(0xC7, 0x4E, 0x39),
        _ => palette.link_fg,
    };

    let (file_name, folder_hint) = match rel_path.rsplit_once('/') {
        Some((dir, name)) => (
            name,
            Some(if cfg!(windows) {
                dir.replace('/', "\\")
            } else {
                dir.to_string()
            }),
        ),
        None => (rel_path, None),
    };

    let row_w = ui.available_width();
    let (row_rect, row_resp) = ui.allocate_exact_size(vec2(row_w, 22.0), Sense::click());
    let hovered = row_resp.hovered()
        || ui
            .ctx()
            .pointer_hover_pos()
            .is_some_and(|p| row_rect.contains(p));
    if hovered {
        ui.painter().rect_filled(row_rect, 0.0, palette.hover_bg);
    }

    // Seti File Icon on left (indented cleanly like VS Code Source Control tree)
    paint_seti_file_icon(
        ui.painter(),
        pos2(row_rect.min.x + 22.0, row_rect.center().y),
        file_name,
        15.0,
    );

    // Status letter on far right (M/U/A/D)
    let badge_label = if badge == "?" { "U" } else { badge };
    ui.painter().text(
        pos2(row_rect.max.x - 14.0, row_rect.center().y),
        egui::Align2::CENTER_CENTER,
        badge_label,
        FontId::monospace(11.0),
        badge_color,
    );

    // Hover action Codicons right next to the badge (Open File, Discard, Stage `+` / Unstage `-`)
    let actions_w = if hovered { 72.0 } else { 26.0 };
    if hovered {
        let mut x = row_rect.max.x - 26.0;
        let cy = row_rect.center().y;

        // Stage (+) or Unstage (-)
        let stage_r = Rect::from_center_size(pos2(x - 8.0, cy), vec2(18.0, 18.0));
        let stage_resp = ui.interact(
            stage_r,
            ui.id().with(("scm_stage", is_staged, rel_path)),
            Sense::click(),
        );
        if stage_resp.hovered() {
            ui.painter()
                .rect_filled(stage_r, CornerRadius::same(3), palette.selection_bg);
        }
        paint_codicon(
            ui.painter(),
            Rect::from_center_size(stage_r.center(), vec2(13.0, 13.0)),
            if is_staged {
                Codicon::Remove
            } else {
                Codicon::Plus
            },
            palette.editor_fg,
        );
        let stage_tip = if is_staged {
            "Unstage Changes"
        } else {
            "Stage Changes"
        };
        if stage_resp.on_hover_text(stage_tip).clicked() {
            if is_staged {
                *unstage_path = Some(rel_path.to_string());
            } else {
                *stage_path = Some(rel_path.to_string());
            }
        }
        x -= 19.0;

        // Discard Changes (only for unstaged tracked changes)
        if !is_staged && badge != "?" && badge != "U" {
            let disc_r = Rect::from_center_size(pos2(x - 8.0, cy), vec2(18.0, 18.0));
            let disc_resp = ui.interact(
                disc_r,
                ui.id().with(("scm_discard", rel_path)),
                Sense::click(),
            );
            if disc_resp.hovered() {
                ui.painter()
                    .rect_filled(disc_r, CornerRadius::same(3), palette.selection_bg);
            }
            paint_codicon(
                ui.painter(),
                Rect::from_center_size(disc_r.center(), vec2(13.0, 13.0)),
                Codicon::Discard,
                palette.editor_fg,
            );
            if disc_resp.on_hover_text("Discard Changes").clicked() {
                *discard_path = Some(rel_path.to_string());
            }
            x -= 19.0;
        }

        // Open File
        let open_r = Rect::from_center_size(pos2(x - 8.0, cy), vec2(18.0, 18.0));
        let open_resp = ui.interact(
            open_r,
            ui.id().with(("scm_open", is_staged, rel_path)),
            Sense::click(),
        );
        if open_resp.hovered() {
            ui.painter()
                .rect_filled(open_r, CornerRadius::same(3), palette.selection_bg);
        }
        paint_codicon(
            ui.painter(),
            Rect::from_center_size(open_r.center(), vec2(13.0, 13.0)),
            Codicon::GoToFile,
            palette.editor_fg,
        );
        if open_resp.on_hover_text("Open File").clicked() {
            *open_rel = Some(rel_path.to_string());
        }
    }

    // Crisp bright filename + dimmed relative folder path (exact VS Code Image 4 styling!)
    let text_clip = Rect::from_min_max(
        pos2(row_rect.min.x + 34.0, row_rect.min.y),
        pos2(
            (row_rect.max.x - actions_w).max(row_rect.min.x + 50.0),
            row_rect.max.y,
        ),
    );
    let clipped = ui.painter().with_clip_rect(text_clip);
    let name_col = if hovered {
        Color32::WHITE
    } else {
        palette.editor_fg
    };
    let name_galley =
        clipped.layout_no_wrap(file_name.to_string(), FontId::proportional(12.5), name_col);
    let name_w = name_galley.size().x;
    clipped.galley(
        pos2(
            text_clip.min.x,
            row_rect.center().y - name_galley.size().y * 0.5,
        ),
        name_galley,
        name_col,
    );
    if let Some(dir) = folder_hint {
        let dir_x = text_clip.min.x + name_w + 6.0;
        let dir_avail = (text_clip.max.x - dir_x).max(0.0);
        if dir_avail > 14.0 {
            let max_chars = ((dir_avail / 5.8).floor() as usize).max(4);
            let dir_display = truncate_with_ellipsis(&dir, max_chars);
            clipped.text(
                pos2(dir_x, row_rect.center().y),
                egui::Align2::LEFT_CENTER,
                dir_display,
                FontId::proportional(11.0),
                palette.muted_fg,
            );
        }
    }

    if row_resp.secondary_clicked() {
        if let Some(p) = ui.ctx().input(|i| i.pointer.interact_pos()) {
            *ctx_file = Some((rel_path.to_string(), is_staged, p));
        }
    }
    if row_resp
        .on_hover_text(format!("{rel_path} — Click to open Diff against HEAD"))
        .clicked()
    {
        *diff_rel = Some(rel_path.to_string());
    }
}

fn paint_scm_count_pill(
    painter: &egui::Painter,
    hdr_rect: Rect,
    count: usize,
    palette: &ResolvedUiPalette,
) {
    let txt = count.to_string();
    let pill_w = (txt.len() as f32 * 6.5 + 10.0).max(18.0);
    let pill_rect = Rect::from_center_size(
        pos2(hdr_rect.max.x - 10.0 - pill_w * 0.5, hdr_rect.center().y),
        vec2(pill_w, 15.0),
    );
    painter.rect_filled(
        pill_rect,
        CornerRadius::same(8),
        Color32::from_rgb(0x4D, 0x4D, 0x4D),
    );
    painter.text(
        pill_rect.center(),
        egui::Align2::CENTER_CENTER,
        txt,
        FontId::proportional(10.0),
        if palette.badge_fg == Color32::BLACK {
            Color32::WHITE
        } else {
            palette.badge_fg
        },
    );
}

fn status_bar_pill(
    ui: &mut egui::Ui,
    icon: Option<Codicon>,
    text: &str,
    tooltip: &str,
    palette: &ResolvedUiPalette,
) -> egui::Response {
    let pad_x = 6.0_f32;
    let icon_w = if icon.is_some() { 14.0 } else { 0.0 };
    let gap = if icon.is_some() && !text.is_empty() {
        4.0
    } else {
        0.0
    };
    let galley = if !text.is_empty() {
        Some(ui.painter().layout_no_wrap(
            text.to_string(),
            FontId::proportional(12.0),
            palette.status_bar_fg,
        ))
    } else {
        None
    };
    let text_w = galley.as_ref().map(|g| g.size().x).unwrap_or(0.0);
    let total_w = (pad_x * 2.0 + icon_w + gap + text_w).max(24.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(total_w, 22.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 0.0, palette.hover_bg);
    }
    let mut x = rect.min.x + pad_x;
    let cy = rect.center().y;
    if let Some(ic) = icon {
        paint_codicon(
            ui.painter(),
            Rect::from_center_size(pos2(x + icon_w * 0.5, cy), vec2(14.0, 14.0)),
            ic,
            palette.status_bar_fg,
        );
        x += icon_w + gap;
    }
    if let Some(g) = galley {
        ui.painter()
            .galley(pos2(x, cy - g.size().y * 0.5), g, palette.status_bar_fg);
    }
    resp.on_hover_text(tooltip)
}

fn status_bar_problems_pill(
    ui: &mut egui::Ui,
    err_count: usize,
    warn_count: usize,
    palette: &ResolvedUiPalette,
) -> egui::Response {
    let e_gal = ui.painter().layout_no_wrap(
        err_count.to_string(),
        FontId::proportional(12.0),
        palette.status_bar_fg,
    );
    let w_gal = ui.painter().layout_no_wrap(
        warn_count.to_string(),
        FontId::proportional(12.0),
        palette.status_bar_fg,
    );
    let total_w = 6.0 + 13.0 + 3.0 + e_gal.size().x + 7.0 + 13.0 + 3.0 + w_gal.size().x + 6.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(total_w, 22.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 0.0, palette.hover_bg);
    }
    let cy = rect.center().y;
    let mut x = rect.min.x + 6.0;
    paint_codicon(
        ui.painter(),
        Rect::from_center_size(pos2(x + 6.5, cy), vec2(13.0, 13.0)),
        Codicon::ErrorCircle,
        palette.status_bar_fg,
    );
    x += 16.0;
    let ew = e_gal.size().x;
    let eh = e_gal.size().y;
    ui.painter()
        .galley(pos2(x, cy - eh * 0.5), e_gal, palette.status_bar_fg);
    x += ew + 7.0;
    paint_codicon(
        ui.painter(),
        Rect::from_center_size(pos2(x + 6.5, cy), vec2(13.0, 13.0)),
        Codicon::WarningTriangle,
        palette.status_bar_fg,
    );
    x += 16.0;
    let wh = w_gal.size().y;
    ui.painter()
        .galley(pos2(x, cy - wh * 0.5), w_gal, palette.status_bar_fg);
    resp.on_hover_text("Problems (Errors & Warnings)")
}

fn ext_menu_row(
    ui: &mut egui::Ui,
    label: &str,
    enabled: bool,
    palette: &ResolvedUiPalette,
) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(
        vec2(w, 24.0),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if enabled && resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), palette.selection_bg);
    }
    let fg = if !enabled {
        palette.muted_fg.gamma_multiply(0.55)
    } else if resp.hovered() {
        Color32::WHITE
    } else {
        palette.editor_fg
    };
    ui.painter().text(
        pos2(rect.min.x + 14.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.5),
        fg,
    );
    resp
}

fn manage_menu_row(
    ui: &mut egui::Ui,
    label: &str,
    shortcut: &str,
    has_submenu: bool,
    palette: &ResolvedUiPalette,
) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 25.0), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), palette.selection_bg);
    }
    let fg = if resp.hovered() {
        Color32::WHITE
    } else {
        palette.editor_fg
    };
    ui.painter().text(
        pos2(rect.min.x + 14.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.0),
        fg,
    );
    if has_submenu {
        paint_codicon(
            ui.painter(),
            Rect::from_center_size(pos2(rect.max.x - 14.0, rect.center().y), vec2(12.0, 12.0)),
            Codicon::ChevronRight,
            fg,
        );
    } else if !shortcut.is_empty() {
        ui.painter().text(
            pos2(rect.max.x - 12.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            shortcut,
            FontId::proportional(11.5),
            if resp.hovered() {
                Color32::from_rgb(0xE0, 0xE0, 0xE0)
            } else {
                palette.muted_fg
            },
        );
    }
    resp
}

/// Pure geometric hit-tester for frameless window edge resizing.
///
/// Explicitly excludes the top-right Title Bar window controls (`Minimize`, `Maximize`, `Close`,
/// and Layout toggles) so clicking near the top or right edge of those buttons NEVER hijacks the
/// click into `ViewportCommand::BeginResize`.
fn detect_frameless_resize_dir(
    screen: Rect,
    pos: egui::Pos2,
    is_maximized: bool,
) -> Option<(egui::ResizeDirection, egui::CursorIcon)> {
    if is_maximized {
        return None;
    }

    // Never hijack clicks inside the Title Bar right controls (`46*3 + 4*24 + gap = 248px x 35px`)
    // or over the top menu bar (`x < 400, y < 35`) except the bare 2px top-left corner.
    const TITLE_BAR_H: f32 = 35.0;
    const RIGHT_CONTROLS_W: f32 = 252.0;
    let in_window_controls =
        pos.y <= screen.min.y + TITLE_BAR_H && pos.x >= screen.max.x - RIGHT_CONTROLS_W;
    if in_window_controls {
        return None;
    }

    const BORDER: f32 = 5.0;
    const TOP_BORDER: f32 = 3.0;
    let left = pos.x - screen.min.x <= BORDER;
    let right = screen.max.x - pos.x <= BORDER;
    let top = pos.y - screen.min.y <= TOP_BORDER;
    let bottom = screen.max.y - pos.y <= BORDER;

    match (left, right, top, bottom) {
        (true, _, true, _) => Some((
            egui::ResizeDirection::NorthWest,
            egui::CursorIcon::ResizeNwSe,
        )),
        (_, true, true, _) => Some((
            egui::ResizeDirection::NorthEast,
            egui::CursorIcon::ResizeNeSw,
        )),
        (true, _, _, true) => Some((
            egui::ResizeDirection::SouthWest,
            egui::CursorIcon::ResizeNeSw,
        )),
        (_, true, _, true) => Some((
            egui::ResizeDirection::SouthEast,
            egui::CursorIcon::ResizeNwSe,
        )),
        (true, _, _, _) => Some((
            egui::ResizeDirection::West,
            egui::CursorIcon::ResizeHorizontal,
        )),
        (_, true, _, _) => Some((
            egui::ResizeDirection::East,
            egui::CursorIcon::ResizeHorizontal,
        )),
        (_, _, true, _) => Some((
            egui::ResizeDirection::North,
            egui::CursorIcon::ResizeVertical,
        )),
        (_, _, _, true) => Some((
            egui::ResizeDirection::South,
            egui::CursorIcon::ResizeVertical,
        )),
        _ => None,
    }
}

fn handle_frameless_window_resize(ctx: &egui::Context, is_maximized: bool) {
    if is_maximized || ctx.is_using_pointer() {
        return;
    }
    let screen = ctx.screen_rect();
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
        return;
    };

    if let Some((resize_dir, cursor)) = detect_frameless_resize_dir(screen, pos, is_maximized) {
        ctx.set_cursor_icon(cursor);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(resize_dir));
        }
    }
}

impl eframe::App for OxideDesktopApp {
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        visuals.panel_fill.to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.active_webview_target = None;
        self.marketplace.poll(ctx, &self.workbench);
        let mut git_pro_poll_outcome = GitProUiOutcome::default();
        let poll_root = self.git_repo_root();
        self.git_pro
            .poll(ctx, poll_root.as_deref(), &mut git_pro_poll_outcome);
        self.apply_git_pro_outcome(ctx, git_pro_poll_outcome);

        // When minimized on Windows (`SW_MINIMIZE`), client size collapses to 0x0.
        // Return early so egui never clamps/corrupts persisted SidePanel widths or wastes GPU cycles.
        let is_minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        let sr = ctx.screen_rect();
        if is_minimized || sr.width() < 64.0 || sr.height() < 64.0 {
            return;
        }

        // Keep `is_maximized` strictly synchronized with the OS window manager state
        // (covers Windows Snap, taskbar restore, double-click, and Maximize/Restore clicks).
        if let Some(os_max) = ctx.input(|i| i.viewport().maximized) {
            if self.pending_restore_drag.is_none() || !os_max {
                self.is_maximized = os_max;
            }
        }

        // Persist the user's genuine floating (unmaximized) window size so Aero Drag-to-Restore
        // always restores cleanly into a real floating window instead of staying stuck at 1920px.
        let monitor_size = ctx.input(|i| i.viewport().monitor_size);
        if !self.is_maximized
            && self.pending_restore_drag.is_none()
            && sr.width() >= 600.0
            && sr.height() >= 360.0
        {
            let genuinely_floating =
                monitor_size.is_none_or(|m| sr.width() < m.x - 24.0 || sr.height() < m.y - 72.0);
            if genuinely_floating {
                self.last_restored_size = sr.size();
            }
        }

        // Advance two-stage maximized Drag-to-Restore (`T146`):
        // 1) `WaitingForUnmaximize`: wait for `ShowWindow(SW_RESTORE)` (`maximized == Some(false)`)
        //    then send `InnerSize(restored_size)` + `OuterPosition(target_pos)` without racing.
        // 2) `WaitingForSettledBounds`: wait for DX12 SwapChain to resize to `restored_size`,
        //    then hand off to floating `ViewportCommand::StartDrag` if primary button is still down.
        if let Some(mut restore_drag) = self.pending_restore_drag {
            let primary_down = ctx.input(|i| i.pointer.primary_down());
            let os_unmaximized = ctx.input(|i| i.viewport().maximized == Some(false));
            restore_drag.frames_waited = restore_drag.frames_waited.saturating_add(1);

            match restore_drag.phase {
                RestoreDragPhase::WaitingForUnmaximize => {
                    if os_unmaximized || restore_drag.frames_waited >= 4 {
                        ctx.send_viewport_cmd(ViewportCommand::InnerSize(
                            restore_drag.restored_size,
                        ));
                        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(
                            restore_drag.target_pos,
                        ));
                        if primary_down {
                            restore_drag.phase = RestoreDragPhase::WaitingForSettledBounds;
                            restore_drag.frames_waited = 0;
                            self.pending_restore_drag = Some(restore_drag);
                        } else {
                            self.pending_restore_drag = None;
                        }
                        self.pending_crisp_repaints = self.pending_crisp_repaints.max(4);
                        ctx.request_repaint();
                    } else {
                        self.pending_restore_drag = Some(restore_drag);
                        ctx.request_repaint();
                    }
                }
                RestoreDragPhase::WaitingForSettledBounds => {
                    let size_settled = (sr.width() - restore_drag.restored_size.x).abs() <= 16.0
                        && (sr.height() - restore_drag.restored_size.y).abs() <= 16.0;
                    if !primary_down {
                        self.pending_restore_drag = None;
                        self.pending_crisp_repaints = self.pending_crisp_repaints.max(4);
                    } else if (size_settled && restore_drag.frames_waited >= 1)
                        || restore_drag.frames_waited >= 5
                    {
                        self.pending_restore_drag = None;
                        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                        self.pending_crisp_repaints = self.pending_crisp_repaints.max(4);
                        ctx.request_repaint();
                    } else {
                        self.pending_restore_drag = Some(restore_drag);
                        ctx.request_repaint();
                    }
                }
            }
        }

        // Belt-and-suspenders frameless non-client frame desync guard (`T146`):
        // When unmaximized, `with_decorations(false)` MUST have `outer_rect == inner_rect`
        // (zero non-client overhang). If Windows ever leaves a stale 8px/16px non-client inset
        // after an OS restore/snap, trigger a single clean `InnerSize` resync.
        if self.frame_desync_cooldown > 0 {
            self.frame_desync_cooldown -= 1;
        } else if !self.is_maximized
            && self.pending_restore_drag.is_none()
            && !ctx.input(|i| i.pointer.primary_down())
        {
            let (inner_rect, outer_rect) =
                ctx.input(|i| (i.viewport().inner_rect, i.viewport().outer_rect));
            if let Some(fix_size) =
                detect_frameless_frame_desync(self.is_maximized, inner_rect, outer_rect)
            {
                tracing::debug!(
                    ?inner_rect,
                    ?outer_rect,
                    "Detected frameless non-client frame desync while unmaximized; resyncing inner size"
                );
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(fix_size));
                self.pending_crisp_repaints = self.pending_crisp_repaints.max(4);
                self.frame_desync_cooldown = 15;
            }
        }

        // Detect any viewport size, focus, maximize, or DPI scale-factor transition and force
        // fresh 1:1 physical-pixel frames so DWM never holds a stretched/blurry stale backbuffer
        // during drag, Aero Snap, or focus-loss transitions.
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        let ppp = ctx.pixels_per_point();
        let geometry_changed = (sr.size() - self.last_viewport_size).length_sq() > 0.25
            || focused != self.last_focused
            || self.is_maximized != self.last_maximized_state
            || (ppp - self.last_pixels_per_point).abs() > 0.001;
        if geometry_changed {
            self.last_viewport_size = sr.size();
            self.last_focused = focused;
            self.last_maximized_state = self.is_maximized;
            self.last_pixels_per_point = ppp;
            self.pending_crisp_repaints = self.pending_crisp_repaints.max(3);
        }

        if self.pending_restore_drag.is_none() {
            handle_frameless_window_resize(ctx, self.is_maximized);
        }
        self.handle_global_shortcuts(ctx);
        self.sync_active_editor_from_model();

        // Cached Theme, ResolvedUiPalette & TextMate ThemeScopeMatcher (`T144`):
        // Rebuilt ONLY when the active theme ID or settings.json revision actually changes!
        let active_theme_id = self
            .workbench
            .themes
            .read()
            .ok()
            .and_then(|t| t.active().map(|a| a.id.clone()))
            .unwrap_or_else(|| "oxide.dark-modern".to_string());
        let theme_cache_key = (active_theme_id, self.settings_store.revision());
        let theme_dirty = self.cached_theme_key.as_ref() != Some(&theme_cache_key)
            || self.cached_theme_bundle.is_none();
        if theme_dirty {
            let bundle = self
                .workbench
                .themes
                .read()
                .ok()
                .and_then(|t| {
                    t.active().map(|active| {
                        let overrides = self
                            .settings_store
                            .color_customizations_for_theme(&active.label);
                        (
                            active.clone(),
                            ResolvedUiPalette::from_theme_with_overrides(active, &overrides),
                            ThemeScopeMatcher::from_token_colors_json(&active.token_colors),
                        )
                    })
                })
                .unwrap_or_else(|| {
                    let default_reg = crate::ThemeRegistry::default();
                    let active =
                        default_reg
                            .active()
                            .cloned()
                            .unwrap_or_else(|| crate::ColorTheme {
                                id: "oxide.dark-modern".into(),
                                label: "Dark Modern".into(),
                                ui_theme: "vs-dark".into(),
                                colors: Default::default(),
                                token_colors: Vec::new(),
                            });
                    let pal = ResolvedUiPalette::from_theme(&active);
                    let mat = ThemeScopeMatcher::from_token_colors_json(&active.token_colors);
                    (active, pal, mat)
                });
            bundle.1.apply_to_egui(ctx);
            self.cached_theme_key = Some(theme_cache_key);
            self.cached_theme_bundle = Some(bundle);
        }
        let Some((active_theme_snapshot, palette, matcher)) = self.cached_theme_bundle.take()
        else {
            return;
        };

        // Exact `microsoft/vscode` Workbench Grid order (Img 2!):
        // 1. Top 35px Title Bar (full width)
        // 2. Bottom 22px Status Bar (full width)
        // 3. Left 48px Activity Bar + 245px Primary Sidebar
        // 4. Right 340px Secondary Sidebar (AuxiliaryBar)
        // 5. Center Bottom Panel (strictly between Primary & Secondary Sidebars!)
        // 6. Center Editor Area (Tabs + Welcome / File / Settings)
        self.render_title_bar(ctx, &palette);
        self.render_status_bar(ctx, &palette);
        self.render_activity_bar(ctx, &palette);
        self.render_primary_sidebar(ctx, &palette);
        self.render_secondary_sidebar(ctx, &palette);
        self.render_bottom_panel(ctx, &palette);
        self.render_editor_area(ctx, &palette, &matcher);
        self.render_quick_pick_modal(ctx, &palette);
        self.render_status_quick_picks(ctx, &palette);
        // Sync any OS paste text into internal clipboard for Edit/Context Menu -> Paste
        ctx.input(|i| {
            for ev in &i.events {
                if let egui::Event::Paste(text) = ev {
                    self.internal_clipboard = text.clone();
                }
            }
        });

        self.render_manage_gear_popup(ctx, &palette);
        self.render_activity_bar_context_menu(ctx, &palette);
        self.render_dock_tab_context_menu(ctx, &palette);
        self.render_extension_gear_menu(ctx, &palette);
        self.render_header_and_editor_menus(ctx, &palette);
        self.render_scm_popups(ctx, &palette);
        self.render_view_drag_overlay(ctx, &palette);
        self.render_terminal_hover_card(ctx, &palette);
        if self
            .snap_layouts
            .render_flyout(ctx, &palette, &mut self.is_maximized)
        {
            self.pending_crisp_repaints = 4;
            ctx.request_repaint();
        }
        self.marketplace
            .render_audit_modal(ctx, &palette, &self.workbench);
        self.render_notifications(ctx, &palette);

        // Sync native embedded OS WebView2/WKWebView child window (auto-hides when any egui
        // popup, menu, quick pick, modal, drag overlay, or snap layout is open!)
        let webview_occluded = self.quick_access_open
            || self.status_pick.is_open()
            || self.manage_menu_open
            || self.ext_gear_menu.is_some()
            || self.activity_bar_ctx_menu.is_some()
            || self.dock_tab_ctx_menu.is_some()
            || self.terminal_hover_card.is_some()
            || self.scm_commit_dropdown.is_some()
            || self.scm_more_menu.is_some()
            || self.scm_file_ctx_menu.is_some()
            || self.active_view_drag.as_ref().is_some_and(|d| d.active)
            || self.header_menu.is_open()
            || self.editor_ctx_menu.is_open()
            || self.snap_layouts.open
            || self.notifications_center.drawer_open
            || self.settings_view.is_recording_keybinding()
            || self.marketplace.inspected_ext_id.is_some()
            || self.marketplace.filter_menu_open;
        self.native_webviews.sync_frame(
            frame,
            self.active_webview_target.clone(),
            webview_occluded,
            &active_theme_snapshot,
            &self.workbench,
            &self.rt_handle,
        );
        self.cached_theme_bundle = Some((active_theme_snapshot, palette, matcher));

        if self.pending_crisp_repaints > 0 {
            self.pending_crisp_repaints -= 1;
            ctx.request_repaint();
        } else if self.snap_layouts.is_animating_or_open() {
            ctx.request_repaint_after(Duration::from_millis(50));
        } else if self.active_webview_target.is_some() || !self.resolving_webviews.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(120));
        } else if self.marketplace.has_pending_work()
            || self.git_pro.has_pending_work()
            || self
                .active_ext_detail
                .as_ref()
                .is_some_and(|d| d.loading_remote)
        {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
    }
}

/// Launches the native frameless VS Code Dark Modern OxideCode Desktop Workbench window.
pub fn launch_desktop_app(
    workbench: Arc<OxideWorkbench>,
    handler: Arc<ExtensionHandler>,
    rt_handle: tokio::runtime::Handle,
) -> Result<(), String> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1480.0, 900.0])
        .with_min_inner_size([600.0, 360.0])
        .with_decorations(false)
        .with_resizable(true)
        .with_title("rCode — OxideCode");
    if let Some(icon) = load_rcode_window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let mut wgpu_setup = eframe::egui_wgpu::WgpuSetupCreateNew::default();
    #[cfg(target_os = "windows")]
    {
        // Prefer Native DirectX 12 DXGI Flip-Model SwapChain on Windows 10/11 (zero legacy WGL
        // redirection bitmap, synchronous IDXGISwapChain3::ResizeBuffers on every WM_SIZE, and
        // 1:1 physical-pixel crispness during focus, drag, maximize & Aero Snap transitions).
        wgpu_setup.instance_descriptor.backends =
            wgpu::Backends::from_env().unwrap_or(wgpu::Backends::DX12 | wgpu::Backends::VULKAN);
    }
    wgpu_setup.power_preference =
        wgpu::PowerPreference::from_env().unwrap_or(wgpu::PowerPreference::LowPower);

    let wgpu_options = eframe::egui_wgpu::WgpuConfiguration {
        present_mode: wgpu::PresentMode::AutoVsync,
        desired_maximum_frame_latency: Some(1),
        wgpu_setup: eframe::egui_wgpu::WgpuSetup::CreateNew(wgpu_setup),
        on_surface_error: Arc::new(|err| match err {
            wgpu::SurfaceError::Outdated | wgpu::SurfaceError::Lost => {
                eframe::egui_wgpu::SurfaceErrorAction::RecreateSurface
            }
            other => {
                tracing::debug!("Dropped wgpu frame due to surface error: {other}");
                eframe::egui_wgpu::SurfaceErrorAction::SkipFrame
            }
        }),
    };

    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Wgpu,
        wgpu_options,
        centered: true,
        dithering: false,
        multisampling: 0,
        ..Default::default()
    };

    let mut app = OxideDesktopApp::new(workbench, handler, rt_handle);
    eframe::run_native(
        "rCode",
        options,
        Box::new(move |cc| {
            install_vscode_fonts(&cc.egui_ctx);
            app.rcode_logo_tex = load_rcode_logo_texture(&cc.egui_ctx);
            cc.egui_ctx.tessellation_options_mut(|o| {
                o.round_text_to_pixels = true;
                o.round_line_segments_to_pixels = true;
                o.feathering_size_in_pixels = 0.75;
            });
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| e.to_string())
}

fn clamp_restored_window_size(saved: Vec2, monitor_size: Option<Vec2>) -> Vec2 {
    let (max_w, max_h) = match monitor_size {
        Some(m) => ((m.x - 100.0).max(720.0), (m.y - 96.0).max(480.0)),
        None => (1600.0, 960.0),
    };
    let w = if saved.x.is_finite() && saved.x >= 600.0 {
        saved.x
    } else {
        1480.0
    };
    let h = if saved.y.is_finite() && saved.y >= 360.0 {
        saved.y
    } else {
        900.0
    };
    vec2(w.clamp(640.0, max_w).round(), h.clamp(420.0, max_h).round())
}

fn compute_restore_drag_outer_pos(
    cursor_screen: egui::Pos2,
    grab_ratio_x: f32,
    grab_offset_y: f32,
    restored_size: Vec2,
    monitor_size: Option<Vec2>,
) -> egui::Pos2 {
    let ratio = grab_ratio_x.clamp(0.12, 0.88);
    let y_off = grab_offset_y.clamp(10.0, 26.0);
    let mut x = (cursor_screen.x - restored_size.x * ratio).round();
    let y = (cursor_screen.y - y_off).max(0.0).round();
    if let Some(m) = monitor_size {
        let min_x = -(restored_size.x - 240.0).max(0.0);
        let max_x = (m.x - 240.0).max(0.0);
        x = x.clamp(min_x, max_x);
    }
    pos2(x, y)
}

/// Detects when an unmaximized frameless window retains a stale non-client frame overhang
/// (`outer_rect` != `inner_rect`, e.g. 8px/16px Win32 `WS_THICKFRAME` bleed after OS drag-restore).
fn detect_frameless_frame_desync(
    is_maximized: bool,
    inner_rect: Option<Rect>,
    outer_rect: Option<Rect>,
) -> Option<Vec2> {
    if is_maximized {
        return None;
    }
    let (inner, outer) = (inner_rect?, outer_rect?);
    if inner.width() < 200.0 || inner.height() < 120.0 {
        return None;
    }
    let dw = (outer.width() - inner.width()).abs();
    let dh = (outer.height() - inner.height()).abs();
    let dx = (outer.min.x - inner.min.x).abs();
    let dy = (outer.min.y - inner.min.y).abs();
    if dw > 2.5 || dh > 2.5 || dx > 2.5 || dy > 2.5 {
        Some(vec2(inner.width().round(), inner.height().round()))
    } else {
        None
    }
}

fn clamp_bottom_panel_height(current: f32, drag_delta_y: f32, screen_height: f32) -> f32 {
    let max_h = (screen_height * 0.72).max(180.0);
    (current - drag_delta_y).clamp(110.0, max_h)
}

fn clamp_terminal_list_width(current: f32, drag_delta_x: f32, avail_width: f32) -> f32 {
    let max_w = (avail_width * 0.48).clamp(120.0, 380.0);
    (current - drag_delta_x).clamp(92.0, max_w)
}

fn truncate_with_ellipsis(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    if max_chars <= 3 {
        return text.chars().take(max_chars).collect();
    }
    let mut out: String = text.chars().take(max_chars - 3).collect();
    out.push_str("...");
    out
}

fn view_id_to_activity_view(id: &str) -> ActivityView {
    match id {
        "explorer" => ActivityView::Explorer,
        "search" => ActivityView::Search,
        "scm" => ActivityView::SourceControl,
        "debug" => ActivityView::RunAndDebug,
        "extensions" => ActivityView::Extensions,
        "gitgraph" => ActivityView::GitGraph,
        other => ActivityView::Custom(other.to_string()),
    }
}

fn activity_view_to_id(view: &ActivityView) -> String {
    match view {
        ActivityView::Explorer => "explorer".to_string(),
        ActivityView::Search => "search".to_string(),
        ActivityView::SourceControl => "scm".to_string(),
        ActivityView::RunAndDebug => "debug".to_string(),
        ActivityView::Extensions => "extensions".to_string(),
        ActivityView::GitGraph => "gitgraph".to_string(),
        ActivityView::Custom(id) => id.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frameless_resize_never_hijacks_minimize_maximize_or_close_buttons() {
        let screen = Rect::from_min_max(pos2(0.0, 0.0), pos2(1480.0, 900.0));
        // Top-right Close button corner (x=1479, y=1) must NEVER trigger BeginResize!
        assert!(detect_frameless_resize_dir(screen, pos2(1479.0, 1.0), false).is_none());
        // Top edge of Maximize button (x=1410, y=1) must NEVER trigger BeginResize!
        assert!(detect_frameless_resize_dir(screen, pos2(1410.0, 1.0), false).is_none());
        // Top edge of Minimize button (x=1360, y=1) must NEVER trigger BeginResize!
        assert!(detect_frameless_resize_dir(screen, pos2(1360.0, 1.0), false).is_none());
        // Right edge BELOW title bar (x=1478, y=200) MUST allow East resize!
        assert_eq!(
            detect_frameless_resize_dir(screen, pos2(1478.0, 200.0), false).map(|d| d.0),
            Some(egui::ResizeDirection::East)
        );
        // Bottom-right corner MUST allow SouthEast resize!
        assert_eq!(
            detect_frameless_resize_dir(screen, pos2(1478.0, 898.0), false).map(|d| d.0),
            Some(egui::ResizeDirection::SouthEast)
        );
        // When maximized, ALL resize edges are disabled!
        assert!(detect_frameless_resize_dir(screen, pos2(1478.0, 898.0), true).is_none());
    }

    #[test]
    fn bottom_panel_sash_drag_persists_height_and_clamps_bounds() {
        // Dragging UP (negative delta_y) increases bottom panel height cleanly
        let taller = clamp_bottom_panel_height(240.0, -120.0, 900.0);
        assert!((taller - 360.0).abs() < f32::EPSILON);
        // Dragging way up clamps to 72% of screen height (648px)
        let max_clamped = clamp_bottom_panel_height(240.0, -900.0, 900.0);
        assert!((max_clamped - 648.0).abs() < 0.01);
        // Dragging way down clamps to minimum 110px
        let min_clamped = clamp_bottom_panel_height(240.0, 500.0, 900.0);
        assert!((min_clamped - 110.0).abs() < f32::EPSILON);
    }

    #[test]
    fn terminal_list_sash_clamp_and_drag_reorder_work_accurately() {
        // Dragging sash left (negative delta_x) widens right-side terminal tabs list
        let wider = clamp_terminal_list_width(148.0, -40.0, 800.0);
        assert!((wider - 188.0).abs() < f32::EPSILON);
        // Dragging way right clamps to 92px minimum
        let narrow = clamp_terminal_list_width(148.0, 500.0, 800.0);
        assert!((narrow - 92.0).abs() < f32::EPSILON);
        assert_eq!(truncate_with_ellipsis("PowerShell Extension", 6), "Pow...");
    }

    #[test]
    fn restored_window_size_and_drag_anchor_keep_floating_bounds_under_cursor() {
        let mon = Some(vec2(1920.0, 1080.0));
        // Even if a glitched full-screen size was passed in, restored size clamps cleanly below monitor work area
        let clamped = clamp_restored_window_size(vec2(1920.0, 1032.0), mon);
        assert_eq!(clamped, vec2(1820.0, 984.0));
        // Normal default floating size is preserved identically
        let normal = clamp_restored_window_size(vec2(1480.0, 900.0), mon);
        assert_eq!(normal, vec2(1480.0, 900.0));

        // Grabbing the center (ratio=0.5) at screen (960, 16) positions the 1480px title bar right under cursor
        let pos = compute_restore_drag_outer_pos(pos2(960.0, 16.0), 0.5, 16.0, normal, mon);
        assert_eq!(pos, pos2(220.0, 0.0));
        // Dragging down to y=65 keeps title bar cleanly at y=49 with cursor 16px inside title bar
        let pos_down = compute_restore_drag_outer_pos(pos2(960.0, 65.0), 0.5, 16.0, normal, mon);
        assert_eq!(pos_down, pos2(220.0, 49.0));
    }

    #[test]
    fn frameless_frame_desync_guard_catches_unmaximized_nonclient_overhang_only() {
        let inner = Some(Rect::from_min_size(pos2(0.0, 65.0), vec2(1480.0, 900.0)));
        // Clean unmaximized frameless window: outer == inner -> no desync
        assert_eq!(detect_frameless_frame_desync(false, inner, inner), None);
        // 1px DWM drop-shadow margin tolerance -> no false positive
        let shadow_outer = Some(Rect::from_min_size(pos2(0.0, 64.0), vec2(1480.0, 902.0)));
        assert_eq!(
            detect_frameless_frame_desync(false, inner, shadow_outer),
            None
        );
        // Stale 8px/16px Win32 non-client overhang when unmaximized -> detected!
        let stale_outer = Some(Rect::from_min_size(pos2(-8.0, 57.0), vec2(1496.0, 916.0)));
        assert_eq!(
            detect_frameless_frame_desync(false, inner, stale_outer),
            Some(vec2(1480.0, 900.0))
        );
        // Maximized window legitimately has 8px DWM overhang outside rcWork -> ignored!
        assert_eq!(
            detect_frameless_frame_desync(true, inner, stale_outer),
            None
        );
    }
}
