//! Live Open VSX Extensions Marketplace Sidebar & Audit Inspector (`T082` / ADR-0018).
//!
//! Provides authentic VS Code Extensions Marketplace UX:
//! - Live asynchronous Open VSX search + one-click category discovery chips
//! - Rich extension cards with monogram avatar, download count, version & description
//! - Concurrent 1-click **Install** (`.vsix` -> `.rvx` conversion + live Workbench mount)
//! - Collapsible **INSTALLED** section with Tier badges, **Activate**, **Apply Theme**,
//!   and a full `.rvx` Capability & Security Audit modal.

use crate::ui::icons::{icon_button, paint_codicon, Codicon};
use crate::ui::theme_bridge::ResolvedUiPalette;
use crate::OxideWorkbench;
use egui::{
    pos2, vec2, Align, Align2, Color32, CornerRadius, FontId, Key, Layout, Margin, Rect, RichText,
    ScrollArea, Sense, Stroke, Ui,
};
use oxide_ext_converter::{
    ConvertedExtension, ExecutionTier, ExtensionHandler, PullRequest, RegistrySearchItem,
};
use oxide_ext_host::{ExtensionState, LoadedExtension};
use std::collections::HashSet;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

const MARKETPLACE_DEBOUNCE_MS: u64 = 300;

enum SearchOutcome {
    Results(Vec<RegistrySearchItem>),
    Error(String),
}

enum InstallOutcome {
    Installed(Box<ConvertedExtension>),
    Failed(String, String),
}

/// Stateful controller for the live VS Code Extensions Marketplace sidebar.
pub struct ExtensionsMarketplaceState {
    pub search_query: String,
    pub last_searched: String,
    pub search_in_flight: bool,
    pub search_results: Vec<RegistrySearchItem>,
    pub search_error: Option<String>,
    pub installing_ids: HashSet<String>,
    pub inspected_ext_id: Option<String>,
    search_rx: Option<mpsc::Receiver<SearchOutcome>>,
    install_tx: mpsc::Sender<InstallOutcome>,
    install_rx: mpsc::Receiver<InstallOutcome>,
    initialized_featured: bool,
    debounce_deadline: Option<Instant>,
}

impl Default for ExtensionsMarketplaceState {
    fn default() -> Self {
        let (install_tx, install_rx) = mpsc::channel();
        Self {
            search_query: String::new(),
            last_searched: String::new(),
            search_in_flight: false,
            search_results: Vec::new(),
            search_error: None,
            installing_ids: HashSet::new(),
            inspected_ext_id: None,
            search_rx: None,
            install_tx,
            install_rx,
            initialized_featured: false,
            debounce_deadline: None,
        }
    }
}

impl ExtensionsMarketplaceState {
    pub fn has_pending_work(&self) -> bool {
        self.search_in_flight || !self.installing_ids.is_empty() || self.debounce_deadline.is_some()
    }

    /// Schedules a debounced marketplace query (300ms after last keystroke — zero Find button).
    pub fn schedule_debounced_search(&mut self) {
        self.debounce_deadline =
            Some(Instant::now() + Duration::from_millis(MARKETPLACE_DEBOUNCE_MS));
    }

    /// Triggers an asynchronous Open VSX marketplace query without blocking UI rendering.
    pub fn trigger_search(
        &mut self,
        query: String,
        handler: &Arc<ExtensionHandler>,
        rt: &tokio::runtime::Handle,
    ) {
        let trimmed = query.trim().to_string();
        self.debounce_deadline = None;
        self.search_query = trimmed.clone();
        self.last_searched = trimmed.clone();
        self.search_error = None;
        self.search_in_flight = true;

        let (tx, rx) = mpsc::channel();
        self.search_rx = Some(rx);
        let h = Arc::clone(handler);
        let q = if trimmed.is_empty() {
            "theme".to_string()
        } else {
            trimmed
        };
        rt.spawn(async move {
            let outcome = match h.search(&q, 18, None).await {
                Ok(items) => SearchOutcome::Results(items),
                Err(err) => SearchOutcome::Error(err.to_string()),
            };
            let _ = tx.send(outcome);
        });
    }

