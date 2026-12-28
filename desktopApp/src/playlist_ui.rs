//! Playlist aberta: capa, nome editável e ações no cabeçalho, a lista de episódios, e os
//! seletores de capa e de adicionar ao playlist. O estado da playlist mora em `main.rs`.

use super::*;

/// Lado da capa no cabeçalho, que também é a altura do bloco de cima.
const PL_HEADER_H: f32 = 152.0;
/// Altura de uma linha da lista e o respiro entre a linha de títulos e a primeira.
const PL_ROW_H: f32 = 56.0;
/// Respiro entre a capa e a faixa de títulos.
const PL_HEAD_GAP: f32 = 20.0;
/// Respiro entre a capa e a coluna de texto ao lado dela.
const PL_COVER_GAP: f32 = 22.0;
/// Altura dos três botões do cabeçalho da playlist.
const PL_BTN_H: f32 = 42.0;
/// Colunas da lista: onde o título começa, e a distância do anime até a direita.
const PL_TITLE_X: f32 = 110.0;
const PL_ANIME_X: f32 = 250.0;
/// Passo das linhas do seletor de capa e o recuo lateral dele.
const COVER_ROW_H: f32 = 44.0;
const COVER_PAD: f32 = 8.0;
/// Recuo lateral das linhas do seletor de playlists.
const PICK_PAD: f32 = 6.0;
const PL_ROWS_TOP: f32 = 26.0;

impl App {
    /// Playlist aberta: capa, nome editável, ações e a lista de episódios.
    pub(crate) fn playlist_view(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        let action = self.playlist_draw(ui, p, rect);
        self.apply_playlist(ui.ctx(), action);
    }

    /// Executa o que a tela da playlist pediu. Só aqui o estado muda.
    fn apply_playlist(&mut self, ctx: &egui::Context, action: PlaylistAction) {
        if let Some(height) = action.content_h {
            self.explorer.content_h = height;
        }
        if let Some(scroll) = action.scroll {
            self.explorer.scroll = scroll;
        }
        for entry in &action.covers {
            self.catalog.ensure_cover(entry);
        }
        if let Some(name) = &action.cover_file {
            let ja_estava = self
                .playlists
                .custom
                .as_ref()
                .is_some_and(|(k, _)| k == name);
            self.playlists.ensure_cover(ctx, name);
            if !ja_estava {
                // A textura chegou neste quadro: sem o pedido, a capa só apareceria no próximo
                // evento do mouse.
                ctx.request_repaint();
            }
        }
        if action.close {
            self.playlists.active = None;
            return;
        }
        if let Some(anchor) = action.open_cover_picker {
            self.playlists.cover_picker = true;
            self.playlists.cover_anchor = Some(anchor);
            self.playlists.cover_error = None;
        }
        if let Some(name) = action.start_rename {
            self.playlists.rename = Some(name);
            self.playlists.rename_fresh = true;
        }
        if let Some(buf) = action.rename_buf {
            self.playlists.rename = Some(buf);
        }
        if action.rename_fresh_used {
            self.playlists.rename_fresh = false;
        }
        if let Some(name) = action.rename_to {
            if let Some(id) = self.playlists.active {
                if let Some(pl) = self.playlists.store.get_mut(id) {
                    pl.name = name;
                }
                self.playlists.save();
            }
        }
        if action.rename_finish {
            self.playlists.rename = None;
        }
        if let Some(i) = action.remove_item {
            if let Some(id) = self.playlists.active {
                self.playlists.store.remove_item(id, i);
                self.playlists.save();
            }
        }
        if let Some((i, shuffle)) = action.play {
            if let Some(id) = self.playlists.active {
                self.play_playlist(ctx, id, i, shuffle);
            }
        }
        if action.leave {
            self.playlists.active = None;
            self.go(ctx, String::new());
        }
    }

