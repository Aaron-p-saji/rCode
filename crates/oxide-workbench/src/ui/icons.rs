//! Official VS Code Codicon (`codicon.ttf`) & Seti File Icon (`seti.ttf`) renderer (`ADR-0020`).
//!
//! Every `Codicon` codepoint is verified directly against
//! `microsoft/vscode/src/vs/base/common/codiconsLibrary.ts`, and every Seti file icon
//! glyph/color matches `microsoft/vscode/extensions/theme-seti/icons/vs-seti-icon-theme.json`.

use crate::ui::fonts::{codicon_family, seti_family};
use crate::ui::theme_bridge::ResolvedUiPalette;
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Response, Sense, Shape,
    Stroke, Ui,
};

/// Embedded official `rCode` brand logo PNG & SVG source (`T131`).
pub const RCODE_LOGO_PNG: &[u8] = include_bytes!("../../assets/logo/rCode.png");
pub const RCODE_LOGO_SVG: &str = include_str!("../../assets/logo/rCode.svg");

/// Decodes the embedded `rCode.png` into an OS taskbar/window [`egui::IconData`].
pub fn load_rcode_window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(RCODE_LOGO_PNG).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

/// Decodes the embedded `rCode.png` into a GPU [`egui::TextureHandle`] for crisp UI display.
pub fn load_rcode_logo_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(RCODE_LOGO_PNG).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    let color_img =
        egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
    Some(ctx.load_texture(
        "rcode_brand_logo_png",
        color_img,
        egui::TextureOptions::LINEAR,
    ))
}

/// Paints the exact geometric `rCode.svg` (`#E45B32` orange chevron brackets) inside `rect`.
pub fn paint_rcode_logo(painter: &Painter, rect: Rect) {
    let size = rect.width().min(rect.height());
    let origin = pos2(rect.center().x - size * 0.5, rect.center().y - size * 0.5);
    let pt = |x: f32, y: f32| pos2(origin.x + (x / 256.0) * size, origin.y + (y / 256.0) * size);
    let orange = Color32::from_rgb(0xE4, 0x5B, 0x32);

    let quads: [[(f32, f32); 4]; 6] = [
        [(116.0, 24.0), (116.0, 73.0), (68.0, 108.0), (24.0, 92.0)],
        [(24.0, 92.0), (68.0, 108.0), (68.0, 148.0), (24.0, 164.0)],
        [(24.0, 164.0), (68.0, 148.0), (116.0, 183.0), (116.0, 232.0)],
        [(140.0, 24.0), (232.0, 92.0), (188.0, 108.0), (140.0, 73.0)],
        [
            (188.0, 108.0),
            (232.0, 92.0),
            (232.0, 164.0),
            (188.0, 148.0),
        ],
        [
            (188.0, 148.0),
            (232.0, 164.0),
            (140.0, 232.0),
            (140.0, 183.0),
        ],
    ];
    for q in quads {
        let pts = vec![
            pt(q[0].0, q[0].1),
            pt(q[1].0, q[1].1),
            pt(q[2].0, q[2].1),
            pt(q[3].0, q[3].1),
        ];
        painter.add(Shape::convex_polygon(pts, orange, Stroke::NONE));
    }
}

