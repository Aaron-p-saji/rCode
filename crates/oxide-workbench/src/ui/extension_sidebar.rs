//! Dynamic `.rvx` Extension Activity Bar Containers, Sidebar Views & `editor/context` Menu
//! Discovery (`T132` — mirrors `microsoft/vscode/src/vs/workbench/browser/parts/activitybar/`).
//!
//! Whenever any VS Code extension with `contributes.viewsContainers.activitybar` or
//! `contributes.views` is installed, its Activity Bar container automatically appears in the
//! sidebar rail and opens an interactive Primary Side Bar view hosting its views, WebView panels,
//! and commands.

use crate::ui::icons::{icon_button, inline_icon, Codicon};
use crate::ui::theme_bridge::ResolvedUiPalette;
use crate::OxideWorkbench;
use egui::{
    pos2, vec2, Align, Align2, Color32, CornerRadius, FontId, Layout, Margin, Rect, Response,
    RichText, ScrollArea, Sense, Stroke, Ui,
};
use oxide_ext_converter::VsCodePackageJson;
use oxide_ext_host::{ExtensionState, LoadedExtension};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

/// Activity Bar position options matching VS Code's Activity Bar context menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActivityBarPosition {
    #[default]
    Side,
    Top,
    Hidden,
}

/// Activity Bar size density options matching VS Code's Activity Bar context menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActivityBarSize {
    #[default]
    Default,
    Compact,
}

impl ActivityBarSize {
    pub fn rail_width(self) -> f32 {
        match self {
            Self::Default => 48.0,
            Self::Compact => 38.0,
        }
    }

    pub fn glyph_size(self) -> f32 {
        match self {
            Self::Default => 24.0,
            Self::Compact => 19.0,
        }
    }
}

/// Single view contributed inside an extension's Activity Bar container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionSidebarView {
    pub id: String,
    pub name: String,
    pub view_type: String,
    pub when: Option<String>,
}

/// Extension-contributed Activity Bar container discovered from `.rvx` manifests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionActivityContainer {
    pub container_id: String,
    pub title: String,
    pub extension_id: String,
    pub extension_name: String,
    pub icon_rel: Option<String>,
    pub views: Vec<ExtensionSidebarView>,
}

/// Extension-contributed command or submenu registered for `menus["editor/context"]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionEditorContextEntry {
    pub extension_id: String,
    pub label: String,
    pub command_id: Option<String>,
    pub children: Vec<(String, String)>,
}

/// Actions returned from [`render_extension_sidebar_panel`] back to `OxideDesktopApp`.
#[derive(Debug, Default)]
pub struct ExtensionSidebarPanelOutcome {
    pub activate_extension: Option<String>,
    pub run_command: Option<String>,
    pub open_extension_settings: Option<String>,
    pub open_extension_detail: Option<String>,
}

fn load_fallback_package_json(ext: &LoadedExtension) -> Option<VsCodePackageJson> {
    let pkg_path = ext
        .rvx_dir
        .join("payload")
        .join("extension")
        .join("package.json");
    let raw = std::fs::read_to_string(pkg_path).ok()?;
    serde_json::from_str::<VsCodePackageJson>(&raw).ok()
}

