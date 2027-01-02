//! Live Open VSX Extensions Marketplace Sidebar with Real Extension Icon Images & Detail Tab Integration
//! modeled on `microsoft/vscode/src/vs/workbench/contrib/extensions/browser/extensionsList.ts`.
//!
//! Provides authentic VS Code Extensions Marketplace UX:
//! - 300ms debounced Open VSX search (ZERO "Find" button!) + slim `#0078D4` animated progress bar
//! - Asynchronous PNG/JPEG extension icon decoding (`image` crate -> `egui::TextureHandle` cache)
//!   loading both local `.rvx` payload icons (`package.json` `"icon"`) and Open VSX `files.icon` URLs
//! - Click any Installed or Marketplace row to open the full `Extension: <Name> ×` README/Details tab
//! - Concurrent 1-click **Install** (`.vsix` -> `.rvx` conversion + live Workbench mount)
//! - Clean 68px/72px clipped rows matching `extensionsList.ts` & `extension.css` (never widens sidebar!)

use crate::ui::extension_detail::local_extension_icon_path;
use crate::ui::icons::{icon_button, paint_codicon, Codicon};
use crate::ui::settings_store::SettingsStore;
use crate::ui::theme_bridge::ResolvedUiPalette;
use crate::OxideWorkbench;
use egui::{
    pos2, vec2, Align, Align2, Color32, ColorImage, CornerRadius, FontId, Key, Layout, Margin,
    Pos2, Rect, RichText, ScrollArea, Sense, Stroke, TextureHandle, TextureOptions, Ui,
};
use oxide_ext_converter::{
    ConvertedExtension, ExecutionTier, ExtensionHandler, PullRequest, RegistrySearchItem,
    RegistrySource,
};
use oxide_ext_host::{ExtensionState, LoadedExtension};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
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

enum CachedIcon {
    Pending,
    Ready(TextureHandle),
    Fallback,
}

/// High-level action emitted by [`ExtensionsMarketplaceState::render_sidebar`] for `OxideDesktopApp`.
#[derive(Debug, Default)]
pub struct ExtensionSidebarOutcome {
    pub activate_id: Option<String>,
    pub open_installed_detail: Option<String>,
    pub open_marketplace_detail: Option<RegistrySearchItem>,
    pub open_gear_menu: Option<(String, Pos2)>,
    pub apply_color_theme: Option<String>,
    pub set_gallery_source: Option<String>,
}

/// Stateful controller for the live VS Code Extensions Marketplace sidebar & real icon texture cache.
pub struct ExtensionsMarketplaceState {
    pub search_query: String,
    pub last_searched: String,
    pub registry_source: RegistrySource,
    pub filter_menu_open: bool,
    pub search_in_flight: bool,
    pub search_results: Vec<RegistrySearchItem>,
    pub search_error: Option<String>,
    pub installing_ids: HashSet<String>,
    pub inspected_ext_id: Option<String>,
    search_rx: Option<mpsc::Receiver<SearchOutcome>>,
    install_tx: mpsc::Sender<InstallOutcome>,
    install_rx: mpsc::Receiver<InstallOutcome>,
    icon_tx: mpsc::Sender<(String, Option<ColorImage>)>,
    icon_rx: mpsc::Receiver<(String, Option<ColorImage>)>,
    icons: HashMap<String, CachedIcon>,
    initialized_featured: bool,
    debounce_deadline: Option<Instant>,
}

impl Default for ExtensionsMarketplaceState {
    fn default() -> Self {
        let (install_tx, install_rx) = mpsc::channel();
        let (icon_tx, icon_rx) = mpsc::channel();
        Self {
            search_query: String::new(),
            last_searched: String::new(),
            registry_source: RegistrySource::All,
            filter_menu_open: false,
            search_in_flight: false,
            search_results: Vec::new(),
            search_error: None,
            installing_ids: HashSet::new(),
            inspected_ext_id: None,
            search_rx: None,
            install_tx,
            install_rx,
            icon_tx,
            icon_rx,
            icons: HashMap::new(),
            initialized_featured: false,
            debounce_deadline: None,
        }
    }
}

impl ExtensionsMarketplaceState {
    pub fn has_pending_work(&self) -> bool {
        self.search_in_flight
            || !self.installing_ids.is_empty()
            || self.debounce_deadline.is_some()
            || self
                .icons
                .values()
                .any(|v| matches!(v, CachedIcon::Pending))
    }

