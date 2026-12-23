//! Unified ixon desktop GUI: QuickPicker, Full Customizer, History, and Settings.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Instant, UNIX_EPOCH};

use egui::{
    Align, Align2, Color32, ColorImage, CornerRadius, FontId, Id, Layout, Margin, Rect, RichText,
    ScrollArea, Sense, Stroke, TextureHandle, TextureOptions, Vec2, ViewportCommand,
};
use ixon_core::config::{AppConfig, IconResolution, ProviderKind};
use ixon_core::icon_engine::{self, IconEngine};
use ixon_core::{
    HistoryStore, IconResult, SearchEngine, SearchPage, applicator, autostart, cache, legal,
    permissions, shell,
};

use crate::effects::{RippleManager, SuccessOverlay};
use crate::icons;
use crate::theme::{
    ACCENT, ACCENT_HOVER, BG_INPUT, BG_MENU, BG_SURFACE, BG_WINDOW, BORDER,
    BORDER_STRONG, CHECKER_A, CHECKER_B, DANGER, DANGER_BG, SGDB_BLUE, SUCCESS, SUCCESS_DARK,
    TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, apply_theme,
};
use crate::tray::{AppTray, TrayAction};

const APP_ICON_PNG: &[u8] = include_bytes!("../../../assets/app_icon.png");
const LOGO_GOOGLE_PNG: &[u8] = include_bytes!("../../../assets/logo_google.png");
const LOGO_ICONS8_PNG: &[u8] = include_bytes!("../../../assets/logo_icons8.png");
const LOGO_SGDB_PNG: &[u8] = include_bytes!("../../../assets/logo_sgdb.png");

const THUMB_PX: u32 = 96;
const CARD_SIZE: f32 = 116.0;
const CARD_GAP: f32 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Customizer,
    History,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    QuickPicker,
    Main(Tab),
}

struct SearchMsg {
    request_id: u64,
    page: Result<SearchPage, String>,
}

struct ThumbMsg {
    key: String,
    image: ColorImage,
}

struct ApplyMsg {
    target_path: PathBuf,
    ico_path: PathBuf,
    title: String,
    is_restore: bool,
    result: Result<String, String>,
}

pub struct IxonApp {
    config: AppConfig,
    history: HistoryStore,
    search_engine: SearchEngine,
    icon_engine: IconEngine,
    mode: ViewMode,
    target_path: Option<PathBuf>,
    search_query: String,
    provider: ProviderKind,
    resolution: IconResolution,
    current_page: usize,
    has_more: bool,
    total_hint: Option<usize>,
    results: Vec<IconResult>,
    selected_idx: usize,
    searching: bool,
    search_error: Option<String>,
    status_toast: Option<(String, bool, Instant)>,

    // Async messaging
    request_counter: u64,
    search_tx: Sender<SearchMsg>,
    search_rx: Receiver<SearchMsg>,
    thumb_tx: Sender<ThumbMsg>,
    thumb_rx: Receiver<ThumbMsg>,
    apply_tx: Sender<ApplyMsg>,
    apply_rx: Receiver<ApplyMsg>,

    // Thumbnail & brand icon textures
    textures: HashMap<String, TextureHandle>,
    inflight_thumbs: HashSet<String>,
    app_icon_tex: Option<TextureHandle>,
    logo_google_tex: Option<TextureHandle>,
    logo_icons8_tex: Option<TextureHandle>,
    logo_sgdb_tex: Option<TextureHandle>,
    applying: bool,

    // UI overlays & effects
    hamburger_open: bool,
    hamburger_opened_at: Option<Instant>,
    legal_modal_open: bool,
    ripples: RippleManager,
    success_overlay: SuccessOverlay,
    cache_stats: cache::CacheStats,
    last_cleanup_note: Option<String>,
    tray: Option<AppTray>,
    hidden_to_tray: bool,
    window_icon_rgba: Vec<u8>,
    window_icon_size: (u32, u32),
    ctx_installed: bool,
    is_admin: bool,
    full_perm: bool,
    start_with_win: bool,
    init_done: bool,
}

impl IxonApp {
    pub fn new_quick(
        cc: &eframe::CreationContext<'_>,
        target: PathBuf,
        icon_rgba: Vec<u8>,
        iw: u32,
        ih: u32,
    ) -> Self {
        let mut app = Self::base(cc, ViewMode::QuickPicker, Some(target), false, icon_rgba, iw, ih);
        app.trigger_search(&cc.egui_ctx, true);
        app
    }

    pub fn new_main(
        cc: &eframe::CreationContext<'_>,
        target: Option<PathBuf>,
        open_settings: bool,
        minimized: bool,
        icon_rgba: Vec<u8>,
        iw: u32,
        ih: u32,
    ) -> Self {
        let tab = if open_settings {
            Tab::Settings
        } else {
            Tab::Customizer
        };
        let mut app = Self::base(cc, ViewMode::Main(tab), target, minimized, icon_rgba, iw, ih);
        if app.target_path.is_some() && !minimized {
            app.trigger_search(&cc.egui_ctx, true);
        }
        app
    }

    fn base(
        cc: &eframe::CreationContext<'_>,
        mode: ViewMode,
        target: Option<PathBuf>,
        minimized: bool,
        icon_rgba: Vec<u8>,
        iw: u32,
        ih: u32,
    ) -> Self {
        apply_theme(&cc.egui_ctx);
        let config = AppConfig::load();
        let history = HistoryStore::load();
        let query = target
            .as_deref()
            .and_then(|p| p.file_stem())
            .map(|s| config.build_search_query(&s.to_string_lossy()))
            .unwrap_or_default();

        let (search_tx, search_rx) = mpsc::channel();
        let (thumb_tx, thumb_rx) = mpsc::channel();
        let (apply_tx, apply_rx) = mpsc::channel();
        let exe = permissions::target_exe_path();
        let tray = AppTray::try_create("ixon — Icon Customizer", &icon_rgba, iw, ih);
        let app_icon_tex = load_png_tex(&cc.egui_ctx, "ixon_brand_app", APP_ICON_PNG, 64);
        let logo_google_tex = load_png_tex(&cc.egui_ctx, "ixon_brand_google", LOGO_GOOGLE_PNG, 64);
        let logo_icons8_tex = load_png_tex(&cc.egui_ctx, "ixon_brand_icons8", LOGO_ICONS8_PNG, 64);
        let logo_sgdb_tex = load_png_tex(&cc.egui_ctx, "ixon_brand_sgdb", LOGO_SGDB_PNG, 64);

        Self {
            provider: config.default_provider,
            resolution: config.icon_resolution,
            ctx_installed: shell::is_installed(),
            is_admin: permissions::is_admin(),
            full_perm: permissions::is_full_permission_enabled(&exe) || config.run_as_admin,
            start_with_win: autostart::is_enabled() || config.start_with_windows,
            cache_stats: cache::stats(),
            config,
            history,
            search_engine: SearchEngine::new(),
            icon_engine: IconEngine::new(),
            mode,
            target_path: target,
            search_query: query,
            current_page: 1,
            has_more: false,
            total_hint: None,
            results: Vec::new(),
            selected_idx: 0,
            searching: false,
            search_error: None,
            status_toast: None,
            request_counter: 0,
            search_tx,
            search_rx,
            thumb_tx,
            thumb_rx,
            apply_tx,
            apply_rx,
            textures: HashMap::new(),
            inflight_thumbs: HashSet::new(),
            app_icon_tex,
            logo_google_tex,
            logo_icons8_tex,
            logo_sgdb_tex,
            applying: false,
            hamburger_open: false,
            hamburger_opened_at: None,
            legal_modal_open: false,
            ripples: RippleManager::default(),
            success_overlay: SuccessOverlay::default(),
            last_cleanup_note: None,
            tray,
            hidden_to_tray: minimized,
            window_icon_rgba: icon_rgba,
            window_icon_size: (iw, ih),
            init_done: false,
        }
    }

