//! Playlist aberta: capa, nome editável e ações no cabeçalho, a lista de episódios, e os
//! seletores de capa e de adicionar ao playlist. O estado da playlist mora em `main.rs`.

use super::*;

impl App {
    /// Capítulos guardados no contêiner, listados como arquivos: clicar abre no leitor de mangá.
    pub(crate) fn playlist_view(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        let Some(id) = self.active_playlist else { return };
        let Some(pl) = self.playlists.get(id).cloned() else {
            self.active_playlist = None;
            return;
        };

        let header = 152.0;
        let head_offset = header + 20.0;
        let height = head_offset + 26.0 + pl.items.len() as f32 * 56.0 + 8.0;
        self.content_h = height;
        self.handle_scroll(ui, rect, (height - rect.height()).max(0.0));
        let outer = Rect::from_min_size(pos2(rect.left(), rect.top() - self.scroll), vec2(rect.width(), height));

        // Capa: a escolhida pelo usuário, senão a do primeiro episódio que exista no catálogo.
        let chosen = match pl.cover.as_deref() {
            Some(spec) => match spec.strip_prefix("anime:").and_then(|s| s.parse::<i64>().ok()) {
                Some(want) => self.catalog.as_ref().and_then(|c| c.iter().find(|e| e.id == want).cloned()),
                None => None,
            },
            None => self.catalog.as_ref().and_then(|c| {
                pl.items.iter().find_map(|item| c.iter().find(|e| item.path.starts_with(&e.folder())).cloned())
            }),
        };
        let local = pl.cover.as_deref().and_then(|s| s.strip_prefix("file:")).map(|s| s.to_owned());
        if let Some(e) = &chosen {
            self.ensure_cover(e);
        }
        if let Some(name) = &local {
            self.ensure_pl_cover(ui.ctx(), name);
        }
        let mosaic = Rect::from_min_size(outer.min, vec2(header, header));
        p.rect_filled(mosaic, CornerRadius::same(12), SURFACE_ELEVATED());
        let cover_tex = local
            .as_ref()
            .and_then(|n| self.pl_custom.as_ref().filter(|(k, _)| k == n).and_then(|(_, t)| t.as_ref()))
            .or_else(|| chosen.as_ref().and_then(|e| self.covers.get(e.id)))
            .cloned();
        match &cover_tex {
            Some(tex) => draw_cover(p, tex, mosaic.shrink(4.0)),
            None => icons::draw(p, Rect::from_center_size(mosaic.center(), vec2(36.0, 36.0)), Icon::List, MUTED(), 2.0),
        }

        let animes: BTreeSet<String> = pl.items.iter().filter_map(|i| anime_of(&i.path)).collect();
        let bytes: i64 = pl.items.iter().map(|i| i.size).sum();
        let meta = format!("{} episódios • {} animes • {}", pl.items.len(), animes.len(), format_size(bytes));
        let tx = mosaic.right() + 22.0;
        text(p, pos2(tx, mosaic.top() + 4.0), "PLAYLIST", font(11.0, 700), PRIMARY());

        // Nome: clique no lápis troca por um campo de edição no lugar.
        let mut rename_to: Option<(String, bool)> = None;
        if let Some(buf) = self.pl_rename.as_mut() {
            let field = Rect::from_min_size(pos2(tx - 6.0, mosaic.top() + 20.0), vec2(360.0, 36.0));
            p.rect_filled(field, CornerRadius::same(RADIUS_CONTROL), SURFACE_ELEVATED());
            p.rect_stroke(field, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, PRIMARY()), StrokeKind::Inside);
            let resp = ui.put(
                field.shrink2(vec2(8.0, 2.0)),
                egui::TextEdit::singleline(buf)
                    .id(ui.scope_id().with("pl-rename-field"))
                    .font(font(24.0, 700))
                    .text_color(FOREGROUND())
                    .frame(egui::Frame::NONE)
                    .align(egui::Align2::LEFT_CENTER),
            );
            if self.pl_rename_fresh {
                resp.request_focus();
                self.pl_rename_fresh = false;
            }
            let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if esc || resp.lost_focus() {
                rename_to = Some((buf.trim().to_owned(), esc));
            }
        } else {
            let name_txt = truncate(&pl.name, 40);
            text(p, pos2(tx, mosaic.top() + 24.0), &name_txt, font(26.0, 700), FOREGROUND());
            let pen = Rect::from_min_size(pos2(tx + text_width_p(p, &name_txt, font(26.0, 700)) + 10.0, mosaic.top() + 30.0), vec2(22.0, 22.0));
            let pen_resp = ui.interact(pen, ui.scope_id().with("pl-rename-btn"), Sense::click()).on_hover_text("Renomear playlist");
            icons::draw(
                p,
                Rect::from_center_size(pen.center(), vec2(13.0, 13.0)),
                Icon::Pencil,
                if pen_resp.hovered() { PRIMARY() } else { MUTED() },
                2.0,
            );
            if pen_resp.clicked() {
                self.pl_rename = Some(pl.name.clone());
                self.pl_rename_fresh = true;
            }
        }
        if let Some((name, cancelled)) = rename_to {
            if !cancelled && !name.is_empty() && name != pl.name {
                if let Some(p2) = self.playlists.get_mut(id) {
                    p2.name = name;
                }
                self.save_playlists();
            }
            self.pl_rename = None;
        }

