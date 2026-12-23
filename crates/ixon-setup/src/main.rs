#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod install;

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;
use std::time::Instant;

use anyhow::Result;
use egui::{
    Align, Color32, CornerRadius, FontId, Layout, Margin, Pos2, Rect, RichText, ScrollArea, Sense,
    Stroke, Vec2, ViewportCommand,
};
use ixon_core::legal;

use crate::install::InstallOptions;

const APP_ICON_PNG: &[u8] = include_bytes!("../../../assets/app_icon.png");
const APP_FONT_OTF: &[u8] = include_bytes!("../../../assets/fonts/zarid-sans-medium.otf");

const BG_WINDOW: Color32 = Color32::from_rgb(0x12, 0x14, 0x1E);
const BG_SURFACE: Color32 = Color32::from_rgb(0x1A, 0x1D, 0x2B);
const BG_INPUT: Color32 = Color32::from_rgb(0x16, 0x19, 0x25);
const BORDER: Color32 = Color32::from_rgb(0x2A, 0x2F, 0x45);
const ACCENT: Color32 = Color32::from_rgb(0x7C, 0x5C, 0xFC);
const ACCENT_HOVER: Color32 = Color32::from_rgb(0x90, 0x73, 0xFF);
const SUCCESS: Color32 = Color32::from_rgb(0x10, 0xB9, 0x81);
const DANGER: Color32 = Color32::from_rgb(0xEF, 0x44, 0x44);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xF8, 0xFA, 0xFC);
const TEXT_SECONDARY: Color32 = Color32::from_rgb(0x94, 0xA3, 0xB8);
const TEXT_MUTED: Color32 = Color32::from_rgb(0x64, 0x74, 0x8B);

#[derive(Clone, PartialEq, Eq)]
enum Step {
    Legal,
    Options,
    Installing,
    Done,
    Failed(String),
}

struct Ripple {
    rect: Rect,
    origin: Pos2,
    started: Instant,
}

enum ProgressMsg {
    Update(String, f32),
    Done(Result<PathBuf, String>),
}

struct SetupApp {
    step: Step,
    accepted_legal: bool,
    opts: InstallOptions,
    install_dir_text: String,
    progress: f32,
    status_text: String,
    launch_after: bool,
    installed_exe: Option<PathBuf>,
    rx: Option<Receiver<ProgressMsg>>,
    ripples: Vec<Ripple>,
    app_icon_tex: Option<egui::TextureHandle>,
}

impl SetupApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "zarid".to_owned(),
            Arc::new(egui::FontData::from_static(APP_FONT_OTF)),
        );
        if let Some(prop) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            prop.insert(0, "zarid".to_owned());
        }
        cc.egui_ctx.set_fonts(fonts);

        let mut visuals = egui::Visuals::dark();
        visuals.window_fill = BG_WINDOW;
        visuals.panel_fill = BG_WINDOW;
        visuals.selection.bg_fill = ACCENT;
        visuals.widgets.inactive.bg_fill = BG_SURFACE;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
        visuals.widgets.inactive.corner_radius = CornerRadius::same(10);
        let mut style = egui::Style {
            visuals,
            ..egui::Style::default()
        };
        style.text_styles.insert(egui::TextStyle::Heading, FontId::proportional(25.0));
        style.text_styles.insert(egui::TextStyle::Body, FontId::proportional(19.0));
        style.text_styles.insert(egui::TextStyle::Button, FontId::proportional(18.5));
        style.text_styles.insert(egui::TextStyle::Small, FontId::proportional(16.0));
        cc.egui_ctx.set_style(style);

        let app_icon_tex = image::load_from_memory(APP_ICON_PNG).ok().map(|im| {
            let rgba = im.resize_exact(64, 64, image::imageops::FilterType::Lanczos3).into_rgba8();
            let ci = egui::ColorImage::from_rgba_unmultiplied([64, 64], rgba.as_raw());
            cc.egui_ctx.load_texture("setup_app_icon", ci, egui::TextureOptions::LINEAR)
        });

        let opts = InstallOptions::default();
        Self {
            step: Step::Legal,
            accepted_legal: false,
            install_dir_text: opts.install_dir.to_string_lossy().into_owned(),
            opts,
            progress: 0.0,
            status_text: "Starting installer...".to_owned(),
            launch_after: true,
            installed_exe: None,
            rx: None,
            ripples: Vec::new(),
            app_icon_tex,
        }
    }

    fn track_ripple(&mut self, resp: &egui::Response) {
        if resp.clicked() {
            let origin = resp
                .interact_pointer_pos()
                .unwrap_or_else(|| resp.rect.center());
            self.ripples.push(Ripple {
                rect: resp.rect,
                origin,
                started: Instant::now(),
            });
        }
    }

    fn start_install(&mut self, ctx: &egui::Context) {
        self.opts.install_dir = PathBuf::from(self.install_dir_text.trim());
        self.step = Step::Installing;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let opts = self.opts.clone();
        let egui_ctx = ctx.clone();

        thread::spawn(move || {
            let res = install::perform_install(&opts, |msg, pct| {
                let _ = tx.send(ProgressMsg::Update(msg.to_owned(), pct));
                egui_ctx.request_repaint();
            })
            .map_err(|e| format!("{e:#}"));
            let _ = tx.send(ProgressMsg::Done(res));
            egui_ctx.request_repaint();
        });
    }
}

