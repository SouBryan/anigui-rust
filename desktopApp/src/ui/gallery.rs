//! Luzes animadas do fundo TWICE escuro.

use crate::ui::theme::{APRICOT, BACKGROUND, NEON_HOVER, PRIMARY};
use crate::ui::{gallery, theme};
use eframe::egui::{self, Color32, pos2, vec2};
use eframe::egui::{CornerRadius, Rect};

fn lights(p: &egui::Painter, rect: egui::Rect) {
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

/// Brilho em volta de um retângulo, no TWICE escuro.
pub(crate) fn twice_glow(
    p: &egui::Painter,
    rect: Rect,
    radius: CornerRadius,
    color: Color32,
    blur: u8,
) {
    let shadow = egui::epaint::Shadow {
        blur,
        color: color.gamma_multiply(0.6),
        ..Default::default()
    };
    p.add(shadow.as_shape(rect, radius));
}

/// Fundo do tema TWICE.
pub(crate) fn paint_twice_background(p: &egui::Painter, rect: Rect) {
    let clipped = p.with_clip_rect(p.clip_rect().intersect(rect));
    clipped.rect_filled(rect, CornerRadius::ZERO, BACKGROUND());
    if theme::is_twice_dark() {
        // Os dois gradientes radiais da galeria, com transparência a 70% do raio.
        for (x, y, w, h, color, alpha) in [
            (0.5, -0.06, 0.70, 0.45, PRIMARY(), 0x33),
            (1.0, 0.40, 0.50, 0.35, theme::APRICOT, 0x0f),
        ] {
            let mut mesh = egui::Mesh::default();
            let center = rect.min + vec2(x * rect.width(), y * rect.height());
            mesh.colored_vertex(center, color.gamma_multiply(alpha as f32 / 255.0));
            for i in 0..64 {
                let angle = std::f32::consts::TAU * i as f32 / 64.0;
                let radius = vec2(
                    w * rect.width() * angle.cos(),
                    h * rect.height() * angle.sin(),
                );
                mesh.colored_vertex(center + radius * 0.7, Color32::TRANSPARENT);
                mesh.add_triangle(0, i + 1, (i + 1) % 64 + 1);
            }
            clipped.add(mesh);
        }
        gallery::lights(&clipped, rect);
        return;
    }
    let dot = Color32::from_rgba_unmultiplied(0xff, 0x5f, 0xa2, 56);
    let step = 22.0;
    let mut y = rect.top() + 11.0;
    while y < rect.bottom() {
        let mut x = rect.left() + 11.0;
        while x < rect.right() {
            clipped.circle_filled(pos2(x, y), 1.2, dot);
            x += step;
        }
        y += step;
    }
}