    /// Returns the decoded GPU texture for an extension's real PNG/JPEG icon, if loaded.
    pub fn get_icon(&self, extension_id: &str) -> Option<&TextureHandle> {
        match self.icons.get(&extension_id.to_ascii_lowercase()) {
            Some(CachedIcon::Ready(tex)) => Some(tex),
            _ => None,
        }
    }

    /// Updates the active gallery source (`"all"`, `"vscode"`, `"openvsx"`, or custom URL).
    pub fn set_registry_source_str(&mut self, value: &str) -> bool {
        let next = RegistrySource::parse(value);
        if next != self.registry_source {
            self.registry_source = next;
            true
        } else {
            false
        }
    }

    /// Schedules a debounced marketplace query (300ms after last keystroke — zero Find button).
    pub fn schedule_debounced_search(&mut self) {
        self.debounce_deadline =
            Some(Instant::now() + Duration::from_millis(MARKETPLACE_DEBOUNCE_MS));
    }

    /// Evaluates whether the debounced query should fire a remote search without EVER mutating
    /// `self.search_query` (so trailing spaces typed between words are never erased!).
    pub fn take_due_debounced_query(&mut self, now: Instant) -> Option<String> {
        let deadline = self.debounce_deadline?;
        if now < deadline {
            return None;
        }
        self.debounce_deadline = None;
        let normalized = self.search_query.trim().to_string();
        if is_local_only_extension_query(&normalized) || normalized == self.last_searched {
            return None;
        }
        Some(normalized)
    }

