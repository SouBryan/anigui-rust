//! Barra do player: tocar, pular, faixas e tela cheia.

use crate::app::App;
use crate::player::chapters::{SkipKind, skip_chapter_at};
use crate::player::controls::{BarView, PlayerAction};
use crate::player::geometry::{CTRL_BOX, volume_panel_rect};
use crate::player::menu::MenuAction;
use crate::player::style::{
    player_accent, player_icon, player_panel, player_panel_border, vgradient,
};
use crate::player::volume::{BalloonSpec, VolumeSpec, volume_popup};
use crate::ui::format::mmss;
use crate::ui::icons::Icon;
use crate::ui::kit::{ButtonSpec, text, text_width_p};
use crate::ui::pills::{player_button, player_num};
use crate::ui::theme::{SURFACE_ELEVATED, WHITE, font};
use eframe::egui;
use eframe::egui::{Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

impl App {
    /// Barra de baixo: horários, trilho da linha do tempo e o gradiente que dá contraste.
    pub(crate) fn player_bar_draw(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        view: &BarView,
        action: &mut PlayerAction,
    ) {
        let bars = view.bars;
        let snap = &view.frame.snapshot;
        vgradient(p, bars.bar, Color32::TRANSPARENT, Color32::BLACK);

        text(
            p,
            pos2(bars.time_l.left(), bars.time_l.top()),
            &mmss(snap.pos),
            font(14.0, 700),
            WHITE(),
        );
        let total = mmss(snap.dur);
        let tw = text_width_p(p, &total, font(14.0, 700));
        text(
            p,
            pos2(bars.time_r.right() - tw, bars.time_r.top()),
            &total,
            font(14.0, 700),
            WHITE(),
        );
        self.player_timeline(ui, p, view, action);
    }

    /// O ícone de volume, o controle que abre sobre ele e o balão com o valor.
    fn player_volume(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        vol_r: Rect,
        view: &BarView,
        action: &mut PlayerAction,
    ) {
        let video = view.frame.video;
        let now = view.frame.now;
        let snap = &view.frame.snapshot;
        let vol_panel = volume_panel_rect(vol_r);
        // Aberto enquanto o mouse estiver no ícone **ou no próprio controle**: antes ele fechava
        // no meio do caminho, porque o ícone deixa de estar em hover quando o mouse sobe.
        let pointer_over = ui
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|q| vol_r.contains(q) || vol_panel.contains(q));
        let vol_resp = ui
            .interact(vol_r, ui.scope_id().with("player-volume"), Sense::click())
            .on_hover_text("Mudo (M) · volume com ↑ ↓");
        if vol_resp.clicked() {
            action.toggle_mute = true;
        }
        let vol_color = if vol_resp.hovered() {
            WHITE()
        } else {
            Color32::from_white_alpha(235)
        };
        player_icon(
            p,
            vol_r,
            if snap.muted {
                Icon::VolumeX
            } else {
                Icon::Volume
            },
            vol_color,
            22.0,
        );
        let volume_open =
            pointer_over || self.player.volume_drag || now - self.player.volume_at < 0.4;
        if volume_open {
            self.player_volume_ui(
                ui,
                p,
                VolumeSpec {
                    panel: vol_panel,
                    volume: snap.volume,
                    muted: snap.muted,
                },
                action,
            );
        }
        if now - self.player.volume_hint_at < 1.6 {
            let balao = BalloonSpec {
                anchor: vol_r,
                panel: vol_panel,
                video,
                volume: snap.volume,
                open: volume_open,
            };
            volume_popup(p, balao);
        }
    }

    /// Transporte à esquerda: play/pausa, próximo episódio, volume com o painel e os 10 segundos.
    pub(crate) fn player_transport(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        view: &BarView,
        action: &mut PlayerAction,
    ) {
        let bars = view.bars;
        let player = view.frame.player;
        let snap = &view.frame.snapshot;
        let live = player.lock().is_ok();
        let box_at =
            |x: f32| Rect::from_min_size(pos2(x, bars.row.top()), vec2(CTRL_BOX, CTRL_BOX));

        let play_r = box_at(bars.row.left());
        if player_button(
            ui,
            p,
            ButtonSpec {
                rect: play_r,
                id: ui.scope_id().with("player-play"),
                enabled: live,
                tooltip: if snap.paused {
                    "Reproduzir (espaço)"
                } else {
                    "Pausar (espaço)"
                },
            },
            if snap.paused { Icon::Play } else { Icon::Pause },
            20.0,
        )
        .clicked()
        {
            action.toggle_pause = true;
        }
        let next_r = box_at(bars.row.left() + CTRL_BOX);
        let has_next = self.queue_pos + 1 < self.queue.len();
        if player_button(
            ui,
            p,
            ButtonSpec {
                rect: next_r,
                id: ui.scope_id().with("player-next"),
                enabled: has_next,
                tooltip: "Próximo episódio",
            },
            Icon::Next,
            22.0,
        )
        .clicked()
        {
            action.queue_step = Some(1);
        }
        self.player_volume(
            ui,
            p,
            box_at(bars.row.left() + CTRL_BOX * 2.0),
            view,
            action,
        );
        for (slot, icon, label, delta) in [
            (3usize, Icon::Back10, "Voltar 10s", -10.0),
            (4, Icon::Fwd10, "Avançar 10s", 10.0),
        ] {
            let r = box_at(bars.row.left() + CTRL_BOX * slot as f32);
            if player_button(
                ui,
                p,
                ButtonSpec {
                    rect: r,
                    id: ui.scope_id().with(("player-skip", label)),
                    enabled: live,
                    tooltip: label,
                },
                icon,
                22.0,
            )
            .clicked()
            {
                action.skip = Some(delta);
            }
            player_num(p, r, "10");
        }
    }

    /// Transporte à direita: tela cheia, engrenagem das trilhas e fechar. Devolve `true` quando o
    /// player foi fechado e o resto do quadro não deve ser desenhado.
    pub(crate) fn player_view_buttons(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        view: &BarView,
        action: &mut PlayerAction,
    ) {
        let bars = view.bars;
        let fullscreen = view.frame.fullscreen;
        let box_at =
            |x: f32| Rect::from_min_size(pos2(x, bars.row.top()), vec2(CTRL_BOX, CTRL_BOX));
        let fs_r = box_at(bars.row.right() - CTRL_BOX);
        if player_button(
            ui,
            p,
            ButtonSpec {
                rect: fs_r,
                id: ui.scope_id().with("player-fs"),
                enabled: true,
                tooltip: if fullscreen {
                    "Sair da tela cheia (F)"
                } else {
                    "Tela cheia (F)"
                },
            },
            if fullscreen {
                Icon::Minimize
            } else {
                Icon::Maximize
            },
            20.0,
        )
        .clicked()
        {
            action.fullscreen = Some(!fullscreen);
        }
        let gear_r = box_at(bars.row.right() - CTRL_BOX * 2.0);
        if player_button(
            ui,
            p,
            ButtonSpec {
                rect: gear_r,
                id: ui.scope_id().with("player-gear"),
                enabled: true,
                tooltip: "Configurações do player",
            },
            Icon::Settings,
            20.0,
        )
        .clicked()
        {
            action.menu = MenuAction::Alternar;
        }
        if self.player.track_menu.is_some() {
            p.circle_filled(gear_r.center(), 20.0, Color32::from_white_alpha(26));
        }
        let close_r = box_at(bars.row.right() - CTRL_BOX * 3.0);
        if player_button(
            ui,
            p,
            ButtonSpec {
                rect: close_r,
                id: ui.scope_id().with("player-close"),
                enabled: true,
                tooltip: "Fechar player",
            },
            Icon::X,
            20.0,
        )
        .clicked()
        {
            action.close = true;
        }
    }

    /// Pular abertura/encerramento: o capítulo do arquivo diz onde começa e termina.
    pub(crate) fn player_skip_chapter(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        view: &BarView,
        action: &mut PlayerAction,
    ) {
        let bars = view.bars;
        let now = view.frame.now;
        let (dur, pos) = (view.frame.snapshot.dur, view.frame.snapshot.pos);
        // Pular abertura/encerramento: o capítulo do arquivo diz onde começa e termina.
        if let Some((kind, target)) = skip_chapter_at(&self.player.chapters, dur, pos) {
            let label = match kind {
                SkipKind::Opening => "Pular abertura",
                SkipKind::Ending => "Pular encerramento",
            };
            let tw = text_width_p(p, label, font(13.0, 700));
            let pill = Rect::from_min_size(
                pos2(
                    (bars.row.right() - tw - 26.0).max(bars.row.left()),
                    bars.bar.top() - 40.0,
                ),
                vec2(tw + 26.0, 28.0),
            );
            let resp = ui
                .interact(
                    pill,
                    ui.scope_id().with("player-skip-chapter"),
                    Sense::click(),
                )
                .on_hover_text("Pular o capítulo");
            p.rect_filled(
                pill,
                CornerRadius::same(6),
                if resp.hovered() {
                    SURFACE_ELEVATED()
                } else {
                    player_panel()
                },
            );
            p.rect_stroke(
                pill,
                CornerRadius::same(6),
                Stroke::new(1.0, player_panel_border()),
                StrokeKind::Inside,
            );
            text(
                p,
                pos2(pill.left() + 13.0, pill.center().y - 8.0),
                label,
                font(13.0, 700),
                if resp.hovered() {
                    player_accent()
                } else {
                    WHITE()
                },
            );
            if resp.clicked() {
                action.seek_exact = Some(target);
                action.controls_at = Some(now);
            }
        }
    }
}