        // Capa: clicar na imagem abre o seletor.
        let cover_resp = ui.interact(mosaic, ui.scope_id().with("pl-cover"), Sense::click()).on_hover_text("Trocar capa");
        if cover_resp.hovered() {
            let pill = Rect::from_min_size(pos2(mosaic.left() + 8.0, mosaic.bottom() - 34.0), vec2(mosaic.width() - 16.0, 26.0));
            p.rect_filled(pill, CornerRadius::same(6), OVERLAY());
            icons::draw(
                p,
                Rect::from_center_size(pos2(pill.left() + 14.0, pill.center().y), vec2(12.0, 12.0)),
                Icon::Pencil,
                WHITE(),
                2.0,
            );
            text(p, pos2(pill.left() + 26.0, pill.center().y - 8.0), "Trocar capa", font(12.0, 600), WHITE());
        }
        if cover_resp.clicked() {
            self.pl_cover_picker = true;
            self.pl_cover_anchor = Some(mosaic);
            self.pl_cover_error = None;
        }

        text(p, pos2(tx, mosaic.top() + 62.0), &meta, font(13.0, 400), MUTED());

        let by = mosaic.bottom() - 42.0;
        let has_items = !pl.items.is_empty();
        if primary_button(ui, p, Rect::from_min_size(pos2(tx, by), vec2(148.0, 42.0)), ui.scope_id().with("pl-play"), "Reproduzir", has_items, "Tocar a playlist").clicked()
            && has_items
        {
            self.play_playlist(ui.ctx(), id, 0, false);
        }
        if secondary_button(ui, p, Rect::from_min_size(pos2(tx + 160.0, by), vec2(118.0, 42.0)), ui.scope_id().with("pl-shuffle"), "Aleatório", has_items, "Ordem aleatória").clicked()
            && has_items
        {
            self.play_playlist(ui.ctx(), id, 0, true);
        }
        if secondary_button(
            ui,
            p,
            Rect::from_min_size(pos2(tx + 290.0, by), vec2(188.0, 42.0)),
            ui.scope_id().with("pl-add"),
            "Adicionar episódios",
            true,
            "Voltar ao acervo e escolher o que entra",
        )
        .clicked()
        {
            self.active_playlist = None;
            self.go(ui.ctx(), String::new());
        }

        let head_y = outer.top() + head_offset;
        p.hline(outer.left()..=outer.right(), head_y, Stroke::new(1.0, BORDER_HALF()));
        text(p, pos2(outer.left() + 110.0, head_y + 8.0), "TÍTULO", font(11.0, 600), MUTED());
        text(p, pos2(outer.right() - 250.0, head_y + 8.0), "ANIME", font(11.0, 600), MUTED());
        text(p, pos2(outer.right() - 96.0, head_y + 8.0), "TAMANHO", font(11.0, 600), MUTED());

        if !has_items {
            centered(p, rect.center().x, head_y + 80.0, "Playlist vazia: adicione episódios pelo acervo");
            return;
        }