    /// A tela da playlist: capa, título, ações e as linhas. Só lê estado e devolve o que os cliques
    /// pediram.
    fn playlist_draw(&self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) -> PlaylistAction {
        let mut action = PlaylistAction::default();
        let Some(id) = self.playlists.active else {
            return action;
        };
        let Some(pl) = self.playlists.store.get(id) else {
            action.close = true;
            return action;
        };

        let height = playlist_height(pl.items.len());
        action.content_h = Some(height);
        let scroll = self
            .explorer
            .scrolled(ui, rect, (height - rect.height()).max(0.0));
        action.scroll = Some(scroll);
        let outer = Rect::from_min_size(
            pos2(rect.left(), rect.top() - scroll),
            vec2(rect.width(), height),
        );

        let mosaic = self.playlist_cover(ui, p, PlaylistSpec { rect: outer, pl }, &mut action);
        self.playlist_title(ui, p, PlaylistSpec { rect: mosaic, pl }, &mut action);
        let has_items = !pl.items.is_empty();
        self.playlist_actions(ui, p, PlaylistSpec { rect: mosaic, pl }, &mut action);

        let head_y = outer.top() + PL_HEADER_H + PL_HEAD_GAP;
        playlist_table_head(p, outer, head_y);

        if !has_items {
            centered(
                p,
                rect.center().x,
                head_y + 80.0,
                "Playlist vazia: adicione episódios pelo acervo",
            );
            return action;
        }
        self.playlist_rows(
            ui,
            p,
            RowsSpec {
                outer,
                clip: rect,
                pl,
                head_y,
            },
            &mut action,
        );
        action
    }

    /// Capa: a escolhida pelo usuário, senão a do primeiro episódio que exista no catálogo. Clicar
    /// abre o seletor. Devolve o quadrado da capa.
    fn playlist_cover(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        spec: PlaylistSpec,
        action: &mut PlaylistAction,
    ) -> Rect {
        let PlaylistSpec { rect: outer, pl } = spec;
        let chosen = if pl.cover.is_none() {
            self.catalog.entries.as_ref().and_then(|c| {
                pl.items.iter().find_map(|item| {
                    c.iter()
                        .find(|e| item.path.starts_with(&e.folder()))
                        .cloned()
                })
            })
        } else {
            cover_anime_id(pl.cover.as_deref()).and_then(|want| {
                self.catalog
                    .entries
                    .as_ref()
                    .and_then(|c| c.iter().find(|e| e.id == want).cloned())
            })
        };
        let local = cover_local_file(pl.cover.as_deref());
        if let Some(e) = &chosen {
            action.covers.push(e.clone());
        }
        if let Some(name) = &local {
            action.cover_file = Some(name.clone());
        }
        let mosaic = Rect::from_min_size(outer.min, vec2(PL_HEADER_H, PL_HEADER_H));
        p.rect_filled(mosaic, CornerRadius::same(12), SURFACE_ELEVATED());
        let cover_tex = local
            .as_ref()
            .and_then(|n| {
                self.playlists
                    .custom
                    .as_ref()
                    .filter(|(k, _)| k == n)
                    .and_then(|(_, t)| t.as_ref())
            })
            .or_else(|| chosen.as_ref().and_then(|e| self.catalog.covers.get(e.id)))
            .cloned();
        match &cover_tex {
            Some(tex) => draw_cover(p, tex, mosaic.shrink(4.0)),
            None => icons::draw(
                p,
                Rect::from_center_size(mosaic.center(), vec2(36.0, 36.0)),
                Icon::List,
                MUTED(),
                2.0,
            ),
        }

        // Clicar na imagem abre o seletor; sob o rato, a pastilha avisa.
        let cover_resp = ui
            .interact(mosaic, ui.scope_id().with("pl-cover"), Sense::click())
            .on_hover_text("Trocar capa");
        if cover_resp.hovered() {
            let pill = Rect::from_min_size(
                pos2(mosaic.left() + 8.0, mosaic.bottom() - 34.0),
                vec2(mosaic.width() - 16.0, 26.0),
            );
            p.rect_filled(pill, CornerRadius::same(6), OVERLAY());
            icons::draw(
                p,
                Rect::from_center_size(pos2(pill.left() + 14.0, pill.center().y), vec2(12.0, 12.0)),
                Icon::Pencil,
                WHITE(),
                2.0,
            );
            text(
                p,
                pos2(pill.left() + 26.0, pill.center().y - 8.0),
                "Trocar capa",
                font(12.0, 600),
                WHITE(),
            );
        }
        if cover_resp.clicked() {
            action.open_cover_picker = Some(mosaic);
        }
        mosaic
    }