/// Official Visual Studio Code Codicons (backed by embedded MIT `codicon.ttf`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codicon {
    /// Custom OxideCode blue chevron-ribbon brand mark for the Title Bar & Welcome tab.
    OxideLogo,
    /// Crisp circular branch-graph vector icon for the native Git Graph Activity Bar & tab.
    GitGraphIcon,
    // Activity Bar & Navigation
    Explorer,
    Search,
    SourceControl,
    RunAndDebug,
    Extensions,
    Account,
    Settings,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDown,
    // Title Bar Layout Toggles (filled active + hollow off, matching VS Code!)
    LayoutCustomize,
    SidebarLeftToggle,
    SidebarLeftOff,
    PanelBottomToggle,
    PanelBottomOff,
    SidebarRightToggle,
    SidebarRightOff,
    // Window Chrome Controls
    WindowMinimize,
    WindowMaximize,
    WindowRestore,
    WindowClose,
    // Tree, Explorer & Actions
    ChevronRight,
    ChevronDown,
    ChevronUp,
    FolderClosed,
    FolderOpen,
    NewFile,
    NewFolder,
    Refresh,
    CollapseAll,
    OpenFile,
    Filter,
    ListFilter,
    Trash,
    ClearAll,
    Discard,
    Diff,
    Pin,
    Pinned,
    Edit,
    GoToFile,
    // Status Bar, Diagnostics & Native GitLens Pro
    RemoteArrows,
    GitBranch,
    GitCommit,
    GitCompare,
    GitMerge,
    GitPullRequest,
    Graph,
    History,
    Flame,
    Tag,
    Cloud,
    CloudUpload,
    Repo,
    Archive,
    Organization,
    Target,
    Copy,
    ArrowSwap,
    FolderLibrary,
    Versions,
    Sync,
    ErrorCircle,
    WarningTriangle,
    Bell,
    BellDot,
    BellSlash,
    // Panel, Terminal & Search Toggles
    TerminalBox,
    Output,
    DebugConsole,
    RadioTower,
    CommentDiscussion,
    Plus,
    Remove,
    SplitRight,
    Book,
    OpenPreview,
    MoreDots,
    CaseSensitive,
    WholeWord,
    Regex,
    PreserveCase,
    Replace,
    ReplaceAll,
    // Misc, Debug & Extensions
    Star,
    Lightbulb,
    Sparkle,
    Hubot,
    SendArrow,
    Check,
    PassFilled,
    CloseX,
    CloudDownload,
    Shield,
    Play,
    DebugStart,
    DebugStop,
    DebugContinue,
    DebugStepOver,
    // Symbol Kinds
    SymbolMethod,
    SymbolStruct,
    SymbolClass,
    SymbolEnum,
    SymbolInterface,
}

