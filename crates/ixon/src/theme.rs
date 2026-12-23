//! Design tokens and visual theme for ixon (dark OLED slate-navy + electric violet).

use std::sync::Arc;

use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke, Style, Visuals};

const APP_FONT_OTF: &[u8] = include_bytes!("../../../assets/fonts/zarid-sans-medium.otf");

pub const BG_WINDOW: Color32 = Color32::from_rgb(0x12, 0x14, 0x1E);
pub const BG_SURFACE: Color32 = Color32::from_rgb(0x1A, 0x1D, 0x2B);
pub const BG_SURFACE_HOVER: Color32 = Color32::from_rgb(0x23, 0x27, 0x3A);
pub const BG_INPUT: Color32 = Color32::from_rgb(0x17, 0x1A, 0x26);
pub const BG_MENU: Color32 = Color32::from_rgb(0x16, 0x19, 0x26);

pub const BORDER: Color32 = Color32::from_rgb(0x29, 0x2E, 0x42);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(0x38, 0x3F, 0x5A);

pub const ACCENT: Color32 = Color32::from_rgb(0x7C, 0x5C, 0xFC);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0x90, 0x73, 0xFF);

pub const SUCCESS: Color32 = Color32::from_rgb(0x10, 0xB9, 0x81);
pub const SUCCESS_DARK: Color32 = Color32::from_rgb(0x06, 0x4E, 0x3B);
pub const SGDB_BLUE: Color32 = Color32::from_rgb(0x5F, 0xB4, 0xF0);
pub const DANGER: Color32 = Color32::from_rgb(0xEF, 0x44, 0x44);
pub const DANGER_BG: Color32 = Color32::from_rgb(0x2A, 0x18, 0x21);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xF8, 0xFA, 0xFC);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0x94, 0xA3, 0xB8);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x64, 0x74, 0x8B);

pub const CHECKER_A: Color32 = Color32::from_rgb(0x20, 0x24, 0x34);
pub const CHECKER_B: Color32 = Color32::from_rgb(0x18, 0x1B, 0x28);

pub fn apply_theme(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts
        .font_data
        .insert("zarid".to_owned(), Arc::new(FontData::from_static(APP_FONT_OTF)));
    if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
        prop.insert(0, "zarid".to_owned());
    }
    ctx.set_fonts(fonts);

    let mut visuals = Visuals::dark();
    visuals.window_fill = BG_WINDOW;
    visuals.panel_fill = BG_WINDOW;
    visuals.extreme_bg_color = BG_INPUT;
    visuals.faint_bg_color = BG_SURFACE;
    visuals.code_bg_color = BG_INPUT;
    visuals.window_corner_radius = CornerRadius::same(18);
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.menu_corner_radius = CornerRadius::same(14);
    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.hyperlink_color = SGDB_BLUE;

    visuals.widgets.noninteractive.bg_fill = BG_SURFACE;
    visuals.widgets.noninteractive.weak_bg_fill = BG_SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(10);

    visuals.widgets.inactive.bg_fill = BG_SURFACE;
    visuals.widgets.inactive.weak_bg_fill = BG_SURFACE;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(10);

    visuals.widgets.hovered.bg_fill = BG_SURFACE_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_SURFACE_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(10);

    visuals.widgets.active.bg_fill = ACCENT;
    visuals.widgets.active.weak_bg_fill = ACCENT;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_HOVER);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.active.corner_radius = CornerRadius::same(10);

    visuals.widgets.open.bg_fill = BG_SURFACE_HOVER;
    visuals.widgets.open.weak_bg_fill = BG_SURFACE_HOVER;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.open.corner_radius = CornerRadius::same(10);

    let mut style = Style {
        visuals,
        ..Style::default()
    };
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 7.0);
    style.spacing.window_margin = Margin::same(0);
    style.spacing.scroll.bar_width = 6.0;
    style.spacing.scroll.bar_inner_margin = 3.0;
    style.spacing.scroll.floating = true;

    use egui::TextStyle;
    style
        .text_styles
        .insert(TextStyle::Heading, FontId::proportional(27.0));
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(20.0));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(19.5));
    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(17.0));

    ctx.set_style(style);
}
