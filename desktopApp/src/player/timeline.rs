//! Linha do tempo do player, com capítulos e o trecho já baixado.

use crate::app::App;
use crate::player::controls::{BarView, PlayerAction};
use crate::player::style::{player_accent, player_buffer, player_track};
use crate::ui::format::mmss;
use crate::ui::kit::{text, text_width_p};
use crate::ui::theme::{WHITE, font};
use eframe::egui;
use eframe::egui::{Color32, CornerRadius, Rect, Sense, Stroke, pos2, vec2};

impl App {
    /// Linha do tempo: trilho de 4 px (laranja = tocado, cinza claro = em cache, cinza = resto),
    /// bolinha só com o mouse em cima, e clique/arraste busca.
    pub(crate) fn player_timeline(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        view: &BarView,
        action: &mut PlayerAction,
    ) {
        let track = view.bars.track;
        let snap = &view.frame.snapshot;
        let hit = Rect::from_min_max(
            pos2(track.left(), track.center().y - 22.0),
            pos2(track.right(), track.center().y + 22.0),
        );
        let resp = ui.interact(
            hit,
            ui.scope_id().with("player-timeline"),
            Sense::click_and_drag(),
        );
        let hovered = resp.hovered() || resp.dragged();
        let total = snap.dur.max(0.001);
        let frac = (snap.pos / total).clamp(0.0, 1.0) as f32;
        // Arquivo local (ou remoto já todo em cache) não tem trecho "carregando" para mostrar.
        let buffered = snap.pos + snap.cache;
        let cache = if buffered >= total - 0.5 {
            0.0
        } else {
            (buffered / total).clamp(0.0, 1.0) as f32
        };
        let h = if hovered { 6.0 } else { 4.0 };
        let radius = CornerRadius::same((h / 2.0) as u8);
        let rail = Rect::from_center_size(track.center(), vec2(track.width(), h));
        p.rect_filled(rail, radius, player_track());
        if cache > frac {
            p.rect_filled(
                Rect::from_min_max(
                    pos2(track.left() + track.width() * frac, rail.top()),
                    pos2(track.left() + track.width() * cache, rail.bottom()),
                ),
                radius,
                player_buffer(),
            );
        }
        let played = track.left() + track.width() * frac;
        p.rect_filled(
            Rect::from_min_max(rail.min, pos2(played, rail.bottom())),
            radius,
            player_accent(),
        );

        let cursor = ui.input(|i| i.pointer.interact_pos()).map(|q| q.x);
        let hovered = hovered && cursor.is_some();
        if hovered {
            if let Some(x) = cursor {
                p.circle_filled(pos2(played, rail.center().y), 7.0, player_accent());
                p.circle_stroke(
                    pos2(played, rail.center().y),
                    7.0,
                    Stroke::new(2.0, Color32::BLACK),
                );
                let time = (x - track.left()) / track.width();
                let label = mmss(time.clamp(0.0, 1.0) as f64 * total);
                let tw = text_width_p(p, &label, font(12.0, 600));
                let cx = x.clamp(
                    track.left() + tw / 2.0 + 8.0,
                    track.right() - tw / 2.0 - 8.0,
                );
                let bubble =
                    Rect::from_center_size(pos2(cx, rail.top() - 16.0), vec2(tw + 16.0, 22.0));
                p.rect_filled(
                    bubble,
                    CornerRadius::same(11),
                    Color32::from_black_alpha(210),
                );
                text(
                    p,
                    pos2(bubble.center().x - tw / 2.0, bubble.center().y - 8.0),
                    &label,
                    font(12.0, 600),
                    WHITE(),
                );
            }
        }
        if resp.clicked() || resp.dragged() || resp.drag_stopped() {
            if let Some(x) = cursor {
                let time = ((x - track.left()) / track.width()).clamp(0.0, 1.0) as f64 * total;
                // Arrastando: busca por keyframe, que responde na hora; ao soltar ou clicar, a
                // posição exata.
                if resp.dragged() {
                    action.seek = Some(time);
                } else {
                    action.seek_exact = Some(time);
                }
            }
        }
    }
}