    fn post_startup_maintenance(&mut self) {
        if self.init_done {
            return;
        }
        self.init_done = true;
        if self.config.auto_clear_cache {
            let refs = self.history.referenced_icon_paths();
            let age = self.config.cache_max_age_days;
            let mb = self.config.cache_max_mb;
            thread::spawn(move || {
                let _ = cache::auto_prune(&refs, age, mb);
            });
        }
    }

    fn switch_to_main(&mut self, ctx: &egui::Context, tab: Tab) {
        self.hamburger_open = false;
        self.mode = ViewMode::Main(tab);
        self.hidden_to_tray = false;
        self.cache_stats = cache::stats();
        self.ctx_installed = shell::is_installed();
        let exe = permissions::target_exe_path();
        self.full_perm = permissions::is_full_permission_enabled(&exe) || self.config.run_as_admin;
        self.start_with_win = autostart::is_enabled();
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(800.0, 600.0)));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
        if self.tray.is_none() {
            let (iw, ih) = self.window_icon_size;
            self.tray = AppTray::try_create("ixon — Icon Customizer", &self.window_icon_rgba, iw, ih);
        }
    }

    fn trigger_search(&mut self, ctx: &egui::Context, reset_page: bool) {
        if reset_page {
            self.current_page = 1;
        }
        let query = self.search_query.trim().to_owned();
        if query.is_empty() {
            return;
        }
        self.search_error = None;
        let limit = self.config.max_results.max(12);

        // Instant 0ms hit from in-memory page cache.
        if let Some(cached) =
            self.search_engine
                .get_cached_page(self.provider, &query, self.current_page, limit)
        {
            self.apply_search_page(ctx, cached);
            return;
        }

        self.request_counter = self.request_counter.wrapping_add(1);
        let req_id = self.request_counter;
        self.searching = true;

        let engine = self.search_engine.clone();
        let provider = self.provider;
        let page = self.current_page;
        let tx = self.search_tx.clone();
        let egui_ctx = ctx.clone();

        thread::spawn(move || {
            let res = engine
                .search(provider, &query, page, limit)
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(SearchMsg {
                request_id: req_id,
                page: res,
            });
            egui_ctx.request_repaint();
        });
    }

    fn apply_search_page(&mut self, ctx: &egui::Context, page: SearchPage) {
        self.searching = false;
        self.current_page = page.page;
        self.has_more = page.has_more;
        self.total_hint = page.total_hint;
        self.results = page.results;
        self.selected_idx = 0;

        // Kick off parallel thumbnail loading immediately.
        self.enqueue_thumbnails(ctx, &self.results.clone());

        // Proactively prefetch next page + its first 8 thumbnails so Next is 0ms instant!
        if self.has_more {
            let engine = self.search_engine.clone();
            let icon_eng = self.icon_engine.clone();
            let provider = self.provider;
            let query = self.search_query.trim().to_owned();
            let next_page = self.current_page + 1;
            let limit = self.config.max_results.max(12);
            thread::spawn(move || {
                if let Ok(next) = engine.search(provider, &query, next_page, limit) {
                    for item in next.results.iter().take(8) {
                        let url = if !item.thumb_url.is_empty() {
                            &item.thumb_url
                        } else {
                            &item.image_url
                        };
                        let _ = icon_eng.download_image(url);
                    }
                }
            });
        }
    }

    fn enqueue_thumbnails(&mut self, ctx: &egui::Context, items: &[IconResult]) {
        let mut to_fetch = Vec::new();
        for item in items {
            let key = if !item.thumb_url.is_empty() {
                item.thumb_url.clone()
            } else {
                item.image_url.clone()
            };
            if key.is_empty()
                || self.textures.contains_key(&key)
                || self.inflight_thumbs.contains(&key)
            {
                continue;
            }
            self.inflight_thumbs.insert(key.clone());
            to_fetch.push((key, item.image_url.clone()));
        }

        if to_fetch.is_empty() {
            return;
        }

        // Split work across up to 8 lightweight threads sharing the pooled HTTP client.
        let chunk_size = to_fetch.len().div_ceil(8).max(1);
        for chunk in to_fetch.chunks(chunk_size) {
            let batch = chunk.to_vec();
            let engine = self.icon_engine.clone();
            let tx = self.thumb_tx.clone();
            let egui_ctx = ctx.clone();
            thread::spawn(move || {
                for (primary, fallback) in batch {
                    let bytes = engine
                        .download_image(&primary)
                        .or_else(|_| {
                            if fallback != primary && !fallback.is_empty() {
                                engine.download_image(&fallback)
                            } else {
                                Err(anyhow::anyhow!("no fallback"))
                            }
                        });
                    let Ok(raw) = bytes else {
                        continue;
                    };
                    let Ok(rgba) = icon_engine::decode_image_bytes(&raw) else {
                        continue;
                    };
                    let clean = icon_engine::ensure_transparent_background(rgba, 40);
                    let fitted = icon_engine::fit_square(&clean, THUMB_PX);
                    let (w, h) = fitted.dimensions();
                    let ci = ColorImage::from_rgba_unmultiplied(
                        [w as usize, h as usize],
                        fitted.as_raw(),
                    );
                    let _ = tx.send(ThumbMsg { key: primary, image: ci });
                    egui_ctx.request_repaint();
                }
            });
        }
    }

    fn apply_remote_icon(&mut self, ctx: &egui::Context, result: &IconResult) {
        let Some(target) = self.target_path.clone() else {
            self.toast("Select a target folder, shortcut, or file first", true);
            return;
        };
        if self.applying {
            return;
        }
        self.applying = true;
        let engine = self.icon_engine.clone();
        let primary = result.image_url.clone();
        let fallback = result.thumb_url.clone();
        let title = result.title.clone();
        let res = self.resolution;
        let stem = target
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "icon".to_owned());
        let tx = self.apply_tx.clone();
        let egui_ctx = ctx.clone();

        thread::spawn(move || {
            let outcome = (|| -> Result<(PathBuf, String), String> {
                let ico_path = engine
                    .create_icon_for_target(&primary, &stem, res, None)
                    .or_else(|_| {
                        if !fallback.is_empty() && fallback != primary {
                            engine.create_icon_for_target(&fallback, &stem, res, None)
                        } else {
                            Err(anyhow::anyhow!("download failed"))
                        }
                    })
                    .map_err(|e| format!("{e:#}"))?;
                let msg = applicator::apply_icon(&target, &ico_path)
                    .map_err(|e| format!("{e:#}"))?;
                Ok((ico_path, msg))
            })();
            let (ico_path, msg_res) = match outcome {
                Ok((ico, m)) => (ico, Ok(m)),
                Err(e) => (PathBuf::new(), Err(e)),
            };
            let _ = tx.send(ApplyMsg {
                target_path: target,
                ico_path,
                title,
                is_restore: false,
                result: msg_res,
            });
            egui_ctx.request_repaint();
        });
    }

    fn apply_local_icon(&mut self, ctx: &egui::Context, local_file: PathBuf) {
        let Some(target) = self.target_path.clone() else {
            self.toast("Select a target first", true);
            return;
        };
        if self.applying {
            return;
        }
        self.applying = true;
        let engine = self.icon_engine.clone();
        let res = self.resolution;
        let stem = target
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "icon".to_owned());
        let title = local_file
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Local Icon".to_owned());
        let tx = self.apply_tx.clone();
        let egui_ctx = ctx.clone();

        thread::spawn(move || {
            let outcome = (|| -> Result<(PathBuf, String), String> {
                let is_ico = local_file
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("ico"));
                let ico_path = if is_ico {
                    local_file.clone()
                } else {
                    engine
                        .create_icon_for_target(&local_file.to_string_lossy(), &stem, res, None)
                        .map_err(|e| format!("{e:#}"))?
                };
                let msg = applicator::apply_icon(&target, &ico_path)
                    .map_err(|e| format!("{e:#}"))?;
                Ok((ico_path, msg))
            })();
            let (ico_path, msg_res) = match outcome {
                Ok((ico, m)) => (ico, Ok(m)),
                Err(e) => (PathBuf::new(), Err(e)),
            };
            let _ = tx.send(ApplyMsg {
                target_path: target,
                ico_path,
                title,
                is_restore: false,
                result: msg_res,
            });
            egui_ctx.request_repaint();
        });
    }

    fn restore_target_icon(&mut self, ctx: &egui::Context, target: PathBuf) {
        if self.applying {
            return;
        }
        self.applying = true;
        let tx = self.apply_tx.clone();
        let egui_ctx = ctx.clone();
        thread::spawn(move || {
            let res = applicator::restore_default(&target)
                .map(|_| "Restored default Windows icon".to_owned())
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(ApplyMsg {
                target_path: target,
                ico_path: PathBuf::new(),
                title: String::new(),
                is_restore: true,
                result: res,
            });
            egui_ctx.request_repaint();
        });
    }

    fn toast(&mut self, msg: impl Into<String>, is_error: bool) {
        self.status_toast = Some((msg.into(), is_error, Instant::now()));
    }

    fn poll_async(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.search_rx.try_recv() {
            if msg.request_id != self.request_counter {
                continue;
            }
            match msg.page {
                Ok(page) => self.apply_search_page(ctx, page),
                Err(err) => {
                    self.searching = false;
                    self.search_error = Some(err);
                }
            }
        }

        // Upload up to 8 textures per frame to keep rendering locked at 60 FPS.
        for _ in 0..8 {
            let Ok(msg) = self.thumb_rx.try_recv() else {
                break;
            };
            self.inflight_thumbs.remove(&msg.key);
            let tex = ctx.load_texture(&msg.key, msg.image, TextureOptions::LINEAR);
            self.textures.insert(msg.key, tex);
        }

        while let Ok(msg) = self.apply_rx.try_recv() {
            self.applying = false;
            match msg.result {
                Ok(ok_msg) => {
                    if msg.is_restore {
                        self.history
                            .remove_entry(&msg.target_path.to_string_lossy());
                    } else {
                        self.history
                            .add_entry(&msg.target_path, &msg.ico_path, &msg.title);
                    }
                    self.toast(ok_msg, false);
                    let close = matches!(self.mode, ViewMode::QuickPicker);
                    self.success_overlay.play(close);
                }
                Err(err) => self.toast(err, true),
            }
        }

        if let Some(tray) = &self.tray
            && let Some(action) = tray.poll()
        {
            match action {
                TrayAction::OpenMain => self.switch_to_main(ctx, Tab::Customizer),
                TrayAction::OpenSettings => self.switch_to_main(ctx, Tab::Settings),
                TrayAction::Quit => ctx.send_viewport_cmd(ViewportCommand::Close),
            }
        }

        // Expire toast after 3.2s.
        if let Some((_, _, at)) = &self.status_toast
            && at.elapsed().as_secs_f32() > 3.2
        {
            self.status_toast = None;
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.legal_modal_open {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.legal_modal_open = false;
            }
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.hamburger_open {
                self.hamburger_open = false;
            } else if matches!(self.mode, ViewMode::QuickPicker) {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F5)) {
            self.search_engine.clear_cache();
            self.trigger_search(ctx, false);
        }
    }
}