    /// Pulls, converts (`.vsix` -> `.rvx`), and mounts an extension asynchronously by ID.
    pub fn trigger_install(
        &mut self,
        extension_id: String,
        handler: &Arc<ExtensionHandler>,
        rt: &tokio::runtime::Handle,
    ) {
        let id = extension_id.trim().to_string();
        if id.is_empty() || self.installing_ids.contains(&id) {
            return;
        }
        self.installing_ids.insert(id.clone());
        let tx = self.install_tx.clone();
        let h = Arc::clone(handler);
        rt.spawn(async move {
            let outcome = match h.pull_and_convert(PullRequest::by_id(id.clone())).await {
                Ok(converted) => InstallOutcome::Installed(Box::new(converted)),
                Err(err) => InstallOutcome::Failed(id, err.to_string()),
            };
            let _ = tx.send(outcome);
        });
    }

    /// Drains background search & install completions on each frame.
    pub fn poll(&mut self, workbench: &Arc<OxideWorkbench>) {
        if let Some(rx) = &self.search_rx {
            if let Ok(outcome) = rx.try_recv() {
                self.search_in_flight = false;
                self.search_rx = None;
                match outcome {
                    SearchOutcome::Results(items) => {
                        self.search_results = items;
                        self.search_error = None;
                    }
                    SearchOutcome::Error(err) => {
                        self.search_error = Some(err);
                    }
                }
            }
        }

        while let Ok(outcome) = self.install_rx.try_recv() {
            match outcome {
                InstallOutcome::Installed(converted) => {
                    let ext_id = converted.manifest.extension_id.clone();
                    self.installing_ids.remove(&ext_id);
                    let ms = converted.report.conversion_duration_ms;
                    let tier = short_tier_label(converted.manifest.execution_tier);
                    match workbench.mount_converted_extension(&converted) {
                        Ok(()) => {
                            if let Ok(mut n) = workbench.notifications.write() {
                                n.info(format!("Installed {ext_id} ({tier}) in {ms} ms"));
                            }
                        }
                        Err(err) => {
                            if let Ok(mut n) = workbench.notifications.write() {
                                n.error(format!("Mounted {ext_id} failed: {err}"));
                            }
                        }
                    }
                }
                InstallOutcome::Failed(id, err) => {
                    self.installing_ids.remove(&id);
                    if let Ok(mut n) = workbench.notifications.write() {
                        n.error(format!("Install '{id}' failed: {err}"));
                    }
                }
            }
        }
    }

