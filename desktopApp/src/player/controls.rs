//! Player embutido na interface: overlay com a barra, trilho, volume, menu de áudio e
//! legendas, e a pílula de "pular abertura". O controle do mpv fica em `player.rs`.

use crate::app::App;
use crate::catalog::links::mal_url;
use crate::platform::browser;
use crate::player::geometry::{
    PlayerBar, fit_aspect, player_area, player_bar_geom, player_gear_rect, sub_pos_for,
};
use crate::player::menu::{MenuAction, MenuSpec};
use crate::player::state;
use crate::player::style::vgradient;
use crate::ui::kit::{text, text_width_p, truncate};
use crate::ui::pills::{PillSpec, reader_pill};
use crate::ui::theme::{DESTRUCTIVE, OVERLAY, RADIUS_CARD, WHITE, font};
use eframe::egui;
use eframe::egui::{Color32, CornerRadius, Rect, Sense, pos2, vec2};
use std::sync::Arc;
impl App {
    /// Formato do vídeo aberto, buscado uma vez antes de desenhar. Enquanto o mpv não informa
    /// (arquivo carregando), fica o último conhecido: com 16:9 de início, e depois o do vídeo que
    /// estava tocando.
    fn player_sync_aspect(&mut self, player: &state::SharedPlayer) -> f64 {
        if let Some(lido) = player.lock().ok().and_then(|pl| pl.video_aspect()) {
            self.player.video_aspect = lido;
        }
        self.player.video_aspect
    }

