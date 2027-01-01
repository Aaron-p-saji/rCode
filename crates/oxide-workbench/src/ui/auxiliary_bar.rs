//! Authentic VS Code Secondary Side Bar (`AuxiliaryBarPart`) modeled on
//! `microsoft/vscode/src/vs/workbench/browser/parts/auxiliarybar/auxiliaryBarPart.ts`:
//! - Collapsed by default (toggled via `Ctrl+Alt+B` or Title Bar Secondary Side Bar icon)
//! - Hosts extension-contributed Secondary Side Bar views (`views` / `webviewViews`)
//! - First-class integration slots for **Antigravity** (`agy`) and **Claude Code** (`claude` /
//!   `anthropic.claude-code`) with live workspace-scoped ConPTY sessions and 1-click Open VSX pull.

use crate::ui::icons::{icon_button, inline_icon, Codicon};
use crate::ui::theme_bridge::ResolvedUiPalette;
use crate::OxideWorkbench;
use egui::{
    pos2, vec2, Align, Color32, CornerRadius, Key, Layout, Margin, RichText, ScrollArea, Stroke,
};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// Active tab inside VS Code's Secondary Side Bar (`AuxiliaryBarPart`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum AuxiliaryTab {
    #[default]
    Antigravity,
    ClaudeCode,
    ExtensionView(String),
}

/// Action returned from rendering the Secondary Side Bar.
#[derive(Debug, Default)]
pub struct AuxiliaryBarOutcome {
    pub close_bar: bool,
    pub search_marketplace: Option<String>,
    pub resolve_webview_view: Option<(String, String, String)>,
    pub webview_viewport: Option<(String, String, egui::Rect)>,
    pub notify_info: Option<String>,
    pub notify_error: Option<String>,
}

/// Secondary Side Bar state hosting Antigravity, Claude Code, and `.rvx` extension views.
#[derive(Debug, Default)]
pub struct AuxiliaryBarState {
    pub active_tab: AuxiliaryTab,
    pub agy_pty_id: Option<u64>,
    pub claude_pty_id: Option<u64>,
    pub prompt_input: String,
    pub detected_cli: Option<(bool, bool)>, // (has_agy, has_claude)
    cached_ext_rev: u64,
    cached_panel_count: usize,
    cached_ext_views: Vec<(String, String)>,
}

impl AuxiliaryBarState {
    fn ensure_cli_probed(&mut self) {
        if self.detected_cli.is_none() {
            self.detected_cli = Some((
                command_exists_on_path("agy"),
                command_exists_on_path("claude"),
            ));
        }
    }

    /// Discovers any installed `.rvx` extensions contributing views/webviews to the Secondary Side Bar.
    pub fn discover_extension_views(workbench: &OxideWorkbench) -> Vec<(String, String)> {
        let mut views = Vec::new();
        if let Ok(wv) = workbench.webviews.read() {
            for panel in wv.list_panels() {
                views.push((panel.handle.clone(), panel.title.clone()));
            }
        }
        for ext in workbench.ext_host.list_extensions() {
            let id = ext.manifest.extension_id.to_ascii_lowercase();
            if (id.contains("claude") || id.contains("antigravity") || id.contains("copilot"))
                && !views
                    .iter()
                    .any(|(vid, _)| vid == &ext.manifest.extension_id)
            {
                views.push((
                    ext.manifest.extension_id.clone(),
                    ext.manifest.display_name.clone(),
                ));
            }
        }
        views
    }