    /// Rótulo, nome com o lápis (ou o campo de edição no lugar) e a linha de números da playlist.
    fn playlist_title(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        spec: PlaylistSpec,
        action: &mut PlaylistAction,
    ) {
        let PlaylistSpec { rect: mosaic, pl } = spec;
        let tx = mosaic.right() + PL_COVER_GAP;
        text(
            p,
            pos2(tx, mosaic.top() + 4.0),
            "PLAYLIST",
            font(11.0, 700),
            PRIMARY(),
        );

        let mut rename_to: Option<(String, bool)> = None;
        if let Some(atual) = &self.playlists.rename {
            // O campo desenha o texto que está digitando; quem guarda é o apply.
            let mut buf = atual.clone();
            let field = Rect::from_min_size(pos2(tx - 6.0, mosaic.top() + 20.0), vec2(360.0, 36.0));
            p.rect_filled(
                field,
                CornerRadius::same(RADIUS_CONTROL),
                SURFACE_ELEVATED(),
            );
            p.rect_stroke(
                field,
                CornerRadius::same(RADIUS_CONTROL),
                Stroke::new(1.0, PRIMARY()),
                StrokeKind::Inside,
            );
            let resp = ui.put(
                field.shrink2(vec2(8.0, 2.0)),
                egui::TextEdit::singleline(&mut buf)
                    .id(ui.scope_id().with("pl-rename-field"))
                    .font(font(24.0, 700))
                    .text_color(FOREGROUND())
                    .frame(egui::Frame::NONE)
                    .align(egui::Align2::LEFT_CENTER),
            );
            if resp.changed() {
                action.rename_buf = Some(buf.clone());
            }
            if self.playlists.rename_fresh {
                resp.request_focus();
                action.rename_fresh_used = true;
            }
            let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if esc || resp.lost_focus() {
                rename_to = Some((buf.trim().to_owned(), esc));
            }
        } else {
            let name_txt = truncate(&pl.name, 40);
            text(
                p,
                pos2(tx, mosaic.top() + 24.0),
                &name_txt,
                font(26.0, 700),
                FOREGROUND(),
            );
            let pen = Rect::from_min_size(
                pos2(
                    tx + text_width_p(p, &name_txt, font(26.0, 700)) + 10.0,
                    mosaic.top() + 30.0,
                ),
                vec2(22.0, 22.0),
            );
            let pen_resp = ui
                .interact(pen, ui.scope_id().with("pl-rename-btn"), Sense::click())
                .on_hover_text("Renomear playlist");
            icons::draw(
                p,
                Rect::from_center_size(pen.center(), vec2(13.0, 13.0)),
                Icon::Pencil,
                if pen_resp.hovered() {
                    PRIMARY()
                } else {
                    MUTED()
                },
                2.0,
            );
            if pen_resp.clicked() {
                action.start_rename = Some(pl.name.clone());
            }
        }
        if let Some((name, cancelled)) = rename_to {
            action.rename_finish = true;
            if !cancelled && !name.is_empty() && name != pl.name {
                action.rename_to = Some(name);
            }
        }

        text(
            p,
            pos2(tx, mosaic.top() + 62.0),
            &playlist_meta(&pl.items),
            font(13.0, 400),
            MUTED(),
        );
    }

    /// Reproduzir, aleatório e o atalho para voltar ao acervo e escolher mais episódios.
    fn playlist_actions(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        spec: PlaylistSpec,
        action: &mut PlaylistAction,
    ) {
        let PlaylistSpec { rect: mosaic, pl } = spec;
        let has_items = !pl.items.is_empty();
        let tx = mosaic.right() + PL_COVER_GAP;
        let by = mosaic.bottom() - 42.0;
        if primary_button(
            ui,
            p,
            ButtonSpec {
                rect: Rect::from_min_size(pos2(tx, by), vec2(148.0, PL_BTN_H)),
                id: ui.scope_id().with("pl-play"),
                enabled: has_items,
                tooltip: "Tocar a playlist",
            },
            "Reproduzir",
        )
        .clicked()
            && has_items
        {
            action.play = Some((0, false));
        }
        if secondary_button(
            ui,
            p,
            ButtonSpec {
                rect: Rect::from_min_size(pos2(tx + 160.0, by), vec2(118.0, PL_BTN_H)),
                id: ui.scope_id().with("pl-shuffle"),
                enabled: has_items,
                tooltip: "Ordem aleatória",
            },
            "Aleatório",
        )
        .clicked()
            && has_items
        {
            action.play = Some((0, true));
        }
        if secondary_button(
            ui,
            p,
            ButtonSpec {
                rect: Rect::from_min_size(pos2(tx + 290.0, by), vec2(188.0, PL_BTN_H)),
                id: ui.scope_id().with("pl-add"),
                enabled: true,
                tooltip: "Voltar ao acervo e escolher o que entra",
            },
            "Adicionar episódios",
        )
        .clicked()
        {
            action.leave = true;
        }
    }