/// Discovers every Activity Bar container contributed by currently mounted `.rvx` extensions.
pub fn discover_extension_activity_containers(
    workbench: &OxideWorkbench,
) -> Vec<ExtensionActivityContainer> {
    let mut exts = workbench.ext_host.list_extensions();
    exts.sort_by(|a, b| a.manifest.extension_id.cmp(&b.manifest.extension_id));

    let mut out = Vec::new();
    let mut seen_ids = HashSet::new();

    for ext in &exts {
        let fallback_pkg =
            if ext.contributes.views_containers.is_empty() && ext.contributes.views.is_empty() {
                load_fallback_package_json(ext)
            } else {
                None
            };

        let vc_map = if !ext.contributes.views_containers.is_empty() {
            &ext.contributes.views_containers
        } else if let Some(pkg) = &fallback_pkg {
            &pkg.contributes.views_containers
        } else {
            &ext.contributes.views_containers
        };

        let views_map = if !ext.contributes.views.is_empty() {
            &ext.contributes.views
        } else if let Some(pkg) = &fallback_pkg {
            &pkg.contributes.views
        } else {
            &ext.contributes.views
        };

        // 1. Explicit `contributes.viewsContainers.activitybar` declarations
        if let Some(arr) = vc_map.get("activitybar").and_then(|v| v.as_array()) {
            for item in arr {
                let Some(id) = item.get("id").and_then(|v| v.as_str()) else {
                    continue;
                };
                if id.is_empty() || !seen_ids.insert(id.to_string()) {
                    continue;
                }
                let title = item
                    .get("title")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&ext.manifest.display_name)
                    .to_string();
                let icon_rel = item
                    .get("icon")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string);

                let views = views_map
                    .get(id)
                    .map(|vs| {
                        vs.iter()
                            .map(|v| ExtensionSidebarView {
                                id: v.id.clone(),
                                name: if v.name.is_empty() {
                                    v.id.clone()
                                } else {
                                    v.name.clone()
                                },
                                view_type: v
                                    .view_type
                                    .clone()
                                    .unwrap_or_else(|| "tree".to_string()),
                                when: v.when.clone(),
                            })
                            .collect()
                    })
                    .unwrap_or_default();

                out.push(ExtensionActivityContainer {
                    container_id: id.to_string(),
                    title,
                    extension_id: ext.manifest.extension_id.clone(),
                    extension_name: ext.manifest.display_name.clone(),
                    icon_rel,
                    views,
                });
            }
        }

        // 2. Fallback: custom view containers referenced in `contributes.views` outside built-in IDs
        for (cid, vs) in views_map {
            if matches!(
                cid.as_str(),
                "explorer" | "scm" | "debug" | "test" | "remote" | "panel"
            ) || vs.is_empty()
                || !seen_ids.insert(cid.clone())
            {
                continue;
            }
            let title = vs
                .first()
                .map(|v| v.name.clone())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| ext.manifest.display_name.clone());
            let views = vs
                .iter()
                .map(|v| ExtensionSidebarView {
                    id: v.id.clone(),
                    name: if v.name.is_empty() {
                        v.id.clone()
                    } else {
                        v.name.clone()
                    },
                    view_type: v.view_type.clone().unwrap_or_else(|| "tree".to_string()),
                    when: v.when.clone(),
                })
                .collect();
            out.push(ExtensionActivityContainer {
                container_id: cid.clone(),
                title,
                extension_id: ext.manifest.extension_id.clone(),
                extension_name: ext.manifest.display_name.clone(),
                icon_rel: None,
                views,
            });
        }
    }

    out
}

/// Discovers every `menus["editor/context"]` command & submenu contributed by mounted `.rvx` extensions.
pub fn discover_extension_editor_context_menus(
    workbench: &OxideWorkbench,
) -> Vec<ExtensionEditorContextEntry> {
    let mut exts = workbench.ext_host.list_extensions();
    exts.sort_by(|a, b| a.manifest.extension_id.cmp(&b.manifest.extension_id));

    let mut out = Vec::new();
    for ext in &exts {
        let fallback_pkg = if ext.contributes.menus.is_empty() {
            load_fallback_package_json(ext)
        } else {
            None
        };
        let menus_map = if !ext.contributes.menus.is_empty() {
            &ext.contributes.menus
        } else if let Some(pkg) = &fallback_pkg {
            &pkg.contributes.menus
        } else {
            continue;
        };
        let submenus_vec = if !ext.contributes.submenus.is_empty() {
            &ext.contributes.submenus
        } else if let Some(pkg) = &fallback_pkg {
            &pkg.contributes.submenus
        } else {
            &ext.contributes.submenus
        };

        let mut cmd_titles: HashMap<&str, String> = HashMap::new();
        for c in &ext.contributes.commands {
            let lbl = if let Some(cat) = &c.category {
                format!("{cat}: {}", c.title)
            } else if !c.title.is_empty() {
                c.title.clone()
            } else {
                c.command.clone()
            };
            cmd_titles.insert(c.command.as_str(), lbl);
        }
        let mut submenu_titles: HashMap<&str, String> = HashMap::new();
        for sm in submenus_vec {
            if let (Some(id), Some(lbl)) = (
                sm.get("id").and_then(|v| v.as_str()),
                sm.get("label").and_then(|v| v.as_str()),
            ) {
                submenu_titles.insert(id, lbl.to_string());
            }
        }

        let Some(ctx_val) = menus_map.get("editor/context") else {
            continue;
        };
        let items: Vec<&Value> = if let Some(arr) = ctx_val.as_array() {
            arr.iter().collect()
        } else if ctx_val.is_object() {
            vec![ctx_val]
        } else {
            Vec::new()
        };

        for item in items {
            if let Some(sub_id) = item.get("submenu").and_then(|v| v.as_str()) {
                let label = submenu_titles
                    .get(sub_id)
                    .cloned()
                    .unwrap_or_else(|| ext.manifest.display_name.clone());
                let mut children = Vec::new();
                if let Some(sub_entries) = menus_map.get(sub_id).and_then(|v| v.as_array()) {
                    for se in sub_entries {
                        if let Some(cid) = se.get("command").and_then(|v| v.as_str()) {
                            let clbl = cmd_titles
                                .get(cid)
                                .cloned()
                                .unwrap_or_else(|| cid.to_string());
                            children.push((clbl, cid.to_string()));
                        }
                    }
                }
                if children.is_empty() {
                    for c in ext.contributes.commands.iter().take(6) {
                        let clbl = if c.title.is_empty() {
                            c.command.clone()
                        } else {
                            c.title.clone()
                        };
                        children.push((clbl, c.command.clone()));
                    }
                }
                out.push(ExtensionEditorContextEntry {
                    extension_id: ext.manifest.extension_id.clone(),
                    label,
                    command_id: None,
                    children,
                });
            } else if let Some(cid) = item.get("command").and_then(|v| v.as_str()) {
                let label = cmd_titles
                    .get(cid)
                    .cloned()
                    .unwrap_or_else(|| cid.to_string());
                out.push(ExtensionEditorContextEntry {
                    extension_id: ext.manifest.extension_id.clone(),
                    label,
                    command_id: Some(cid.to_string()),
                    children: Vec::new(),
                });
            }
        }
    }
    out
}

