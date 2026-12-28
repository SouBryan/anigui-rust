//! Player embutido na interface: overlay com a barra, trilho, volume, menu de áudio e
//! legendas, e a pílula de "pular abertura". O controle do mpv fica em `player.rs`.

use super::*;

impl App {
    /// Formato do vídeo aberto, buscado uma vez antes de desenhar. Enquanto o mpv não informa
    /// (arquivo carregando), fica o último conhecido: com 16:9 de início, e depois o do vídeo que
    /// estava tocando.
    fn player_sync_aspect(&mut self, player: &player::SharedPlayer) -> f64 {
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
                if let Err(e) = auth::open_url(&mal_url(false, id)) {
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

    /// Executa o que o menu da engrenagem pediu.
    fn apply_player_menu(
        &mut self,
        ctx: &egui::Context,
        player: &player::SharedPlayer,
        menu: MenuAction,
    ) {
        match menu {
            MenuAction::Nada => {}
            MenuAction::Alternar => {
                self.player.track_menu = match self.player.track_menu.as_deref() {
                    Some("player") => None,
                    _ => Some("player".to_owned()),
                };
            }
            MenuAction::Voltar => self.player.track_menu = Some("player".to_owned()),
            MenuAction::Abrir(target) => self.player.track_menu = Some(target.to_owned()),
            MenuAction::Anterior => {
                self.player.track_menu = None;
                self.queue_step(ctx, -1);
            }
            MenuAction::Escolher(value) => {
                // O menu está aberto na faixa que pediu o valor: o título aberto diz qual é.
                let kind = self.player.track_menu.clone().unwrap_or_default();
                if let Ok(pl) = player.lock() {
                    if kind == "speed" {
                        pl.set_speed(value);
                    } else if value < 0.0 {
                        pl.disable_track(&kind);
                    } else {
                        pl.set_track(&kind, value as i64);
                    }
                }
                self.player.track_menu = Some("player".to_owned());
            }
            MenuAction::Fechar => self.player.track_menu = None,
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

    /// Teclado do player: espaço, setas, Esc, F, M e o volume que sobe segurando a seta.
    fn player_keys(
        &mut self,
        ui: &mut egui::Ui,
        player: &player::SharedPlayer,
        fullscreen: bool,
        now: f64,
    ) {
        let (space, left, right, esc, f, m) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Space),
                i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
                i.key_pressed(egui::Key::Escape),
                i.key_pressed(egui::Key::F),
                i.key_pressed(egui::Key::M),
            )
        });
        if let Ok(pl) = player.lock() {
            if space {
                pl.toggle_pause();
            }
            if left {
                pl.skip(-10.0);
            }
            if right {
                pl.skip(10.0);
            }
            if m {
                pl.toggle_mute();
            }
        }
        if f {
            self.player.set_fullscreen(ui.ctx(), !fullscreen);
        }
        if esc && fullscreen {
            self.player.set_fullscreen(ui.ctx(), false);
        }
        // Volume pelas setas: toque = 5%; segurando mais de 1 s, 10% a cada 0,25 s.
        let (up_pressed, down_pressed, up_held, down_held) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::ArrowDown),
                i.key_down(egui::Key::ArrowUp),
                i.key_down(egui::Key::ArrowDown),
            )
        });
        let dir = if up_pressed {
            1.0
        } else if down_pressed {
            -1.0
        } else {
            0.0
        };
        let held = if self.player.vol_keys.dir > 0.0 {
            up_held
        } else {
            down_held
        };
        let current = player.lock().map(|p| p.volume()).unwrap_or(70.0);
        if let Some(v) = self.player.vol_keys.step(dir, held, now, current) {
            self.apply_player_volume(&player, v, now);
        }
        if self.player.vol_keys.pressed_at > 0.0 {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(150));
        }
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
        player: &player::SharedPlayer,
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
    fn player_read_chapters(&mut self, player: &player::SharedPlayer, dur: f64) {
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

    /// Barra de baixo: horários, trilho da linha do tempo e o gradiente que dá contraste.
    fn player_bar_draw(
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

    /// Transporte à esquerda: play/pausa, próximo episódio, volume com o painel e os 10 segundos.
    fn player_transport(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        view: &BarView,
        action: &mut PlayerAction,
    ) {
        let bars = view.bars;
        let player = view.frame.player;
        let video = view.frame.video;
        let now = view.frame.now;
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
            action.queue_step = Some(1 as isize);
        }
        let vol_r = box_at(bars.row.left() + CTRL_BOX * 2.0);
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
    fn player_view_buttons(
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
    fn player_skip_chapter(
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

    /// Linha do tempo: trilho de 4 px (laranja = tocado, cinza claro = em cache, cinza = resto),
    /// bolinha só com o mouse em cima, e clique/arraste busca.
    fn player_timeline(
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

    /// Aplica o volume (slider ou teclas), guarda no tipo certo e marca o balão com a %.
    fn apply_player_volume(&mut self, player: &player::SharedPlayer, value: f64, now: f64) {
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
    fn player_volume_ui(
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

    /// Menu da engrenagem no desenho do player de referência: cartão de 320 px colado acima da
    /// barra, linhas de 50 px, valor em cinza à direita e a lista de opções no lugar das linhas.
    /// Menu da engrenagem: o nível aberto (`player` é a raiz), o painel e as linhas. Só lê estado e
    /// devolve o que o clique pediu.
    fn player_menu_ui(&self, ui: &mut egui::Ui, p: &egui::Painter, spec: MenuSpec) -> MenuAction {
        let MenuSpec {
            player,
            kind,
            anchor,
            bounds,
        } = spec;
        let (tracks, speed) = match player.lock() {
            Ok(pl) => (pl.tracks(), pl.speed()),
            Err(_) => (Vec::new(), 1.0),
        };
        let rows = self.menu_rows(kind, &tracks, speed);
        let panel = menu_panel(anchor, bounds, rows.len());
        p.rect_filled(panel, CornerRadius::same(8), player_panel());
        p.rect_stroke(
            panel,
            CornerRadius::same(8),
            Stroke::new(1.0, player_panel_border()),
            StrokeKind::Inside,
        );

        let mut clicado: Option<MenuAction> = None;
        for (i, row) in rows.iter().enumerate() {
            let rect = Rect::from_min_size(
                pos2(panel.left(), panel.top() + i as f32 * MENU_ROW_H),
                vec2(MENU_W, MENU_ROW_H),
            );
            if self.menu_row_draw(ui, p, row, rect, ui.scope_id().with(("pm", kind, i))) {
                clicado = Some(row.act);
            }
        }

        if ui.input(|i| i.pointer.any_click())
            && ui
                .input(|i| i.pointer.interact_pos())
                .is_some_and(|pos| !panel.contains(pos) && !anchor.contains(pos))
        {
            return MenuAction::Fechar;
        }

        clicado.unwrap_or(MenuAction::Nada)
    }

    /// As linhas do nível aberto: a raiz (áudio, legendas, velocidade e o episódio anterior) ou o
    /// submenu das faixas. `speed` e as faixas vêm do mpv, lidas uma vez pelo chamador.
    fn menu_rows(&self, kind: &str, tracks: &[player::Track], speed: f64) -> Vec<MenuRow> {
        let current = |k: &str| {
            tracks
                .iter()
                .find(|t| t.kind == k && t.selected)
                .map(|t| t.label())
                .unwrap_or_else(|| "Nenhum".to_owned())
        };
        let sub_title = match kind {
            "audio" => Some("Áudio"),
            "sub" => Some("Legendas/CC"),
            "speed" => Some("Velocidade"),
            _ => None,
        };

        let mut rows: Vec<MenuRow> = Vec::new();
        let Some(title) = sub_title else {
            for (label, value, target) in [
                ("Áudio".to_owned(), current("audio"), "audio"),
                ("Legendas/CC".to_owned(), current("sub"), "sub"),
                (
                    "Velocidade de reprodução".to_owned(),
                    format!("{speed}x"),
                    "speed",
                ),
            ] {
                rows.push(MenuRow {
                    label,
                    value,
                    selected: false,
                    disabled: false,
                    act: MenuAction::Abrir(target),
                });
            }
            // O player de referência não tem botão de episódio anterior; aqui a ação mora no menu
            // para não perder o recurso da fila.
            if self.queue_pos > 0 {
                rows.push(MenuRow {
                    label: "Episódio anterior".to_owned(),
                    value: String::new(),
                    selected: false,
                    disabled: false,
                    act: MenuAction::Anterior,
                });
            }
            return rows;
        };

        rows.push(MenuRow {
            label: title.to_owned(),
            value: String::new(),
            selected: false,
            disabled: false,
            act: MenuAction::Voltar,
        });
        match kind {
            "speed" => {
                for s in [0.5, 0.75, 1.0, 1.25, 1.5, 2.0] {
                    rows.push(MenuRow {
                        label: format!("{s}x"),
                        value: String::new(),
                        selected: (speed - s).abs() < 0.01,
                        disabled: false,
                        act: MenuAction::Escolher(s),
                    });
                }
            }
            _ => {
                if kind == "sub" {
                    rows.push(MenuRow {
                        label: "Desativadas".to_owned(),
                        value: String::new(),
                        selected: !tracks.iter().any(|t| t.kind == "sub" && t.selected),
                        disabled: false,
                        act: MenuAction::Escolher(-1.0),
                    });
                }
                for t in tracks.iter().filter(|t| t.kind == kind) {
                    rows.push(MenuRow {
                        label: t.label(),
                        value: String::new(),
                        selected: t.selected,
                        disabled: false,
                        act: MenuAction::Escolher(t.id as f64),
                    });
                }
                if rows.len() == 1 {
                    rows.push(MenuRow {
                        label: "Nenhuma faixa disponível".to_owned(),
                        value: String::new(),
                        selected: false,
                        disabled: true,
                        act: MenuAction::Escolher(-2.0),
                    });
                }
            }
        }
        rows
    }

    /// Uma linha do menu: fundo do hover, rótulo (com a seta do voltar), valor à direita, o chevron
    /// do submenu e o check do escolhido. Devolve `true` quando a linha foi clicada.
    fn menu_row_draw(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        row: &MenuRow,
        rect: Rect,
        id: egui::Id,
    ) -> bool {
        let resp = ui.interact(rect, id, Sense::click());
        if resp.hovered() {
            p.rect_filled(rect, CornerRadius::ZERO, Color32::from_white_alpha(14));
        }
        let cy = rect.center().y;
        let tx = if matches!(row.act, MenuAction::Voltar) {
            icons::draw(
                p,
                Rect::from_center_size(pos2(rect.left() + MENU_PAD, cy), vec2(16.0, 16.0)),
                Icon::ArrowLeft,
                MUTED(),
                2.0,
            );
            rect.left() + 44.0
        } else {
            rect.left() + MENU_PAD
        };
        let label_color = if row.disabled { MUTED() } else { WHITE() };
        text(
            p,
            pos2(tx, cy - 9.0),
            &truncate(&row.label, 34),
            font(14.0, 500),
            label_color,
        );
        if !row.value.is_empty() {
            let v = truncate(&row.value, 24);
            let vw = text_width_p(p, &v, font(14.0, 400));
            text(
                p,
                pos2(rect.right() - MENU_PAD * 2.0 - vw, cy - 9.0),
                &v,
                font(14.0, 400),
                Color32::from_rgb(0xbb, 0xbb, 0xbb),
            );
        }
        if matches!(row.act, MenuAction::Abrir(_)) {
            icons::draw(
                p,
                Rect::from_center_size(pos2(rect.right() - 26.0, cy), vec2(16.0, 16.0)),
                Icon::ChevronRight,
                Color32::from_rgb(0xbb, 0xbb, 0xbb),
                2.0,
            );
        }
        if row.selected {
            icons::draw(
                p,
                Rect::from_center_size(pos2(rect.right() - 22.0, cy), vec2(16.0, 16.0)),
                Icon::Check,
                player_accent(),
                2.0,
            );
        }
        resp.clicked() && !row.disabled
    }
}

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

/// Posição vertical das legendas, em % da altura do vídeo (100 = base), para deixá-las 8 px
/// acima da barra de 116 px do player.
///
/// Medido na tela: o mpv já deixa 5% de folga na base e cada ponto de `sub-pos` vale 1% da
/// altura, então `base_da_legenda = 5% + (100 - pos)%`. Igualar isso a (116 + 8) px da barra
/// dá `pos = 105 - 12400 / altura_do_vídeo`. Em 618,8 px isso dá 85 (a legenda sobe 124 px); em
/// 1080 px dá 93,5 (sobe os mesmos 124 px, e não a altura toda como a porcentagem crua sugere).
pub(crate) fn sub_pos_for(video_h: f32) -> f64 {
    (105.0 - 12400.0 / video_h.max(1.0) as f64).clamp(50.0, 100.0)
}

/// Barra do player: 116 px de altura, 20 px de margem lateral, linha de transporte de 44 px em
/// cima e tempo + linha do tempo embaixo (medidas do player de referência a 1889x816).
#[derive(Clone, Copy)]
pub(crate) struct PlayerBar {
    pub(crate) bar: Rect,
    pub(crate) row: Rect,
    pub(crate) time_l: Rect,
    pub(crate) time_r: Rect,
    pub(crate) track: Rect,
}

pub(crate) fn player_bar_geom(video: Rect) -> PlayerBar {
    const H: f32 = 116.0;
    const PAD: f32 = 20.0;
    const ROW: f32 = 44.0;
    const TIME_W: f32 = 100.0;
    const GAP: f32 = 10.0;
    let bar = Rect::from_min_max(pos2(video.left(), video.bottom() - H), video.max);
    let row = Rect::from_min_size(
        pos2(bar.left() + PAD, bar.top() + PAD),
        vec2((bar.width() - PAD * 2.0).max(1.0), ROW),
    );
    let labels = row.bottom() + (ROW - 21.0) / 2.0;
    let time_l = Rect::from_min_size(pos2(bar.left() + PAD, labels), vec2(TIME_W, 21.0));
    let time_r = Rect::from_min_size(pos2(bar.right() - PAD - TIME_W, labels), vec2(TIME_W, 21.0));
    let track = Rect::from_min_size(
        pos2(time_l.right() + GAP, row.bottom() + 16.5 - 2.0),
        vec2((time_r.left() - GAP - (time_l.right() + GAP)).max(8.0), 4.0),
    );
    PlayerBar {
        bar,
        row,
        time_l,
        time_r,
        track,
    }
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

/// Retângulo do controle vertical de volume, aberto acima do ícone (44x100, como a referência).
pub(crate) fn volume_panel_rect(anchor: Rect) -> Rect {
    Rect::from_min_size(
        pos2(
            anchor.center().x - CTRL_BOX / 2.0,
            anchor.top() - (VOL_PANEL_H + 8.0),
        ),
        vec2(CTRL_BOX, VOL_PANEL_H),
    )
}

/// O balão do volume num quadro: o ícone que ele acompanha, o painel (que decide se ele sobe mais),
/// o vídeo em que precisa caber, o valor e se o controle está aberto.
#[derive(Clone, Copy)]
pub(crate) struct BalloonSpec {
    anchor: Rect,
    panel: Rect,
    video: Rect,
    volume: f64,
    open: bool,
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

/// Entrega o vídeo ao mpv: ele desenha direto no contexto OpenGL do egui, dentro do retângulo do
/// vídeo. O cadeado protege a troca de arquivo no meio do quadro.
fn player_render_video(ui: &egui::Ui, player: &player::SharedPlayer, video: Rect) {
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

/// Retângulo da engrenagem na barra: é a âncora do menu de trilhas.
fn player_gear_rect(bars: PlayerBar) -> Rect {
    Rect::from_min_size(
        pos2(bars.row.right() - CTRL_BOX * 2.0, bars.row.top()),
        vec2(CTRL_BOX, CTRL_BOX),
    )
}

/// Formato usado enquanto o mpv não informa o do arquivo.
const ASPECT_16_9: f64 = 16.0 / 9.0;
/// Margem entre a janela e o card do player fora da tela cheia.
const PLAYER_CARD_MARGIN: f32 = 80.0;
/// Teto do card: em monitor grande o vídeo não estica além das medidas de referência.
const PLAYER_CARD_MAX_W: f32 = 1100.0;
const PLAYER_CARD_MAX_H: f32 = 760.0;
/// Lado dos botoes da fileira do player, que e tambem o passo entre eles.
const CTRL_BOX: f32 = 44.0;
/// Altura do controle de volume vertical; ele fica 8 px acima do icone.
const VOL_PANEL_H: f32 = 100.0;

/// Área disponível para o card: em tela cheia é a tela inteira; fora dela, um retângulo centrado
/// com margem e teto.
fn player_area(full: Rect, fullscreen: bool) -> Rect {
    if fullscreen {
        full
    } else {
        Rect::from_center_size(
            full.center(),
            vec2(
                (full.width() - PLAYER_CARD_MARGIN).min(PLAYER_CARD_MAX_W),
                (full.height() - PLAYER_CARD_MARGIN).min(PLAYER_CARD_MAX_H),
            ),
        )
    }
}

/// O maior retângulo com o formato do vídeo que cabe na área, centrado. O card é esse retângulo:
/// a imagem o preenche inteiro e a barra de controles cobre a base dela.
fn fit_aspect(area: Rect, aspect: f64) -> Rect {
    let aspect = if aspect.is_finite() && aspect > 0.05 {
        aspect as f32
    } else {
        ASPECT_16_9 as f32
    };
    let (w, h) = if area.width() / area.height() > aspect {
        (area.height() * aspect, area.height())
    } else {
        (area.width(), area.width() / aspect)
    };
    Rect::from_center_size(area.center(), vec2(w.max(1.0), h.max(1.0)))
}

/// O que os cliques do player pedem, para aplicar depois de desenhar.
#[derive(Default)]
struct PlayerAction {
    /// Fechar o player (fundo escuro ou o X da barra).
    close: bool,
    /// Alternar pausa e mudo, que o mpv guarda.
    toggle_pause: bool,
    toggle_mute: bool,
    /// Entrar ou sair da tela cheia.
    fullscreen: Option<bool>,
    /// Pular N segundos: os 10 s dos botões e das setas.
    skip: Option<f64>,
    /// Buscar no keyframe (arraste da linha do tempo) ou na posição exata (clique solto).
    seek: Option<f64>,
    seek_exact: Option<f64>,
    /// Volume novo, em 0-100.
    volume: Option<f64>,
    /// Passo na fila: 1 próximo episódio, -1 anterior.
    queue_step: Option<isize>,
    /// Abrir o anime no MyAnimeList.
    open_mal: bool,
    /// Instante do último movimento: é ele que conta os 3 s até esconder os controles.
    controls_at: Option<f64>,
    /// Balão do volume aberto por último.
    volume_at: Option<f64>,
    /// Arraste do controle de volume em andamento.
    volume_drag: Option<bool>,
    /// O que o menu da engrenagem pediu.
    menu: MenuAction,
}

/// Largura do menu da engrenagem e altura de cada linha dele.
const MENU_W: f32 = 320.0;
const MENU_ROW_H: f32 = 50.0;
/// Recuo do conteudo dentro da linha do menu.
const MENU_PAD: f32 = 20.0;
/// Respiro entre o painel do menu e a borda do video.
const MENU_MARGIN: f32 = 8.0;

/// Uma linha do menu da engrenagem: o que mostra, o valor à direita, se está marcada, se está
/// desabilitada e o que o clique pede.
struct MenuRow {
    label: String,
    value: String,
    selected: bool,
    disabled: bool,
    act: MenuAction,
}

/// Onde o menu cai: acima da engrenagem, alinhado à direita dela e preso dentro da área do vídeo,
/// com 8 px de respiro nas bordas.
fn menu_panel(anchor: Rect, bounds: Rect, rows: usize) -> Rect {
    let h = rows as f32 * MENU_ROW_H;
    let x = (anchor.right() - MENU_W).clamp(
        bounds.left() + MENU_MARGIN,
        (bounds.right() - MENU_W - MENU_MARGIN).max(bounds.left() + MENU_MARGIN),
    );
    let y = (anchor.top() - h).clamp(
        bounds.top() + MENU_MARGIN,
        (bounds.bottom() - h - MENU_MARGIN).max(bounds.top() + MENU_MARGIN),
    );
    Rect::from_min_size(pos2(x, y), vec2(MENU_W, h))
}

/// O que o menu da engrenagem pediu, para o `apply` executar.
#[derive(Clone, Copy, Default)]
enum MenuAction {
    /// Nada foi clicado.
    #[default]
    Nada,
    /// A engrenagem: abre o menu raiz ou fecha o que estiver aberto.
    Alternar,
    /// Voltar do submenu para o menu raiz.
    Voltar,
    /// Abrir um submenu: "audio", "sub" ou "speed".
    Abrir(&'static str),
    /// Escolher um valor do submenu: id da faixa, ou -1 para desativar, ou a velocidade.
    Escolher(f64),
    /// Episódio anterior, que só existe no menu raiz.
    Anterior,
    /// Clique fora do menu.
    Fechar,
}

/// O quadro do player: geometria, estado do mpv e instantes, para o desenho não buscar nada.
struct PlayerFrame<'a> {
    player: &'a player::SharedPlayer,
    video: Rect,
    fullscreen: bool,
    controls_visible: bool,
    snapshot: PlayerSnapshot,
    now: f64,
}

/// A barra do player num quadro: onde cada pedaço dela está e a foto do mpv que ela desenha. Existe
/// para as peças da barra não receberem posição, duração, volume e pausa soltos — e para a foto não
/// ser copiada por parâmetro.
#[derive(Clone, Copy)]
struct BarView<'a> {
    frame: &'a PlayerFrame<'a>,
    bars: PlayerBar,
}

/// O menu da engrenagem num quadro: de quem ler as trilhas, o nível aberto e onde ele cabe (o
/// retângulo da engrenagem ancora o cartão, o do vídeo o prende dentro da tela).
#[derive(Clone, Copy)]
struct MenuSpec<'a> {
    player: &'a player::SharedPlayer,
    kind: &'a str,
    anchor: Rect,
    bounds: Rect,
}

/// O controle de volume do hover: o painel que aparece acima do ícone e o estado que ele mostra.
#[derive(Clone, Copy)]
struct VolumeSpec {
    panel: Rect,
    volume: f64,
    muted: bool,
}

/// Foto do mpv num quadro: uma leitura só do cadeado, com o recado de erro quando ele não responde.
#[derive(Clone)]
struct PlayerSnapshot {
    pos: f64,
    dur: f64,
    paused: bool,
    err: Option<String>,
    volume: f64,
    muted: bool,
    cache: f64,
}

fn player_snapshot(player: &player::SharedPlayer) -> PlayerSnapshot {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn janela(largura: f32, altura: f32) -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(largura, altura))
    }

    /// Medida calculada em f32 nunca fecha igual no último bit; para geometria, um centésimo basta.
    fn perto(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn em_tela_cheia_a_area_e_a_tela_toda() {
        let full = janela(1920.0, 1080.0);
        assert_eq!(player_area(full, true), full);
    }

    #[test]
    fn fora_da_tela_cheia_a_area_e_centrada_com_margem_e_teto() {
        let full = janela(1920.0, 1080.0);
        let area = player_area(full, false);
        assert_eq!(
            area.size(),
            vec2(PLAYER_CARD_MAX_W, PLAYER_CARD_MAX_H),
            "o teto vale em monitor grande"
        );
        assert_eq!(area.center(), full.center(), "centrado na janela");

        let area = player_area(janela(800.0, 600.0), false);
        assert_eq!(
            area.size(),
            vec2(720.0, 520.0),
            "janela pequena perde 80 px de cada lado"
        );
    }

    #[test]
    fn o_card_tem_o_formato_do_video_e_nao_sobra_tarja() {
        let area = janela(1100.0, 760.0);

        let video = fit_aspect(area, ASPECT_16_9);
        assert_eq!(video.width(), 1100.0);
        assert!(
            perto(video.height(), 1100.0 * 9.0 / 16.0),
            "16:9 numa área 4:3 perde altura"
        );
        assert_eq!(video.center(), area.center());

        let quatro_tres = fit_aspect(area, 4.0 / 3.0);
        assert_eq!(quatro_tres.height(), 760.0, "4:3 usa a altura toda da área");
        assert!(perto(quatro_tres.width(), 760.0 * 4.0 / 3.0));
        assert!(quatro_tres.width() <= area.width());

        let ultra = fit_aspect(area, 21.0 / 9.0);
        assert_eq!(ultra.width(), 1100.0);
        assert!(perto(ultra.height(), 1100.0 * 9.0 / 21.0));
    }

    #[test]
    fn formato_estranho_vira_16_por_9_e_area_vazia_nao_zera_o_card() {
        let area = janela(1100.0, 760.0);
        assert_eq!(
            fit_aspect(area, f64::NAN).size(),
            fit_aspect(area, ASPECT_16_9).size()
        );
        assert_eq!(
            fit_aspect(area, 0.0).size(),
            fit_aspect(area, ASPECT_16_9).size()
        );

        let vazio = fit_aspect(janela(0.0, 0.0), ASPECT_16_9);
        assert!(vazio.width() >= 1.0 && vazio.height() >= 1.0);
    }
    #[test]
    fn o_menu_do_player_cai_acima_da_engrenagem_e_dentro_do_video() {
        let video = janela(1889.0, 816.0);
        let anchor = player_gear_rect(player_bar_geom(video));
        let painel = menu_panel(anchor, video, 5);

        assert_eq!(painel.width(), MENU_W);
        assert_eq!(painel.height(), 5.0 * MENU_ROW_H);
        assert_eq!(painel.bottom(), anchor.top(), "nasce acima da engrenagem");
        assert_eq!(painel.right(), anchor.right(), "alinhado com ela");
        assert!(video.contains_rect(painel));
    }

    #[test]
    fn menu_colado_no_topo_do_video_encosta_no_respiro_de_oito() {
        let video = janela(800.0, 400.0);
        let anchor = Rect::from_min_size(pos2(700.0, 4.0), vec2(44.0, 44.0));
        let painel = menu_panel(anchor, video, 6);

        assert_eq!(painel.top(), video.top() + 8.0, "não sai por cima");
        assert!(video.contains_rect(painel));
    }

    #[test]
    fn a_engrenagem_fica_no_canto_direito_da_fileira_de_botoes() {
        let bars = player_bar_geom(Rect::from_min_size(pos2(0.0, 0.0), vec2(1889.0, 816.0)));
        let gear = player_gear_rect(bars);
        assert_eq!(gear.size(), vec2(44.0, 44.0));
        assert_eq!(
            gear.right(),
            bars.row.right() - 44.0,
            "44 px de folga antes do X"
        );
        assert_eq!(gear.top(), bars.row.top(), "alinhada com a fileira");
    }
}