    /// Renders VS Code's `AuxiliaryBarPart` cleanly on the right side of the workbench.
    pub fn render(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        palette: &ResolvedUiPalette,
        workbench: &Arc<OxideWorkbench>,
        workspace_root: &Path,
    ) -> AuxiliaryBarOutcome {
        let mut outcome = AuxiliaryBarOutcome::default();
        self.ensure_cli_probed();
        let (has_agy, has_claude) = self.detected_cli.unwrap_or((false, false));
        let ext_rev = workbench.ext_host.extensions_revision();
        let panel_count = workbench
            .webviews
            .read()
            .map(|wv| wv.panel_count())
            .unwrap_or(0);
        if self.cached_ext_rev != ext_rev || self.cached_panel_count != panel_count {
            self.cached_ext_views = Self::discover_extension_views(workbench);
            self.cached_ext_rev = ext_rev;
            self.cached_panel_count = panel_count;
        }
        let ext_views = self.cached_ext_views.clone();

        let rect = ui.max_rect();
        ui.painter().line_segment(
            [rect.left_top(), rect.left_bottom()],
            Stroke::new(1.0_f32, palette.border),
        );

        // 1. 35px Auxiliary Bar Composite Header (Tabs: Antigravity | Claude Code | Ext Views + Actions)
        egui::Frame::new()
            .inner_margin(Margin::symmetric(10, 7))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 0.0);

                    let agy_active = self.active_tab == AuxiliaryTab::Antigravity;
                    let r_agy = ui.selectable_label(
                        false,
                        RichText::new("Antigravity")
                            .size(12.0)
                            .color(if agy_active {
                                Color32::WHITE
                            } else {
                                palette.muted_fg
                            }),
                    );
                    if agy_active {
                        ui.painter().line_segment(
                            [
                                pos2(r_agy.rect.min.x, r_agy.rect.max.y + 4.0),
                                pos2(r_agy.rect.max.x, r_agy.rect.max.y + 4.0),
                            ],
                            Stroke::new(1.5_f32, palette.accent),
                        );
                    }
                    if r_agy.clicked() {
                        self.active_tab = AuxiliaryTab::Antigravity;
                    }

                    let claude_active = self.active_tab == AuxiliaryTab::ClaudeCode;
                    let r_cl = ui.selectable_label(
                        false,
                        RichText::new("Claude Code")
                            .size(12.0)
                            .color(if claude_active {
                                Color32::WHITE
                            } else {
                                palette.muted_fg
                            }),
                    );
                    if claude_active {
                        ui.painter().line_segment(
                            [
                                pos2(r_cl.rect.min.x, r_cl.rect.max.y + 4.0),
                                pos2(r_cl.rect.max.x, r_cl.rect.max.y + 4.0),
                            ],
                            Stroke::new(1.5_f32, palette.accent),
                        );
                    }
                    if r_cl.clicked() {
                        self.active_tab = AuxiliaryTab::ClaudeCode;
                    }