    /// As linhas da playlist: numeração, capa, título, anime e tamanho, cada uma com o X de remover.
    fn playlist_rows(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        spec: RowsSpec,
        action: &mut PlaylistAction,
    ) {
        let RowsSpec {
            outer,
            clip,
            pl,
            head_y,
        } = spec;
        let mut play = None;
        let mut remove = None;
        for (i, item) in pl.items.iter().enumerate() {
            let row = playlist_row_rect(outer, head_y, i);
            if !clip.intersects(row) {
                continue;
            }
            // Id próprio do X: a lixeira da sidebar e o X da linha da playlist aberta convivem no
            // mesmo frame, e id repetido compartilha hover/clique (um clique vira os dois).
            let line = RowLine {
                rect: row,
                clip,
                id: ui.scope_id().with(("pl-row", i)),
                x_id: ui.scope_id().with(("pl-item-rm", i)),
                x_tooltip: "Remover da playlist",
                active: false,
                outline: false,
                radius: RADIUS_CONTROL,
                x_offset: vec2(-40.0, 14.0),
                x_size: 28.0,
                x_icon: 12.0,
            };
            let hit = line.show(ui, p, || {
                text(
                    p,
                    pos2(row.left() + 8.0, row.center().y - 8.0),
                    &(i + 1).to_string(),
                    font(12.0, 500),
                    MUTED(),
                );

                // Cada linha usa a capa do próprio anime, não a do primeiro item.
                let row_entry = self.catalog.entries.as_ref().and_then(|c| {
                    c.iter()
                        .find(|e| item.path.starts_with(&e.folder()))
                        .cloned()
                });
                if let Some(e) = &row_entry {
                    action.covers.push(e.clone());
                }
                let thumb = Rect::from_min_size(
                    pos2(row.left() + 34.0, row.top() + 10.0),
                    vec2(64.0, 36.0),
                );
                match row_entry
                    .as_ref()
                    .and_then(|e| self.catalog.covers.get(e.id))
                {
                    Some(tex) => draw_cover(p, tex, thumb),
                    None => {
                        p.rect_filled(thumb, CornerRadius::same(4), SURFACE());
                    }
                }

                let series = row_entry
                    .as_ref()
                    .map(|e| e.title.clone())
                    .or_else(|| {
                        anime_of(&item.path)
                            .and_then(|p| p.rsplit('/').next().map(|s| s.to_owned()))
                    })
                    .unwrap_or_default();
                let title_x = row.left() + PL_TITLE_X;
                let anime_x = outer.right() - PL_ANIME_X;
                let title = truncate_w(p, &item.name, font(14.0, 600), anime_x - title_x - 24.0);
                text(
                    p,
                    pos2(title_x, row.center().y - 9.0),
                    &title,
                    font(14.0, 600),
                    FOREGROUND(),
                );
                text(
                    p,
                    pos2(anime_x, row.center().y - 8.0),
                    &truncate_w(p, &series, font(12.0, 400), outer.right() - 104.0 - anime_x),
                    font(12.0, 400),
                    MUTED(),
                );
                let size = format_size(item.size);
                let size_w = text_width_p(p, &size, font(12.0, 400));
                text(
                    p,
                    pos2(outer.right() - 40.0 - size_w, row.center().y - 8.0),
                    &size,
                    font(12.0, 400),
                    MUTED(),
                );
            });
            if hit.x {
                remove = Some(i);
            } else if hit.row {
                play = Some(i);
            }
        }

        if let Some(i) = remove {
            action.remove_item = Some(i);
        } else if let Some(i) = play {
            action.play = Some((i, false));
        }
    }

    /// Seletor de capa: um anime da playlist (capa do catálogo) ou imagem do computador.
    pub(crate) fn pl_cover_picker_ui(&mut self, ui: &mut egui::Ui, p: &egui::Painter) {
        let action = self.cover_picker_draw(ui, p);
        self.apply_cover_picker(action);
    }

    /// Executa o que o seletor de capa pediu.
    fn apply_cover_picker(&mut self, action: CoverPickerAction) {
        for entry in &action.covers {
            self.catalog.ensure_cover(entry);
        }
        if action.close {
            self.playlists.cover_picker = false;
        }
        if action.pick_file {
            if let Some(id) = self.playlists.active {
                self.pick_cover_file(id);
            }
        }
        if let Some(spec) = action.set_cover {
            if let Some(id) = self.playlists.active {
                self.set_cover(id, spec);
            }
            self.playlists.cover_picker = false;
        }
    }