impl Codicon {
    /// Returns the exact Unicode Private Use Area codepoint in `@vscode/codicons` (`codicon.ttf`).
    pub fn glyph(self) -> Option<char> {
        let cp: u32 = match self {
            Self::OxideLogo | Self::GitGraphIcon => return None,
            Self::Explorer => 0xEAF0,           // files
            Self::Search => 0xEA6D,             // search
            Self::SourceControl => 0xEA68,      // source-control
            Self::RunAndDebug => 0xEB91,        // debug-alt
            Self::Extensions => 0xEAE6,         // extensions
            Self::Account => 0xEB99,            // account
            Self::Settings => 0xEB51,           // settings-gear
            Self::ArrowLeft => 0xEA9B,          // arrow-left
            Self::ArrowRight => 0xEA9C,         // arrow-right
            Self::ArrowUp => 0xEAA1,            // arrow-up
            Self::ArrowDown => 0xEA9A,          // arrow-down
            Self::LayoutCustomize => 0xEBEB,    // layout
            Self::SidebarLeftToggle => 0xEBF3,  // layout-sidebar-left
            Self::SidebarLeftOff => 0xEC02,     // layout-sidebar-left-off
            Self::PanelBottomToggle => 0xEBF2,  // layout-panel
            Self::PanelBottomOff => 0xEC01,     // layout-panel-off
            Self::SidebarRightToggle => 0xEBF4, // layout-sidebar-right
            Self::SidebarRightOff => 0xEC00,    // layout-sidebar-right-off
            Self::WindowMinimize => 0xEABA,     // chrome-minimize
            Self::WindowMaximize => 0xEAB9,     // chrome-maximize
            Self::WindowRestore => 0xEABB,      // chrome-restore
            Self::WindowClose => 0xEAB8,        // chrome-close
            Self::ChevronRight => 0xEAB6,       // chevron-right
            Self::ChevronDown => 0xEAB4,        // chevron-down
            Self::ChevronUp => 0xEAB7,          // chevron-up
            Self::FolderClosed => 0xEA83,       // folder
            Self::FolderOpen => 0xEAF7,         // folder-opened
            Self::NewFile => 0xEA7F,            // new-file
            Self::NewFolder => 0xEA80,          // new-folder
            Self::Refresh => 0xEB37,            // refresh
            Self::CollapseAll => 0xEAC5,        // collapse-all
            Self::OpenFile => 0xEA7B,           // file
            Self::Filter => 0xEAF1,             // filter
            Self::ListFilter => 0xEB83,         // list-filter
            Self::Trash => 0xEA81,              // trash
            Self::ClearAll => 0xEABF,           // clear-all
            Self::Discard => 0xEAE2,            // discard
            Self::Diff => 0xEAE1,               // diff
            Self::Pin => 0xEB2B,                // pin
            Self::Pinned => 0xEBA0,             // pinned
            Self::Edit => 0xEA73,               // edit
            Self::GoToFile => 0xEA94,           // go-to-file
            Self::RemoteArrows => 0xEB3A,       // remote
            Self::GitBranch => 0xEC6F,          // git-branch
            Self::GitCommit => 0xEAFC,          // git-commit
            Self::GitCompare => 0xEAFD,         // git-compare
            Self::GitMerge => 0xEAFE,           // git-merge
            Self::GitPullRequest => 0xEA64,     // git-pull-request
            Self::Graph => 0xEB03,              // graph
            Self::History => 0xEA82,            // history
            Self::Flame => 0xEAF2,              // flame
            Self::Tag => 0xEA66,                // tag
            Self::Cloud => 0xEBAA,              // cloud
            Self::CloudUpload => 0xEAC3,        // cloud-upload
            Self::Repo => 0xEA62,               // repo
            Self::Archive => 0xEA98,            // archive
            Self::Organization => 0xEA7E,       // organization
            Self::Target => 0xEBF8,             // target
            Self::Copy => 0xEBCC,               // copy
            Self::ArrowSwap => 0xEBCB,          // arrow-swap
            Self::FolderLibrary => 0xEBDF,      // folder-library
            Self::Versions => 0xEB78,           // versions
            Self::Sync => 0xEA77,               // sync
            Self::ErrorCircle => 0xEA87,        // error
            Self::WarningTriangle => 0xEA6C,    // warning
            Self::Bell => 0xEAA2,               // bell
            Self::BellDot => 0xEB9A,            // bell-dot
            Self::BellSlash => 0xEC08,          // bell-slash
            Self::TerminalBox => 0xEA85,        // terminal
            Self::Output => 0xEB9D,             // output
            Self::DebugConsole => 0xEB9B,       // debug-console
            Self::RadioTower => 0xEB34,         // radio-tower
            Self::CommentDiscussion => 0xEAC7,  // comment-discussion
            Self::Plus => 0xEA60,               // plus
            Self::Remove => 0xEB3B,             // remove (-)
            Self::SplitRight => 0xEB56,         // split-horizontal
            Self::Book => 0xEAA4,               // book
            Self::OpenPreview => 0xEB28,        // open-preview
            Self::MoreDots => 0xEA7C,           // ellipsis
            Self::CaseSensitive => 0xEAB1,      // case-sensitive
            Self::WholeWord => 0xEB7E,          // whole-word
            Self::Regex => 0xEB38,              // regex
            Self::PreserveCase => 0xEB2E,       // preserve-case
            Self::Replace => 0xEB3D,            // replace
            Self::ReplaceAll => 0xEB3C,         // replace-all
            Self::Star => 0xEA6A,               // star-empty
            Self::Lightbulb => 0xEA61,          // lightbulb
            Self::Sparkle => 0xEC10,            // sparkle
            Self::Hubot => 0xEB08,              // hubot
            Self::SendArrow => 0xEC0F,          // send
            Self::Check => 0xEAB2,              // check
            Self::PassFilled => 0xEBB3,         // pass-filled
            Self::CloseX => 0xEA76,             // close
            Self::CloudDownload => 0xEAC2,      // cloud-download
            Self::Shield => 0xEB53,             // shield
            Self::Play => 0xEB2C,               // play
            Self::DebugStart => 0xEAD3,         // debug-start
            Self::DebugStop => 0xEAD7,          // debug-stop
            Self::DebugContinue => 0xEACF,      // debug-continue
            Self::DebugStepOver => 0xEAD6,      // debug-step-over
            Self::SymbolMethod => 0xEA8C,       // symbol-method
            Self::SymbolStruct => 0xEA91,       // symbol-struct
            Self::SymbolClass => 0xEB5B,        // symbol-class
            Self::SymbolEnum => 0xEA95,         // symbol-enum
            Self::SymbolInterface => 0xEB61,    // symbol-interface
        };
        char::from_u32(cp)
    }
}