                    for (vid, title) in &ext_views {
                        let is_act = self.active_tab == AuxiliaryTab::ExtensionView(vid.clone());
                        let r = ui.selectable_label(
                            false,
                            RichText::new(title).size(11.5).color(if is_act {
                                Color32::WHITE
                            } else {
                                palette.muted_fg
                            }),
                        );
                        if r.clicked() {
                            self.active_tab = AuxiliaryTab::ExtensionView(vid.clone());
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                        if icon_button(
                            ui,
                            Codicon::CloseX,
                            20.0,
                            14.0,
                            "Hide Secondary Side Bar (Ctrl+Alt+B)",
                            palette.muted_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            outcome.close_bar = true;
                        }
                        if icon_button(
                            ui,
                            Codicon::Extensions,
                            20.0,
                            14.0,
                            "Install Agent Extensions from Marketplace",
                            palette.muted_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                        {
                            outcome.search_marketplace = Some("claude".into());
                        }
                    });
                });
            });

        let sep_y = ui.cursor().min.y;
        ui.painter().line_segment(
            [pos2(rect.min.x, sep_y), pos2(rect.max.x, sep_y)],
            Stroke::new(1.0_f32, palette.border),
        );

        // 2. Active Agent / Extension View Body
        match self.active_tab.clone() {
            AuxiliaryTab::Antigravity => {
                // If the real Google Antigravity VS Code extension is installed, host its genuine
                // live WebView2 UI (`antigravity.panel`) seamlessly right inside the Secondary Side Bar!
                let installed_agy = workbench.ext_host.list_extensions().into_iter().find(|e| {
                    e.manifest
                        .extension_id
                        .eq_ignore_ascii_case("google.google-antigravity")
                });
                if let Some(ext) = installed_agy {
                    let view_id = "antigravity.panel";
                    let panel = workbench
                        .webviews
                        .read()
                        .ok()
                        .and_then(|wv| wv.find_panel_by_view_type(view_id));
                    if let Some(p) = panel.filter(|p| !p.html.trim().is_empty()) {
                        let avail = ui.available_size();
                        let (wv_rect, _) = ui.allocate_exact_size(
                            vec2(avail.x.max(40.0), avail.y.max(40.0)),
                            egui::Sense::hover(),
                        );
                        ui.painter()
                            .rect_filled(wv_rect, CornerRadius::ZERO, palette.sidebar_bg);
                        outcome.webview_viewport = Some((p.handle, view_id.to_string(), wv_rect));
                    } else {
                        outcome.resolve_webview_view = Some((
                            ext.manifest.extension_id.clone(),
                            view_id.to_string(),
                            "Antigravity".to_string(),
                        ));
                        egui::Frame::new()
                            .inner_margin(Margin::symmetric(14, 18))
                            .show(ui, |ui| {
                                ui.vertical_centered(|ui| {
                                    ui.add_space(24.0);
                                    ui.spinner();
                                    ui.add_space(10.0);
                                    ui.label(
                                        RichText::new("Starting Google Antigravity...")
                                            .size(13.0)
                                            .strong()
                                            .color(palette.editor_fg),
                                    );
                                    ui.label(
                                        RichText::new(
                                            "Connecting WebviewView 'antigravity.panel' to local agy hub",
                                        )
                                        .size(11.0)
                                        .color(palette.muted_fg),
                                    );
                                });
                            });
                    }
                } else {
                    self.render_agent_slot(
                        ui,
                        ctx,
                        palette,
                        workbench,
                        workspace_root,
                        AgentSlotConfig {
                            name: "Antigravity",
                            cli_cmd: "agy",
                            cli_available: has_agy,
                            marketplace_query: "antigravity",
                            description: "Host Google Antigravity directly inside rCode's Secondary Side Bar via native ConPTY / MCP / .rvx extension view.",
                            is_claude: false,
                        },
                        &mut outcome,
                    );
                }
            }
            AuxiliaryTab::ClaudeCode => {
                self.render_agent_slot(
                    ui,
                    ctx,
                    palette,
                    workbench,
                    workspace_root,
                    AgentSlotConfig {
                        name: "Claude Code",
                        cli_cmd: "claude",
                        cli_available: has_claude,
                        marketplace_query: "claude code",
                        description: "Host Anthropic Claude Code inside OxideCode's Secondary Side Bar via live `claude` ConPTY session or the converted `.rvx` VS Code extension.",
                        is_claude: true,
                    },
                    &mut outcome,
                );
            }
            AuxiliaryTab::ExtensionView(view_id) => {
                egui::Frame::new()
                    .inner_margin(Margin::symmetric(14, 12))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            inline_icon(ui, Codicon::Extensions, 16.0, palette.link_fg);
                            ui.label(
                                RichText::new(&view_id)
                                    .size(13.0)
                                    .strong()
                                    .color(palette.editor_fg),
                            );
                        });
                        ui.add_space(6.0);
                        let html_preview = workbench
                            .webviews
                            .read()
                            .ok()
                            .and_then(|wv| wv.get_panel(&view_id).map(|p| p.html.clone()));
                        if let Some(html) = html_preview {
                            ScrollArea::vertical().show(ui, |ui| {
                                ui.label(
                                    RichText::new(html)
                                        .monospace()
                                        .size(11.5)
                                        .color(palette.muted_fg),
                                );
                            });
                        } else {
                            ui.label(
                                RichText::new(
                                    "Extension mounted in Secondary Side Bar. Activate it via Extensions or Command Palette to stream WebView / MCP content.",
                                )
                                .size(12.0)
                                .color(palette.muted_fg),
                            );
                        }
                    });
            }
        }

        outcome
    }

    #[allow(clippy::too_many_arguments)]
    fn render_agent_slot(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        palette: &ResolvedUiPalette,
        workbench: &Arc<OxideWorkbench>,
        workspace_root: &Path,
        cfg: AgentSlotConfig<'_>,
        outcome: &mut AuxiliaryBarOutcome,
    ) {
        let pty_id = if cfg.is_claude {
            self.claude_pty_id
        } else {
            self.agy_pty_id
        };

        if let Some(id) = pty_id {
            // Live Interactive Agent ConPTY Session inside the Secondary Side Bar
            egui::Frame::new()
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        inline_icon(ui, Codicon::PassFilled, 13.0, palette.gutter_added);
                        ui.label(
                            RichText::new(format!("{} Session Active", cfg.name))
                                .size(11.5)
                                .color(palette.editor_fg),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(
                                ui,
                                Codicon::Trash,
                                20.0,
                                13.0,
                                "Stop Session",
                                palette.muted_fg,
                                palette.hover_bg,
                            )
                            .clicked()
                            {
                                let _ = workbench.pty.close_terminal(id);
                                if cfg.is_claude {
                                    self.claude_pty_id = None;
                                } else {
                                    self.agy_pty_id = None;
                                }
                            }
                        });
                    });
                });

            if let Ok(snap) = workbench.pty.snapshot(id) {
                let scroll_h = (ui.available_height() - 46.0).max(120.0);
                ScrollArea::vertical()
                    .id_salt(format!("oxide_aux_pty_{id}"))
                    .max_height(scroll_h)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        egui::Frame::new()
                            .inner_margin(Margin::symmetric(10, 4))
                            .show(ui, |ui| {
                                for line in &snap.lines {
                                    let trimmed = line.trim_end();
                                    if !trimmed.is_empty() {
                                        ui.label(
                                            RichText::new(trimmed)
                                                .monospace()
                                                .size(12.0)
                                                .color(palette.editor_fg),
                                        );
                                    }
                                }
                            });
                    });

                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    egui::Frame::new()
                        .inner_margin(Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            egui::Frame::new()
                                .fill(palette.input_bg)
                                .stroke(Stroke::new(1.0_f32, palette.input_border))
                                .corner_radius(CornerRadius::same(4))
                                .inner_margin(Margin::symmetric(8, 5))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let resp = ui.add(
                                            egui::TextEdit::singleline(&mut self.prompt_input)
                                                .frame(false)
                                                .desired_width(ui.available_width() - 28.0)
                                                .hint_text(format!("Send to {}...", cfg.name)),
                                        );
                                        let send = icon_button(
                                            ui,
                                            Codicon::SendArrow,
                                            22.0,
                                            14.0,
                                            "Send",
                                            palette.link_fg,
                                            palette.hover_bg,
                                        )
                                        .clicked()
                                            || (resp.lost_focus()
                                                && ui.input(|i| i.key_pressed(Key::Enter)));
                                        if send && !self.prompt_input.is_empty() {
                                            let line = format!("{}\r\n", self.prompt_input);
                                            let _ = workbench.pty.write_input(id, line.as_bytes());
                                            self.prompt_input.clear();
                                            resp.request_focus();
                                        }
                                    });
                                });
                        });
                });
                ctx.request_repaint_after(Duration::from_millis(80));
            }
            return;
        }

        // Clean VS Code-style Secondary Side Bar empty/connect state for Antigravity / Claude Code
        egui::Frame::new()
            .inner_margin(Margin::symmetric(16, 18))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    inline_icon(
                        ui,
                        if cfg.is_claude {
                            Codicon::Hubot
                        } else {
                            Codicon::Sparkle
                        },
                        18.0,
                        palette.link_fg,
                    );
                    ui.label(
                        RichText::new(cfg.name)
                            .size(14.5)
                            .strong()
                            .color(Color32::WHITE),
                    );
                });
                ui.add_space(8.0);
                ui.label(
                    RichText::new(cfg.description)
                        .size(12.5)
                        .color(palette.muted_fg),
                );
                ui.add_space(14.0);

                let status_txt = if cfg.cli_available {
                    format!("Detected `{}` CLI on PATH — ready to launch.", cfg.cli_cmd)
                } else {
                    format!(
                        "`{}` CLI not found on PATH yet. Install it or pull the VS Code extension from Open VSX.",
                        cfg.cli_cmd
                    )
                };
                ui.label(
                    RichText::new(status_txt).size(11.5).color(if cfg.cli_available {
                        palette.gutter_added
                    } else {
                        palette.muted_fg
                    }),
                );
                ui.add_space(12.0);

                let launch_btn = egui::Button::new(
                    RichText::new(format!("Launch {} ({})", cfg.name, cfg.cli_cmd))
                        .size(12.5)
                        .color(Color32::WHITE),
                )
                .fill(palette.button_bg)
                .stroke(Stroke::NONE);
                if ui
                    .add_sized(vec2(ui.available_width(), 28.0), launch_btn)
                    .clicked()
                {
                    match workbench.pty.spawn_terminal(
                        cfg.name,
                        Some(cfg.cli_cmd),
                        workspace_root,
                        24,
                        80,
                    ) {
                        Ok(id) => {
                            if cfg.is_claude {
                                self.claude_pty_id = Some(id);
                            } else {
                                self.agy_pty_id = Some(id);
                            }
                            outcome.notify_info = Some(format!(
                                "Started {} session in Secondary Side Bar.",
                                cfg.name
                            ));
                        }
                        Err(err) => {
                            outcome.notify_error = Some(format!(
                                "Could not launch `{}` ({err}). Try installing the extension below.",
                                cfg.cli_cmd
                            ));
                        }
                    }
                }

                ui.add_space(8.0);
                if ui
                    .add_sized(
                        vec2(ui.available_width(), 26.0),
                        egui::Button::new(
                            RichText::new(format!("Install {} Extension (.vsix -> .rvx)", cfg.name))
                                .size(12.0),
                        ),
                    )
                    .clicked()
                {
                    outcome.search_marketplace = Some(cfg.marketplace_query.to_string());
                }

                ui.add_space(16.0);
                let mcp_count = workbench
                    .ai_mcp
                    .read()
                    .map(|r| r.list_mcp_servers().len())
                    .unwrap_or(0);
                ui.label(
                    RichText::new(format!(
                        "VS Code Extension Views & MCP Ready ({mcp_count} MCP servers registered)"
                    ))
                    .size(11.0)
                    .color(palette.muted_fg),
                );
            });
    }
}