    /// O seletor de capa desenhado ao lado do quadrado da capa.
    fn cover_picker_draw(&self, ui: &mut egui::Ui, p: &egui::Painter) -> CoverPickerAction {
        let mut action = CoverPickerAction::default();
        if !self.playlists.cover_picker {
            return action;
        }
        let (Some(anchor), Some(id)) = (self.playlists.cover_anchor, self.playlists.active) else {
            action.close = true;
            return action;
        };
        let Some(pl) = self.playlists.store.get(id) else {
            action.close = true;
            return action;
        };

        let mut picks: Vec<catalog::Entry> = Vec::new();
        if let Some(cat) = &self.catalog.entries {
            for item in &pl.items {
                if let Some(e) = cat
                    .iter()
                    .find(|e| !e.image.is_empty() && item.path.starts_with(&e.folder()))
                {
                    if !picks.iter().any(|q| q.id == e.id) {
                        picks.push(e.clone());
                    }
                    if picks.len() == 4 {
                        break;
                    }
                }
            }
        }
        action.covers.extend(picks.iter().cloned());

        let custom = pl.cover.is_some();
        let w = 300.0;
        let h = 30.0
            + picks.len() as f32 * COVER_ROW_H
            + 8.0
            + 40.0
            + if custom { 40.0 } else { 0.0 }
            + 26.0;
        let max_x = (ui.clip_rect().right() - 8.0).max(anchor.left() + w);
        let x = (anchor.right() + 12.0).min(max_x - w).max(anchor.left());
        let panel = Rect::from_min_size(pos2(x, anchor.top()), vec2(w, h));

        let pointer = ui.input(|i| i.pointer.interact_pos());
        if ui.input(|i| i.pointer.any_click())
            && pointer
                .map(|q| !panel.contains(q) && !anchor.contains(q))
                .unwrap_or(false)
        {
            action.close = true;
            return action;
        }

        p.rect_filled(
            panel.translate(vec2(0.0, 4.0)),
            CornerRadius::same(RADIUS_TABLE),
            SHADOW(),
        );
        p.rect_filled(panel, CornerRadius::same(RADIUS_TABLE), SURFACE());
        p.rect_stroke(
            panel,
            CornerRadius::same(RADIUS_TABLE),
            Stroke::new(1.0, BORDER()),
            StrokeKind::Inside,
        );
        text(
            p,
            pos2(panel.left() + 12.0, panel.top() + 10.0),
            "Capa da playlist",
            font(12.0, 600),
            MUTED(),
        );

        let mut set: Option<Option<String>> = None;
        let mut y = panel.top() + 30.0;
        for e in &picks {
            let row = Rect::from_min_size(
                pos2(panel.left() + COVER_PAD, y),
                vec2(w - COVER_PAD * 2.0, 40.0),
            );
            let resp = ui.interact(
                row,
                ui.scope_id().with(("pl-cover-pick", e.id)),
                Sense::click(),
            );
            if resp.hovered() {
                p.rect_filled(row, CornerRadius::same(6), SECONDARY_HALF());
            }
            let thumb =
                Rect::from_min_size(pos2(row.left() + 4.0, row.top() + 4.0), vec2(28.0, 32.0));
            match self.catalog.covers.get(e.id) {
                Some(tex) => draw_cover(p, tex, thumb),
                None => {
                    p.rect_filled(thumb, CornerRadius::same(4), SURFACE_ELEVATED());
                }
            }
            let spec = format!("anime:{}", e.id);
            let selected = pl.cover.as_deref() == Some(spec.as_str());
            let label = truncate_w(p, &e.title, font(12.0, 500), w - 92.0);
            text(
                p,
                pos2(thumb.right() + 8.0, row.center().y - 8.0),
                &label,
                font(12.0, 500),
                if selected { PRIMARY() } else { FOREGROUND() },
            );
            if resp.clicked() {
                set = Some(Some(spec));
            }
            y += COVER_ROW_H;
        }

        y += 8.0;
        let file_btn = Rect::from_min_size(
            pos2(panel.left() + COVER_PAD, y),
            vec2(w - COVER_PAD * 2.0, 32.0),
        );
        if secondary_button(
            ui,
            p,
            ButtonSpec {
                rect: file_btn,
                id: ui.scope_id().with("pl-cover-file"),
                enabled: true,
                tooltip: "Abrir um PNG ou JPG do computador",
            },
            "Escolher imagem…",
        )
        .clicked()
        {
            action.pick_file = true;
            return action;
        }
        y += 40.0;

        if custom {
            let reset = Rect::from_min_size(
                pos2(panel.left() + COVER_PAD, y),
                vec2(w - COVER_PAD * 2.0, 32.0),
            );
            if secondary_button(
                ui,
                p,
                ButtonSpec {
                    rect: reset,
                    id: ui.scope_id().with("pl-cover-reset"),
                    enabled: true,
                    tooltip: "Remove a capa escolhida",
                },
                "Voltar à capa do anime",
            )
            .clicked()
            {
                set = Some(None);
            }
            y += 40.0;
        }
        if let Some(e) = &self.playlists.cover_error {
            text(
                p,
                pos2(panel.left() + 12.0, y),
                &truncate(e, 42),
                font(11.0, 400),
                DESTRUCTIVE(),
            );
        }

        if let Some(spec) = set {
            action.set_cover = Some(spec);
        }
        action
    }