/// Paints an official VS Code Codicon glyph (or custom OxideCode ribbon logo) centered in `rect`.
pub fn paint_codicon(painter: &Painter, rect: Rect, icon: Codicon, color: Color32) {
    if let Some(ch) = icon.glyph() {
        let size = rect.width().min(rect.height());
        let mut buf = [0u8; 4];
        let glyph_str = ch.encode_utf8(&mut buf);
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            glyph_str,
            FontId::new(size, codicon_family()),
            color,
        );
        return;
    }

    if icon == Codicon::GitGraphIcon {
        // Crisp circular Git Graph branch icon (outer circle + vertical trunk + curved side branch)
        let c = rect.center();
        let r = rect.width().min(rect.height()) * 0.43;
        let sw = (r * 0.16).clamp(1.2, 1.8);
        painter.circle_stroke(c, r, Stroke::new(sw, color));
        let lx = c.x - r * 0.22;
        let rx = c.x + r * 0.30;
        let ty = c.y - r * 0.46;
        let by = c.y + r * 0.46;
        let my = c.y - r * 0.04;
        painter.line_segment(
            [pos2(lx, ty + r * 0.14), pos2(lx, by - r * 0.14)],
            Stroke::new(sw, color),
        );
        painter.line_segment(
            [pos2(lx, by - r * 0.18), pos2(rx, my + r * 0.14)],
            Stroke::new(sw, color),
        );
        let dot_r = (r * 0.17).clamp(1.4, 2.2);
        painter.circle_filled(pos2(lx, ty), dot_r, color);
        painter.circle_filled(pos2(lx, by), dot_r, color);
        painter.circle_filled(pos2(rx, my), dot_r, color);
        return;
    }

    // Exact `rCode.svg` Rust-orange geometric chevron brackets logo (`#E45B32`)
    paint_rcode_logo(painter, rect);
}

/// Interactive square icon button using official VS Code Codicons.
pub fn icon_button(
    ui: &mut Ui,
    icon: Codicon,
    box_size: f32,
    glyph_size: f32,
    tooltip: &str,
    fg: Color32,
    hover_bg: Color32,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(box_size, box_size), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), hover_bg);
    }
    let glyph_rect = Rect::from_center_size(rect.center(), vec2(glyph_size, glyph_size));
    paint_codicon(ui.painter(), glyph_rect, icon, fg);
    resp.on_hover_text(tooltip)
}

/// Non-interactive inline Codicon rendered seamlessly inside horizontal layouts.
pub fn inline_icon(ui: &mut Ui, icon: Codicon, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    paint_codicon(ui.painter(), rect, icon, color);
}

/// Native Windows 11 / VS Code frameless window control button (`46px x 35px`).
pub fn window_control_button(
    ui: &mut Ui,
    icon: Codicon,
    fg: Color32,
    hover_bg: Color32,
    hover_fg: Color32,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(46.0, 35.0), Sense::click());
    let draw_fg = if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::ZERO, hover_bg);
        hover_fg
    } else {
        fg
    };
    let glyph_rect = Rect::from_center_size(rect.center(), vec2(14.0, 14.0));
    paint_codicon(ui.painter(), glyph_rect, icon, draw_fg);
    resp
}