    /// Triggers an asynchronous Marketplace query without blocking UI rendering and without
    /// mutating the user's live `self.search_query` input buffer.
    pub fn trigger_search(
        &mut self,
        query: String,
        handler: &Arc<ExtensionHandler>,
        rt: &tokio::runtime::Handle,
    ) {
        let trimmed = query.trim().to_string();
        self.debounce_deadline = None;
        self.last_searched = trimmed.clone();
        self.search_error = None;
        if is_local_only_extension_query(&trimmed) {
            self.search_in_flight = false;
            return;
        }
        self.search_in_flight = true;

        let (tx, rx) = mpsc::channel();
        self.search_rx = Some(rx);
        let h = Arc::clone(handler);
        let source = self.registry_source.clone();
        rt.spawn(async move {
            let outcome = match h.search_with_source(&trimmed, 30, &source).await {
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
        let source = self.registry_source.clone();
        rt.spawn(async move {
            let outcome = match h
                .pull_and_convert_with_source(PullRequest::by_id(id.clone()), Some(&source))
                .await
            {
                Ok(converted) => InstallOutcome::Installed(Box::new(converted)),
                Err(err) => InstallOutcome::Failed(id, err.to_string()),
            };
            let _ = tx.send(outcome);
        });
    }

    /// Queues asynchronous decoding of a local `.rvx` extension's `"icon"` image file.
    pub fn ensure_local_icon(
        &mut self,
        extension_id: &str,
        rvx_dir: PathBuf,
        rt: &tokio::runtime::Handle,
    ) {
        let key = extension_id.to_ascii_lowercase();
        if self.icons.contains_key(&key) {
            return;
        }
        self.icons.insert(key.clone(), CachedIcon::Pending);
        let tx = self.icon_tx.clone();
        rt.spawn_blocking(move || {
            let decoded = local_extension_icon_path(&rvx_dir)
                .and_then(|p| std::fs::read(p).ok())
                .and_then(|bytes| decode_icon_bytes(&bytes));
            let _ = tx.send((key, decoded));
        });
    }

    /// Queues asynchronous fetching & decoding of an Open VSX extension icon URL.
    pub fn ensure_remote_icon(
        &mut self,
        extension_id: &str,
        icon_url: &str,
        handler: &Arc<ExtensionHandler>,
        rt: &tokio::runtime::Handle,
    ) {
        let key = extension_id.to_ascii_lowercase();
        if self.icons.contains_key(&key) {
            return;
        }
        self.icons.insert(key.clone(), CachedIcon::Pending);
        let tx = self.icon_tx.clone();
        let h = Arc::clone(handler);
        let url = icon_url.to_string();
        rt.spawn(async move {
            let decoded = match h.fetch_asset_bytes(&url).await {
                Ok(bytes) => decode_icon_bytes(&bytes),
                Err(_) => None,
            };
            let _ = tx.send((key, decoded));
        });
    }

    /// Drains background search, install, and icon texture completions on each frame.
    pub fn poll(&mut self, ctx: &egui::Context, workbench: &Arc<OxideWorkbench>) {
        // Upload decoded PNG/JPEG extension icons into GPU textures
        while let Ok((key, maybe_img)) = self.icon_rx.try_recv() {
            if let Some(img) = maybe_img {
                let tex = ctx.load_texture(format!("ext_icon_{key}"), img, TextureOptions::LINEAR);
                self.icons.insert(key, CachedIcon::Ready(tex));
            } else {
                self.icons.insert(key, CachedIcon::Fallback);
            }
        }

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
                            // Clear any fallback cache entry so local `.rvx` icon loads fresh
                            self.icons.remove(&ext_id.to_ascii_lowercase());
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

    /// Renders the complete VS Code Extensions Marketplace sidebar with real icon images & detail triggers.
    #[allow(clippy::too_many_arguments)]
    pub fn render_sidebar(
        &mut self,
        ui: &mut Ui,
        palette: &ResolvedUiPalette,
        workbench: &Arc<OxideWorkbench>,
        handler: &Arc<ExtensionHandler>,
        rt: &tokio::runtime::Handle,
        settings_store: &SettingsStore,
        active_detail_id: Option<&str>,
    ) -> ExtensionSidebarOutcome {
        let mut outcome = ExtensionSidebarOutcome::default();

        if !self.initialized_featured && self.search_results.is_empty() && !self.search_in_flight {
            self.initialized_featured = true;
            // Load popular VS Code + Open VSX extensions with an empty search input (just like VS Code!)
            self.trigger_search(String::new(), handler, rt);
        }

        // Fire debounced search once user pauses typing for 300ms (never mutating `self.search_query`!)
        if let Some(due_query) = self.take_due_debounced_query(Instant::now()) {
            self.trigger_search(due_query, handler, rt);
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
                    self.trigger_search(String::new(), handler, rt);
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
        let mut filter_btn_rect = Rect::NOTHING;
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
                        self.trigger_search(String::new(), handler, rt);
                    }
                    let filter_resp = icon_button(
                        ui,
                        Codicon::Filter,
                        18.0,
                        12.0,
                        "Filter Extensions & Choose Marketplace Source",
                        if self.filter_menu_open {
                            Color32::WHITE
                        } else {
                            palette.muted_fg
                        },
                        palette.hover_bg,
                    );
                    filter_btn_rect = filter_resp.rect;
                    if filter_resp.clicked() {
                        self.filter_menu_open = !self.filter_menu_open;
                    }
                });
            });

        // Filter & Marketplace Source Dropdown (`All (VS Code + Open VSX)` | `VS Code Marketplace` | `Open VSX` + `@installed`, etc.)
        if self.filter_menu_open {
            let popup_pos = pos2(
                (filter_btn_rect.max.x - 216.0).max(8.0),
                filter_btn_rect.max.y + 4.0,
            );
            let mut close_menu = false;
            let area = egui::Area::new(egui::Id::new("oxide_extensions_filter_popup"))
                .order(egui::Order::Foreground)
                .fixed_pos(popup_pos)
                .show(ui.ctx(), |ui| {
                    egui::Frame::new()
                        .fill(palette.quick_input_bg)
                        .stroke(Stroke::new(1.0_f32, palette.input_border))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(4, 4))
                        .shadow(egui::Shadow {
                            offset: [0, 4],
                            blur: 14,
                            spread: 0,
                            color: Color32::from_black_alpha(140),
                        })
                        .show(ui, |ui| {
                            ui.set_min_width(210.0);
                            ui.label(
                                RichText::new("  MARKETPLACE SOURCE")
                                    .size(10.0)
                                    .strong()
                                    .color(palette.muted_fg),
                            );
                            for (key, label) in [
                                ("all", "All (VS Code + Open VSX)"),
                                ("vscode", "VS Code Marketplace"),
                                ("openvsx", "Open VSX Registry"),
                            ] {
                                let selected = self.registry_source.as_setting_str() == key;
                                let prefix = if selected { "✓ " } else { "   " };
                                let btn = egui::Button::new(
                                    RichText::new(format!("{prefix}{label}")).size(12.0).color(
                                        if selected {
                                            Color32::WHITE
                                        } else {
                                            palette.editor_fg
                                        },
                                    ),
                                )
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE)
                                .min_size(vec2(202.0, 24.0));
                                if ui.add(btn).clicked() {
                                    self.set_registry_source_str(key);
                                    outcome.set_gallery_source = Some(key.to_string());
                                    run_search = true;
                                    close_menu = true;
                                }
                            }
                            ui.separator();
                            ui.label(
                                RichText::new("  FILTERS")
                                    .size(10.0)
                                    .strong()
                                    .color(palette.muted_fg),
                            );
                            for (filter_query, label) in [
                                ("@popular", "Popular"),
                                ("@installed", "Installed"),
                                ("@enabled", "Enabled"),
                                ("@disabled", "Disabled"),
                                ("@category:themes", "Category: Themes"),
                                ("@category:\"programming languages\"", "Category: Languages"),
                            ] {
                                let btn = egui::Button::new(
                                    RichText::new(format!("   {label}"))
                                        .size(12.0)
                                        .color(palette.editor_fg),
                                )
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE)
                                .min_size(vec2(202.0, 22.0));
                                if ui.add(btn).clicked() {
                                    self.search_query = filter_query.to_string();
                                    run_search = true;
                                    close_menu = true;
                                }
                            }
                        });
                });
            let clicked_outside = ui.ctx().input(|i| {
                i.key_pressed(Key::Escape)
                    || (i.pointer.primary_pressed()
                        && i.pointer.interact_pos().is_some_and(|p| {
                            !area.response.rect.contains(p) && !filter_btn_rect.contains(p)
                        }))
            });
            if close_menu || clicked_outside {
                self.filter_menu_open = false;
            }
        }

        // Slim 2px `#0078D4` animated search progress bar (identical to VS Code!)
        if self.search_in_flight {
            let (bar_r, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 2.0), Sense::hover());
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
                ("Popular", ""),
                ("Themes", "theme"),
                ("Icons", "icon"),
                ("AI", "claude"),
                ("Python", "python"),
                ("Rust", "rust"),
                ("Git", "git"),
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
        // Trigger local `.rvx` icon decoding for every installed extension
        for ext in &installed {
            self.ensure_local_icon(&ext.manifest.extension_id, ext.rvx_dir.clone(), rt);
        }
        // Trigger remote Open VSX icon decoding for every visible marketplace item
        let mp_snapshot = self.search_results.clone();
        for item in &mp_snapshot {
            if let Some(url) = item.icon_url() {
                self.ensure_remote_icon(&item.extension_id(), url, handler, rt);
            }
        }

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

                let local_only = is_local_only_extension_query(self.search_query.trim());
                let filtered_installed: Vec<LoadedExtension> = installed
                    .iter()
                    .filter(|ext| {
                        let is_disabled =
                            settings_store.is_extension_disabled(&ext.manifest.extension_id);
                        matches_installed_filter(
                            &ext.manifest.extension_id,
                            &ext.manifest.display_name,
                            &ext.manifest.publisher,
                            is_disabled,
                            &self.search_query,
                        )
                    })
                    .cloned()
                    .collect();

                // --- Section 1: INSTALLED ---
                egui::CollapsingHeader::new(
                    RichText::new(format!("INSTALLED ({})", filtered_installed.len()))
                        .size(11.0)
                        .strong()
                        .color(palette.muted_fg),
                )
                .default_open(true)
                .show(ui, |ui| {
                    if filtered_installed.is_empty() {
                        ui.label(
                            RichText::new(if installed.is_empty() {
                                "No .rvx extensions installed yet."
                            } else {
                                "No installed extensions match filter."
                            })
                            .size(11.5)
                            .color(palette.muted_fg),
                        );
                    } else {
                        let mut sorted = filtered_installed;
                        sorted
                            .sort_by(|a, b| a.manifest.display_name.cmp(&b.manifest.display_name));
                        for ext in &sorted {
                            let is_disabled =
                                settings_store.is_extension_disabled(&ext.manifest.extension_id);
                            let is_selected = active_detail_id.is_some_and(|id| {
                                id.eq_ignore_ascii_case(&ext.manifest.extension_id)
                            });
                            let tex = self.get_icon(&ext.manifest.extension_id);
                            render_installed_row(
                                ui,
                                palette,
                                ext,
                                is_disabled,
                                is_selected,
                                tex,
                                &mut outcome,
                            );
                        }
                    }
                });

                if !local_only {
                    ui.add_space(4.0);

                    // --- Section 2: MARKETPLACE RESULTS ---
                    let mp_header = if self.search_in_flight {
                        "MARKETPLACE (Searching...)".to_string()
                    } else if self.last_searched.is_empty() {
                        format!("POPULAR ({})", mp_snapshot.len())
                    } else {
                        format!("MARKETPLACE ({})", mp_snapshot.len())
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
                                    RichText::new(format!(
                                        "Searching {}...",
                                        self.registry_source.display_label()
                                    ))
                                    .size(11.5)
                                    .color(palette.muted_fg),
                                );
                            });
                        } else if mp_snapshot.is_empty() {
                            ui.label(
                                RichText::new("No matching extensions found in Marketplace.")
                                    .size(11.5)
                                    .color(palette.muted_fg),
                            );
                        } else {
                            for item in &mp_snapshot {
                                let ext_id = item.extension_id();
                                let already = installed_ids.contains(&ext_id.to_ascii_lowercase());
                                let busy = self.installing_ids.contains(&ext_id);
                                let is_selected = active_detail_id
                                    .is_some_and(|id| id.eq_ignore_ascii_case(&ext_id));
                                let tex = self.get_icon(&ext_id);
                                let (inst, open_detail) = render_marketplace_row(
                                    ui,
                                    palette,
                                    item,
                                    already,
                                    busy,
                                    is_selected,
                                    tex,
                                );
                                if let Some(req) = inst {
                                    install_request = Some(req);
                                }
                                if open_detail {
                                    outcome.open_marketplace_detail = Some(item.clone());
                                }
                            }
                        }
                    });
                }
            });

        if let Some(id) = install_request {
            self.trigger_install(id, handler, rt);
        }
        outcome
    }

    /// Renders the Capability & Security Audit Inspector Modal when triggered directly.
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