/// Renders an extension's dynamic Activity Bar icon button (with 2px accent indicator & tooltip).
pub fn extension_activity_bar_button(
    ui: &mut Ui,
    container: &ExtensionActivityContainer,
    icon_tex: Option<&egui::TextureHandle>,
    selected: bool,
    rail_w: f32,
    on_right: bool,
    palette: &ResolvedUiPalette,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(rail_w, rail_w), Sense::click());
    let painter = ui.painter();

    if selected {
        let bar = if on_right {
            Rect::from_min_max(pos2(rect.max.x - 2.0, rect.min.y), rect.max)
        } else {
            Rect::from_min_max(rect.min, pos2(rect.min.x + 2.0, rect.max.y))
        };
        painter.rect_filled(bar, CornerRadius::ZERO, palette.accent);
    }

    let fg = if selected || response.hovered() {
        palette.activity_bar_fg
    } else {
        palette.activity_bar_inactive_fg
    };

    if let Some(tex) = icon_tex {
        let img_rect = Rect::from_center_size(rect.center(), vec2(22.0, 22.0));
        painter.image(
            tex.id(),
            img_rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            if selected || response.hovered() {
                Color32::WHITE
            } else {
                Color32::from_rgba_unmultiplied(215, 215, 215, 215)
            },
        );
    } else {
        // Crisp rounded monogram outline badge matching VS Code extension icon geometry
        let box_r = Rect::from_center_size(rect.center(), vec2(22.0, 22.0));
        painter.rect_stroke(
            box_r,
            CornerRadius::same(5),
            Stroke::new(1.5_f32, fg),
            egui::StrokeKind::Inside,
        );
        let initials: String = container
            .title
            .split_whitespace()
            .filter_map(|w| w.chars().next())
            .take(2)
            .collect::<String>()
            .to_uppercase();
        let monogram = if initials.is_empty() {
            "EX".to_string()
        } else {
            initials
        };
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            monogram,
            FontId::proportional(9.5),
            fg,
        );
    }

    response.on_hover_text(format!("{} ({})", container.title, container.extension_id))
}

