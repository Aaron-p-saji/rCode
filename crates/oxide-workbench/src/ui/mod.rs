//! Feature-gated GPU Desktop Workbench UI (`desktop-ui`, ADR-0002 / ADR-0013, T030-T031).

pub mod app;
pub mod auxiliary_bar;
pub mod diff_view;
pub mod editor_widgets;
pub mod explorer_view;
pub mod extension_detail;
pub mod extension_sidebar;
pub mod extensions_view;
pub mod find_widget;
pub mod fonts;
pub mod git_pro_view;
pub mod icons;
pub mod keybindings_store;
pub mod markdown_preview;
pub mod menus;
pub mod native_webview;
pub mod notifications_center;
pub mod quick_access;
pub mod quick_pick_popups;
pub mod search_view;
pub mod settings_store;
pub mod settings_view;
pub mod snap_layouts;
pub mod terminal_groups;
pub mod theme_bridge;
pub mod view_layout;

pub use app::{launch_desktop_app, OxideDesktopApp};
pub use auxiliary_bar::{AuxiliaryBarOutcome, AuxiliaryBarState, AuxiliaryTab};
pub use diff_view::{
    build_side_by_side_rows, render_diff_editor, DiffDisplayMode, DiffDocument, DiffLineRow,
    DiffRowKind, DiffStats, DiffViewOutcome,
};
pub use editor_widgets::{
    apply_completion_at, build_suggest_items, compute_folding_starts, compute_gutter_diff_map,
    delete_line, duplicate_line_down, identifier_prefix_at, line_comment_prefix, move_line_down,
    move_line_up, toggle_line_comment, GutterDiffKind, SuggestItem, SuggestWidgetState,
};
pub use explorer_view::{
    build_git_badge_map, filter_explorer_rows, safe_rename_target, ExplorerOutcome,
    ExplorerViewState,
};
pub use extension_detail::{
    local_extension_icon_path, ExtensionDetailOutcome, ExtensionDetailSubTab,
    ExtensionDetailTabState,
};
pub use extensions_view::{format_downloads, ExtensionSidebarOutcome, ExtensionsMarketplaceState};
pub use find_widget::{FindMatch, FindReplaceWidget, FindWidgetOutcome};
pub use fonts::{codicon_family, install_vscode_fonts, seti_family};
pub use icons::{
    activity_bar_icon_button, file_type_badge, icon_button, inline_icon, inline_seti_file_icon,
    load_rcode_logo_texture, load_rcode_window_icon, paint_code_minimap, paint_codicon,
    paint_rcode_logo, paint_seti_file_icon, seti_file_icon, window_control_button, Codicon,
};
pub use notifications_center::{
    convert_eol, detect_eol_label, NotificationCenterState, SUPPORTED_LANGUAGE_MODES,
};
pub use quick_access::{
    extract_document_symbols, parse_goto_line_query, search_workspace_symbols, GotoLineTarget,
    NavigationHistory, NavigationLocation, OutlineSymbol, QuickAccessMode,
};
pub use quick_pick_popups::{StatusQuickPick, StatusQuickPickAction, StatusQuickPickState};
pub use search_view::{
    group_search_matches, matches_include_exclude_filters, SearchViewOutcome, SearchViewState,
};
pub use settings_store::{
    extract_extension_settings, ExtensionSettingKind, ExtensionSettingSchema, SettingsStore,
};
pub use settings_view::{
    filter_keybindings, setting_matches_query, EditorPreferences, KeybindingRow, SettingsCategory,
    SettingsRenderOutcome, SettingsScope, SettingsViewState, BUILTIN_KEYBINDINGS,
};
pub use theme_bridge::{
    build_highlighted_layout_job, build_highlighted_layout_job_with_find, parse_hex_color,
    ResolvedUiPalette,
};