    /// Renders the complete VS Code Extensions Marketplace sidebar.
    pub fn render_sidebar(
        &mut self,
        ui: &mut Ui,
        palette: &ResolvedUiPalette,
        workbench: &Arc<OxideWorkbench>,
        handler: &Arc<ExtensionHandler>,
        rt: &tokio::runtime::Handle,
        on_activate: &mut Option<String>,
    ) {
        if !self.initialized_featured && self.search_results.is_empty() && !self.search_in_flight {
            self.initialized_featured = true;
            self.trigger_search("theme".into(), handler, rt);
        }

        // Fire debounced search once user pauses typing for 300ms
        if let Some(deadline) = self.debounce_deadline {
            if Instant::now() >= deadline {
                self.debounce_deadline = None;
                let q = self.search_query.clone();
                self.trigger_search(q, handler, rt);
            }
        }

        // VS Code Sidebar Header (`EXTENSIONS` + Refresh + Clear Search)
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("EXTENSIONS")
                    .size(11.0)
                    .strong()
                    .color(palette.muted_fg),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                if icon_button(
                    ui,
                    Codicon::ClearAll,
                    22.0,
                    14.0,
                    "Clear Extensions Search Results",
                    palette.muted_fg,
                    palette.hover_bg,
                )
                .clicked()
                {
                    self.search_query.clear();
                    self.trigger_search("theme".into(), handler, rt);
                }
                if icon_button(
                    ui,
                    Codicon::Refresh,
                    22.0,
                    14.0,
                    "Refresh Extensions",
                    palette.muted_fg,
                    palette.hover_bg,
                )
                .clicked()
                {
                    let q = self.search_query.clone();
                    self.trigger_search(q, handler, rt);
                }
            });
        });
        ui.add_space(4.0);

        // Authentic VS Code Flat Debounced Search Input (ZERO "Find" button!)
        let mut run_search = false;
        let input_id = ui.make_persistent_id("oxide_marketplace_search_input");
        let is_focused = ui.memory(|m| m.has_focus(input_id));
        let border_col = if is_focused {
            palette.accent
        } else {
            palette.input_border
        };
        egui::Frame::new()
            .fill(palette.input_bg)
            .stroke(Stroke::new(1.0_f32, border_col))
            .corner_radius(CornerRadius::same(2))
            .inner_margin(Margin::symmetric(6, 3))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                    let trailing_w = if self.search_query.is_empty() {
                        20.0
                    } else {
                        38.0
                    };
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.search_query)
                            .id(input_id)
                            .frame(false)
                            .desired_width((ui.available_width() - trailing_w).max(60.0))
                            .hint_text("Search Extensions in Marketplace"),
                    );
                    if resp.changed() {
                        self.schedule_debounced_search();
                    }
                    if resp.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        run_search = true;
                    }
                    if !self.search_query.is_empty()
                        && icon_button(
                            ui,
                            Codicon::CloseX,
                            18.0,
                            12.0,
                            "Clear Search",
                            palette.muted_fg,
                            palette.hover_bg,
                        )
                        .clicked()
                    {
                        self.search_query.clear();
                        self.trigger_search("theme".into(), handler, rt);
                    }
                    let _ = icon_button(
                        ui,
                        Codicon::Filter,
                        18.0,
                        12.0,
                        "Filter Extensions (@installed, publisher.ext)",
                        palette.muted_fg,
                        palette.hover_bg,
                    );
                });
            });

        // Slim 2px `#0078D4` animated search progress bar (identical to VS Code!)
        if self.search_in_flight {
            let (bar_r, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 2.0), egui::Sense::hover());
            let t = (ui.input(|i| i.time) * 1.6) % 1.0;
            let seg_w = bar_r.width() * 0.34;
            let x0 = bar_r.min.x + (bar_r.width() + seg_w) * t as f32 - seg_w;
            let seg = Rect::from_min_max(
                pos2(x0.max(bar_r.min.x), bar_r.min.y),
                pos2((x0 + seg_w).min(bar_r.max.x), bar_r.max.y),
            );
            ui.painter()
                .rect_filled(seg, CornerRadius::ZERO, palette.accent);
        }

        // Quick-Filter Discovery Chips
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for (label, query) in [
                ("Themes", "theme"),
                ("Rust", "rust"),
                ("Python", "python"),
                ("Prettier", "prettier"),
                ("Git", "git"),
                ("Icons", "icon"),
            ] {
                let active = self.last_searched.eq_ignore_ascii_case(query);
                let chip = egui::Button::new(RichText::new(label).size(10.5).color(if active {
                    Color32::WHITE
                } else {
                    palette.editor_fg
                }))
                .fill(if active {
                    palette.button_bg
                } else {
                    palette.hover_bg
                })
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(3));
                if ui.add(chip).clicked() {
                    self.search_query = query.to_string();
                    run_search = true;
                }
            }
        });

        // Direct ID install shortcut if user typed `publisher.extension`
        let direct_id = self.search_query.trim().to_string();
        if direct_id.contains('.') && !direct_id.contains(' ') {
            ui.add_space(4.0);
            let is_busy = self.installing_ids.contains(&direct_id);
            let label_txt = if is_busy {
                format!("Installing {}...", truncate_ellipsis(&direct_id, 24))
            } else {
                format!("Install {}", truncate_ellipsis(&direct_id, 26))
            };
            let btn = egui::Button::new(RichText::new(label_txt).size(11.5).color(Color32::WHITE))
                .fill(palette.button_bg)
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(2));
            if ui
                .add_enabled(
                    !is_busy,
                    btn.min_size(vec2(ui.available_width().max(80.0), 24.0)),
                )
                .on_hover_text(format!(
                    "Pull '{direct_id}' directly via API and convert .vsix -> .rvx"
                ))
                .clicked()
            {
                self.trigger_install(direct_id, handler, rt);
            }
        }

        if run_search {
            let q = self.search_query.clone();
            self.trigger_search(q, handler, rt);
        }

        ui.add_space(6.0);

        let installed = workbench.ext_host.list_extensions();
        let installed_ids: HashSet<String> = installed
            .iter()
            .map(|e| e.manifest.extension_id.to_ascii_lowercase())
            .collect();

        let mut install_request: Option<String> = None;

        ScrollArea::vertical()
            .id_salt("oxide_extensions_sidebar_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let list_w = ui.available_width().max(140.0);
                ui.set_max_width(list_w);

                // --- Section 1: INSTALLED ---
                egui::CollapsingHeader::new(
                    RichText::new(format!("INSTALLED ({})", installed.len()))
                        .size(11.0)
                        .strong()
                        .color(palette.muted_fg),
                )
                .default_open(true)
                .show(ui, |ui| {
                    if installed.is_empty() {
                        ui.label(
                            RichText::new("No .rvx extensions installed yet.")
                                .size(11.5)
                                .color(palette.muted_fg),
                        );
                    } else {
                        let mut sorted = installed.clone();
                        sorted
                            .sort_by(|a, b| a.manifest.extension_id.cmp(&b.manifest.extension_id));
                        for ext in &sorted {
                            self.render_installed_card(ui, palette, workbench, ext, on_activate);
                        }
                    }
                });

                ui.add_space(4.0);

                // --- Section 2: MARKETPLACE RESULTS ---
                let mp_header = if self.search_in_flight {
                    "OPEN VSX MARKETPLACE (Searching...)".to_string()
                } else {
                    format!("OPEN VSX MARKETPLACE ({})", self.search_results.len())
                };
                egui::CollapsingHeader::new(
                    RichText::new(mp_header)
                        .size(11.0)
                        .strong()
                        .color(palette.muted_fg),
                )
                .default_open(true)
                .show(ui, |ui| {
                    if let Some(err) = &self.search_error {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("Search offline/error: {err}"))
                                    .size(11.0)
                                    .color(Color32::from_rgb(0xF8, 0x71, 0x71)),
                            )
                            .wrap(),
                        );
                    } else if self.search_in_flight {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(
                                RichText::new("Querying Open VSX...")
                                    .size(11.5)
                                    .color(palette.muted_fg),
                            );
                        });
                    } else if self.search_results.is_empty() {
                        ui.label(
                            RichText::new("Type a keyword to search Open VSX.")
                                .size(11.5)
                                .color(palette.muted_fg),
                        );
                    } else {
                        for item in &self.search_results {
                            let ext_id = item.extension_id();
                            let already = installed_ids.contains(&ext_id.to_ascii_lowercase());
                            let busy = self.installing_ids.contains(&ext_id);
                            if let Some(req) =
                                render_marketplace_card(ui, palette, item, already, busy)
                            {
                                install_request = Some(req);
                            }
                        }
                    }
                });
            });

        if let Some(id) = install_request {
            self.trigger_install(id, handler, rt);
        }
    }

    /// Flat 68px VS Code installed extension row modeled on
    /// `microsoft/vscode/src/vs/workbench/contrib/extensions/browser/extensionsList.ts`.
    /// Strictly clipped to `ui.available_width()` so it NEVER widens the sidebar!
    fn render_installed_card(
        &mut self,
        ui: &mut Ui,
        palette: &ResolvedUiPalette,
        workbench: &Arc<OxideWorkbench>,
        ext: &LoadedExtension,
        on_activate: &mut Option<String>,
    ) {
        let ext_id = &ext.manifest.extension_id;
        let row_w = ui.available_width().max(140.0);
        let (row_rect, row_resp) = ui.allocate_exact_size(vec2(row_w, 68.0), Sense::hover());

        let hovered = row_resp.hovered()
            || ui
                .ctx()
                .pointer_hover_pos()
                .is_some_and(|p| row_rect.contains(p));
        if hovered {
            ui.painter()
                .rect_filled(row_rect, CornerRadius::same(3), palette.hover_bg);
        }
        // Subtle bottom hairline separator
        ui.painter().line_segment(
            [
                pos2(row_rect.min.x + 6.0, row_rect.max.y),
                pos2(row_rect.max.x - 6.0, row_rect.max.y),
            ],
            Stroke::new(1.0_f32, palette.border.gamma_multiply(0.55)),
        );

        // Left 34x34 monogram avatar
        let avatar_rect = Rect::from_min_size(
            pos2(row_rect.min.x + 4.0, row_rect.center().y - 17.0),
            vec2(34.0, 34.0),
        );
        paint_monogram_avatar_in(ui.painter(), avatar_rect, &ext.manifest.publisher);

        let text_left = avatar_rect.max.x + 8.0;
        let right_edge = row_rect.max.x - 10.0;

        // Line 1: Bold Display Name (left, clipped) + Version (right)
        let ver_str = format!("v{}", ext.manifest.version);
        let ver_w = 46.0_f32;
        ui.painter().text(
            pos2(right_edge, row_rect.min.y + 13.0),
            Align2::RIGHT_CENTER,
            &ver_str,
            FontId::proportional(10.5),
            palette.muted_fg,
        );
        let title_clip = Rect::from_min_max(
            pos2(text_left, row_rect.min.y + 3.0),
            pos2(
                (right_edge - ver_w).max(text_left + 20.0),
                row_rect.min.y + 23.0,
            ),
        );
        ui.painter().with_clip_rect(title_clip).text(
            pos2(text_left, row_rect.min.y + 13.0),
            Align2::LEFT_CENTER,
            &ext.manifest.display_name,
            FontId::proportional(12.5),
            palette.editor_fg,
        );

        // Line 2: Extension ID + Execution Tier (single-line clipped)
        let sub_clip = Rect::from_min_max(
            pos2(text_left, row_rect.min.y + 23.0),
            pos2(right_edge, row_rect.min.y + 40.0),
        );
        ui.painter().with_clip_rect(sub_clip).text(
            pos2(text_left, row_rect.min.y + 31.0),
            Align2::LEFT_CENTER,
            format!(
                "{} · {}",
                ext_id,
                short_tier_label(ext.manifest.execution_tier)
            ),
            FontId::proportional(11.0),
            palette.muted_fg,
        );

        // Line 3: Status/Actions row (Activate / Apply Theme / Audit Gear — always inside right_edge!)
        let row3_y = row_rect.min.y + 52.0;

        // Far-right Audit gear button (exact VS Code extension manage gear!)
        let gear_r = Rect::from_center_size(pos2(right_edge - 10.0, row3_y), vec2(20.0, 20.0));
        let gear_resp = ui.interact(
            gear_r,
            ui.id().with(("ext_audit_gear", ext_id)),
            Sense::click(),
        );
        if gear_resp.hovered() {
            ui.painter()
                .rect_filled(gear_r, CornerRadius::same(3), palette.selection_bg);
        }
        paint_codicon(
            ui.painter(),
            Rect::from_center_size(gear_r.center(), vec2(13.0, 13.0)),
            Codicon::Settings,
            palette.muted_fg,
        );
        if gear_resp
            .on_hover_text("Inspect .rvx Capability & Security Audit")
            .clicked()
        {
            self.inspected_ext_id = Some(ext_id.clone());
        }

        let mut action_right = gear_r.min.x - 4.0;

        // Optional 1-click Apply Theme pill
        if let Some(first_theme) = ext.contributes.themes.first() {
            let theme_w = 50.0_f32;
            if action_right - theme_w > text_left + 44.0 {
                let tr = Rect::from_min_max(
                    pos2(action_right - theme_w, row3_y - 9.0),
                    pos2(action_right, row3_y + 9.0),
                );
                let tresp = ui.interact(
                    tr,
                    ui.id().with(("ext_apply_theme", ext_id)),
                    Sense::click(),
                );
                let bg = if tresp.hovered() {
                    palette.button_hover_bg
                } else {
                    palette.hover_bg
                };
                ui.painter().rect_filled(tr, CornerRadius::same(2), bg);
                ui.painter().text(
                    tr.center(),
                    Align2::CENTER_CENTER,
                    "Theme",
                    FontId::proportional(10.5),
                    palette.editor_fg,
                );
                if tresp
                    .on_hover_text(format!("Apply Color Theme: {}", first_theme.label))
                    .clicked()
                {
                    let theme_id = first_theme.id.as_deref().unwrap_or(&first_theme.label);
                    workbench.set_active_theme(theme_id);
                }
                action_right = tr.min.x - 4.0;
            }
        }

        // Left status or Activate pill
        match &ext.state {
            ExtensionState::Active => {
                paint_codicon(
                    ui.painter(),
                    Rect::from_center_size(pos2(text_left + 6.0, row3_y), vec2(12.0, 12.0)),
                    Codicon::Check,
                    Color32::from_rgb(0x4E, 0xC9, 0xB0),
                );
                ui.painter().text(
                    pos2(text_left + 16.0, row3_y),
                    Align2::LEFT_CENTER,
                    "Active",
                    FontId::proportional(10.5),
                    Color32::from_rgb(0x4E, 0xC9, 0xB0),
                );
            }
            ExtensionState::Failed(msg) => {
                let fail_r = Rect::from_min_max(
                    pos2(text_left, row3_y - 9.0),
                    pos2((text_left + 58.0).min(action_right), row3_y + 9.0),
                );
                paint_codicon(
                    ui.painter(),
                    Rect::from_center_size(pos2(text_left + 6.0, row3_y), vec2(12.0, 12.0)),
                    Codicon::ErrorCircle,
                    Color32::from_rgb(0xF1, 0x4C, 0x4C),
                );
                ui.painter().text(
                    pos2(text_left + 16.0, row3_y),
                    Align2::LEFT_CENTER,
                    "Failed",
                    FontId::proportional(10.5),
                    Color32::from_rgb(0xF1, 0x4C, 0x4C),
                );
                let _ = ui
                    .interact(
                        fail_r,
                        ui.id().with(("ext_fail_tip", ext_id)),
                        Sense::hover(),
                    )
                    .on_hover_text(msg);
            }
            _ => {
                let act_r = Rect::from_min_max(
                    pos2(text_left, row3_y - 9.0),
                    pos2((text_left + 56.0).min(action_right), row3_y + 9.0),
                );
                let aresp = ui.interact(
                    act_r,
                    ui.id().with(("ext_activate", ext_id)),
                    Sense::click(),
                );
                let bg = if aresp.hovered() {
                    palette.button_hover_bg
                } else {
                    palette.button_bg
                };
                ui.painter().rect_filled(act_r, CornerRadius::same(2), bg);
                ui.painter().text(
                    act_r.center(),
                    Align2::CENTER_CENTER,
                    "Activate",
                    FontId::proportional(10.5),
                    Color32::WHITE,
                );
                if aresp.clicked() {
                    *on_activate = Some(ext_id.clone());
                }
            }
        }
    }

    /// Renders the Capability & Security Audit Inspector Modal when an extension's `Audit` button is clicked.
    pub fn render_audit_modal(
        &mut self,
        ctx: &egui::Context,
        palette: &ResolvedUiPalette,
        workbench: &Arc<OxideWorkbench>,
    ) {
        let Some(target_id) = self.inspected_ext_id.clone() else {
            return;
        };
        let ext = workbench
            .ext_host
            .list_extensions()
            .into_iter()
            .find(|e| e.manifest.extension_id == target_id);
        let Some(ext) = ext else {
            self.inspected_ext_id = None;
            return;
        };

        let mut open = true;
        egui::Window::new(format!("Extension Audit — {}", ext.manifest.display_name))
            .open(&mut open)
            .resizable(true)
            .default_width(480.0)
            .show(ctx, |ui| {
                ui.label(RichText::new(&ext.manifest.extension_id).strong());
                ui.label(
                    RichText::new(format!(
                        "Version: {}  |  Tier: {:?}  |  Risk: {:?}",
                        ext.manifest.version,
                        ext.manifest.execution_tier,
                        ext.manifest.capabilities.risk_level
                    ))
                    .small()
                    .color(palette.muted_fg),
                );
                ui.separator();
                let caps = &ext.manifest.capabilities;
                ui.label(format!("Filesystem Access: {}", caps.filesystem_access));
                ui.label(format!("Subprocess Spawn: {}", caps.subprocess_spawn));
                ui.label(format!("Network Access: {}", caps.network_access));
                ui.label(format!("Secret Storage: {}", caps.secret_storage));
                ui.label(format!("WebViews: {}", caps.webviews));
                ui.label(format!(
                    "Uses LanguageClient: {}",
                    caps.uses_language_client
                ));
                if !caps.native_replacements.is_empty() {
                    ui.label(format!(
                        "Native Rust Replacements: {:?}",
                        caps.native_replacements
                    ));
                }
                if !ext.manifest.activation_events.is_empty() {
                    ui.separator();
                    ui.label(
                        RichText::new(format!(
                            "Activation Events: {}",
                            ext.manifest.activation_events.join(", ")
                        ))
                        .small(),
                    );
                }
                ui.separator();
                ui.label(
                    RichText::new(format!("SHA-256: {}", ext.manifest.vsix_sha256))
                        .monospace()
                        .size(10.0)
                        .color(palette.muted_fg),
                );
            });
        if !open {
            self.inspected_ext_id = None;
        }
    }
}