impl eframe::App for SetupApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::TRANSPARENT.to_array()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(rx) = &self.rx {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    ProgressMsg::Update(text, pct) => {
                        self.status_text = text;
                        self.progress = pct;
                    }
                    ProgressMsg::Done(Ok(exe)) => {
                        self.installed_exe = Some(exe);
                        self.progress = 1.0;
                        self.step = Step::Done;
                    }
                    ProgressMsg::Done(Err(err)) => {
                        self.step = Step::Failed(err);
                    }
                }
            }
        }

        let card = egui::Frame::new()
            .fill(BG_WINDOW)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(Margin::same(22));

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.inner_margin(Margin::same(4)))
            .show(ctx, |ui| {
                card.show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    // Draggable title bar.
                    let (bar, drag) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::drag());
                    if drag.drag_started() {
                        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                    let mut left = ui.new_child(egui::UiBuilder::new().max_rect(bar).layout(Layout::left_to_right(Align::Center)));
                    let (badge, _) = left.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                    if let Some(tex) = &self.app_icon_tex {
                        left.painter().image(
                            tex.id(),
                            badge,
                            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }
                    left.add_space(8.0);
                    left.label(RichText::new("ixon Setup").strong().size(23.0).color(TEXT_PRIMARY));
                    left.label(RichText::new(format!("v{}", env!("CARGO_PKG_VERSION"))).small().color(TEXT_MUTED));

                    let mut right = ui.new_child(egui::UiBuilder::new().max_rect(bar).layout(Layout::right_to_left(Align::Center)));
                    let close_btn = right.add(
                        egui::Button::new(RichText::new("X").strong().color(DANGER))
                            .fill(BG_SURFACE)
                            .min_size(Vec2::splat(28.0))
                            .corner_radius(CornerRadius::same(14)),
                    );
                    self.track_ripple(&close_btn);
                    if close_btn.clicked() {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }

                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(12.0);

                    match self.step.clone() {
                        Step::Legal => {
                            ui.label(RichText::new(legal::LEGAL_DISCLAIMER_TITLE).strong().size(22.0).color(TEXT_PRIMARY));
                            ui.label(RichText::new("Please review and accept before continuing.").small().color(TEXT_SECONDARY));
                            ui.add_space(10.0);
                            egui::Frame::new()
                                .fill(BG_INPUT)
                                .stroke(Stroke::new(1.0_f32, BORDER))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::same(12))
                                .show(ui, |ui| {
                                    ScrollArea::vertical().max_height(250.0).show(ui, |ui| {
                                        ui.label(RichText::new(legal::LEGAL_DISCLAIMER_TEXT).size(17.5).color(TEXT_SECONDARY));
                                    });
                                });
                            ui.add_space(12.0);
                            let chk = ui.checkbox(
                                &mut self.accepted_legal,
                                RichText::new("I have read and accept the Legal Disclaimer, Copyright Notice, and Terms").color(TEXT_PRIMARY),
                            );
                            self.track_ripple(&chk);
                            ui.add_space(12.0);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let next = ui.add_enabled(
                                    self.accepted_legal,
                                    egui::Button::new(RichText::new("Continue").strong().color(Color32::WHITE))
                                        .fill(if self.accepted_legal { ACCENT } else { BG_SURFACE })
                                        .min_size(Vec2::new(120.0, 34.0))
                                        .corner_radius(CornerRadius::same(10)),
                                );
                                self.track_ripple(&next);
                                if next.clicked() {
                                    self.step = Step::Options;
                                }
                                let cancel = ui.button("Cancel");
                                self.track_ripple(&cancel);
                                if cancel.clicked() {
                                    ctx.send_viewport_cmd(ViewportCommand::Close);
                                }
                            });
                        }
                        Step::Options => {
                            ui.label(RichText::new("Installation Options").strong().size(22.0).color(TEXT_PRIMARY));
                            ui.label(RichText::new("Installed to your C: drive for the fastest launch times.").small().color(TEXT_SECONDARY));
                            ui.add_space(12.0);

                            egui::Frame::new()
                                .fill(BG_SURFACE)
                                .stroke(Stroke::new(1.0_f32, BORDER))
                                .corner_radius(CornerRadius::same(12))
                                .inner_margin(Margin::same(14))
                                .show(ui, |ui| {
                                    ui.label(RichText::new("INSTALL LOCATION").small().strong().color(TEXT_MUTED));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.install_dir_text)
                                            .desired_width(f32::INFINITY),
                                    );
                                    ui.add_space(12.0);
                                    let c1 = ui.checkbox(&mut self.opts.context_menu, "Add \"Change Icon\" to Windows Explorer context menu");
                                    let c2 = ui.checkbox(&mut self.opts.full_admin, "Grant Full Administrator access (~ RUNASADMIN & UAC shield)");
                                    let c3 = ui.checkbox(&mut self.opts.start_with_windows, "Start ixon quietly with Windows (system tray)");
                                    let c4 = ui.checkbox(&mut self.opts.create_shortcuts, "Create Start Menu and Desktop shortcuts");
                                    for c in [&c1, &c2, &c3, &c4] {
                                        self.track_ripple(c);
                                    }
                                });

                            ui.add_space(18.0);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let inst = ui.add(
                                    egui::Button::new(RichText::new("Install Now").strong().color(Color32::WHITE))
                                        .fill(ACCENT)
                                        .stroke(Stroke::new(1.0_f32, ACCENT_HOVER))
                                        .min_size(Vec2::new(132.0, 36.0))
                                        .corner_radius(CornerRadius::same(10)),
                                );
                                self.track_ripple(&inst);
                                if inst.clicked() {
                                    self.start_install(ctx);
                                }
                                let back = ui.button("Back");
                                self.track_ripple(&back);
                                if back.clicked() {
                                    self.step = Step::Legal;
                                }
                            });
                        }
                        Step::Installing => {
                            ui.add_space(60.0);
                            ui.vertical_centered(|ui| {
                                ui.label(RichText::new("Installing ixon...").strong().size(25.0).color(TEXT_PRIMARY));
                                ui.add_space(8.0);
                                ui.label(RichText::new(&self.status_text).color(TEXT_SECONDARY));
                                ui.add_space(18.0);
                                ui.add(egui::ProgressBar::new(self.progress).desired_width(420.0).fill(ACCENT));
                            });
                        }
                        Step::Done => {
                            ui.add_space(36.0);
                            ui.vertical_centered(|ui| {
                                let (cr, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
                                ui.painter().circle_filled(cr.center(), 30.0, SUCCESS);
                                let c = cr.center();
                                let stroke = Stroke::new(4.0_f32, Color32::WHITE);
                                ui.painter().line_segment([c + Vec2::new(-12.0, 0.0), c + Vec2::new(-3.0, 9.0)], stroke);
                                ui.painter().line_segment([c + Vec2::new(-3.0, 9.0), c + Vec2::new(13.0, -9.0)], stroke);
                                ui.add_space(14.0);
                                ui.label(RichText::new("ixon is installed").strong().size(26.0).color(TEXT_PRIMARY));
                                ui.label(RichText::new("Right-click any folder, shortcut, or file and choose \"Change Icon\".").color(TEXT_SECONDARY));
                                ui.add_space(18.0);
                                ui.checkbox(&mut self.launch_after, "Launch ixon now");
                                ui.add_space(18.0);
                                let fin = ui.add(
                                    egui::Button::new(RichText::new("Finish").strong().color(Color32::WHITE))
                                        .fill(ACCENT)
                                        .min_size(Vec2::new(132.0, 36.0))
                                        .corner_radius(CornerRadius::same(10)),
                                );
                                self.track_ripple(&fin);
                                if fin.clicked() {
                                    if self.launch_after
                                        && let Some(exe) = &self.installed_exe
                                    {
                                        let _ = std::process::Command::new(exe).spawn();
                                    }
                                    ctx.send_viewport_cmd(ViewportCommand::Close);
                                }
                            });
                        }
                        Step::Failed(err) => {
                            ui.add_space(40.0);
                            ui.vertical_centered(|ui| {
                                ui.label(RichText::new("Installation Failed").strong().size(25.0).color(DANGER));
                                ui.add_space(8.0);
                                ui.label(RichText::new(err).font(FontId::proportional(18.5)).color(TEXT_SECONDARY));
                                ui.add_space(18.0);
                                let close = ui.button("Close");
                                self.track_ripple(&close);
                                if close.clicked() {
                                    ctx.send_viewport_cmd(ViewportCommand::Close);
                                }
                            });
                        }
                    }
                });
            });

        // Paint white 20% opacity click-drop ripples.
        if !self.ripples.is_empty() {
            let now = Instant::now();
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("setup_ripples"),
            ));
            self.ripples.retain(|r| {
                let t = now.duration_since(r.started).as_secs_f32() / 0.28;
                if t >= 1.0 {
                    return false;
                }
                let ease = 1.0 - (1.0 - t).powi(3);
                let max_r = (r.rect.width().hypot(r.rect.height())) * 0.9;
                let alpha = (51.0 * (1.0 - ease * ease)).round().clamp(0.0, 51.0) as u8;
                painter.with_clip_rect(r.rect.expand(1.0)).circle_filled(
                    r.origin,
                    max_r * ease,
                    Color32::from_rgba_unmultiplied(255, 255, 255, alpha),
                );
                true
            });
            if !self.ripples.is_empty() {
                ctx.request_repaint();
            }
        }
    }
}