impl eframe::App for IxonApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::TRANSPARENT.to_array()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.post_startup_maintenance();
        self.poll_async(ctx);
        if self.hidden_to_tray {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
            return;
        }
        self.handle_shortcuts(ctx);

        // Handle dropped files onto the window.
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if let Some(first) = dropped.into_iter().next() {
            self.target_path = Some(first.clone());
            if let Some(stem) = first.file_stem() {
                self.search_query = self.config.build_search_query(&stem.to_string_lossy());
            }
            self.trigger_search(ctx, true);
            self.toast(
                format!(
                    "Target: {}",
                    first
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default()
                ),
                false,
            );
        }

        let outer_rect = ctx.screen_rect();
        let frame = egui::Frame::new()
            .fill(BG_WINDOW)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(Margin::same(12));

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                frame.show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    ui.set_max_size(ui.available_size());
                    self.paint_header(ui, ctx);
                    ui.add_space(10.0);

                    match self.mode {
                        ViewMode::QuickPicker | ViewMode::Main(Tab::Customizer) => {
                            self.paint_search_bar(ui, ctx);
                            ui.add_space(10.0);
                            let avail = (ui.available_height() - 42.0).max(150.0);
                            self.paint_icon_grid(ui, ctx, avail);
                            ui.add_space(6.0);
                            self.paint_pagination(ui, ctx);
                        }
                        ViewMode::Main(Tab::History) => self.paint_history_tab(ui, ctx),
                        ViewMode::Main(Tab::Settings) => self.paint_settings_tab(ui, ctx),
                    }

                    self.paint_toast(ui);
                });
            });

        if self.hamburger_open {
            self.paint_hamburger_dropdown(ctx);
        }
        if self.legal_modal_open {
            self.paint_legal_modal(ctx);
        }

        // Paint global tactile white 20%-opacity click-drop ripples.
        self.ripples.paint(ctx);

        // Paint animated green checkmark overlay (closes QuickPicker on completion).
        let card_rect = outer_rect.shrink(4.0);
        if self.success_overlay.paint(ctx, card_rect) {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }
}