/// Authentic 68px VS Code Installed Extension Row (`extensionsList.ts` — real icon image + Gear menu + click opens README!).
#[allow(clippy::too_many_arguments)]
fn render_installed_row(
    ui: &mut Ui,
    palette: &ResolvedUiPalette,
    ext: &LoadedExtension,
    is_disabled: bool,
    is_selected: bool,
    icon_tex: Option<&TextureHandle>,
    outcome: &mut ExtensionSidebarOutcome,
) {
    let ext_id = &ext.manifest.extension_id;
    let row_w = ui.available_width().max(140.0);
    let (row_rect, row_resp) = ui.allocate_exact_size(vec2(row_w, 68.0), Sense::click());

    let hovered = row_resp.hovered()
        || ui
            .ctx()
            .pointer_hover_pos()
            .is_some_and(|p| row_rect.contains(p));
    if is_selected {
        ui.painter()
            .rect_filled(row_rect, CornerRadius::same(3), palette.selection_bg);
    } else if hovered {
        ui.painter()
            .rect_filled(row_rect, CornerRadius::same(3), palette.hover_bg);
    }
    ui.painter().line_segment(
        [
            pos2(row_rect.min.x + 6.0, row_rect.max.y),
            pos2(row_rect.max.x - 6.0, row_rect.max.y),
        ],
        Stroke::new(1.0_f32, palette.border.gamma_multiply(0.45)),
    );

    // Left 38x38 real extension icon image (or crisp monogram fallback)
    let icon_rect = Rect::from_min_size(
        pos2(row_rect.min.x + 4.0, row_rect.center().y - 19.0),
        vec2(38.0, 38.0),
    );
    let tint = if is_disabled {
        Color32::from_white_alpha(120)
    } else {
        Color32::WHITE
    };
    if let Some(tex) = icon_tex {
        ui.painter().image(
            tex.id(),
            icon_rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            tint,
        );
    } else {
        paint_monogram_avatar_in(ui.painter(), icon_rect, &ext.manifest.publisher);
    }

    let text_left = icon_rect.max.x + 10.0;
    let right_edge = row_rect.max.x - 10.0;
    let title_col = if is_disabled {
        palette.muted_fg
    } else if is_selected {
        Color32::WHITE
    } else {
        palette.editor_fg
    };

    // Line 1: Bold Display Name + right-aligned version/status
    let ver_str = if is_disabled {
        "Disabled".to_string()
    } else {
        format!("v{}", ext.manifest.version)
    };
    let ver_w = 52.0_f32;
    ui.painter().text(
        pos2(right_edge, row_rect.min.y + 14.0),
        Align2::RIGHT_CENTER,
        &ver_str,
        FontId::proportional(10.5),
        palette.muted_fg,
    );
    let title_clip = Rect::from_min_max(
        pos2(text_left, row_rect.min.y + 3.0),
        pos2(
            (right_edge - ver_w).max(text_left + 20.0),
            row_rect.min.y + 24.0,
        ),
    );
    ui.painter().with_clip_rect(title_clip).text(
        pos2(text_left, row_rect.min.y + 14.0),
        Align2::LEFT_CENTER,
        &ext.manifest.display_name,
        FontId::proportional(12.5),
        title_col,
    );

    // Line 2: Subtitle (`publisher.ext · Tier`)
    let sub_clip = Rect::from_min_max(
        pos2(text_left, row_rect.min.y + 24.0),
        pos2(right_edge, row_rect.min.y + 42.0),
    );
    ui.painter().with_clip_rect(sub_clip).text(
        pos2(text_left, row_rect.min.y + 33.0),
        Align2::LEFT_CENTER,
        format!(
            "{} · {}",
            ext.manifest.extension_id,
            short_tier_label(ext.manifest.execution_tier)
        ),
        FontId::proportional(11.0),
        palette.muted_fg,
    );

    // Line 3: Verified Publisher on left + Manage Gear (`⚙`) on right!
    let row3_y = row_rect.min.y + 53.0;
    let gear_r = Rect::from_center_size(pos2(right_edge - 10.0, row3_y), vec2(22.0, 22.0));
    let gear_resp = ui.interact(
        gear_r,
        ui.id().with(("ext_manage_gear", ext_id)),
        Sense::click(),
    );
    if gear_resp.hovered() {
        ui.painter()
            .rect_filled(gear_r, CornerRadius::same(3), palette.selection_bg);
    }
    paint_codicon(
        ui.painter(),
        Rect::from_center_size(gear_r.center(), vec2(14.0, 14.0)),
        Codicon::Settings,
        if gear_resp.hovered() {
            Color32::WHITE
        } else {
            palette.muted_fg
        },
    );

    let gear_clicked = gear_resp
        .on_hover_text("Manage Extension (Enable, Disable, Uninstall, Settings...)")
        .clicked();
    if gear_clicked {
        outcome.open_gear_menu = Some((ext_id.clone(), pos2(gear_r.max.x, gear_r.max.y)));
    }

    // Verified publisher + status indicator on bottom-left
    let status_dot_col = match &ext.state {
        ExtensionState::Active if !is_disabled => Color32::from_rgb(0x4E, 0xC9, 0xB0),
        ExtensionState::Failed(_) => Color32::from_rgb(0xF1, 0x4C, 0x4C),
        _ => Color32::from_rgb(0x37, 0x94, 0xFF),
    };
    paint_codicon(
        ui.painter(),
        Rect::from_center_size(pos2(text_left + 6.0, row3_y), vec2(12.0, 12.0)),
        Codicon::PassFilled,
        status_dot_col,
    );
    let pub_clip = Rect::from_min_max(
        pos2(text_left + 16.0, row3_y - 10.0),
        pos2((gear_r.min.x - 6.0).max(text_left + 20.0), row3_y + 10.0),
    );
    ui.painter().with_clip_rect(pub_clip).text(
        pos2(text_left + 16.0, row3_y),
        Align2::LEFT_CENTER,
        &ext.manifest.publisher,
        FontId::proportional(11.0),
        palette.muted_fg,
    );

    // Clicking anywhere on the row (outside the gear button) opens the full Extension Detail/README tab!
    if row_resp.clicked() && !gear_clicked {
        outcome.open_installed_detail = Some(ext_id.clone());
    }
}