        let mut play = None;
        let mut remove = None;
        for (i, item) in pl.items.iter().enumerate() {
            let row = Rect::from_min_size(pos2(outer.left(), head_y + 26.0 + i as f32 * 56.0), vec2(outer.width(), 56.0));
            if !rect.intersects(row) {
                continue;
            }
            let resp = ui.interact(row, ui.scope_id().with(("pl-row", i)), Sense::click());
            if resp.hovered() {
                p.rect_filled(row, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
            }
            text(p, pos2(row.left() + 8.0, row.center().y - 8.0), &(i + 1).to_string(), font(12.0, 500), MUTED());

            // Cada linha usa a capa do próprio anime, não a do primeiro item.
            let row_entry = self
                .catalog
                .as_ref()
                .and_then(|c| c.iter().find(|e| item.path.starts_with(&e.folder())).cloned());
            if let Some(e) = &row_entry {
                self.ensure_cover(e);
            }
            let thumb = Rect::from_min_size(pos2(row.left() + 34.0, row.top() + 10.0), vec2(64.0, 36.0));
            match row_entry.as_ref().and_then(|e| self.covers.get(e.id)) {
                Some(tex) => draw_cover(p, tex, thumb),
                None => {
                    p.rect_filled(thumb, CornerRadius::same(4), SURFACE());
                }
            }

            let series = row_entry
                .as_ref()
                .map(|e| e.title.clone())
                .or_else(|| anime_of(&item.path).and_then(|p| p.rsplit('/').next().map(|s| s.to_owned())))
                .unwrap_or_default();
            let title_x = row.left() + 110.0;
            let anime_x = outer.right() - 250.0;
            let title = truncate_w(p, &item.name, font(14.0, 600), anime_x - title_x - 24.0);
            text(p, pos2(title_x, row.center().y - 9.0), &title, font(14.0, 600), FOREGROUND());
            text(
                p,
                pos2(anime_x, row.center().y - 8.0),
                &truncate_w(p, &series, font(12.0, 400), outer.right() - 104.0 - anime_x),
                font(12.0, 400),
                MUTED(),
            );
            let size = format_size(item.size);
            let size_w = text_width_p(p, &size, font(12.0, 400));
            text(p, pos2(outer.right() - 40.0 - size_w, row.center().y - 8.0), &size, font(12.0, 400), MUTED());

            let rm = Rect::from_center_size(pos2(outer.right() - 26.0, row.center().y), vec2(28.0, 28.0));
            // Id próprio: a lixeira da sidebar e o X da linha da playlist aberta convivem no
            // mesmo frame, e id repetido compartilha hover/clique (um clique vira os dois).
            let rm_resp = ui.interact(rm, ui.scope_id().with(("pl-item-rm", i)), Sense::click()).on_hover_text("Remover da playlist");
            if resp.hovered() || rm_resp.hovered() {
                icons::draw(
                    p,
                    Rect::from_center_size(rm.center(), vec2(12.0, 12.0)),
                    Icon::X,
                    if rm_resp.hovered() { DESTRUCTIVE() } else { MUTED() },
                    2.0,
                );
            }
            if rm_resp.clicked() {
                remove = Some(i);
            } else if resp.clicked() {
                play = Some(i);
            }
        }

        if let Some(i) = remove {
            self.playlists.remove_item(id, i);
            self.save_playlists();
        } else if let Some(i) = play {
            self.play_playlist(ui.ctx(), id, i, false);
        }
    }