/// Authentic 72px VS Code Extension List Row (`extensionsList.ts` `EXTENSION_LIST_ELEMENT_HEIGHT = 72`).
/// Strictly constrained to `ui.available_width()` with exact rect clipping — NEVER expands sidebar width!
fn render_marketplace_card(
    ui: &mut Ui,
    palette: &ResolvedUiPalette,
    item: &RegistrySearchItem,
    already_installed: bool,
    installing: bool,
) -> Option<String> {
    let mut install_clicked = None;
    let ext_id = item.extension_id();
    let title = item
        .display_name
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(&item.name);
    let desc = item.description.as_deref().unwrap_or("");

    let row_w = ui.available_width().max(140.0);
    let (row_rect, row_resp) = ui.allocate_exact_size(vec2(row_w, 72.0), Sense::hover());

    let hovered = row_resp.hovered()
        || ui
            .ctx()
            .pointer_hover_pos()
            .is_some_and(|p| row_rect.contains(p));
    if hovered {
        ui.painter()
            .rect_filled(row_rect, CornerRadius::same(3), palette.hover_bg);
    }
    ui.painter().line_segment(
        [
            pos2(row_rect.min.x + 6.0, row_rect.max.y),
            pos2(row_rect.max.x - 6.0, row_rect.max.y),
        ],
        Stroke::new(1.0_f32, palette.border.gamma_multiply(0.55)),
    );

    // Left 36x36 rounded monogram avatar
    let avatar_rect = Rect::from_min_size(
        pos2(row_rect.min.x + 4.0, row_rect.center().y - 18.0),
        vec2(36.0, 36.0),
    );
    paint_monogram_avatar_in(ui.painter(), avatar_rect, &item.namespace);

    let text_left = avatar_rect.max.x + 8.0;
    let right_edge = row_rect.max.x - 10.0;

    // Line 1 (Header): Clipped Title + right-aligned CloudDownload + Count
    let dl_txt = format_downloads(item.download_count);
    let dl_galley =
        ui.painter()
            .layout_no_wrap(dl_txt, FontId::proportional(10.5), palette.muted_fg);
    let dl_w = dl_galley.size().x;
    let dl_x = right_edge - dl_w;
    ui.painter().galley(
        pos2(dl_x, row_rect.min.y + 13.0 - dl_galley.size().y * 0.5),
        dl_galley,
        palette.muted_fg,
    );
    paint_codicon(
        ui.painter(),
        Rect::from_center_size(pos2(dl_x - 8.0, row_rect.min.y + 13.0), vec2(11.0, 11.0)),
        Codicon::CloudDownload,
        palette.muted_fg,
    );

    let title_clip = Rect::from_min_max(
        pos2(text_left, row_rect.min.y + 3.0),
        pos2((dl_x - 18.0).max(text_left + 16.0), row_rect.min.y + 23.0),
    );
    ui.painter().with_clip_rect(title_clip).text(
        pos2(text_left, row_rect.min.y + 13.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(12.5),
        palette.editor_fg,
    );

    // Line 2 (Description): Single-line clipped description (matching `.description.ellipsis`)
    if !desc.is_empty() {
        let desc_clip = Rect::from_min_max(
            pos2(text_left, row_rect.min.y + 23.0),
            pos2(right_edge, row_rect.min.y + 42.0),
        );
        ui.painter().with_clip_rect(desc_clip).text(
            pos2(text_left, row_rect.min.y + 32.0),
            Align2::LEFT_CENTER,
            desc,
            FontId::proportional(11.0),
            palette.muted_fg,
        );
    }

    // Line 3 (Footer): Clipped Publisher on left + crisp Install / Installed pill on right
    let row3_y = row_rect.min.y + 54.0;
    let action_w: f32 = if already_installed {
        66.0
    } else if installing {
        68.0
    } else {
        48.0
    };
    let pub_clip = Rect::from_min_max(
        pos2(text_left, row3_y - 10.0),
        pos2(
            (right_edge - action_w - 6.0).max(text_left + 16.0),
            row3_y + 10.0,
        ),
    );
    ui.painter().with_clip_rect(pub_clip).text(
        pos2(text_left, row3_y),
        Align2::LEFT_CENTER,
        &item.namespace,
        FontId::proportional(10.5),
        palette.muted_fg,
    );

    if already_installed {
        paint_codicon(
            ui.painter(),
            Rect::from_center_size(pos2(right_edge - 56.0, row3_y), vec2(11.0, 11.0)),
            Codicon::Check,
            Color32::from_rgb(0x4E, 0xC9, 0xB0),
        );
        ui.painter().text(
            pos2(right_edge, row3_y),
            Align2::RIGHT_CENTER,
            "Installed",
            FontId::proportional(10.5),
            Color32::from_rgb(0x4E, 0xC9, 0xB0),
        );
    } else if installing {
        ui.painter().text(
            pos2(right_edge, row3_y),
            Align2::RIGHT_CENTER,
            "Installing...",
            FontId::proportional(10.5),
            palette.accent,
        );
    } else {
        let btn_r = Rect::from_min_max(
            pos2(right_edge - 48.0, row3_y - 9.5),
            pos2(right_edge, row3_y + 9.5),
        );
        let btn_resp = ui.interact(
            btn_r,
            ui.id().with(("ext_install_btn", &ext_id)),
            Sense::click(),
        );
        let bg = if btn_resp.hovered() {
            palette.button_hover_bg
        } else {
            palette.button_bg
        };
        ui.painter().rect_filled(btn_r, CornerRadius::same(2), bg);
        ui.painter().text(
            btn_r.center(),
            Align2::CENTER_CENTER,
            "Install",
            FontId::proportional(11.0),
            Color32::WHITE,
        );
        if btn_resp
            .on_hover_text(format!("Install {ext_id} (.vsix -> .rvx)"))
            .clicked()
        {
            install_clicked = Some(ext_id.clone());
        }
    }

    if !desc.is_empty() && row_resp.hovered() {
        let on_action = ui
            .ctx()
            .pointer_hover_pos()
            .is_some_and(|p| p.y >= row3_y - 11.0 && p.x >= right_edge - action_w - 4.0);
        if !on_action {
            let _ = row_resp.on_hover_text(format!("{title} ({ext_id})\n{desc}"));
        }
    }

    install_clicked
}

fn paint_monogram_avatar_in(painter: &egui::Painter, rect: Rect, publisher: &str) {
    let hash = publisher
        .bytes()
        .fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32));
    let palette_colors = [
        Color32::from_rgb(0x00, 0x78, 0xD4),
        Color32::from_rgb(0x7C, 0x3A, 0xED),
        Color32::from_rgb(0x05, 0x96, 0x69),
        Color32::from_rgb(0xD9, 0x77, 0x06),
        Color32::from_rgb(0xDB, 0x27, 0x77),
        Color32::from_rgb(0x02, 0x84, 0xC7),
    ];
    let bg = palette_colors[(hash as usize) % palette_colors.len()];
    let initials: String = publisher
        .chars()
        .take(2)
        .collect::<String>()
        .to_ascii_uppercase();
    painter.rect_filled(rect, CornerRadius::same(4), bg);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        if initials.is_empty() { "OX" } else { &initials },
        FontId::proportional(12.0),
        Color32::WHITE,
    );
}