/// Authentic 72px VS Code Marketplace Extension Row (`extensionsList.ts`) with real icon image,
/// verified publisher badge, download count, Install button, and click-to-open README tab!
#[allow(clippy::too_many_arguments)]
fn render_marketplace_row(
    ui: &mut Ui,
    palette: &ResolvedUiPalette,
    item: &RegistrySearchItem,
    already_installed: bool,
    installing: bool,
    is_selected: bool,
    icon_tex: Option<&TextureHandle>,
) -> (Option<String>, bool) {
    let mut install_clicked = None;
    let ext_id = item.extension_id();
    let title = item
        .display_name
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(&item.name);
    let desc = item.description.as_deref().unwrap_or("");

    let row_w = ui.available_width().max(140.0);
    let (row_rect, row_resp) = ui.allocate_exact_size(vec2(row_w, 72.0), Sense::click());

    let hovered = row_resp.hovered()
        || ui
            .ctx()
            .pointer_hover_pos()
            .is_some_and(|p| row_rect.contains(p));
    if is_selected {
        ui.painter()
            .rect_filled(row_rect, CornerRadius::same(3), palette.selection_bg);
    } else if hovered {
        ui.painter()
            .rect_filled(row_rect, CornerRadius::same(3), palette.hover_bg);
    }
    ui.painter().line_segment(
        [
            pos2(row_rect.min.x + 6.0, row_rect.max.y),
            pos2(row_rect.max.x - 6.0, row_rect.max.y),
        ],
        Stroke::new(1.0_f32, palette.border.gamma_multiply(0.45)),
    );

    // Left 38x38 real extension icon image (or crisp monogram fallback while loading)
    let icon_rect = Rect::from_min_size(
        pos2(row_rect.min.x + 4.0, row_rect.center().y - 19.0),
        vec2(38.0, 38.0),
    );
    if let Some(tex) = icon_tex {
        ui.painter().image(
            tex.id(),
            icon_rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        paint_monogram_avatar_in(ui.painter(), icon_rect, &item.namespace);
    }

    let text_left = icon_rect.max.x + 10.0;
    let right_edge = row_rect.max.x - 10.0;

    // Line 1: Bold Display Name + right-aligned Downloads
    let dl_txt = format_downloads(item.download_count);
    let dl_galley =
        ui.painter()
            .layout_no_wrap(dl_txt, FontId::proportional(10.5), palette.muted_fg);
    let dl_w = dl_galley.size().x;
    let dl_x = right_edge - dl_w;
    ui.painter().galley(
        pos2(dl_x, row_rect.min.y + 14.0 - dl_galley.size().y * 0.5),
        dl_galley,
        palette.muted_fg,
    );
    paint_codicon(
        ui.painter(),
        Rect::from_center_size(pos2(dl_x - 8.0, row_rect.min.y + 14.0), vec2(11.0, 11.0)),
        Codicon::CloudDownload,
        palette.muted_fg,
    );

    let title_clip = Rect::from_min_max(
        pos2(text_left, row_rect.min.y + 3.0),
        pos2((dl_x - 18.0).max(text_left + 16.0), row_rect.min.y + 24.0),
    );
    ui.painter().with_clip_rect(title_clip).text(
        pos2(text_left, row_rect.min.y + 14.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(12.5),
        if is_selected {
            Color32::WHITE
        } else {
            palette.editor_fg
        },
    );

    // Line 2: Single-line clipped description
    if !desc.is_empty() {
        let desc_clip = Rect::from_min_max(
            pos2(text_left, row_rect.min.y + 24.0),
            pos2(right_edge, row_rect.min.y + 43.0),
        );
        ui.painter().with_clip_rect(desc_clip).text(
            pos2(text_left, row_rect.min.y + 33.0),
            Align2::LEFT_CENTER,
            desc,
            FontId::proportional(11.0),
            palette.muted_fg,
        );
    }

    // Line 3: Verified Publisher on left + Install / Installed button on right
    let row3_y = row_rect.min.y + 55.0;
    let action_w: f32 = if already_installed {
        66.0
    } else if installing {
        68.0
    } else {
        48.0
    };

    let mut pub_x = text_left;
    if item.verified {
        paint_codicon(
            ui.painter(),
            Rect::from_center_size(pos2(pub_x + 6.0, row3_y), vec2(12.0, 12.0)),
            Codicon::PassFilled,
            Color32::from_rgb(0x37, 0x94, 0xFF),
        );
        pub_x += 16.0;
    }
    let pub_clip = Rect::from_min_max(
        pos2(pub_x, row3_y - 10.0),
        pos2(
            (right_edge - action_w - 6.0).max(pub_x + 16.0),
            row3_y + 10.0,
        ),
    );
    ui.painter().with_clip_rect(pub_clip).text(
        pos2(pub_x, row3_y),
        Align2::LEFT_CENTER,
        &item.namespace,
        FontId::proportional(11.0),
        palette.muted_fg,
    );

    let mut action_btn_clicked = false;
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
            action_btn_clicked = true;
        }
    }

    let open_detail = row_resp.clicked() && !action_btn_clicked;
    (install_clicked, open_detail)
}

