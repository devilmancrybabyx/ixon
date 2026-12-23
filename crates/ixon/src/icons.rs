//! Crisp procedural white UI vector icons (provider logos & app icon are embedded PNGs).

use std::f32::consts::PI;

use egui::{Color32, Pos2, Rect, Shape, Stroke, Vec2};

/// Crisp centered magnifying glass icon (well padded inside button).
pub fn draw_search(p: &Painter, rect: Rect, color: Color32) {
    let s = rect.width().min(rect.height());
    let c = rect.center() + Vec2::new(-s * 0.06, -s * 0.06);
    let r = s * 0.19;
    let stroke = Stroke::new(1.9_f32, color);
    p.circle_stroke(c, r, stroke);
    let d = r * 0.72;
    p.line_segment(
        [c + Vec2::new(d, d), c + Vec2::new(s * 0.25, s * 0.25)],
        stroke,
    );
}

/// Minimalist white history clock/counter-clockwise arrow icon.
pub fn draw_history(p: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let r = s * 0.27;
    let stroke = Stroke::new(1.8_f32, color);

    // Open arc from -145° around to +155°.
    let steps = 16;
    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let a = (-145.0_f32 + 300.0_f32 * (i as f32 / steps as f32)).to_radians();
            Pos2::new(c.x + r * a.cos(), c.y + r * a.sin())
        })
        .collect();
    p.add(Shape::line(pts, stroke));

    // Tiny arrow head at start of arc (top-left).
    let a0 = (-145.0_f32).to_radians();
    let tip = Pos2::new(c.x + r * a0.cos(), c.y + r * a0.sin());
    p.line_segment([tip, tip + Vec2::new(0.0, -4.5)], stroke);
    p.line_segment([tip, tip + Vec2::new(4.5, 0.2)], stroke);

    // Clock hands.
    p.line_segment([c, c + Vec2::new(0.0, -r * 0.56)], stroke);
    p.line_segment([c, c + Vec2::new(r * 0.42, r * 0.22)], stroke);
}

/// Minimalist 6-tooth settings gear icon.
pub fn draw_gear(p: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let outer = s * 0.31;
    let inner = s * 0.22;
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
    let stroke = Stroke::new(1.7_f32, color);
    p.add(Shape::closed_line(pts, stroke));
    p.circle_stroke(c, s * 0.10, stroke);
}

/// Sleek 3-line hamburger menu icon.
pub fn draw_hamburger(p: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let half_w = s * 0.24;
    let dy = s * 0.17;
    let stroke = Stroke::new(1.8_f32, color);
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
    let d = rect.width().min(rect.height()) * 0.19;
    let stroke = Stroke::new(1.9_f32, color);
    p.line_segment([c + Vec2::new(-d, -d), c + Vec2::new(d, d)], stroke);
    p.line_segment([c + Vec2::new(d, -d), c + Vec2::new(-d, d)], stroke);
}

/// Left or right chevron arrow.
pub fn draw_chevron(p: &Painter, rect: Rect, color: Color32, right: bool) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let dx = if right { s * 0.12 } else { -s * 0.12 };
    let dy = s * 0.19;
    let stroke = Stroke::new(1.9_f32, color);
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

/// Image / local icon file glyph.
pub fn draw_image_file(p: &Painter, rect: Rect, color: Color32) {
    let s = rect.width().min(rect.height());
    let r = Rect::from_center_size(rect.center(), Vec2::new(s * 0.64, s * 0.52));
    let stroke = Stroke::new(1.6_f32, color);
    p.rect_stroke(r, egui::CornerRadius::same(3), stroke, egui::StrokeKind::Inside);
    p.circle_filled(r.min + Vec2::new(r.width() * 0.28, r.height() * 0.32), 1.6, color);
    let pts = vec![
        r.left_bottom() + Vec2::new(2.0, -2.0),
        r.left_bottom() + Vec2::new(r.width() * 0.38, -r.height() * 0.42),
        r.left_bottom() + Vec2::new(r.width() * 0.62, -r.height() * 0.20),
        r.left_bottom() + Vec2::new(r.width() * 0.80, -r.height() * 0.48),
        r.right_bottom() + Vec2::new(-2.0, -2.0),
    ];
    p.add(Shape::line(pts, stroke));
}

/// Circular reset arrow icon.
pub fn draw_reset(p: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.25;
    let stroke = Stroke::new(1.7_f32, color);
    let steps = 14;
    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let a = (-30.0_f32 + 290.0_f32 * (i as f32 / steps as f32)).to_radians();
            Pos2::new(c.x + r * a.cos(), c.y + r * a.sin())
        })
        .collect();
    p.add(Shape::line(pts, stroke));
    let tip = Pos2::new(
        c.x + r * (-30.0_f32).to_radians().cos(),
        c.y + r * (-30.0_f32).to_radians().sin(),
    );
    p.line_segment([tip, tip + Vec2::new(0.0, -4.5)], stroke);
    p.line_segment([tip, tip + Vec2::new(-4.5, 0.0)], stroke);
}

use egui::Painter;