impl IxonApp {
    fn paint_header(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let header_h = 30.0;
        let (rect, drag_resp) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), header_h),
            Sense::drag(),
        );
        if drag_resp.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }

        let mut left = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center)));
        let (badge_rect, badge_resp) = left.allocate_exact_size(Vec2::splat(24.0), Sense::click());
        if let Some(tex) = &self.app_icon_tex {
            left.painter().image(
                tex.id(),
                badge_rect,
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        if badge_resp.clicked() && matches!(self.mode, ViewMode::Main(Tab::History | Tab::Settings)) {
            self.mode = ViewMode::Main(Tab::Customizer);
        }
        left.add_space(6.0);

        let title = match (&self.target_path, self.mode) {
            (_, ViewMode::Main(Tab::History)) => "History".to_owned(),
            (_, ViewMode::Main(Tab::Settings)) => "Settings".to_owned(),
            (Some(p), _) => p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "ixon".to_owned()),
            (None, _) => "ixon".to_owned(),
        };
        let title_r = left.add(egui::Label::new(RichText::new(title).strong().size(14.0).color(TEXT_PRIMARY)).sense(Sense::click()));
        if title_r.clicked() && matches!(self.mode, ViewMode::Main(Tab::History | Tab::Settings)) {
            self.mode = ViewMode::Main(Tab::Customizer);
        }

        let mut right = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::right_to_left(Align::Center)),
        );
        right.spacing_mut().item_spacing.x = 4.0;

        // Close button (minimal red X).
        let close_r = icon_ghost_btn(&mut right, 28.0, false, DANGER, "Close", |p, r, hov| {
            icons::draw_close(p, r, if hov { Color32::WHITE } else { DANGER });
        });
        self.ripples.track(&close_r, 14.0);
        if close_r.clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }

        // Dropdown menu right next to Settings gear (Restore original, Local icon, Folder, Resolution).
        let menu_r = icon_ghost_btn(&mut right, 28.0, self.hamburger_open, Color32::WHITE, "Options", |p, r, _| {
            icons::draw_hamburger(p, r, Color32::WHITE);
        });
        self.ripples.track(&menu_r, 14.0);
        if menu_r.clicked() {
            self.hamburger_open = !self.hamburger_open;
            self.hamburger_opened_at = Some(Instant::now());
        }

        // Settings gear (white logo only — toggles Settings <-> Customizer).
        let in_settings = matches!(self.mode, ViewMode::Main(Tab::Settings));
        let gear_r = icon_ghost_btn(&mut right, 28.0, in_settings, Color32::WHITE, "Settings", |p, r, _| {
            icons::draw_gear(p, r, Color32::WHITE);
        });
        self.ripples.track(&gear_r, 14.0);
        if gear_r.clicked() {
            if in_settings {
                self.mode = ViewMode::Main(Tab::Customizer);
            } else {
                self.switch_to_main(ctx, Tab::Settings);
            }
        }

        // History clock (white logo only — toggles History <-> Customizer).
        let in_history = matches!(self.mode, ViewMode::Main(Tab::History));
        let hist_r = icon_ghost_btn(&mut right, 28.0, in_history, Color32::WHITE, "History", |p, r, _| {
            icons::draw_history(p, r, Color32::WHITE);
        });
        self.ripples.track(&hist_r, 14.0);
        if hist_r.clicked() {
            if in_history {
                self.mode = ViewMode::Main(Tab::Customizer);
            } else {
                self.switch_to_main(ctx, Tab::History);
            }
        }
    }

    fn paint_search_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::Frame::new()
            .fill(BG_INPUT)
            .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
            .corner_radius(CornerRadius::same(22))
            .inner_margin(Margin::symmetric(12, 5))
            .show(ui, |ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), 34.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        // Reserve exact width for 3 provider buttons (30*3) + search btn (32) + gaps (6*4).
                        let controls_w = 30.0 * 3.0 + 32.0 + 6.0 * 4.0 + 6.0;
                        let text_w = (ui.available_width() - controls_w).max(120.0);
                        let te = egui::TextEdit::singleline(&mut self.search_query)
                            .hint_text("Search icons (e.g. minecraft, folder)...")
                            .frame(false)
                            .vertical_align(Align::Center)
                            .desired_width(text_w)
                            .font(FontId::proportional(14.0))
                            .text_color(TEXT_PRIMARY);
                        let resp = ui.add_sized([text_w, 30.0], te);
                        let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if (resp.lost_focus() || resp.has_focus()) && enter_pressed {
                            self.trigger_search(ctx, true);
                        }

                        for kind in ProviderKind::ALL {
                            let active = self.provider == kind;
                            let fill = if active { Color32::from_rgb(0x28, 0x22, 0x4A) } else { BG_SURFACE };
                            let border = if active { ACCENT } else { BORDER };
                            let tip = match kind {
                                ProviderKind::Web => "Google & Web Transparent Images",
                                ProviderKind::Icons8 => "Icons8 Library",
                                ProviderKind::SteamGridDb => "SteamGridDB Icons",
                            };
                            let tex = match kind {
                                ProviderKind::Web => self.logo_google_tex.as_ref(),
                                ProviderKind::Icons8 => self.logo_icons8_tex.as_ref(),
                                ProviderKind::SteamGridDb => self.logo_sgdb_tex.as_ref(),
                            };
                            let r = logo_circle_btn(ui, 30.0, fill, border, ACCENT_HOVER, tip, tex);
                            self.ripples.track(&r, 15.0);
                            if r.clicked() && self.provider != kind {
                                self.provider = kind;
                                self.config.default_provider = kind;
                                let _ = self.config.save();
                                self.trigger_search(ctx, true);
                            }
                        }

                        let search_r = icon_circle_btn(
                            ui,
                            32.0,
                            ACCENT,
                            ACCENT_HOVER,
                            ACCENT_HOVER,
                            "Search",
                            |p, rect, _| icons::draw_search(p, rect, Color32::WHITE),
                        );
                        self.ripples.track(&search_r, 16.0);
                        if search_r.clicked() {
                            self.trigger_search(ctx, true);
                        }
                    },
                );
            });
    }

    fn paint_icon_grid(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, max_h: f32) {
        let scroll = ScrollArea::vertical()
            .max_height(max_h)
            .auto_shrink([false, false]);
        scroll.show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            if self.searching && self.results.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.spinner();
                });
                return;
            }
            if let Some(err) = &self.search_error
                && self.results.is_empty()
            {
                ui.vertical_centered(|ui| {
                    ui.add_space(40.0);
                    ui.label(RichText::new("Search failed").strong().color(DANGER));
                    ui.label(RichText::new(err).small().color(TEXT_SECONDARY));
                });
                return;
            }
            if self.results.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(40.0);
                    ui.label(RichText::new("No icons found. Try another keyword or switch provider.").color(TEXT_SECONDARY));
                });
                return;
            }

            let avail_w = (ui.available_width() - 10.0).max(CARD_SIZE);
            let cols = (((avail_w + CARD_GAP) / (CARD_SIZE + CARD_GAP)).floor() as usize).clamp(2, 5);
            let results = self.results.clone();
            let mut clicked_item: Option<(usize, IconResult)> = None;

            for (row_idx, row_slice) in results.chunks(cols).enumerate() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let row_w = cols as f32 * CARD_SIZE
                        + (cols.saturating_sub(1)) as f32 * CARD_GAP;
                    let pad = ((avail_w - row_w) * 0.5).max(0.0);
                    ui.add_space(pad);
                    for (col_i, item) in row_slice.iter().enumerate() {
                        let idx = row_idx * cols + col_i;
                        let selected = idx == self.selected_idx;
                        let key = if !item.thumb_url.is_empty() {
                            &item.thumb_url
                        } else {
                            &item.image_url
                        };
                        let tex = self.textures.get(key);
                        let resp = paint_icon_card(ui, item, tex, selected);
                        self.ripples.track(&resp, 14.0);
                        if resp.clicked() {
                            clicked_item = Some((idx, item.clone()));
                        }
                        if col_i + 1 < row_slice.len() {
                            ui.add_space(CARD_GAP);
                        }
                    }
                });
                ui.add_space(CARD_GAP);
            }

            if let Some((idx, item)) = clicked_item {
                self.selected_idx = idx;
                self.apply_remote_icon(ctx, &item);
            }
        });
    }

    fn paint_pagination(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let pill_w = 56.0;
            let btn_sz = 30.0;
            let total_w = btn_sz + 8.0 + pill_w + 8.0 + btn_sz;
            ui.add_space(((ui.available_width() - total_w) * 0.5).max(0.0));

            let can_prev = self.current_page > 1 && !self.searching;
            let prev_r = ui.add_enabled_ui(can_prev, |ui| {
                icon_circle_btn(ui, btn_sz, BG_SURFACE, BORDER, ACCENT, "Previous page", |p, r, hov| {
                    let c = if !can_prev { TEXT_MUTED } else if hov { TEXT_PRIMARY } else { TEXT_SECONDARY };
                    icons::draw_chevron(p, r, c, false);
                })
            }).inner;
            self.ripples.track(&prev_r, 15.0);
            if prev_r.clicked() && can_prev {
                self.current_page -= 1;
                self.trigger_search(ctx, false);
            }

            let pill_text = if let Some(total) = self.total_hint {
                let pages = total.div_ceil(self.config.max_results.max(12)).max(1);
                format!("{} / {pages}", self.current_page)
            } else {
                self.current_page.to_string()
            };
            let (pill_rect, _) = ui.allocate_exact_size(Vec2::new(pill_w, btn_sz), Sense::hover());
            let pp = ui.painter();
            pp.rect_filled(pill_rect, CornerRadius::same(15), ACCENT);
            pp.text(
                pill_rect.center(),
                Align2::CENTER_CENTER,
                pill_text,
                FontId::proportional(12.5),
                TEXT_PRIMARY,
            );

            let can_next = self.has_more && !self.searching;
            let next_r = ui.add_enabled_ui(can_next, |ui| {
                icon_circle_btn(ui, btn_sz, BG_SURFACE, BORDER, ACCENT, "Next page", |p, r, hov| {
                    let c = if !can_next { TEXT_MUTED } else if hov { TEXT_PRIMARY } else { TEXT_SECONDARY };
                    icons::draw_chevron(p, r, c, true);
                })
            }).inner;
            self.ripples.track(&next_r, 15.0);
            if next_r.clicked() && can_next {
                self.current_page += 1;
                self.trigger_search(ctx, false);
            }
        });
    }

    fn paint_history_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let entries = self.history.entries().to_vec();
        if entries.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(80.0);
                ui.label(RichText::new("No customized items yet").strong().size(15.0).color(TEXT_SECONDARY));
                ui.label(RichText::new("Icons you apply will appear here for quick editing or restore.").small().color(TEXT_MUTED));
            });
            return;
        }
        ScrollArea::vertical().show(ui, |ui| {
            for entry in entries {
                egui::Frame::new()
                    .fill(BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&entry.target_name).strong().color(TEXT_PRIMARY));
                                ui.label(RichText::new(&entry.target_path).small().color(TEXT_SECONDARY));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let rst = ui.add(
                                    egui::Button::new(RichText::new("Restore").color(DANGER))
                                        .fill(DANGER_BG)
                                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x4A, 0x22, 0x30))),
                                );
                                self.ripples.track(&rst, 10.0);
                                if rst.clicked() {
                                    self.restore_target_icon(ctx, PathBuf::from(&entry.target_path));
                                }
                                let edit = ui.button("Edit");
                                self.ripples.track(&edit, 10.0);
                                if edit.clicked() {
                                    let p = PathBuf::from(&entry.target_path);
                                    if let Some(stem) = p.file_stem() {
                                        self.search_query = self.config.build_search_query(&stem.to_string_lossy());
                                    }
                                    self.target_path = Some(p);
                                    self.mode = ViewMode::Main(Tab::Customizer);
                                    self.trigger_search(ctx, true);
                                }
                                let _ = UNIX_EPOCH;
                            });
                        });
                    });
                ui.add_space(6.0);
            }
        });
    }

    fn paint_settings_tab(&mut self, ui: &mut egui::Ui, _ctx: &egui::Context) {
        ScrollArea::vertical().show(ui, |ui| {
            let max_w = ui.available_width().min(740.0);
            let pad = ((ui.available_width() - max_w) * 0.5).max(0.0);
            ui.horizontal(|ui| {
                ui.add_space(pad);
                ui.vertical(|ui| {
                    ui.set_width(max_w);

                    // 1. System Integration
                    settings_card(ui, "System Integration", |ui| {
                        // Context menu toggle row
                        let status_badge = if self.ctx_installed { "Active" } else { "Off" };
                        let badge_bg = if self.ctx_installed { SUCCESS_DARK } else { BG_INPUT };
                        let badge_fg = if self.ctx_installed { SUCCESS } else { TEXT_MUTED };
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.horizontal_centered(|ui| {
                                    ui.label(RichText::new("Explorer Context Menu").strong().color(TEXT_PRIMARY));
                                    pill_badge(ui, status_badge, badge_bg, badge_fg);
                                });
                                ui.label(RichText::new("Adds \"Change Icon\" when right-clicking folders, shortcuts, and files").small().color(TEXT_SECONDARY));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let label = if self.ctx_installed { "Remove" } else { "Install" };
                                let btn = egui::Button::new(label)
                                    .fill(if self.ctx_installed { DANGER_BG } else { ACCENT })
                                    .min_size(Vec2::new(82.0, 30.0));
                                let r = ui.add(btn);
                                self.ripples.track(&r, 10.0);
                                if r.clicked() {
                                    let exe = permissions::target_exe_path();
                                    let res = if self.ctx_installed {
                                        shell::uninstall()
                                    } else {
                                        shell::install(&exe, &self.config.context_menu_label, self.full_perm, self.is_admin)
                                    };
                                    match res {
                                        Ok(()) => {
                                            self.ctx_installed = shell::is_installed();
                                            self.toast(
                                                if self.ctx_installed { "Context menu installed" } else { "Context menu removed" },
                                                false,
                                            );
                                        }
                                        Err(e) => self.toast(format!("{e}"), true),
                                    }
                                }
                            });
                        });
                        ui.separator();

                        // Start with Windows
                        let mut boot = self.start_with_win;
                        if setting_toggle_row(
                            ui,
                            "Start with Windows",
                            "Launches quietly in the system tray at sign-in for instant access",
                            &mut boot,
                            &mut self.ripples,
                        ) {
                            let exe = permissions::target_exe_path();
                            if autostart::set_enabled(boot, &exe).is_ok() {
                                self.start_with_win = boot;
                                self.config.start_with_windows = boot;
                                let _ = self.config.save();
                                self.toast(if boot { "Enabled startup with Windows" } else { "Disabled startup with Windows" }, false);
                            }
                        }
                        ui.separator();

                        // Full Administrator Permissions
                        let mut admin_flag = self.full_perm;
                        if setting_toggle_row(
                            ui,
                            "Full Administrator Access",
                            "Applies ~ RUNASADMIN & UAC shield to customize protected folders and Public Desktop",
                            &mut admin_flag,
                            &mut self.ripples,
                        ) {
                            let exe = permissions::target_exe_path();
                            match permissions::set_full_permission(&exe, admin_flag) {
                                Ok(()) => {
                                    self.full_perm = admin_flag;
                                    self.config.run_as_admin = admin_flag;
                                    let _ = self.config.save();
                                    self.toast("Administrator permission setting updated", false);
                                }
                                Err(e) => self.toast(format!("{e}"), true),
                            }
                        }
                    });
                    ui.add_space(12.0);

                    // 2. Search & Resolution
                    settings_card(ui, "Search & Defaults", |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Default Provider").strong().color(TEXT_PRIMARY));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                for kind in ProviderKind::ALL.into_iter().rev() {
                                    let active = self.config.default_provider == kind;
                                    let r = ui.add(
                                        egui::Button::new(
                                            RichText::new(kind.label())
                                                .small()
                                                .strong()
                                                .color(if active { TEXT_PRIMARY } else { TEXT_SECONDARY }),
                                        )
                                        .fill(if active { ACCENT } else { BG_INPUT })
                                        .stroke(Stroke::new(1.0_f32, if active { ACCENT_HOVER } else { BORDER }))
                                        .corner_radius(CornerRadius::same(10)),
                                    );
                                    self.ripples.track(&r, 10.0);
                                    if r.clicked() {
                                        self.config.default_provider = kind;
                                        self.provider = kind;
                                        let _ = self.config.save();
                                    }
                                }
                            });
                        });
                        ui.separator();

                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Icon Resolution").strong().color(TEXT_PRIMARY));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                egui::ComboBox::from_id_salt("settings_res")
                                    .selected_text(self.config.icon_resolution.label())
                                    .width(200.0)
                                    .show_ui(ui, |ui| {
                                        for res in IconResolution::ALL {
                                            if ui.selectable_value(&mut self.config.icon_resolution, res, res.label()).clicked() {
                                                self.resolution = res;
                                                let _ = self.config.save();
                                            }
                                        }
                                    });
                            });
                        });
                        ui.separator();

                        ui.horizontal_centered(|ui| {
                            ui.label(RichText::new("Query Suffix").strong().color(TEXT_PRIMARY));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let r = ui.add_sized(
                                    [220.0, 28.0],
                                    egui::TextEdit::singleline(&mut self.config.search_suffix)
                                        .margin(Margin::symmetric(10, 4))
                                        .vertical_align(Align::Center)
                                        .hint_text("icon png"),
                                );
                                if r.lost_focus() {
                                    let _ = self.config.save();
                                }
                            });
                        });
                    });
                    ui.add_space(12.0);

                    // 3. Storage & Automatic Cache Cleanup
                    settings_card(ui, "Storage & Auto-Cleanup", |ui| {
                        let mut auto_clean = self.config.auto_clear_cache;
                        if setting_toggle_row(
                            ui,
                            "Auto-clear unused icons cache",
                            "Automatically prunes expired thumbnails and unreferenced .ico files on launch",
                            &mut auto_clean,
                            &mut self.ripples,
                        ) {
                            self.config.auto_clear_cache = auto_clean;
                            let _ = self.config.save();
                        }
                        ui.separator();

                        let mb = self.cache_stats.total_bytes as f64 / (1024.0 * 1024.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{} saved icons  ·  {} cached  ·  {mb:.1} MB",
                                    self.cache_stats.saved_icons, self.cache_stats.cached_files
                                ))
                                .color(TEXT_SECONDARY),
                            );
                            if let Some(note) = &self.last_cleanup_note {
                                ui.label(RichText::new(note).small().color(SUCCESS));
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let clear = ui.button("Clear Cache");
                                self.ripples.track(&clear, 10.0);
                                if clear.clicked() {
                                    let rep = cache::clear_thumbnails();
                                    let refs = self.history.referenced_icon_paths();
                                    let rep2 = cache::auto_prune(&refs, 1, 1);
                                    self.icon_engine.clear_mem_cache();
                                    self.cache_stats = cache::stats();
                                    let freed_mb = (rep.freed_bytes + rep2.freed_bytes) as f64 / (1024.0 * 1024.0);
                                    self.last_cleanup_note = Some(format!("Freed {freed_mb:.1} MB"));
                                    self.toast("Unused cache cleared", false);
                                }
                                let refresh = ui.button("Refresh Shell");
                                self.ripples.track(&refresh, 10.0);
                                if refresh.clicked() {
                                    applicator::notify_shell(None);
                                    self.toast("Windows Explorer icon cache refreshed", false);
                                }
                                let open = ui.button("Open Folder");
                                self.ripples.track(&open, 10.0);
                                if open.clicked() {
                                    let _ = std::process::Command::new("explorer")
                                        .arg(ixon_core::icons_dir())
                                        .spawn();
                                }
                            });
                        });
                    });
                    ui.add_space(12.0);

                    // 4. Legal & About
                    settings_card(ui, "About & Legal", |ui| {
                        ui.horizontal_centered(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new("ixon v2.0.0 — Native Rust").strong().color(TEXT_PRIMARY));
                                ui.label(RichText::new(legal::COPYRIGHT_NOTICE).small().color(TEXT_SECONDARY));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let legal_btn = ui.button("Legal Disclaimer");
                                self.ripples.track(&legal_btn, 10.0);
                                if legal_btn.clicked() {
                                    self.legal_modal_open = true;
                                }
                            });
                        });
                    });
                    ui.add_space(16.0);
                });
            });
        });
    }

    fn paint_hamburger_dropdown(&mut self, ctx: &egui::Context) {
        let elapsed = self
            .hamburger_opened_at
            .map(|t| t.elapsed().as_secs_f32())
            .unwrap_or(1.0);
        let alpha = (elapsed / 0.14).clamp(0.0, 1.0);
        if alpha < 1.0 {
            ctx.request_repaint();
        }

        let area = egui::Area::new(Id::new("ixon_hamburger_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(ctx.screen_rect().right() - 252.0, 52.0));
        let resp = area.show(ctx, |ui| {
            egui::Frame::new()
                .fill(BG_MENU.linear_multiply(alpha))
                .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(220.0);
                    ui.label(RichText::new("ICON RESOLUTION").small().strong().color(TEXT_MUTED));
                    egui::ComboBox::from_id_salt("quick_res_combo")
                        .selected_text(self.resolution.label())
                        .width(214.0)
                        .show_ui(ui, |ui| {
                            for res in IconResolution::ALL {
                                if ui.selectable_value(&mut self.resolution, res, res.label()).clicked() {
                                    self.config.icon_resolution = res;
                                    let _ = self.config.save();
                                }
                            }
                        });
                    ui.separator();
                    let pick_target = menu_action_row(ui, "Choose Folder / Target...", TEXT_PRIMARY, BG_SURFACE, |p, r| {
                        icons::draw_folder(p, r, SGDB_BLUE);
                    });
                    self.ripples.track(&pick_target, 9.0);
                    if pick_target.clicked() {
                        self.hamburger_open = false;
                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                            if let Some(stem) = dir.file_stem() {
                                self.search_query = self.config.build_search_query(&stem.to_string_lossy());
                            }
                            self.target_path = Some(dir);
                            self.mode = ViewMode::Main(Tab::Customizer);
                            self.trigger_search(ctx, true);
                        }
                    }
                    let browse = menu_action_row(ui, "Choose Local Icon...", TEXT_PRIMARY, BG_SURFACE, |p, r| {
                        icons::draw_image_file(p, r, ACCENT);
                    });
                    self.ripples.track(&browse, 9.0);
                    if browse.clicked() {
                        self.hamburger_open = false;
                        if let Some(f) = rfd::FileDialog::new()
                            .add_filter("Icons & Images", &["ico", "png", "webp", "jpg", "jpeg", "exe", "dll", "lnk"])
                            .pick_file()
                        {
                            self.apply_local_icon(ctx, f);
                        }
                    }
                    let restore = menu_action_row(ui, "Restore Original Icon", DANGER, DANGER_BG, |p, r| {
                        icons::draw_reset(p, r, DANGER);
                    });
                    self.ripples.track(&restore, 9.0);
                    if restore.clicked() {
                        self.hamburger_open = false;
                        if let Some(t) = self.target_path.clone() {
                            self.restore_target_icon(ctx, t);
                        } else {
                            self.toast("Select a target folder or shortcut first", true);
                        }
                    }
                });
        });

        // Close on outside click.
        if elapsed > 0.15
            && ctx.input(|i| i.pointer.any_pressed())
            && let Some(pos) = ctx.input(|i| i.pointer.interact_pos())
            && !resp.response.rect.contains(pos)
        {
            self.hamburger_open = false;
        }
    }

    fn paint_legal_modal(&mut self, ctx: &egui::Context) {
        egui::Window::new(legal::LEGAL_DISCLAIMER_TITLE)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(560.0, 420.0))
            .frame(
                egui::Frame::new()
                    .fill(BG_MENU)
                    .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::same(18)),
            )
            .show(ctx, |ui| {
                ScrollArea::vertical().max_height(330.0).show(ui, |ui| {
                    ui.label(RichText::new(legal::LEGAL_DISCLAIMER_TEXT).small().color(TEXT_SECONDARY));
                });
                ui.add_space(10.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let close = ui.add(
                        egui::Button::new("Close")
                            .fill(ACCENT)
                            .min_size(Vec2::new(90.0, 32.0)),
                    );
                    self.ripples.track(&close, 10.0);
                    if close.clicked() {
                        self.legal_modal_open = false;
                    }
                });
            });
    }

    fn paint_toast(&mut self, ui: &mut egui::Ui) {
        if let Some((msg, is_err, _)) = &self.status_toast {
            let fg = if *is_err { DANGER } else { SUCCESS };
            let bg = if *is_err { DANGER_BG } else { SUCCESS_DARK };
            egui::Area::new(Id::new("ixon_toast"))
                .order(egui::Order::Foreground)
                .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -18.0))
                .show(ui.ctx(), |ui| {
                    egui::Frame::new()
                        .fill(bg)
                        .stroke(Stroke::new(1.0_f32, fg))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::symmetric(14, 7))
                        .show(ui, |ui| {
                            ui.label(RichText::new(msg).small().strong().color(TEXT_PRIMARY));
                        });
                });
        }
    }
}

