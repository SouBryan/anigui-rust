//! Volume do player: teclas, painel e balão.

use crate::app::App;
use crate::player::controls::PlayerAction;
use crate::player::state;
use crate::player::style::{player_accent, player_panel_border, player_track};
use crate::settings;
use crate::ui::kit::{text, text_width_p};
use crate::ui::theme::{WHITE, font};
use eframe::egui;
use eframe::egui::{Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

/// Volume pelas setas: toque muda 5%; segurando, a partir de 1 s, 10% a cada 0,25 s.
pub(crate) const VOLUME_TAP: f64 = 5.0;

pub(crate) const VOLUME_HOLD: f64 = 10.0;

pub(crate) const VOLUME_HOLD_AFTER: f64 = 1.0;

pub(crate) const VOLUME_HOLD_EVERY: f64 = 0.25;

/// Volume depois de um passo, preso entre 0 e 100%.
pub(crate) fn volume_after(current: f64, delta: f64) -> f64 {
    (current + delta).clamp(0.0, 100.0)
}

/// Estado das setas de volume: toque aplica 5%; segurando, 10% a partir de 1 s, a cada 0,25 s.
#[derive(Clone, Copy, Default)]
pub(crate) struct VolumeKeys {
    pub(crate) pressed_at: f64,
    pub(crate) dir: f64,
    pub(crate) next_at: f64,
}

impl VolumeKeys {
    /// Novo volume a aplicar agora, ou `None` enquanto não é hora de outro passo.
    pub(crate) fn step(&mut self, dir: f64, held: bool, now: f64, current: f64) -> Option<f64> {
        if dir != 0.0 && self.pressed_at == 0.0 {
            self.pressed_at = now;
            self.dir = dir;
            self.next_at = now + VOLUME_HOLD_AFTER;
            return Some(volume_after(current, dir * VOLUME_TAP));
        }
        if self.pressed_at == 0.0 {
            return None;
        }
        if !held {
            self.pressed_at = 0.0;
            return None;
        }
        if now >= self.next_at {
            self.next_at = now + VOLUME_HOLD_EVERY;
            return Some(volume_after(current, self.dir * VOLUME_HOLD));
        }
        None
    }
}

/// O balão do volume num quadro: o ícone que ele acompanha, o painel (que decide se ele sobe mais),
/// o vídeo em que precisa caber, o valor e se o controle está aberto.
#[derive(Clone, Copy)]
pub(crate) struct BalloonSpec {
    pub(crate) anchor: Rect,
    pub(crate) panel: Rect,
    pub(crate) video: Rect,
    pub(crate) volume: f64,
    pub(crate) open: bool,
}

/// Balão com a porcentagem atual do volume, no desenho da barra (preto translúcido com borda).
/// Fica acima do controle quando ele está aberto, senão acima do próprio ícone.
pub(crate) fn volume_popup(p: &egui::Painter, spec: BalloonSpec) {
    let BalloonSpec {
        anchor,
        panel,
        video,
        volume,
        open: panel_open,
    } = spec;
    let label = format!("{:.0}%", volume.clamp(0.0, 100.0));
    let tw = text_width_p(p, &label, font(12.0, 700));
    let size = vec2(tw + 18.0, 22.0);
    let bottom = (if panel_open {
        panel.top()
    } else {
        anchor.top()
    }) - 8.0;
    let x =
        (anchor.center().x - size.x / 2.0).clamp(video.left() + 4.0, video.right() - size.x - 4.0);
    let y = (bottom - size.y).max(video.top() + 4.0);
    let rect = Rect::from_min_size(pos2(x, y), size);
    p.rect_filled(rect, CornerRadius::same(6), Color32::from_black_alpha(215));
    p.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, player_panel_border()),
        StrokeKind::Inside,
    );
    text(
        p,
        pos2(rect.center().x - tw / 2.0, rect.center().y - 7.5),
        &label,
        font(12.0, 700),
        WHITE(),
    );
}

/// O controle de volume do hover: o painel que aparece acima do ícone e o estado que ele mostra.
#[derive(Clone, Copy)]
pub(crate) struct VolumeSpec {
    pub(crate) panel: Rect,
    pub(crate) volume: f64,
    pub(crate) muted: bool,
}

impl App {
    /// Aplica o volume (slider ou teclas), guarda no tipo certo e marca o balão com a %.
    pub(crate) fn apply_player_volume(
        &mut self,
        player: &state::SharedPlayer,
        value: f64,
        now: f64,
    ) {
        let value = value.clamp(0.0, 100.0).round();
        if let Ok(pl) = player.lock() {
            pl.set_volume(value);
            if pl.muted() && value > 0.0 {
                pl.toggle_mute();
            }
        }
        let slot = if self.player.audio {
            &mut self.settings.current.volume_audio
        } else {
            &mut self.settings.current.volume_video
        };
        if *slot != value as u32 {
            *slot = value as u32;
            let _ = settings::save(&self.settings.current);
        }
        self.player.volume_hint_at = now;
        self.player.controls_at = now;
    }

    /// Volume no hover do ícone: controle vertical de 100 px sobre o botão, como no player de
    /// referência (o slider horizontal do app sumiu da barra).
    pub(crate) fn player_volume_ui(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        spec: VolumeSpec,
        action: &mut PlayerAction,
    ) {
        let VolumeSpec {
            panel,
            volume,
            muted,
        } = spec;
        p.rect_filled(panel, CornerRadius::same(8), Color32::from_black_alpha(215));
        let resp = ui.interact(
            panel,
            ui.scope_id().with("player-volume-slider"),
            Sense::click_and_drag(),
        );
        let now = ui.input(|i| i.time);
        if resp.hovered() || resp.dragged() {
            action.volume_at = Some(now);
        }
        if resp.drag_started() {
            action.volume_drag = Some(true);
        }
        if resp.drag_stopped() {
            action.volume_drag = Some(false);
        }
        let track = Rect::from_center_size(panel.center(), vec2(4.0, panel.height() - 24.0));
        if resp.dragged() || resp.clicked() {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                let v = ((track.bottom() - pos.y) / track.height()).clamp(0.0, 1.0) * 100.0;
                action.volume = Some(v as f64);
            }
        }
        p.rect_filled(track, CornerRadius::same(2), player_track());
        let frac = if muted {
            0.0
        } else {
            (volume / 100.0).clamp(0.0, 1.0) as f32
        };
        let top = track.bottom() - track.height() * frac;
        if frac > 0.0 {
            p.rect_filled(
                Rect::from_min_max(pos2(track.left(), top), track.max),
                CornerRadius::same(2),
                player_accent(),
            );
        }
        p.circle_filled(pos2(track.center().x, top), 6.0, WHITE());
    }
}

#[cfg(test)]
mod tests;
