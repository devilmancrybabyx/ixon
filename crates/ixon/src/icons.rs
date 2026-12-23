//! Crisp procedural vector icons (no emojis, scales cleanly at any DPI).

use std::f32::consts::PI;

use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, Vec2};

use crate::theme::{SGDB_BLUE, SUCCESS};

/// Google multi-color 'G' brand emblem.
pub fn draw_google(p: &Painter, rect: Rect) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.36;
    let w = (r * 0.34).max(2.2);
    let draw_arc = |start_deg: f32, sweep_deg: f32, color: Color32| {
        let steps = 12;
        let pts: Vec<Pos2> = (0..=steps)
            .map(|i| {
                let a = (start_deg + sweep_deg * (i as f32 / steps as f32)).to_radians();
                Pos2::new(c.x + r * a.cos(), c.y + r * a.sin())
            })
            .collect();
        p.add(Shape::line(pts, Stroke::new(w, color)));
    };
    draw_arc(215.0, 95.0, Color32::from_rgb(0xEA, 0x43, 0x35)); // Red top
    draw_arc(125.0, 90.0, Color32::from_rgb(0xFB, 0xBC, 0x05)); // Yellow left
    draw_arc(35.0, 90.0, Color32::from_rgb(0x34, 0xA8, 0x53)); // Green bottom
    draw_arc(-2.0, 40.0, Color32::from_rgb(0x42, 0x85, 0xF4)); // Blue right
    p.line_segment(
        [Pos2::new(c.x, c.y), Pos2::new(c.x + r + w * 0.25, c.y)],
        Stroke::new(w, Color32::from_rgb(0x42, 0x85, 0xF4)),
    );
}

/// Icons8 emerald double-circle '8' emblem.
pub fn draw_icons8(p: &Painter, rect: Rect, active: bool) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let color = if active { Color32::WHITE } else { SUCCESS };
    let stroke = Stroke::new((s * 0.11).max(2.0), color);
    let top_r = s * 0.17;
    let bot_r = s * 0.20;
    p.circle_stroke(Pos2::new(c.x, c.y - s * 0.17), top_r, stroke);
    p.circle_stroke(Pos2::new(c.x, c.y + s * 0.17), bot_r, stroke);
}

/// SteamGridDB minimal 2×2 grid emblem in brand sky blue.
pub fn draw_sgdb(p: &Painter, rect: Rect, active: bool) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.56;
    let gap = s * 0.16;
    let cell = (s - gap) * 0.5;
    let base = Pos2::new(c.x - s * 0.5, c.y - s * 0.5);
    let primary = if active { Color32::WHITE } else { SGDB_BLUE };
    let muted = if active {
        Color32::from_rgba_unmultiplied(255, 255, 255, 190)
    } else {
        Color32::from_rgb(0x3B, 0x82, 0xB8)
    };
    let r = CornerRadius::same(2);
    p.rect_filled(Rect::from_min_size(base, Vec2::splat(cell)), r, primary);
    p.rect_filled(
        Rect::from_min_size(base + Vec2::new(cell + gap, 0.0), Vec2::splat(cell)),
        r,
        muted,
    );
    p.rect_filled(
        Rect::from_min_size(base + Vec2::new(0.0, cell + gap), Vec2::splat(cell)),
        r,
        muted,
    );
    p.rect_filled(
        Rect::from_min_size(base + Vec2::new(cell + gap, cell + gap), Vec2::splat(cell)),
        r,
        primary,
    );
}

/// Magnifying glass search icon.
pub fn draw_search(p: &Painter, rect: Rect, color: Color32) {
    let s = rect.width().min(rect.height());
    let c = rect.center() + Vec2::new(-s * 0.06, -s * 0.06);
    let r = s * 0.24;
    let stroke = Stroke::new((s * 0.11).max(1.8), color);
    p.circle_stroke(c, r, stroke);
    let d = r * 0.72;
    p.line_segment(
        [c + Vec2::new(d, d), c + Vec2::new(s * 0.36, s * 0.36)],
        stroke,
    );
}