fn icon_circle_btn<F>(
    ui: &mut egui::Ui,
    size: f32,
    fill: Color32,
    border: Color32,
    hover_border: Color32,
    tooltip: &str,
    paint_glyph: F,
) -> egui::Response
where
    F: FnOnce(&egui::Painter, Rect, bool),
{
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let hovered = resp.hovered() && ui.is_enabled();
    let bg = if hovered {
        Color32::from_rgb(
            fill.r().saturating_add(16),
            fill.g().saturating_add(16),
            fill.b().saturating_add(16),
        )
    } else {
        fill
    };
    let stroke_c = if hovered { hover_border } else { border };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same((size * 0.5) as u8), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same((size * 0.5) as u8),
        Stroke::new(1.0_f32, stroke_c),
        egui::StrokeKind::Inside,
    );
    paint_glyph(painter, rect, hovered);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tooltip)
}

fn paint_icon_card(
    ui: &mut egui::Ui,
    item: &IconResult,
    tex: Option<&TextureHandle>,
    selected: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(CARD_SIZE), Sense::click());
    let p = ui.painter();

    // Subtle transparency checkerboard background inside rounded tile.
    let inner = rect.shrink(2.0);
    p.rect_filled(inner, CornerRadius::same(14), CHECKER_B);
    let tile = 10.0;
    let clip = p.with_clip_rect(inner);
    let mut y = inner.top();
    let mut row = 0usize;
    while y < inner.bottom() {
        let mut x = inner.left();
        let mut col = 0usize;
        while x < inner.right() {
            if (row + col) % 2 == 0 {
                clip.rect_filled(
                    Rect::from_min_size(egui::pos2(x, y), Vec2::splat(tile)),
                    CornerRadius::ZERO,
                    CHECKER_A,
                );
            }
            x += tile;
            col += 1;
        }
        y += tile;
        row += 1;
    }

    if let Some(handle) = tex {
        let draw_rect = Rect::from_center_size(inner.center(), Vec2::splat(84.0));
        p.image(
            handle.id(),
            draw_rect,
            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        // Minimal shimmering dot while loading.
        p.circle_filled(inner.center(), 4.0, TEXT_MUTED);
    }

    let stroke = if selected {
        Stroke::new(2.2_f32, ACCENT)
    } else if resp.hovered() {
        Stroke::new(1.5_f32, SGDB_BLUE)
    } else {
        Stroke::new(1.0_f32, BORDER)
    };
    p.rect_stroke(inner, CornerRadius::same(14), stroke, egui::StrokeKind::Inside);

    let tip = format!("{}\n{}", item.title, item.source);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip)
}

