//! Click ripple drop animation (white 20% opacity wave) and animated success checkmark.

use std::time::Instant;

use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Stroke, Vec2};

use crate::theme::{SUCCESS, TEXT_PRIMARY};

const RIPPLE_DURATION_SECS: f32 = 0.28;
const SUCCESS_DURATION_SECS: f32 = 0.62;

struct Ripple {
    rect: Rect,
    origin: Pos2,
    radius: f32,
    started: Instant,
}

/// Manages tactile white 20%-opacity expanding click-drop ripples across all controls.
#[derive(Default)]
pub struct RippleManager {
    ripples: Vec<Ripple>,
}

impl RippleManager {
    /// Triggers a new click-drop ripple clipped to `rect`, originating at `origin`.
    pub fn spawn(&mut self, rect: Rect, origin: Pos2, corner_radius: f32) {
        let clamped = Pos2::new(
            origin.x.clamp(rect.left(), rect.right()),
            origin.y.clamp(rect.top(), rect.bottom()),
        );
        self.ripples.push(Ripple {
            rect,
            origin: clamped,
            radius: corner_radius,
            started: Instant::now(),
        });
    }

    /// Convenience helper: spawns a ripple if `response` was clicked this frame.
    pub fn track(&mut self, response: &egui::Response, corner_radius: f32) {
        if response.clicked() {
            let pos = response
                .interact_pointer_pos()
                .unwrap_or_else(|| response.rect.center());
            self.spawn(response.rect, pos, corner_radius);
        }
    }

    /// Draws all active ripples on top of the UI layer and requests repaints while animating.
    pub fn paint(&mut self, ctx: &egui::Context) {
        if self.ripples.is_empty() {
            return;
        }
        let now = Instant::now();
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("ixon_click_ripples"),
        ));

        self.ripples.retain(|r| {
            let t = now.duration_since(r.started).as_secs_f32() / RIPPLE_DURATION_SECS;
            if t >= 1.0 {
                return false;
            }
            let ease = 1.0 - (1.0 - t).powi(3);
            let max_dx = (r.origin.x - r.rect.left()).max(r.rect.right() - r.origin.x);
            let max_dy = (r.origin.y - r.rect.top()).max(r.rect.bottom() - r.origin.y);
            let max_radius = (max_dx * max_dx + max_dy * max_dy).sqrt() + 4.0;
            let cur_radius = max_radius * ease;

            // Starts at exact white 20% opacity (alpha 51) and dissolves smoothly.
            let alpha = (51.0 * (1.0 - ease * ease)).round().clamp(0.0, 51.0) as u8;
            let clipped = painter.with_clip_rect(r.rect.expand(1.0));
            clipped.circle_filled(r.origin, cur_radius, Color32::from_rgba_unmultiplied(255, 255, 255, alpha));

            // Subtle white sheen across the clicked button face (fades quickly).
            let sheen_alpha = (38.0 * (1.0 - t)).round().clamp(0.0, 38.0) as u8;
            clipped.rect_filled(
                r.rect,
                CornerRadius::same(r.radius.clamp(0.0, 255.0) as u8),
                Color32::from_rgba_unmultiplied(255, 255, 255, sheen_alpha),
            );
            true
        });

        if !self.ripples.is_empty() {
            ctx.request_repaint();
        }
    }
}

/// Full-card animated green circle + checkmark overlay played after applying an icon.
#[derive(Default)]
pub struct SuccessOverlay {
    started: Option<Instant>,
    close_on_finish: bool,
}

impl SuccessOverlay {
    pub fn play(&mut self, close_on_finish: bool) {
        self.started = Some(Instant::now());
        self.close_on_finish = close_on_finish;
    }

    /// Returns `true` on the frame the animation finishes and requests auto-close.
    pub fn paint(&mut self, ctx: &egui::Context, card_rect: Rect) -> bool {
        let Some(started) = self.started else {
            return false;
        };
        let elapsed = started.elapsed().as_secs_f32();
        let t = (elapsed / SUCCESS_DURATION_SECS).clamp(0.0, 1.0);

        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("ixon_success_overlay"),
        ));
        paint_checkmark(&painter, card_rect, t);

        if elapsed >= SUCCESS_DURATION_SECS + 0.16 {
            let should_close = self.close_on_finish;
            self.started = None;
            return should_close;
        }
        ctx.request_repaint();
        false
    }
}

fn paint_checkmark(painter: &Painter, rect: Rect, t: f32) {
    let bg_alpha = (160.0 * (t * 2.2).min(1.0)) as u8;
    painter.rect_filled(
        rect,
        CornerRadius::same(18),
        Color32::from_rgba_unmultiplied(18, 20, 30, bg_alpha),
    );

    let center = rect.center();
    let circle_t = (t / 0.42).min(1.0);
    let overshoot = if circle_t < 1.0 {
        1.0 + 0.14 * (1.0 - circle_t) * (circle_t * std::f32::consts::PI).sin()
    } else {
        1.0
    };
    let r = 38.0 * ease_out_cubic(circle_t) * overshoot;

    if r > 1.0 {
        painter.circle_filled(
            center,
            r * 1.45,
            Color32::from_rgba_unmultiplied(16, 185, 129, (72.0 * circle_t) as u8),
        );
        painter.circle_filled(center, r, SUCCESS);
    }

    if t > 0.28 {
        let tick_t = ((t - 0.28) / 0.56).min(1.0);
        let p1 = center + Vec2::new(-15.0, -1.0);
        let p2 = center + Vec2::new(-4.0, 11.0);
        let p3 = center + Vec2::new(17.0, -10.0);
        let stroke = Stroke::new(4.2_f32, TEXT_PRIMARY);

        let seg1 = (tick_t / 0.42).min(1.0);
        let m1 = p1.lerp(p2, seg1);
        painter.line_segment([p1, m1], stroke);
        if tick_t > 0.42 {
            let seg2 = ((tick_t - 0.42) / 0.58).min(1.0);
            let m2 = p2.lerp(p3, seg2);
            painter.line_segment([p2, m2], stroke);
        }
    }

    if t > 0.50 {
        let alpha = (255.0 * ((t - 0.50) / 0.4).min(1.0)) as u8;
        painter.text(
            center + Vec2::new(0.0, r + 22.0),
            egui::Align2::CENTER_CENTER,
            "Applied",
            egui::FontId::proportional(22.5),
            Color32::from_rgba_unmultiplied(248, 250, 252, alpha),
        );
    }
}

fn ease_out_cubic(x: f32) -> f32 {
    1.0 - (1.0 - x).powi(3)
}