/// Authentic 48x48 (or 38x38 compact) VS Code Activity Bar button with official Codicon, 2px left active bar & badge.
pub fn activity_bar_icon_button(
    ui: &mut Ui,
    icon: Codicon,
    tooltip: &str,
    selected: bool,
    badge_count: usize,
    palette: &ResolvedUiPalette,
) -> Response {
    let sz = ui.available_width().clamp(36.0, 48.0);
    let glyph_sz = (sz * 0.5).clamp(18.0, 24.0);
    let (rect, response) = ui.allocate_exact_size(vec2(sz, sz), Sense::click_and_drag());
    let painter = ui.painter();

    if selected {
        let bar = Rect::from_min_max(rect.min, pos2(rect.min.x + 2.0, rect.max.y));
        painter.rect_filled(bar, CornerRadius::ZERO, palette.accent);
    }

    let fg = if selected || response.hovered() {
        palette.activity_bar_fg
    } else {
        palette.activity_bar_inactive_fg
    };

    let glyph_rect = Rect::from_center_size(rect.center(), vec2(glyph_sz, glyph_sz));
    paint_codicon(painter, glyph_rect, icon, fg);

    if badge_count > 0 {
        let txt = if badge_count > 99 {
            "99+".to_string()
        } else {
            badge_count.to_string()
        };
        let badge_center = pos2(rect.max.x - 13.0, rect.max.y - 13.0);
        let badge_w = if txt.len() > 2 { 22.0 } else { 16.0 };
        let badge_rect = Rect::from_center_size(badge_center, vec2(badge_w, 16.0));
        painter.rect_filled(badge_rect, CornerRadius::same(8), palette.badge_bg);
        painter.text(
            badge_center,
            Align2::CENTER_CENTER,
            txt,
            FontId::proportional(9.5),
            palette.badge_fg,
        );
    }

    response.on_hover_text(tooltip)
}