fn load_png_tex(ctx: &egui::Context, id: &str, bytes: &[u8], max_px: u32) -> Option<TextureHandle> {
    let im = image::load_from_memory(bytes).ok()?;
    let rgba = im
        .resize(max_px, max_px, image::imageops::FilterType::Lanczos3)
        .into_rgba8();
    let (w, h) = rgba.dimensions();
    let ci = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
    Some(ctx.load_texture(id, ci, TextureOptions::LINEAR))
}

/// Transparent header icon button (just the crisp white logo; subtle hover circle & active dot).
fn icon_ghost_btn<F>(
    ui: &mut egui::Ui,
    size: f32,
    active: bool,
    hover_tint: Color32,
    tooltip: &str,
    paint_glyph: F,
) -> egui::Response
where
    F: FnOnce(&egui::Painter, Rect, bool),
{
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let hovered = resp.hovered() && ui.is_enabled();
    let p = ui.painter();
    if hovered {
        let bg = if hover_tint == DANGER {
            DANGER
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 26)
        };
        p.circle_filled(rect.center(), size * 0.5, bg);
    } else if active {
        p.circle_filled(rect.center(), size * 0.5, Color32::from_rgba_unmultiplied(255, 255, 255, 18));
    }
    paint_glyph(p, rect, hovered);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tooltip)
}