    pub(crate) fn playlist_picker_ui(&mut self, ui: &mut egui::Ui, p: &egui::Painter) {
        let action = self.picker_draw(ui, p);
        self.apply_playlist_picker(action);
    }

    /// Executa o que o seletor de adicionar pediu.
    fn apply_playlist_picker(&mut self, action: PickerAction) {
        if action.close {
            self.playlists.picker = false;
            if action.drop_pending {
                self.playlists.pending.clear();
            }
            return;
        }
        if action.target.is_none() && !action.create_new {
            return;
        }
        let id = match action.target {
            Some(id) => id,
            None => self.playlists.store.create(""),
        };
        let items = std::mem::take(&mut self.playlists.pending);
        if self.playlists.store.add(id, items) > 0 {
            self.playlists.save();
        }
        self.playlists.target = Some(id);
        self.playlists.picker = false;
    }

    /// O seletor de adicionar: as playlists que existem e a linha de criar uma nova.
    fn picker_draw(&self, ui: &mut egui::Ui, p: &egui::Painter) -> PickerAction {
        let mut action = PickerAction::default();
        if !self.playlists.picker {
            return action;
        }
        let Some(anchor) = self.playlists.picker_anchor else {
            action.close = true;
            return action;
        };
        let row_h = 36.0;
        let shown = self.playlists.store.playlists.len().min(6);
        let w = 260.0;
        let h = 8.0 + shown as f32 * row_h + row_h + 8.0;
        let x = (anchor.right() - w).max(12.0);
        let panel = Rect::from_min_size(pos2(x, anchor.top() - 6.0 - h), vec2(w, h));

        let pointer = ui.input(|i| i.pointer.interact_pos());
        if ui.input(|i| i.pointer.any_click())
            && pointer
                .map(|pos| !panel.contains(pos) && !anchor.contains(pos))
                .unwrap_or(false)
        {
            action.close = true;
            action.drop_pending = true;
            return action;
        }

        p.rect_filled(
            panel.translate(vec2(0.0, 4.0)),
            CornerRadius::same(RADIUS_TABLE),
            SHADOW(),
        );
        p.rect_filled(panel, CornerRadius::same(RADIUS_TABLE), SURFACE());
        p.rect_stroke(
            panel,
            CornerRadius::same(RADIUS_TABLE),
            Stroke::new(1.0, BORDER()),
            StrokeKind::Inside,
        );

        let mut chosen = None;
        for (i, pl) in self.playlists.store.playlists.iter().take(6).enumerate() {
            let row = Rect::from_min_size(
                pos2(
                    panel.left() + PICK_PAD,
                    panel.top() + 8.0 + i as f32 * row_h,
                ),
                vec2(w - PICK_PAD * 2.0, row_h),
            );
            let resp = ui.interact(row, ui.scope_id().with(("pl-pick", i)), Sense::click());
            if resp.hovered() {
                p.rect_filled(row, CornerRadius::same(6), SECONDARY_HALF());
            }
            icons::draw(
                p,
                Rect::from_center_size(pos2(row.left() + 16.0, row.center().y), vec2(13.0, 13.0)),
                Icon::List,
                MUTED(),
                2.0,
            );
            text(
                p,
                pos2(row.left() + 32.0, row.center().y - 8.0),
                &truncate(&pl.name, 28),
                font(13.0, 500),
                FOREGROUND(),
            );
            if resp.clicked() {
                chosen = Some(pl.id);
            }
        }

        let new_row = Rect::from_min_size(
            pos2(
                panel.left() + PICK_PAD,
                panel.top() + 8.0 + shown as f32 * row_h,
            ),
            vec2(w - PICK_PAD * 2.0, row_h),
        );
        let new_resp = ui.interact(new_row, ui.scope_id().with("pl-pick-new"), Sense::click());
        if new_resp.hovered() {
            p.rect_filled(new_row, CornerRadius::same(6), SECONDARY_HALF());
        }
        icons::draw(
            p,
            Rect::from_center_size(
                pos2(new_row.left() + 16.0, new_row.center().y),
                vec2(13.0, 13.0),
            ),
            Icon::Plus,
            PRIMARY(),
            2.0,
        );
        text(
            p,
            pos2(new_row.left() + 32.0, new_row.center().y - 8.0),
            "Nova playlist",
            font(13.0, 500),
            PRIMARY(),
        );

        if chosen.is_some() || new_resp.clicked() {
            action.target = chosen;
            action.create_new = new_resp.clicked();
        }
        action
    }
}

