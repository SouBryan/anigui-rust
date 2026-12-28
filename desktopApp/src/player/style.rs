//! Cores e desenhos próprios do player.

use crate::ui::icons;
use crate::ui::icons::Icon;
use crate::ui::theme::PRIMARY;
use eframe::egui;
use eframe::egui::{Color32, Pos2, Rect, vec2};

/// Cores do player na paleta do app (DESIGN.md): o acento é o mesmo vermelho do resto da
/// interface e o trilho usa os cinzas de borda/texto. O player fica sempre sobre o vídeo, então
/// esses tons não seguem o tema claro.
pub(crate) fn player_accent() -> Color32 {
    PRIMARY()
}

pub(crate) fn player_track() -> Color32 {
    Color32::from_rgb(0x27, 0x27, 0x2a)
}

pub(crate) fn player_buffer() -> Color32 {
    Color32::from_rgb(0x71, 0x71, 0x7a)
}

pub(crate) fn player_panel() -> Color32 {
    Color32::from_rgb(0x12, 0x12, 0x15)
}

pub(crate) fn player_panel_border() -> Color32 {
    Color32::from_rgb(0x27, 0x27, 0x2a)
}

/// Degradê vertical de duas cores (topo do vídeo e base do player).
pub(crate) fn vgradient(p: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let uv = egui::Pos2::ZERO;
    let v = |pos: Pos2, color: Color32| egui::epaint::Vertex { pos, uv, color };
    let mut mesh = egui::Mesh::default();
    mesh.vertices.push(v(rect.left_top(), top));
    mesh.vertices.push(v(rect.right_top(), top));
    mesh.vertices.push(v(rect.right_bottom(), bottom));
    mesh.vertices.push(v(rect.left_bottom(), bottom));
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    p.add(egui::Shape::mesh(mesh));
}

pub(crate) fn player_icon(p: &egui::Painter, rect: Rect, icon: Icon, color: Color32, size: f32) {
    icons::draw(
        p,
        Rect::from_center_size(rect.center(), vec2(size, size)),
        icon,
        color,
        2.0,
    );
}
