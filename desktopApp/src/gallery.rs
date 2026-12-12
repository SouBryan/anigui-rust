//! Luzes animadas do fundo TWICE escuro.

use eframe::egui::{self, Color32, pos2, vec2};

use crate::theme::{APRICOT, NEON_HOVER, PRIMARY};

pub fn lights(p: &egui::Painter, rect: egui::Rect) {
    let t = p.ctx().input(|i| i.time) as f32;
    let mut fade = egui::Mesh::default();
    let top = rect.bottom() - rect.height() * 0.32;
    for x in [rect.left(), rect.right()] {
        fade.colored_vertex(pos2(x, top), Color32::TRANSPARENT);
        fade.colored_vertex(
            pos2(x, rect.bottom()),
            Color32::from_rgba_unmultiplied(255, 46, 136, 33),
        );
    }
    fade.add_triangle(0, 1, 2);
    fade.add_triangle(1, 2, 3);
    p.add(fade);
    for (step, offset, color, period) in [
        (vec2(19.8, 19.8), vec2(10.0, 7.0), PRIMARY(), 4.3),
        (vec2(54.9, 42.3), vec2(17.0, 26.0), APRICOT, 2.9),
        (vec2(80.1, 65.7), vec2(37.0, 24.0), NEON_HOVER, 12.0),
    ] {
        let alpha = 0.34 + 0.10 * (t * std::f32::consts::PI / period).cos();
        let mut y = rect.top() + offset.y;
        while y < rect.bottom() {
            let mut x = rect.left() + offset.x;
            while x < rect.right() {
                let mut opacity = alpha;
                if color == NEON_HOVER {
                    let wave = (t / period).fract() * 1.6 - 0.3;
                    opacity *= (1.0
                        - (((x - rect.left() + y * 0.16) / rect.width() - wave) * 4.0).abs())
                    .max(0.0);
                }
                if opacity > 0.01 {
                    if color != PRIMARY() {
                        p.circle_filled(pos2(x, y), 2.4, color.gamma_multiply(opacity * 0.22));
                    }
                    p.circle_filled(
                        pos2(x, y),
                        if color == PRIMARY() { 1.0 } else { 1.35 },
                        color.gamma_multiply(opacity),
                    );
                }
                x += step.x;
            }
            y += step.y;
        }
    }
    p.ctx()
        .request_repaint_after(std::time::Duration::from_millis(66));
}