fn truncate_ellipsis(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        format!(
            "{}...",
            s.chars()
                .take(max_chars.saturating_sub(3))
                .collect::<String>()
        )
    }
}

pub fn format_downloads(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}K", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

fn short_tier_label(tier: ExecutionTier) -> &'static str {
    match tier {
        ExecutionTier::Tier0Declarative => "Tier 0 Native",
        ExecutionTier::Tier1ToolingWrapper => "Tier 1 LSP",
        ExecutionTier::Tier2WebJs => "Tier 2 JS",
        ExecutionTier::Tier3NodeRuntime => "Tier 3 Node",
        ExecutionTier::Tier4NativeAddon => "Tier 4 Sidecar",
        ExecutionTier::Tier5WebviewHybrid => "Tier 5 WebView",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_marketplace_download_counts_compactly() {
        assert_eq!(format_downloads(2_450_000), "2.5M");
        assert_eq!(format_downloads(18_400), "18.4K");
        assert_eq!(format_downloads(512), "512");
    }

    #[test]
    fn schedules_debounced_marketplace_search_without_button() {
        let mut state = ExtensionsMarketplaceState::default();
        assert!(!state.has_pending_work());
        state.schedule_debounced_search();
        assert!(state.has_pending_work());
        assert!(state.debounce_deadline.is_some());
    }

    #[test]
    fn truncates_long_extension_ids_without_expanding_sidebar() {
        assert_eq!(truncate_ellipsis("short.id", 20), "short.id");
        assert_eq!(
            truncate_ellipsis("very-long-publisher.super-long-extension-name", 16),
            "very-long-pub..."
        );
    }
}