    /// Player embutido no desenho do player da Crunchyroll: o vídeo ocupa o card e a barra de
    /// controles fica **por cima** dele, com gradiente preto embaixo, transporte em ícones e a
    /// linha do tempo na cor do app (medidas tiradas do player de referência a 1889x816).
    pub(crate) fn player_overlay(&mut self, ui: &mut egui::Ui, p: &egui::Painter, full: Rect) {
        let Some(player) = self.player.mpv.clone() else {
            return;
        };
        if self.player.hidden || self.show_connect_modal() {
            return;
        }
        let now = ui.input(|i| i.time);
        // Entrada e ajustes do mpv acontecem aqui; o desenho só lê.
        self.player_track_idle(ui, now);
        let fullscreen = self.player.fullscreen;
        let controls_visible = self.player_controls_visible(ui, now);

        if !ui.ctx().egui_wants_keyboard_input() {
            self.player_keys(ui, &player, fullscreen, now);
        }

        // O card tem o formato do próprio vídeo: nada de tarja sobrando em volta, e a barra de
        // controles fica por cima da base da imagem.
        let aspect = self.player_sync_aspect(&player);
        let video = fit_aspect(player_area(full, fullscreen), aspect);
        let snapshot = player_snapshot(&player);
        self.player_sync_sub_pos(&player, video, controls_visible);
        self.player_read_chapters(&player, snapshot.dur);

        let frame = PlayerFrame {
            player: &player,
            video,
            fullscreen,
            controls_visible,
            snapshot,
            now,
        };
        let action = self.player_draw(ui, p, full, &frame);
        self.apply_player(ui.ctx(), &frame, action);

        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(120));
    }

    /// O desenho do player: fundo, vídeo, faixa de cima, barra de controles, transporte, menu e a
    /// pílula de pular capítulo. Só lê estado e devolve o que os cliques pediram.
    fn player_draw(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        full: Rect,
        frame: &PlayerFrame,
    ) -> PlayerAction {
        let mut action = PlayerAction::default();
        let video = frame.video;
        let fullscreen = frame.fullscreen;
        let controls_visible = frame.controls_visible;
        let now = frame.now;
        let player = frame.player;
        if fullscreen {
            p.rect_filled(full, CornerRadius::ZERO, Color32::BLACK);
        } else {
            p.rect_filled(full, CornerRadius::ZERO, OVERLAY());
            p.rect_filled(video, CornerRadius::same(RADIUS_CARD), Color32::BLACK);
        }
        let bars = player_bar_geom(video);
        // As peças do player leem a foto do mpv por aqui, em vez de receberem cada valor solto.
        let view = BarView { frame, bars };

        // O fundo entra antes do vídeo e dos botões, então clique neles não conta como clique nele.
        if !fullscreen && self.player_backdrop_closes(ui, full, video) {
            action.close = true;
            return action;
        }
        self.player_video_clicks(ui, &view, &mut action);
        player_render_video(ui, player, video);

        if controls_visible {
            self.player_top_info(ui, p, frame, &mut action);
            self.player_bar_draw(ui, p, &view, &mut action);
            self.player_transport(ui, p, &view, &mut action);
            self.player_view_buttons(ui, p, &view, &mut action);
            if action.close {
                return action;
            }
            self.player_skip_chapter(ui, p, &view, &mut action);
            if let Some(kind) = self.player.track_menu.clone() {
                let spec = MenuSpec {
                    player,
                    kind: kind.as_str(),
                    anchor: player_gear_rect(bars),
                    bounds: video,
                };
                action.menu = self.player_menu_ui(ui, p, spec);
            }
        } else if fullscreen && ui.input(|i| i.pointer.any_click()) {
            action.controls_at = Some(now);
        }

        action
    }

    /// Executa o que o desenho do player pediu. Só aqui o estado muda e o mpv é comandado.
    fn apply_player(&mut self, ctx: &egui::Context, frame: &PlayerFrame, action: PlayerAction) {
        let player = frame.player;
        let now = frame.now;
        if action.toggle_pause {
            if let Ok(pl) = player.lock() {
                pl.toggle_pause();
            }
        }
        if action.toggle_mute {
            if let Ok(pl) = player.lock() {
                pl.toggle_mute();
            }
        }
        if let Some(delta) = action.skip {
            if let Ok(pl) = player.lock() {
                pl.skip(delta);
            }
        }
        if let Some(time) = action.seek {
            if let Ok(pl) = player.lock() {
                pl.seek(time);
            }
        }
        if let Some(time) = action.seek_exact {
            if let Ok(pl) = player.lock() {
                pl.seek_exact(time);
            }
        }
        if let Some(value) = action.volume {
            self.apply_player_volume(player, value, now);
        }
        if let Some(open) = action.fullscreen {
            self.player.set_fullscreen(ctx, open);
        }
        if action.open_mal {
            if let Some(id) = self.player_mal_id() {
                if let Err(e) = browser::open_url(&mal_url(false, id)) {
                    self.player.error = Some(format!("abrir no MyAnimeList: {e}"));
                }
            }
        }
        if let Some(step) = action.queue_step {
            self.queue_step(ctx, step);
        }
        if let Some(at) = action.controls_at {
            self.player.controls_at = at;
        }
        if let Some(at) = action.volume_at {
            self.player.volume_at = at;
        }
        if let Some(drag) = action.volume_drag {
            self.player.volume_drag = drag;
        }
        self.apply_player_menu(ctx, player, action.menu);
        if action.close {
            self.player.close(ctx);
        }
    }

    /// Marca o instante do último movimento do mouse: em tela cheia é ele que conta os três
    /// segundos até esconder os controles.
    fn player_track_idle(&mut self, ui: &mut egui::Ui, now: f64) {
        if ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) || ui.input(|i| i.pointer.any_down())
        {
            self.player.controls_at = now;
        }
        if !self.player.fullscreen {
            self.player.controls_at = now;
        }
    }

    /// Controles e cursor aparecem com o mouse mexendo ou com o menu de trilhas aberto.
    fn player_controls_visible(&self, ui: &mut egui::Ui, now: f64) -> bool {
        let fullscreen = self.player.fullscreen;
        // Em tela cheia, três segundos com o mouse parado escondem controles e cursor.
        let controls_visible =
            !fullscreen || now - self.player.controls_at < 3.0 || self.player.track_menu.is_some();
        if fullscreen && !controls_visible {
            ui.ctx().set_cursor_icon(egui::CursorIcon::None);
        }

        controls_visible
    }

    /// Clique no fundo escuro, fora do card, fecha o player.
    fn player_backdrop_closes(&self, ui: &mut egui::Ui, full: Rect, card: Rect) -> bool {
        let backdrop = ui.interact(full, ui.scope_id().with("player-backdrop"), Sense::click());
        let outside = ui
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|pos| !card.contains(pos));
        backdrop.clicked() && outside
    }

    /// Clique e duplo clique no vídeo: pausa e entra ou sai da tela cheia.
    fn player_video_clicks(&self, ui: &mut egui::Ui, view: &BarView, action: &mut PlayerAction) {
        let video = view.frame.video;
        let bars = view.bars;
        let (fullscreen, now) = (view.frame.fullscreen, view.frame.now);
        let video_resp = ui.interact(video, ui.scope_id().with("player-video"), Sense::click());
        let on_bar = ui
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|pos| bars.bar.contains(pos));
        if !on_bar && video_resp.double_clicked() {
            action.fullscreen = Some(!fullscreen);
        } else if !on_bar && video_resp.clicked() {
            action.toggle_pause = true;
            action.controls_at = Some(now);
        }
    }

    /// Legenda sobe enquanto a barra está na frente dela e volta ao padrão quando a barra some.
    fn player_sync_sub_pos(
        &mut self,
        player: &state::SharedPlayer,
        video: Rect,
        controls_visible: bool,
    ) {
        // Legendas: o mpv desenha na base do vídeo, que a barra cobre. Sobem enquanto a barra está
        // visível e voltam ao padrão quando ela some.
        let wanted_pos = if controls_visible {
            sub_pos_for(video.height())
        } else {
            100.0
        };
        if (wanted_pos - self.player.sub_pos).abs() > 0.01 {
            self.player.sub_pos = wanted_pos;
            if let Ok(pl) = player.lock() {
                pl.set_sub_pos(wanted_pos);
            }
        }
    }

    /// Capítulos (abertura e encerramento) só existem depois que o arquivo carrega: lê uma vez
    /// por (título, duração) para não consultar a propriedade a cada quadro.
    fn player_read_chapters(&mut self, player: &state::SharedPlayer, dur: f64) {
        // Capítulos (abertura/encerramento) só existem depois que o arquivo carregou: lê uma vez
        // por (título, duração) para não consultar a propriedade a cada frame.
        if dur > 0.0
            && (self.player.chapters_for.0 != self.player.title
                || (self.player.chapters_for.1 - dur).abs() > 1.0)
        {
            if let Ok(pl) = player.lock() {
                self.player.chapters = pl.chapters();
            }
            self.player.chapters_for = (self.player.title.clone(), dur);
        }
    }

    /// Faixa de cima: título, botão do MyAnimeList e o recado de erro do mpv.
    /// Recebe o quadro inteiro porque o vídeo e o recado de erro vêm dele: a faixa de cima não usa a
    /// geometria da barra.
    fn player_top_info(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        frame: &PlayerFrame,
        action: &mut PlayerAction,
    ) {
        let video = frame.video;
        let err = &frame.snapshot.err;
        let top = Rect::from_min_size(
            video.min,
            vec2(video.width(), 92.0_f32.min(video.height() * 0.45)),
        );
        vgradient(p, top, Color32::from_black_alpha(170), Color32::TRANSPARENT);
        let title = truncate(&self.player.title, 80);
        text(
            p,
            pos2(video.left() + 20.0, video.top() + 16.0),
            &title,
            font(16.0, 600),
            WHITE(),
        );
        // Botão do MyAnimeList ao lado do título: sem par no MAL, não aparece. A posição é presa
        // dentro do vídeo, senão um título longo em janela estreita joga a etiqueta para fora.
        let mal_id = self.player_mal_id();
        let mal_x = (32.0 + text_width_p(p, &title, font(16.0, 600)))
            .clamp(0.0, (video.width() - 60.0).max(0.0));
        let mal_rect = Rect::from_min_size(
            pos2(video.left() + mal_x, video.top() + 12.0),
            vec2(44.0, 24.0),
        );
        let mal_clicked = mal_id.is_some()
            && reader_pill(
                ui,
                p,
                PillSpec {
                    rect: mal_rect,
                    id: ui.scope_id().with("player-mal"),
                    active: false,
                    tooltip: "Abrir no MyAnimeList",
                },
                "MAL",
            )
            .clicked();
        if mal_clicked {
            action.open_mal = true;
        }
        if let Some(e) = err {
            let msg = truncate(e, 90);
            let tw = text_width_p(p, &msg, font(12.0, 500));
            let pill = Rect::from_center_size(
                pos2(video.center().x, video.top() + 56.0),
                vec2(tw + 24.0, 26.0),
            );
            p.rect_filled(pill, CornerRadius::same(13), Color32::from_black_alpha(200));
            text(
                p,
                pos2(pill.center().x - tw / 2.0, pill.center().y - 8.0),
                &msg,
                font(12.0, 500),
                DESTRUCTIVE(),
            );
        }
    }
}