/// Maps any filename or extension to its official VS Code Seti File Icon glyph & exact hex color
/// directly from `microsoft/vscode/extensions/theme-seti/icons/vs-seti-icon-theme.json`.
pub fn seti_file_icon(filename: &str) -> (char, Color32) {
    let lower = filename.to_ascii_lowercase();
    let (cp, rgb): (u32, (u8, u8, u8)) = match lower.as_str() {
        "readme.md" | "readme" | "readme.txt" => (0xE04D, (0x51, 0x9A, 0xBA)),
        "license" | "license.md" | "license.txt" => (0xE05A, (0xCB, 0xCB, 0x41)),
        "cargo.lock" | "package-lock.json" | "yarn.lock" | "pnpm-lock.yaml" => {
            (0xE05D, (0x8D, 0xC1, 0x49))
        }
        "tsconfig.json" => (0xE097, (0x51, 0x9A, 0xBA)),
        "package.json" => (0xE067, (0xCC, 0x3E, 0x44)),
        "dockerfile" => (0xE025, (0x51, 0x9A, 0xBA)),
        ".gitignore" | ".gitattributes" | ".gitmodules" => (0xE034, (0x41, 0x53, 0x5B)),
        _ => {
            let ext = lower.rsplit('.').next().unwrap_or("");
            match ext {
                "rs" => (0xE082, (0xE3, 0x79, 0x33)),
                "toml" | "ini" | "cfg" | "conf" | "env" => (0xE019, (0x6D, 0x80, 0x86)),
                "lock" => (0xE05D, (0x8D, 0xC1, 0x49)),
                "md" | "mdx" | "markdown" => (0xE060, (0x51, 0x9A, 0xBA)),
                "json" | "jsonc" => (0xE055, (0xCB, 0xCB, 0x41)),
                "ts" => (0xE099, (0x51, 0x9A, 0xBA)),
                "tsx" | "jsx" => (0xE07D, (0x51, 0x9A, 0xBA)),
                "js" | "mjs" | "cjs" => (0xE051, (0xCB, 0xCB, 0x41)),
                "py" => (0xE07B, (0x51, 0x9A, 0xBA)),
                "html" | "htm" => (0xE048, (0xE3, 0x79, 0x33)),
                "css" => (0xE01D, (0x51, 0x9A, 0xBA)),
                "scss" | "sass" => (0xE084, (0xF5, 0x53, 0x85)),
                "yml" | "yaml" => (0xE0A7, (0xA0, 0x74, 0xC4)),
                "sh" | "bash" | "zsh" => (0xE089, (0x8D, 0xC1, 0x49)),
                "ps1" | "psm1" => (0xE074, (0x51, 0x9A, 0xBA)),
                "c" => (0xE00C, (0x51, 0x9A, 0xBA)),
                "cpp" | "cc" | "cxx" => (0xE01A, (0x51, 0x9A, 0xBA)),
                "h" | "hpp" => (0xE00C, (0xA0, 0x74, 0xC4)),
                "go" => (0xE03A, (0x51, 0x9A, 0xBA)),
                "java" => (0xE050, (0xCC, 0x3E, 0x44)),
                "xml" => (0xE0A5, (0xE3, 0x79, 0x33)),
                "svg" => (0xE091, (0xA0, 0x74, 0xC4)),
                "png" | "jpg" | "jpeg" | "gif" | "webp" | "ico" => (0xE04C, (0xA0, 0x74, 0xC4)),
                "sql" => (0xE022, (0xF5, 0x53, 0x85)),
                "vue" => (0xE09D, (0x8D, 0xC1, 0x49)),
                "svelte" => (0xE090, (0xCC, 0x3E, 0x44)),
                "php" => (0xE070, (0xA0, 0x74, 0xC4)),
                "kt" => (0xE058, (0xE3, 0x79, 0x33)),
                "swift" => (0xE092, (0xE3, 0x79, 0x33)),
                "dart" => (0xE021, (0x51, 0x9A, 0xBA)),
                "zig" => (0xE0A8, (0xE3, 0x79, 0x33)),
                "lua" => (0xE05E, (0x51, 0x9A, 0xBA)),
                "wasm" => (0xE09E, (0xA0, 0x74, 0xC4)),
                "zip" | "gz" | "tar" | "vsix" | "rvx" => (0xE0A9, (0x6D, 0x80, 0x86)),
                "pdf" => (0xE06D, (0xCC, 0x3E, 0x44)),
                _ => (0xE023, (0xD4, 0xD7, 0xD6)), // official Seti default file glyph
            }
        }
    };
    (
        char::from_u32(cp).unwrap_or(' '),
        Color32::from_rgb(rgb.0, rgb.1, rgb.2),
    )
}

/// Paints an official Seti File Icon (`seti.ttf`) centered at `center`.
pub fn paint_seti_file_icon(painter: &Painter, center: Pos2, filename: &str, size: f32) {
    let (ch, col) = seti_file_icon(filename);
    let mut buf = [0u8; 4];
    let s = ch.encode_utf8(&mut buf);
    painter.text(
        center,
        Align2::CENTER_CENTER,
        s,
        FontId::new(size, seti_family()),
        col,
    );
}

/// Inline Seti file icon widget for Editor Tabs, Search Results, and Quick Open rows.
pub fn inline_seti_file_icon(ui: &mut Ui, filename: &str, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    paint_seti_file_icon(ui.painter(), rect.center(), filename, size * 1.15);
}