/// Circular pill button displaying an official embedded brand PNG logo with clean padding.
fn logo_circle_btn(
    ui: &mut egui::Ui,
    size: f32,
    fill: Color32,
    border: Color32,
    hover_border: Color32,
    tooltip: &str,
    tex: Option<&TextureHandle>,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let hovered = resp.hovered() && ui.is_enabled();
    let bg = if hovered {
        Color32::from_rgb(
            fill.r().saturating_add(16),
            fill.g().saturating_add(16),
            fill.b().saturating_add(16),
        )
    } else {
        fill
    };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same((size * 0.5) as u8), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same((size * 0.5) as u8),
        Stroke::new(if hovered || border == ACCENT { 1.4_f32 } else { 1.0_f32 }, if hovered { hover_border } else { border }),
        egui::StrokeKind::Inside,
    );
    if let Some(handle) = tex {
        let logo_rect = Rect::from_center_size(rect.center(), Vec2::splat(size * 0.72));
        p.image(
            handle.id(),
            logo_rect,
            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tooltip)
}

fn settings_card(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.label(RichText::new(title.to_ascii_uppercase()).small().strong().color(TEXT_MUTED));
            ui.add_space(6.0);
            body(ui);
        });
}

fn menu_action_row(
    ui: &mut egui::Ui,
    label: &str,
    fg: Color32,
    fill: Color32,
    draw_icon: impl FnOnce(&egui::Painter, Rect),
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(214.0, 34.0), Sense::click());
    let bg = if resp.hovered() {
        Color32::from_rgb(
            fill.r().saturating_add(14),
            fill.g().saturating_add(14),
            fill.b().saturating_add(14),
        )
    } else {
        fill
    };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(9), bg);
    let icon_rect = Rect::from_min_size(rect.min + Vec2::new(10.0, 7.0), Vec2::splat(20.0));
    draw_icon(p, icon_rect);
    p.text(
        rect.left_center() + Vec2::new(38.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.0),
        fg,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn pill_badge(ui: &mut egui::Ui, text: &str, bg: Color32, fg: Color32) {
    egui::Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().strong().color(fg));
        });
}