/// Renders the interactive Primary Side Bar UI for an installed `.rvx` extension container.
pub fn render_extension_sidebar_panel(
    ui: &mut Ui,
    container: &ExtensionActivityContainer,
    workbench: &OxideWorkbench,
    palette: &ResolvedUiPalette,
) -> ExtensionSidebarPanelOutcome {
    let mut out = ExtensionSidebarPanelOutcome::default();
    let loaded = workbench
        .ext_host
        .list_extensions()
        .into_iter()
        .find(|e| e.manifest.extension_id == container.extension_id);

    let (state_label, state_col, is_active) = match loaded.as_ref().map(|e| &e.state) {
        Some(ExtensionState::Active) => ("Active", Color32::from_rgb(0x4E, 0xC9, 0xB0), true),
        Some(ExtensionState::Activating) => {
            ("Activating...", Color32::from_rgb(0xDC, 0xDC, 0xAA), false)
        }
        Some(ExtensionState::Failed(_)) => ("Error", palette.error_fg, false),
        _ => ("Idle (Lazy)", palette.muted_fg, false),
    };

    // Header strip (`ANTIGRAVITY` + Activate / Detail / Settings buttons)
    egui::Frame::new()
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(container.title.to_uppercase())
                        .size(11.0)
                        .strong()
                        .color(palette.muted_fg),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                    if icon_button(
                        ui,
                        Codicon::Settings,
                        20.0,
                        12.5,
                        "Extension Settings",
                        palette.muted_fg,
                        palette.hover_bg,
                    )
                    .clicked()
                    {
                        out.open_extension_settings = Some(container.extension_id.clone());
                    }
                    if icon_button(
                        ui,
                        Codicon::Extensions,
                        20.0,
                        12.5,
                        "Open Extension Details",
                        palette.muted_fg,
                        palette.hover_bg,
                    )
                    .clicked()
                    {
                        out.open_extension_detail = Some(container.extension_id.clone());
                    }
                    if icon_button(
                        ui,
                        Codicon::Play,
                        20.0,
                        12.5,
                        "Activate Extension",
                        palette.link_fg,
                        palette.hover_bg,
                    )
                    .clicked()
                    {
                        out.activate_extension = Some(container.extension_id.clone());
                    }
                });
            });
        });

    ScrollArea::vertical()
        .id_salt(("oxide_ext_sidebar_scroll", &container.container_id))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::new()
                .inner_margin(Margin::symmetric(10, 4))
                .show(ui, |ui| {
                    // Extension status card
                    egui::Frame::new()
                        .fill(palette.card_bg)
                        .stroke(Stroke::new(1.0_f32, palette.border))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                inline_icon(ui, Codicon::Extensions, 13.0, palette.link_fg);
                                ui.label(
                                    RichText::new(&container.extension_name)
                                        .size(12.0)
                                        .strong()
                                        .color(palette.editor_fg),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(state_label).size(10.5).color(state_col),
                                    );
                                });
                            });
                            ui.label(
                                RichText::new(&container.extension_id)
                                    .monospace()
                                    .size(10.0)
                                    .color(palette.muted_fg),
                            );
                            if !is_active {
                                ui.add_space(6.0);
                                let btn = egui::Button::new(
                                    RichText::new(format!("Start {}", container.title))
                                        .size(11.5)
                                        .color(Color32::WHITE),
                                )
                                .fill(palette.button_bg)
                                .corner_radius(CornerRadius::same(2));
                                if ui
                                    .add_sized(vec2(ui.available_width(), 24.0), btn)
                                    .clicked()
                                {
                                    out.activate_extension = Some(container.extension_id.clone());
                                }
                            }
                        });

                    ui.add_space(10.0);

                    // Contributed Views inside this container
                    let live_webviews = workbench
                        .webviews
                        .read()
                        .map(|w| w.list_panels())
                        .unwrap_or_default();
                    for view in &container.views {
                        egui::CollapsingHeader::new(
                            RichText::new(view.name.to_uppercase())
                                .size(10.5)
                                .strong()
                                .color(palette.editor_fg),
                        )
                        .id_salt(("oxide_ext_view", &view.id))
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "View ID: {}  ({})",
                                    view.id, view.view_type
                                ))
                                .monospace()
                                .size(10.0)
                                .color(palette.muted_fg),
                            );
                            if let Some(panel) = live_webviews
                                .iter()
                                .find(|p| p.view_type == view.id || p.title == view.name)
                            {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!(
                                        "Live WebView Panel mounted ({} bytes HTML)",
                                        panel.html.len()
                                    ))
                                    .size(11.0)
                                    .color(Color32::from_rgb(0x4E, 0xC9, 0xB0)),
                                );
                            }
                        });
                        ui.add_space(4.0);
                    }

                    // Contributed Commands runnable directly from the sidebar
                    if let Some(ext) = &loaded {
                        if !ext.contributes.commands.is_empty() {
                            ui.add_space(6.0);
                            egui::CollapsingHeader::new(
                                RichText::new(format!(
                                    "COMMANDS ({})",
                                    ext.contributes.commands.len()
                                ))
                                .size(10.5)
                                .strong()
                                .color(palette.editor_fg),
                            )
                            .id_salt(("oxide_ext_cmds", &container.container_id))
                            .default_open(true)
                            .show(ui, |ui| {
                                for cmd in ext.contributes.commands.iter().take(24) {
                                    let lbl = if cmd.title.is_empty() {
                                        cmd.command.as_str()
                                    } else {
                                        cmd.title.as_str()
                                    };
                                    let r = ui
                                        .selectable_label(
                                            false,
                                            RichText::new(lbl).size(11.5).color(palette.editor_fg),
                                        )
                                        .on_hover_text(&cmd.command);
                                    if r.clicked() {
                                        out.run_command = Some(cmd.command.clone());
                                    }
                                }
                            });
                        }
                    }
                });
        });

    out
}