/// Entrega o vídeo ao mpv: ele desenha direto no contexto OpenGL do egui, dentro do retângulo do
/// vídeo. O cadeado protege a troca de arquivo no meio do quadro.
fn player_render_video(ui: &egui::Ui, player: &state::SharedPlayer, video: Rect) {
    let cb_player = player.clone();
    let callback = egui_glow::CallbackFn::new(move |info, painter| {
        if let Ok(mut pl) = cb_player.lock() {
            pl.render(painter.gl(), info);
        }
    });
    ui.painter().add(egui::PaintCallback {
        rect: video,
        callback: Arc::new(callback),
    });
}

/// O que os cliques do player pedem, para aplicar depois de desenhar.
#[derive(Default)]
pub(crate) struct PlayerAction {
    /// Fechar o player (fundo escuro ou o X da barra).
    pub(crate) close: bool,
    /// Alternar pausa e mudo, que o mpv guarda.
    pub(crate) toggle_pause: bool,
    pub(crate) toggle_mute: bool,
    /// Entrar ou sair da tela cheia.
    pub(crate) fullscreen: Option<bool>,
    /// Pular N segundos: os 10 s dos botões e das setas.
    pub(crate) skip: Option<f64>,
    /// Buscar no keyframe (arraste da linha do tempo) ou na posição exata (clique solto).
    pub(crate) seek: Option<f64>,
    pub(crate) seek_exact: Option<f64>,
    /// Volume novo, em 0-100.
    pub(crate) volume: Option<f64>,
    /// Passo na fila: 1 próximo episódio, -1 anterior.
    pub(crate) queue_step: Option<isize>,
    /// Abrir o anime no MyAnimeList.
    open_mal: bool,
    /// Instante do último movimento: é ele que conta os 3 s até esconder os controles.
    pub(crate) controls_at: Option<f64>,
    /// Balão do volume aberto por último.
    pub(crate) volume_at: Option<f64>,
    /// Arraste do controle de volume em andamento.
    pub(crate) volume_drag: Option<bool>,
    /// O que o menu da engrenagem pediu.
    pub(crate) menu: MenuAction,
}