    /// Seletor de capa: um anime da playlist (capa do catálogo) ou imagem do computador.
    pub(crate) fn pl_cover_picker_ui(&mut self, ui: &mut egui::Ui, p: &egui::Painter) {
        if !self.pl_cover_picker {
            return;
        }
        let (Some(anchor), Some(id)) = (self.pl_cover_anchor, self.active_playlist) else {
            self.pl_cover_picker = false;
            return;
        };
        let Some(pl) = self.playlists.get(id).cloned() else {
            self.pl_cover_picker = false;
            return;
        };

        let mut picks: Vec<catalog::Entry> = Vec::new();
        if let Some(cat) = &self.catalog {
            for item in &pl.items {
                if let Some(e) = cat.iter().find(|e| !e.image.is_empty() && item.path.starts_with(&e.folder())) {
                    if !picks.iter().any(|q| q.id == e.id) {
                        picks.push(e.clone());
                    }
                    if picks.len() == 4 {
                        break;
                    }
                }
            }
        }
        for e in &picks {
            self.ensure_cover(e);
        }

        let custom = pl.cover.is_some();
        let w = 300.0;
        let h = 30.0 + picks.len() as f32 * 44.0 + 8.0 + 40.0 + if custom { 40.0 } else { 0.0 } + 26.0;
        let max_x = (ui.clip_rect().right() - 8.0).max(anchor.left() + w);
        let x = (anchor.right() + 12.0).min(max_x - w).max(anchor.left());
        let panel = Rect::from_min_size(pos2(x, anchor.top()), vec2(w, h));

        let pointer = ui.input(|i| i.pointer.interact_pos());
        if ui.input(|i| i.pointer.any_click())
            && pointer.map(|q| !panel.contains(q) && !anchor.contains(q)).unwrap_or(false)
        {
            self.pl_cover_picker = false;
            return;
        }

        p.rect_filled(panel.translate(vec2(0.0, 4.0)), CornerRadius::same(RADIUS_TABLE), SHADOW());
        p.rect_filled(panel, CornerRadius::same(RADIUS_TABLE), SURFACE());
        p.rect_stroke(panel, CornerRadius::same(RADIUS_TABLE), Stroke::new(1.0, BORDER()), StrokeKind::Inside);
        text(p, pos2(panel.left() + 12.0, panel.top() + 10.0), "Capa da playlist", font(12.0, 600), MUTED());

        let mut set: Option<Option<String>> = None;
        let mut y = panel.top() + 30.0;
        for e in &picks {
            let row = Rect::from_min_size(pos2(panel.left() + 8.0, y), vec2(w - 16.0, 40.0));
            let resp = ui.interact(row, ui.scope_id().with(("pl-cover-pick", e.id)), Sense::click());
            if resp.hovered() {
                p.rect_filled(row, CornerRadius::same(6), SECONDARY_HALF());
            }
            let thumb = Rect::from_min_size(pos2(row.left() + 4.0, row.top() + 4.0), vec2(28.0, 32.0));
            match self.covers.get(e.id) {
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
            y += 44.0;
        }

        y += 8.0;
        let file_btn = Rect::from_min_size(pos2(panel.left() + 8.0, y), vec2(w - 16.0, 32.0));
        if secondary_button(
            ui,
            p,
            file_btn,
            ui.scope_id().with("pl-cover-file"),
            "Escolher imagem…",
            true,
            "Abrir um PNG ou JPG do computador",
        )
        .clicked()
        {
            self.pick_cover_file(id);
            return;
        }
        y += 40.0;

        if custom {
            let reset = Rect::from_min_size(pos2(panel.left() + 8.0, y), vec2(w - 16.0, 32.0));
            if secondary_button(
                ui,
                p,
                reset,
                ui.scope_id().with("pl-cover-reset"),
                "Voltar à capa do anime",
                true,
                "Remove a capa escolhida",
            )
            .clicked()
            {
                set = Some(None);
            }
            y += 40.0;
        }
        if let Some(e) = &self.pl_cover_error {
            text(p, pos2(panel.left() + 12.0, y), &truncate(e, 42), font(11.0, 400), DESTRUCTIVE());
        }

        if let Some(spec) = set {
            self.set_cover(id, spec);
            self.pl_cover_picker = false;
        }
    }

    pub(crate) fn playlist_picker_ui(&mut self, ui: &mut egui::Ui, p: &egui::Painter) {
        if !self.pl_picker {
            return;
        }
        let Some(anchor) = self.pl_picker_anchor else {
            self.pl_picker = false;
            return;
        };
        let row_h = 36.0;
        let shown = self.playlists.playlists.len().min(6);
        let w = 260.0;
        let h = 8.0 + shown as f32 * row_h + row_h + 8.0;
        let x = (anchor.right() - w).max(12.0);
        let panel = Rect::from_min_size(pos2(x, anchor.top() - 6.0 - h), vec2(w, h));

        let pointer = ui.input(|i| i.pointer.interact_pos());
        if ui.input(|i| i.pointer.any_click())
            && pointer.map(|pos| !panel.contains(pos) && !anchor.contains(pos)).unwrap_or(false)
        {
            self.pl_picker = false;
            self.pl_pending.clear();
            return;
        }

        p.rect_filled(panel.translate(vec2(0.0, 4.0)), CornerRadius::same(RADIUS_TABLE), SHADOW());
        p.rect_filled(panel, CornerRadius::same(RADIUS_TABLE), SURFACE());
        p.rect_stroke(panel, CornerRadius::same(RADIUS_TABLE), Stroke::new(1.0, BORDER()), StrokeKind::Inside);

        let mut chosen = None;
        for (i, pl) in self.playlists.playlists.iter().take(6).enumerate() {
            let row = Rect::from_min_size(pos2(panel.left() + 6.0, panel.top() + 8.0 + i as f32 * row_h), vec2(w - 12.0, row_h));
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
            text(p, pos2(row.left() + 32.0, row.center().y - 8.0), &truncate(&pl.name, 28), font(13.0, 500), FOREGROUND());
            if resp.clicked() {
                chosen = Some(pl.id);
            }
        }

        let new_row = Rect::from_min_size(pos2(panel.left() + 6.0, panel.top() + 8.0 + shown as f32 * row_h), vec2(w - 12.0, row_h));
        let new_resp = ui.interact(new_row, ui.scope_id().with("pl-pick-new"), Sense::click());
        if new_resp.hovered() {
            p.rect_filled(new_row, CornerRadius::same(6), SECONDARY_HALF());
        }
        icons::draw(
            p,
            Rect::from_center_size(pos2(new_row.left() + 16.0, new_row.center().y), vec2(13.0, 13.0)),
            Icon::Plus,
            PRIMARY(),
            2.0,
        );
        text(p, pos2(new_row.left() + 32.0, new_row.center().y - 8.0), "Nova playlist", font(13.0, 500), PRIMARY());

        if chosen.is_some() || new_resp.clicked() {
            let id = match chosen {
                Some(id) => id,
                None => self.playlists.create(""),
            };
            let items = std::mem::take(&mut self.pl_pending);
            if self.playlists.add(id, items) > 0 {
                self.save_playlists();
            }
            self.pl_target = Some(id);
            self.pl_picker = false;
        }
    }

}