/// O que os cliques da tela da playlist pedem, para aplicar depois de desenhar.
#[derive(Default)]
struct PlaylistAction {
    /// A playlist aberta não existe mais: fecha a tela.
    close: bool,
    /// Altura do conteúdo, para a barra de rolagem do explorador.
    content_h: Option<f32>,
    /// Rolagem já travada no que cabe.
    scroll: Option<f32>,
    /// Capas do catálogo que o desenho viu e precisam ser carregadas.
    covers: Vec<catalog::Entry>,
    /// Capa de arquivo local a carregar (nome dentro de `covers/`).
    cover_file: Option<String>,
    /// Abrir o seletor de capa, ancorado no quadrado da capa.
    open_cover_picker: Option<Rect>,
    /// Começar a renomear, com o nome atual no campo.
    start_rename: Option<String>,
    /// Texto digitado no campo de renomear.
    rename_buf: Option<String>,
    /// O campo novo já pediu foco (o pedido vale uma vez só).
    rename_fresh_used: bool,
    /// Nome novo, quando a edição terminou com um nome válido.
    rename_to: Option<String>,
    /// A edição terminou: fecha o campo.
    rename_finish: bool,
    /// Índice a remover da playlist aberta.
    remove_item: Option<usize>,
    /// Tocar a partir de: (índice, aleatório).
    play: Option<(usize, bool)>,
    /// Sair da playlist e voltar ao acervo para escolher mais episódios.
    leave: bool,
}

/// O que o seletor de capa pede.
#[derive(Default)]
struct CoverPickerAction {
    /// Fechar o seletor.
    close: bool,
    /// Capas do catálogo que faltam carregar.
    covers: Vec<catalog::Entry>,
    /// Escolher uma imagem do computador.
    pick_file: bool,
    /// Capa escolhida: `Some(None)` volta para a do anime.
    set_cover: Option<Option<String>>,
}

/// O que o seletor de adicionar pede.
#[derive(Default)]
struct PickerAction {
    /// Fechar o seletor.
    close: bool,
    /// Fechar também descarta o que esperava ser adicionado.
    drop_pending: bool,
    /// Playlist escolhida na lista.
    target: Option<u64>,
    /// A linha "Nova playlist": cria uma e adiciona nela.
    create_new: bool,
}

/// Altura total da playlist aberta: cabeçalho, faixa dos títulos e as linhas.
fn playlist_height(n: usize) -> f32 {
    PL_HEADER_H + PL_HEAD_GAP + PL_ROWS_TOP + n as f32 * PL_ROW_H + 8.0
}

/// Retângulo da linha `i`, abaixo da faixa de títulos.
fn playlist_row_rect(outer: Rect, head_y: f32, i: usize) -> Rect {
    Rect::from_min_size(
        pos2(outer.left(), head_y + PL_ROWS_TOP + i as f32 * PL_ROW_H),
        vec2(outer.width(), PL_ROW_H),
    )
}

/// A playlist aberta e o retângulo em que a peça desenha: a lista inteira para a capa, o quadrado da
/// capa para o título e para os botões.
#[derive(Clone, Copy)]
struct PlaylistSpec<'a> {
    rect: Rect,
    pl: &'a playlist::Playlist,
}

/// As linhas da playlist enquanto se desenham: onde a lista inteira cai, o recorte visível, a
/// playlist aberta e a linha da faixa de títulos.
#[derive(Clone, Copy)]
struct RowsSpec<'a> {
    outer: Rect,
    clip: Rect,
    pl: &'a playlist::Playlist,
    head_y: f32,
}