/// O quadro do player: geometria, estado do mpv e instantes, para o desenho não buscar nada.
pub(crate) struct PlayerFrame<'a> {
    pub(crate) player: &'a state::SharedPlayer,
    pub(crate) video: Rect,
    pub(crate) fullscreen: bool,
    controls_visible: bool,
    pub(crate) snapshot: PlayerSnapshot,
    pub(crate) now: f64,
}

/// A barra do player num quadro: onde cada pedaço dela está e a foto do mpv que ela desenha. Existe
/// para as peças da barra não receberem posição, duração, volume e pausa soltos — e para a foto não
/// ser copiada por parâmetro.
#[derive(Clone, Copy)]
pub(crate) struct BarView<'a> {
    pub(crate) frame: &'a PlayerFrame<'a>,
    pub(crate) bars: PlayerBar,
}

/// Foto do mpv num quadro: uma leitura só do cadeado, com o recado de erro quando ele não responde.
#[derive(Clone)]
pub(crate) struct PlayerSnapshot {
    pub(crate) pos: f64,
    pub(crate) dur: f64,
    pub(crate) paused: bool,
    err: Option<String>,
    pub(crate) volume: f64,
    pub(crate) muted: bool,
    pub(crate) cache: f64,
}

fn player_snapshot(player: &state::SharedPlayer) -> PlayerSnapshot {
    match player.lock() {
        Ok(pl) => PlayerSnapshot {
            pos: pl.time_pos(),
            dur: pl.duration(),
            paused: pl.paused(),
            err: pl.error.clone(),
            volume: pl.volume(),
            muted: pl.muted(),
            cache: pl.cache_ahead(),
        },
        Err(_) => PlayerSnapshot {
            pos: 0.0,
            dur: 0.0,
            paused: false,
            err: Some("player travado".to_owned()),
            volume: 100.0,
            muted: false,
            cache: 0.0,
        },
    }
}
