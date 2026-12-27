//! Catálogo e busca: a grade de capas das telas de catálogo e de mangá, e o resultado da busca
//! (volta às pastas, grade do catálogo local ou linhas do servidor). O estado mora em `catalog.rs`.

use super::*;

/// O que a tela pede de quem age: abrir a pasta escolhida ou voltar para as pastas.
enum CatalogAction {
    None,
    Open(String),
    Back,
}

impl App {
    /// Grade de capas do catálogo e das telas de mangá.
    pub(crate) fn catalog_grid(&mut self, ui: &mut egui::Ui, p: &egui::Painter, clip: Rect, entries: &[catalog::Entry], unit: &str) {
        let action = self.catalog_grid_draw(ui, p, clip, entries, unit);
        self.apply_catalog(ui.ctx(), action);
    }

    /// Resultado da busca.
    pub(crate) fn search_results(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        let action = self.search_results_draw(ui, p, rect);
        self.apply_catalog(ui.ctx(), action);
    }

    fn search_results_draw(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) -> CatalogAction {
        let q = self.catalog.query.trim().to_owned();
        let back = Rect::from_min_size(pos2(rect.right() - 132.0, rect.top()), vec2(132.0, 30.0));
        if secondary_button(
            ui,
            p,
            ButtonSpec {
                rect: back,
                id: ui.scope_id().with("search-back"),
                enabled: true,
                tooltip: "Limpar busca",
            },
            "Voltar às pastas",
        ).clicked() {
            return CatalogAction::Back;
        }

        // Fallback do catálogo local: grade com capas, como sempre foi.
        if !self.catalog.hits.is_empty() {
            let hits = self.catalog.hits.clone();
            let label = format!("{} no catálogo local para \"{q}\"", hits.len());
            text(p, pos2(rect.left(), rect.top() + 4.0), &label, font(13.0, 500), MUTED());
            let grid = Rect::from_min_max(pos2(rect.left(), rect.top() + 42.0), rect.max);
            return self.catalog_grid_draw(ui, p, grid, &hits, "eps");
        }

        // Resultado do servidor: linha por pasta, com o tipo, exatos primeiro.
        let (rows, split): (Vec<(String, String, String, bool)>, usize) = match &self.catalog.search {
            Some(server) => {
                let (matched, others) = split_hits(&server.results, &q);
                let rows = matched
                    .iter()
                    .map(|r| (r.kind.clone(), r.name.clone(), r.path.clone(), true))
                    .chain(others.iter().map(|r| (r.kind.clone(), r.name.clone(), r.path.clone(), false)))
                    .collect();
                (rows, matched.len())
            }
            None => (Vec::new(), 0),
        };

        if rows.is_empty() {
            let msg = if self.catalog.search_loading { "Buscando…" } else { "Nenhum resultado encontrado" };
            centered(p, rect.center().x, rect.top() + 60.0, msg);
            return CatalogAction::None;
        }

        let has_others = split > 0 && split < rows.len();
        let label = if has_others {
            format!(
                "{} resultados para \"{q}\" — {split} casam e {} são aproximados",
                rows.len(),
                rows.len() - split
            )
        } else {
            format!("{} resultados para \"{q}\"", rows.len())
        };
        text(p, pos2(rect.left(), rect.top() + 4.0), &label, font(13.0, 500), MUTED());

        let list = Rect::from_min_max(pos2(rect.left(), rect.top() + 34.0), rect.max);
        let row_h = 46.0;
        let group_h = if has_others { 30.0 } else { 0.0 };
        let content_h = rows.len() as f32 * row_h + group_h + 8.0;
        self.explorer.content_h = content_h;
        self.explorer.handle_scroll(ui, list, (content_h - list.height()).max(0.0));

        let clipped = p.with_clip_rect(p.clip_rect().intersect(list));
        let cp = &clipped;
        let mut y = list.top() - self.explorer.scroll;
        let mut navigate = None;
        for (i, (kind, name, path, matched)) in rows.iter().enumerate() {
            if i == split && has_others {
                y += group_h;
                text(cp, pos2(list.left() + 4.0, y - group_h + 8.0), "Outros resultados (por aproximação)", font(12.0, 600), MUTED());
            }
            let row = Rect::from_min_size(pos2(list.left(), y), vec2(list.width(), row_h - 6.0));
            y += row_h;
            if !list.intersects(row) {
                continue;
            }
            let resp = ui.interact(row.intersect(list), ui.scope_id().with(("srv-hit", i)), Sense::click());
            if resp.hovered() {
                p.rect_filled(row, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
            }
            let kw = text_width_p(cp, kind, font(10.0, 700));
            let badge = Rect::from_min_size(pos2(row.left() + 8.0, row.center().y - 9.0), vec2(kw + 12.0, 18.0));
            p.rect_filled(badge, CornerRadius::same(5), SURFACE_ELEVATED());
            text(cp, pos2(badge.left() + 6.0, badge.center().y - 7.0), kind, font(10.0, 700), if *matched { PRIMARY() } else { MUTED() });
            let text_x = badge.right() + 10.0;
            text(cp, pos2(text_x, row.top() + 4.0), name, font(14.0, 600), if *matched { FOREGROUND() } else { MUTED() });
            text(cp, pos2(text_x, row.top() + 22.0), path, font(11.0, 400), MUTED());
            if resp.clicked() {
                navigate = Some(path.clone());
            }
        }
        match navigate {
            Some(path) => CatalogAction::Open(path),
            None => CatalogAction::None,
        }
    }

    fn catalog_grid_draw(&mut self, ui: &mut egui::Ui, p: &egui::Painter, clip: Rect, entries: &[catalog::Entry], unit: &str) -> CatalogAction {
        if entries.is_empty() {
            self.explorer.content_h = 0.0;
            centered(p, clip.center().x, clip.center().y - 10.0, "Nenhum resultado encontrado");
            return CatalogAction::None;
        }
        let cols = (((clip.width() + 16.0) / 200.0).floor() as usize).max(1);
        let gap = 16.0;
        let card_w = (clip.width() - gap * (cols as f32 - 1.0)) / cols as f32;
        let cover_h = card_w * 1.5;
        let card_h = cover_h + 62.0;
        let rows = (entries.len() + cols - 1) / cols;
        let total_h = rows as f32 * (card_h + gap);

        self.explorer.content_h = total_h;
        let max_scroll = (self.explorer.content_h - clip.height()).max(0.0);
        self.explorer.handle_scroll(ui, clip, max_scroll);

        let clipped = p.with_clip_rect(p.clip_rect().intersect(clip));
        let cp = &clipped;
        let mut navigate = None;
        for (i, entry) in entries.iter().enumerate() {
            let row = i / cols;
            let col = i % cols;
            let x = clip.left() + col as f32 * (card_w + gap);
            let card = Rect::from_min_size(
                pos2(x, clip.top() + row as f32 * (card_h + gap) - self.explorer.scroll),
                vec2(card_w, card_h),
            );
            if !clip.intersects(card) {
                continue;
            }
            self.catalog.ensure_cover(entry);
            // Recorte no `clip`: card rolado para fora não pode roubar o clique da barra de letras.
            let resp = ui.interact(card.intersect(clip), ui.scope_id().with(("catalog-card", entry.id, i)), Sense::click());
            let hovered = resp.hovered();
            cp.rect_filled(card, CornerRadius::same(RADIUS_CARD), if hovered { SECONDARY_HALF() } else { SURFACE() });
            cp.rect_stroke(
                card,
                CornerRadius::same(RADIUS_CARD),
                Stroke::new(1.0, if hovered { PRIMARY_THIRTY() } else { BORDER_HALF() }),
                StrokeKind::Inside,
            );
            let cover = Rect::from_min_size(card.min, vec2(card_w, cover_h));
            match self.catalog.covers.get(entry.id) {
                Some(tex) => draw_cover(cp, tex, cover),
                None => {
                    cp.rect_filled(cover, CornerRadius { nw: RADIUS_CARD, ne: RADIUS_CARD, sw: 0, se: 0 }, SURFACE_ELEVATED());
                    icons::draw(
                        cp,
                        Rect::from_center_size(cover.center(), vec2(28.0, 28.0)),
                        Icon::Folder,
                        MUTED(),
                        2.0,
                    );
                }
            }
            let inner_w = card_w - 16.0;
            let max_chars = (inner_w / 7.6).max(8.0) as usize;
            text(cp, pos2(card.left() + 8.0, card.top() + cover_h + 6.0), &truncate(&entry.title, max_chars), font(13.0, 600), FOREGROUND());
            let mut meta = Vec::new();
            if let Some(year) = entry.year {
                meta.push(year.to_string());
            }
            if let Some(eps) = entry.episodes {
                meta.push(format!("{eps} {unit}"));
            }
            let meta = meta.join(" • ");
            text(cp, pos2(card.left() + 8.0, card.top() + cover_h + 26.0), &truncate(&meta, max_chars + 4), font(11.0, 400), MUTED());
            if let Some(score) = entry.score {
                let score = format!("{score:.2}");
                let sw = text_width_p(cp, &score, font(11.0, 500));
                let sx = card.right() - 8.0 - sw;
                icons::draw(
                    cp,
                    Rect::from_min_size(pos2(sx - 13.0, card.top() + cover_h + 28.0), vec2(10.0, 10.0)),
                    Icon::Star,
                    WARNING(),
                    1.6,
                );
                text(cp, pos2(sx, card.top() + cover_h + 26.0), &score, font(11.0, 500), MUTED());
            }
            if resp.clicked() {
                navigate = Some(entry.folder());
            }
        }
        match navigate {
            Some(target) => CatalogAction::Open(target),
            None => CatalogAction::None,
        }
    }

    /// Quem age: abrir a pasta escolhida, saindo do catálogo, ou voltar para as pastas.
    fn apply_catalog(&mut self, ctx: &egui::Context, action: CatalogAction) {
        match action {
            CatalogAction::None => {}
            CatalogAction::Open(target) => {
                self.catalog.catalog_mode = false;
                self.catalog.mangas_mode = false;
                self.settings.current.catalog = false;
                let _ = settings::save(&self.settings.current);
                self.go(ctx, target);
            }
            CatalogAction::Back => self.catalog.search_page = false,
        }
    }
}