fn setting_toggle_row(
    ui: &mut egui::Ui,
    title: &str,
    desc: &str,
    value: &mut bool,
    ripples: &mut RippleManager,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new(title).strong().color(TEXT_PRIMARY));
            ui.label(RichText::new(desc).small().color(TEXT_SECONDARY));
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(44.0, 24.0), Sense::click());
            ripples.track(&resp, 12.0);
            if resp.clicked() {
                *value = !*value;
                changed = true;
            }
            let t = ui.ctx().animate_bool(resp.id, *value);
            let bg = Color32::from_rgb(
                (BG_INPUT.r() as f32 + (ACCENT.r() as f32 - BG_INPUT.r() as f32) * t) as u8,
                (BG_INPUT.g() as f32 + (ACCENT.g() as f32 - BG_INPUT.g() as f32) * t) as u8,
                (BG_INPUT.b() as f32 + (ACCENT.b() as f32 - BG_INPUT.b() as f32) * t) as u8,
            );
            let p = ui.painter();
            p.rect_filled(rect, CornerRadius::same(12), bg);
            p.rect_stroke(rect, CornerRadius::same(12), Stroke::new(1.0_f32, if *value { ACCENT_HOVER } else { BORDER_STRONG }), egui::StrokeKind::Inside);
            let knob_x = rect.left() + 12.0 + t * 20.0;
            p.circle_filled(egui::pos2(knob_x, rect.center().y), 8.5, Color32::WHITE);
        });
    });
    changed
}