/// Decodes raw PNG or JPEG bytes into an `egui::ColorImage` (downscaled cleanly if > 128px).
pub fn decode_icon_bytes(bytes: &[u8]) -> Option<ColorImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let resized = if img.width() > 128 || img.height() > 128 {
        img.thumbnail(128, 128)
    } else {
        img
    };
    let rgba = resized.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

/// Paints a crisp rounded monogram avatar fallback when an extension has no icon image yet.
pub fn paint_monogram_avatar_in(painter: &egui::Painter, rect: Rect, publisher: &str) {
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
    let font_sz = (rect.height() * 0.34).clamp(11.0, 28.0);
    painter.rect_filled(rect, CornerRadius::same(6), bg);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        if initials.is_empty() { "OX" } else { &initials },
        FontId::proportional(font_sz),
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

fn is_local_only_extension_query(trimmed: &str) -> bool {
    let lower = trimmed.to_ascii_lowercase();
    lower
        .split_whitespace()
        .any(|tok| matches!(tok, "@installed" | "@enabled" | "@disabled"))
}

fn matches_installed_filter(
    ext_id: &str,
    display_name: &str,
    publisher: &str,
    is_disabled: bool,
    raw_query: &str,
) -> bool {
    let trimmed = raw_query.trim();
    if trimmed.is_empty() {
        return true;
    }
    let mut want_enabled = false;
    let mut want_disabled = false;
    let mut keywords = Vec::new();
    for tok in trimmed.split_whitespace() {
        let lower = tok.to_ascii_lowercase();
        match lower.as_str() {
            "@installed" | "@popular" | "@recommended" => {}
            "@enabled" => want_enabled = true,
            "@disabled" => want_disabled = true,
            t if t.starts_with("@category:") || t.starts_with("category:") => {}
            _ => keywords.push(lower),
        }
    }
    if want_enabled && is_disabled {
        return false;
    }
    if want_disabled && !is_disabled {
        return false;
    }
    if keywords.is_empty() {
        return true;
    }
    let haystack = format!(
        "{} {} {}",
        ext_id.to_ascii_lowercase(),
        display_name.to_ascii_lowercase(),
        publisher.to_ascii_lowercase()
    );
    keywords.iter().all(|kw| haystack.contains(kw))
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

    #[test]
    fn decodes_valid_png_icon_bytes_into_rgba_color_image() {
        // Minimal valid 1x1 red PNG
        let mut png_bytes = Vec::new();
        {
            let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255]));
            let mut cursor = std::io::Cursor::new(&mut png_bytes);
            image::DynamicImage::ImageRgba8(img)
                .write_to(&mut cursor, image::ImageFormat::Png)
                .expect("encode png");
        }
        let decoded = decode_icon_bytes(&png_bytes).expect("decode valid png");
        assert_eq!(decoded.size, [4, 4]);
    }

    #[test]
    fn typing_spaces_and_debounced_search_never_erases_spaces_in_query() {
        // User types "claude" and search runs
        let mut state = ExtensionsMarketplaceState {
            search_query: "claude".to_string(),
            last_searched: "claude".to_string(),
            ..Default::default()
        };
        // User presses Space so live input is "claude " and debounce timer expires
        state.search_query.push(' ');
        state.debounce_deadline = Some(Instant::now() - Duration::from_millis(10));
        // Debounce sees trimmed == last_searched ("claude"): skips redundant search & keeps space!
        assert!(state.take_due_debounced_query(Instant::now()).is_none());
        assert_eq!(state.search_query, "claude ");

        // User types "code" -> live input becomes "claude code", debounce emits "claude code"
        state.search_query.push_str("code");
        state.debounce_deadline = Some(Instant::now() - Duration::from_millis(10));
        assert_eq!(
            state.take_due_debounced_query(Instant::now()),
            Some("claude code".to_string())
        );
        // Trailing space after multi-word query is also preserved!
        state.search_query.push(' ');
        state.debounce_deadline = Some(Instant::now() - Duration::from_millis(10));
        let due = state.take_due_debounced_query(Instant::now());
        assert_eq!(due, Some("claude code".to_string()));
        assert_eq!(state.search_query, "claude code ");
    }

    #[test]
    fn local_installed_filters_handle_enabled_disabled_and_keywords() {
        assert!(is_local_only_extension_query("@installed"));
        assert!(is_local_only_extension_query("@disabled dracula"));
        assert!(!is_local_only_extension_query("claude code"));
        assert!(matches_installed_filter(
            "anthropic.claude-code",
            "Claude Code",
            "anthropic",
            false,
            "@enabled claude"
        ));
        assert!(!matches_installed_filter(
            "anthropic.claude-code",
            "Claude Code",
            "anthropic",
            true,
            "@enabled claude"
        ));
        assert!(matches_installed_filter(
            "anthropic.claude-code",
            "Claude Code",
            "anthropic",
            true,
            "@disabled"
        ));
    }
}