/// Minimalist 6-tooth settings gear icon.
pub fn draw_gear(p: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let outer = s * 0.36;
    let inner = s * 0.26;
    let teeth = 6;
    let mut pts = Vec::with_capacity(teeth * 4);
    for i in 0..teeth {
        let a0 = (i as f32) * (2.0 * PI / teeth as f32);
        let step = 2.0 * PI / (teeth as f32 * 4.0);
        pts.push(Pos2::new(c.x + inner * (a0 - step).cos(), c.y + inner * (a0 - step).sin()));
        pts.push(Pos2::new(c.x + outer * a0.cos(), c.y + outer * a0.sin()));
        pts.push(Pos2::new(c.x + outer * (a0 + step).cos(), c.y + outer * (a0 + step).sin()));
        pts.push(Pos2::new(c.x + inner * (a0 + 2.0 * step).cos(), c.y + inner * (a0 + 2.0 * step).sin()));
    }
    let stroke = Stroke::new((s * 0.085).max(1.6), color);
    p.add(Shape::closed_line(pts, stroke));
    p.circle_stroke(c, s * 0.12, stroke);
}

/// Three-line hamburger menu icon.
pub fn draw_hamburger(p: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let half_w = s * 0.26;
    let dy = s * 0.19;
    let stroke = Stroke::new((s * 0.09).max(1.8), color);
    for off in [-dy, 0.0, dy] {
        p.line_segment(
            [Pos2::new(c.x - half_w, c.y + off), Pos2::new(c.x + half_w, c.y + off)],
            stroke,
        );
    }
}

/// Minimal X close icon.
pub fn draw_close(p: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let d = rect.width().min(rect.height()) * 0.22;
    let stroke = Stroke::new(2.0_f32, color);
    p.line_segment([c + Vec2::new(-d, -d), c + Vec2::new(d, d)], stroke);
    p.line_segment([c + Vec2::new(d, -d), c + Vec2::new(-d, d)], stroke);
}

/// Left or right chevron arrow.
pub fn draw_chevron(p: &Painter, rect: Rect, color: Color32, right: bool) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let dx = if right { s * 0.14 } else { -s * 0.14 };
    let dy = s * 0.22;
    let stroke = Stroke::new(2.0_f32, color);
    p.add(Shape::line(
        vec![
            c + Vec2::new(-dx, -dy),
            c + Vec2::new(dx, 0.0),
            c + Vec2::new(-dx, dy),
        ],
        stroke,
    ));
}

/// Minimalist folder glyph.
pub fn draw_folder(p: &Painter, rect: Rect, color: Color32) {
    let s = rect.width().min(rect.height());
    let min = rect.center() - Vec2::splat(s * 0.34);
    let pts = vec![
        min + Vec2::new(0.0, s * 0.14),
        min + Vec2::new(s * 0.26, s * 0.14),
        min + Vec2::new(s * 0.34, s * 0.24),
        min + Vec2::new(s * 0.68, s * 0.24),
        min + Vec2::new(s * 0.68, s * 0.56),
        min + Vec2::new(0.0, s * 0.56),
    ];
    p.add(Shape::closed_line(pts, Stroke::new(1.7_f32, color)));
}

/// Circular reset arrow icon.
pub fn draw_reset(p: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.26;
    let stroke = Stroke::new(1.7_f32, color);
    let steps = 14;
    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let a = (-30.0 + 290.0 * (i as f32 / steps as f32)).to_radians();
            Pos2::new(c.x + r * a.cos(), c.y + r * a.sin())
        })
        .collect();
    p.add(Shape::line(pts, stroke));
    let tip = Pos2::new(c.x + r * (-30.0f32).to_radians().cos(), c.y + r * (-30.0f32).to_radians().sin());
    p.line_segment([tip, tip + Vec2::new(0.0, -5.0)], stroke);
    p.line_segment([tip, tip + Vec2::new(-5.0, 0.0)], stroke);
}

/// Crisp brand app emblem badge used inside headers and settings.
pub fn draw_app_badge(p: &Painter, rect: Rect) {
    p.rect_filled(rect, CornerRadius::same(8), Color32::from_rgb(0x7C, 0x5C, 0xFC));
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let stroke = Stroke::new((s * 0.08).max(1.5), Color32::WHITE);
    let r = s * 0.24;
    p.rect_stroke(
        Rect::from_center_size(c, Vec2::splat(r * 2.0)),
        CornerRadius::same(4),
        stroke,
        egui::StrokeKind::Inside,
    );
    p.circle_filled(c, s * 0.09, Color32::WHITE);
}