/// Compact ASCII text badge fallback for headless/test callers.
pub fn file_type_badge(filename: &str) -> (&'static str, Color32) {
    let lower = filename.to_ascii_lowercase();
    let ext = lower.rsplit('.').next().unwrap_or("");
    match ext {
        "rs" => ("RS", Color32::from_rgb(0xDE, 0x7A, 0x3A)),
        "ts" | "tsx" => ("TS", Color32::from_rgb(0x31, 0x78, 0xC6)),
        "js" | "jsx" | "mjs" | "cjs" => ("JS", Color32::from_rgb(0xF1, 0xE0, 0x5A)),
        "json" | "jsonc" => ("{}", Color32::from_rgb(0xCB, 0xCB, 0x41)),
        "toml" => ("TM", Color32::from_rgb(0x9C, 0x42, 0x21)),
        "md" | "markdown" => ("MD", Color32::from_rgb(0x51, 0x9A, 0xBA)),
        "mdx" => ("MDX", Color32::from_rgb(0xF9, 0xAC, 0x00)),
        "py" => ("PY", Color32::from_rgb(0x35, 0x72, 0xA5)),
        "html" | "htm" => ("<>", Color32::from_rgb(0xE3, 0x4C, 0x26)),
        "css" | "scss" => ("#", Color32::from_rgb(0x56, 0x3D, 0x7C)),
        "yml" | "yaml" => ("YM", Color32::from_rgb(0xCB, 0x17, 0x1E)),
        "sh" | "ps1" | "bat" => (">_", Color32::from_rgb(0x89, 0xE0, 0x51)),
        "ipynb" => ("NB", Color32::from_rgb(0xDA, 0x5B, 0x0B)),
        _ => ("", Color32::from_rgb(0x9D, 0x9D, 0x9D)),
    }
}

/// Paints a lightweight VS Code Code Minimap strip on the right edge of the editor canvas.
pub fn paint_code_minimap(
    ui: &mut Ui,
    text: &str,
    bg: Color32,
    border: Color32,
    fg: Color32,
    accent: Color32,
) {
    let height = ui.available_height().max(120.0);
    let (rect, _) = ui.allocate_exact_size(vec2(72.0, height), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::ZERO, bg);
    painter.line_segment(
        [rect.left_top(), rect.left_bottom()],
        Stroke::new(1.0_f32, border),
    );

    let line_color = fg.gamma_multiply(0.32);
    let max_rows = ((height - 8.0) / 2.6).max(1.0) as usize;
    for (idx, line) in text.lines().take(max_rows).enumerate() {
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            continue;
        }
        let indent = (line.len() - trimmed.len()).min(24) as f32 * 1.1;
        let len = (trimmed.len().min(54) as f32) * 1.05;
        let y = rect.min.y + 4.0 + (idx as f32) * 2.6;
        let x0 = (rect.min.x + 6.0 + indent).min(rect.max.x - 4.0);
        let x1 = (x0 + len).min(rect.max.x - 4.0);
        painter.line_segment([pos2(x0, y), pos2(x1, y)], Stroke::new(1.3_f32, line_color));
    }

    let slider = Rect::from_min_max(
        pos2(rect.min.x + 1.0, rect.min.y),
        pos2(rect.max.x, (rect.min.y + 72.0).min(rect.max.y)),
    );
    painter.rect_filled(slider, CornerRadius::ZERO, accent.gamma_multiply(0.11));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_common_source_extensions_to_badges() {
        assert_eq!(file_type_badge("main.rs").0, "RS");
        assert_eq!(file_type_badge("package.json").0, "{}");
        assert_eq!(file_type_badge("README.md").0, "MD");
    }

    #[test]
    fn seti_and_codicon_glyphs_resolve_exact_codepoints() {
        assert_eq!(Codicon::Explorer.glyph(), Some('\u{EAF0}'));
        assert_eq!(Codicon::GitBranch.glyph(), Some('\u{EC6F}'));
        assert_eq!(Codicon::Extensions.glyph(), Some('\u{EAE6}'));
        assert_eq!(Codicon::CaseSensitive.glyph(), Some('\u{EAB1}'));
        assert_eq!(seti_file_icon("main.rs").0, '\u{E082}');
        assert_eq!(seti_file_icon("README.md").0, '\u{E04D}');
        assert_eq!(seti_file_icon("Cargo.lock").0, '\u{E05D}');
        assert_eq!(seti_file_icon(".gitignore").0, '\u{E034}');
    }
}