struct AgentSlotConfig<'a> {
    name: &'a str,
    cli_cmd: &'a str,
    cli_available: bool,
    marketplace_query: &'a str,
    description: &'a str,
    is_claude: bool,
}

/// Checks cleanly whether an executable exists on `PATH` without spawning a subprocess.
pub fn command_exists_on_path(cmd: &str) -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    let exts: &[&str] = if cfg!(windows) {
        &["", ".exe", ".cmd", ".bat"]
    } else {
        &[""]
    };
    for dir in std::env::split_paths(&path_var) {
        for ext in exts {
            if dir.join(format!("{cmd}{ext}")).is_file() {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auxiliary_bar_defaults_to_antigravity_and_discovers_webview_views() {
        let state = AuxiliaryBarState::default();
        assert_eq!(state.active_tab, AuxiliaryTab::Antigravity);

        let wb = OxideWorkbench::new(oxide_platform::WorkspaceTrustState::Trusted);
        if let Ok(mut wv) = wb.webviews.write() {
            wv.create_panel(
                "claude.code.view".to_string(),
                "claudeCode".to_string(),
                "Claude Code".to_string(),
                Default::default(),
            );
        }
        let discovered = AuxiliaryBarState::discover_extension_views(&wb);
        assert_eq!(discovered.len(), 1);
        assert_eq!(discovered[0].0, "claude.code.view");
    }
}