fn load_icon() -> egui::IconData {
    let img = image::load_from_memory(APP_ICON_PNG)
        .map(|i| i.into_rgba8())
        .unwrap_or_else(|_| image::RgbaImage::from_pixel(32, 32, image::Rgba([124, 92, 252, 255])));
    let (width, height) = img.dimensions();
    egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    }
}

fn main() -> Result<()> {
    // SAFETY: static NUL-terminated UTF-16 literal.
    let _ = unsafe {
        windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(windows::core::w!(
            "devilmancrybabyx.ixon.setup"
        ))
    };
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--uninstall") {
        install::perform_uninstall()?;
        return Ok(());
    }
    if args.iter().any(|a| a == "--install-silent") {
        let _ = install::perform_install(&InstallOptions::default(), |_, _| {})?;
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("ixon Setup")
            .with_inner_size([640.0, 520.0])
            .with_resizable(false)
            .with_decorations(false)
            .with_transparent(true)
            .with_taskbar(true)
            .with_icon(Arc::new(load_icon())),
        centered: true,
        ..Default::default()
    };
    eframe::run_native("ixon Setup", options, Box::new(|cc| Ok(Box::new(SetupApp::new(cc)))))
        .map_err(|e| anyhow::anyhow!("installer UI error: {e}"))?;
    Ok(())
}