/// Resolves an extension container icon path on disk if it is a raster PNG/JPEG/ICO/WEBP.
pub fn resolve_container_raster_icon(
    workbench: &OxideWorkbench,
    container: &ExtensionActivityContainer,
) -> Option<PathBuf> {
    let rel = container.icon_rel.as_deref()?;
    let ext = workbench
        .ext_host
        .list_extensions()
        .into_iter()
        .find(|e| e.manifest.extension_id == container.extension_id)?;
    let cand = ext
        .rvx_dir
        .join("payload")
        .join("extension")
        .join(rel.trim_start_matches("./"));
    let lower = cand.to_string_lossy().to_ascii_lowercase();
    if cand.exists()
        && (lower.ends_with(".png")
            || lower.ends_with(".jpg")
            || lower.ends_with(".jpeg")
            || lower.ends_with(".webp"))
    {
        Some(cand)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxide_ext_converter::{ConverterConfig, ExtensionHandler};
    use oxide_platform::WorkspaceTrustState;
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    #[test]
    fn installed_extension_with_views_containers_appears_in_sidebar_and_editor_context() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let handler = ExtensionHandler::new(ConverterConfig {
            store_dir: tmp.path().join("store"),
            ..ConverterConfig::default()
        })
        .expect("handler");

        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default();
            zip.start_file("extension/package.json", opts)
                .expect("start pkg");
            zip.write_all(
                br#"{
                "name": "containers-ui",
                "displayName": "Containers",
                "publisher": "acme",
                "version": "1.0.0",
                "main": "./dist/index.js",
                "contributes": {
                    "commands": [
                        { "command": "containers.refresh", "title": "Refresh Containers" },
                        { "command": "containers.inspect", "title": "Inspect Image" }
                    ],
                    "viewsContainers": {
                        "activitybar": [
                            { "id": "acme-containers", "title": "Containers", "icon": "media/docker.svg" }
                        ]
                    },
                    "views": {
                        "acme-containers": [
                            { "id": "containers.list", "name": "Running Containers", "type": "tree" }
                        ]
                    },
                    "submenus": [
                        { "id": "acme.editorMenu", "label": "Containers" }
                    ],
                    "menus": {
                        "editor/context": [
                            { "submenu": "acme.editorMenu", "group": "9_acme" }
                        ],
                        "acme.editorMenu": [
                            { "command": "containers.inspect" }
                        ]
                    }
                }
            }"#,
            )
            .expect("write pkg");
            zip.start_file("extension/dist/index.js", opts)
                .expect("start js");
            zip.write_all(b"module.exports = { activate() {} };")
                .expect("write js");
            zip.finish().expect("finish");
        }

        let converted = handler
            .convert_vsix_bytes(&cursor.into_inner(), true)
            .expect("convert vsix -> rvx");
        let wb = OxideWorkbench::new(WorkspaceTrustState::Trusted);
        wb.mount_converted_extension(&converted)
            .expect("mount converted extension");

        let containers = discover_extension_activity_containers(&wb);
        assert_eq!(containers.len(), 1);
        assert_eq!(containers[0].container_id, "acme-containers");
        assert_eq!(containers[0].title, "Containers");
        assert_eq!(containers[0].views.len(), 1);
        assert_eq!(containers[0].views[0].id, "containers.list");

        let editor_menus = discover_extension_editor_context_menus(&wb);
        assert_eq!(editor_menus.len(), 1);
        assert_eq!(editor_menus[0].label, "Containers");
        assert_eq!(
            editor_menus[0].children,
            vec![(
                "Inspect Image".to_string(),
                "containers.inspect".to_string()
            )]
        );
    }
}