/// Id do anime dentro de uma capa `anime:<id>`; qualquer outra especificação não aponta para o
/// catálogo.
fn cover_anime_id(spec: Option<&str>) -> Option<i64> {
    spec?.strip_prefix("anime:")?.parse().ok()
}

/// Nome do arquivo de capa em `file:<nome>`.
fn cover_local_file(spec: Option<&str>) -> Option<String> {
    spec?.strip_prefix("file:").map(|s| s.to_owned())
}

/// Linha de números da playlist: quantos episódios, de quantos animes, e o tamanho somado.
fn playlist_meta(items: &[playlist::Item]) -> String {
    let animes: BTreeSet<String> = items.iter().filter_map(|i| anime_of(&i.path)).collect();
    let bytes: i64 = items.iter().map(|i| i.size).sum();
    format!(
        "{} episódios • {} animes • {}",
        items.len(),
        animes.len(),
        format_size(bytes)
    )
}

/// Faixa de títulos acima das linhas, com o nome de cada coluna.
fn playlist_table_head(p: &egui::Painter, outer: Rect, head_y: f32) {
    p.hline(
        outer.left()..=outer.right(),
        head_y,
        Stroke::new(1.0, BORDER_HALF()),
    );
    text(
        p,
        pos2(outer.left() + PL_TITLE_X, head_y + 8.0),
        "TÍTULO",
        font(11.0, 600),
        MUTED(),
    );
    text(
        p,
        pos2(outer.right() - PL_ANIME_X, head_y + 8.0),
        "ANIME",
        font(11.0, 600),
        MUTED(),
    );
    text(
        p,
        pos2(outer.right() - 96.0, head_y + 8.0),
        "TAMANHO",
        font(11.0, 600),
        MUTED(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(path: &str, size: i64) -> playlist::Item {
        playlist::Item {
            path: path.to_owned(),
            name: path.rsplit('/').next().unwrap_or(path).to_owned(),
            size,
        }
    }

    #[test]
    fn a_altura_da_playlist_cresce_uma_linha_por_episodio() {
        let vazia = playlist_height(0);
        assert_eq!(vazia, PL_HEADER_H + 20.0 + PL_ROWS_TOP + 8.0);
        assert_eq!(playlist_height(1) - vazia, PL_ROW_H);
        assert_eq!(playlist_height(12) - vazia, 12.0 * PL_ROW_H);
    }

    #[test]
    fn as_linhas_comecam_abaixo_da_faixa_de_titulos() {
        let outer = Rect::from_min_size(pos2(20.0, 80.0), vec2(900.0, playlist_height(3)));
        let head_y = outer.top() + PL_HEADER_H + 20.0;

        let primeira = playlist_row_rect(outer, head_y, 0);
        assert_eq!(primeira.top(), head_y + PL_ROWS_TOP);
        assert_eq!(primeira.left(), outer.left());
        assert_eq!(primeira.width(), outer.width());
        assert_eq!(primeira.height(), PL_ROW_H);
        assert_eq!(
            playlist_row_rect(outer, head_y, 1).top() - primeira.top(),
            PL_ROW_H
        );
    }

    #[test]
    fn a_especificacao_da_capa_diz_de_onde_vem_a_imagem() {
        assert_eq!(cover_anime_id(Some("anime:4242")), Some(4242));
        assert_eq!(
            cover_anime_id(Some("file:minha.png")),
            None,
            "capa de arquivo não é do catálogo"
        );
        assert_eq!(cover_anime_id(None), None);
        assert_eq!(cover_anime_id(Some("anime:xx")), None);

        assert_eq!(
            cover_local_file(Some("file:minha.png")).as_deref(),
            Some("minha.png")
        );
        assert_eq!(cover_local_file(Some("anime:1")), None);
        assert_eq!(cover_local_file(None), None);
    }

    #[test]
    fn a_linha_de_numeros_conta_episodios_animes_e_o_tamanho() {
        assert_eq!(
            playlist_meta(&[]),
            format!("0 episódios • 0 animes • {}", format_size(0))
        );

        let itens = vec![
            item("Animes/Re Zero/01.mkv", 1_000),
            item("Animes/Re Zero/02.mkv", 2_000),
            item("Animes/Bocchi/01.mkv", 3_000),
        ];
        assert_eq!(
            playlist_meta(&itens),
            format!("3 episódios • 2 animes • {}", format_size(6_000))
        );
    }
}
