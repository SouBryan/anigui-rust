//! Catálogo e busca: a grade de capas das telas de catálogo e de mangá, e o resultado da busca
//! (volta às pastas, grade do catálogo local ou linhas do servidor). O estado mora em `catalog.rs`.

use super::*;

/// Largura e altura do "Voltar às pastas", na direita da linha de cima da busca.
const SEARCH_BACK_W: f32 = 132.0;
const SEARCH_BACK_H: f32 = 30.0;
/// Onde a grade do catálogo local começa, abaixo do rótulo da consulta.
const SEARCH_GRID_TOP: f32 = 42.0;
/// Onde a lista de resultados do servidor começa.
const SEARCH_LIST_TOP: f32 = 34.0;
/// Altura de uma linha de resultado e o respiro entre elas.
const SEARCH_ROW_H: f32 = 46.0;
const SEARCH_ROW_GAP: f32 = 6.0;
/// Altura da faixa "Outros resultados", que só existe quando há casamento parcial.
const SEARCH_GROUP_H: f32 = 30.0;
/// Respiro no pé da lista de resultados.
const SEARCH_LIST_PAD: f32 = 8.0;
/// Etiqueta do tipo (anime/mangá): altura, respiro lateral e a distância até o texto da linha.
const SEARCH_BADGE_H: f32 = 18.0;
const SEARCH_BADGE_PAD: f32 = 6.0;
const SEARCH_TEXT_GAP: f32 = 10.0;
/// Recuo da esquerda dentro da linha de resultado.
const SEARCH_ROW_PAD: f32 = 8.0;

/// Largura mínima de um cartão da grade e o respiro entre cartões.
const CARD_MIN_W: f32 = 200.0;
const CARD_GAP: f32 = 16.0;
/// Proporção da capa (altura pela largura) e a faixa de texto embaixo dela.
const CARD_COVER_RATIO: f32 = 1.5;
const CARD_INFO_H: f32 = 62.0;
/// Recuo do texto dentro do cartão e a largura média de um caractere, para truncar pelo espaço.
const CARD_PAD: f32 = 8.0;
const CARD_CHAR_W: f32 = 7.6;
/// Lado do ícone de pasta quando a capa do cartão ainda não chegou.
const CARD_ICON: f32 = 28.0;
/// Base do título e da linha de ano/episódios, contadas a partir do pé da capa.
const CARD_TITLE_Y: f32 = 6.0;
const CARD_META_Y: f32 = 26.0;
/// Nota no canto do cartão: onde o ícone começa, de que lado e o lado dele.
const CARD_STAR_Y: f32 = 28.0;
const CARD_STAR_GAP: f32 = 13.0;
const CARD_STAR: f32 = 10.0;

/// A grade num quadro: quantas colunas cabem na largura, o lado do cartão e a altura total a rolar.
struct GridMetrics {
    cols: usize,
    card_w: f32,
    card_h: f32,
    content_h: f32,
}

/// Cartão de no mínimo `CARD_MIN_W`, capa de `CARD_COVER_RATIO` e a faixa de texto embaixo dela.
fn grid_metrics(width: f32, count: usize) -> GridMetrics {
    let cols = (((width + CARD_GAP) / CARD_MIN_W).floor() as usize).max(1);
    let card_w = (width - CARD_GAP * (cols as f32 - 1.0)) / cols as f32;
    let card_h = card_w * CARD_COVER_RATIO + CARD_INFO_H;
    let rows = (count + cols - 1) / cols;
    GridMetrics {
        cols,
        card_w,
        card_h,
        content_h: rows as f32 * (card_h + CARD_GAP),
    }
}

/// O rótulo acima da lista: quantos resultados e, quando há aproximados, quantos casam de fato.
fn results_label(query: &str, total: usize, split: usize) -> String {
    if split > 0 && split < total {
        format!(
            "{total} resultados para \"{query}\" — {split} casam e {} são aproximados",
            total - split
        )
    } else {
        format!("{total} resultados para \"{query}\"")
    }
}

/// O que a tela pede de quem age: abrir a pasta escolhida ou voltar para as pastas.
enum CatalogAction {
    None,
    Open(String),
    Back,
}

impl App {
    /// Grade de capas do catálogo e das telas de mangá.
    pub(crate) fn catalog_grid(
        &mut self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        clip: Rect,
        entries: &[catalog::Entry],
        unit: &str,
    ) {
        let action = self.catalog_grid_draw(ui, p, clip, entries, unit);
        self.apply_catalog(ui.ctx(), action);
    }

    /// Resultado da busca.
    pub(crate) fn search_results(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        let action = self.search_results_draw(ui, p, rect);
        self.apply_catalog(ui.ctx(), action);
    }

    fn search_results_draw(
        &mut self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        rect: Rect,
    ) -> CatalogAction {
        let q = self.catalog.query.trim().to_owned();
        let back = Rect::from_min_size(
            pos2(rect.right() - SEARCH_BACK_W, rect.top()),
            vec2(SEARCH_BACK_W, SEARCH_BACK_H),
        );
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
        )
        .clicked()
        {
            return CatalogAction::Back;
        }

        // Fallback do catálogo local: grade com capas, como sempre foi.
        if !self.catalog.hits.is_empty() {
            let hits = self.catalog.hits.clone();
            let label = format!("{} no catálogo local para \"{q}\"", hits.len());
            text(
                p,
                pos2(rect.left(), rect.top() + 4.0),
                &label,
                font(13.0, 500),
                MUTED(),
            );
            let grid =
                Rect::from_min_max(pos2(rect.left(), rect.top() + SEARCH_GRID_TOP), rect.max);
            return self.catalog_grid_draw(ui, p, grid, &hits, "eps");
        }

        // Resultado do servidor: linha por pasta, com o tipo, exatos primeiro.
        let (rows, split): (Vec<(String, String, String, bool)>, usize) = match &self.catalog.search
        {
            Some(server) => {
                let (matched, others) = split_hits(&server.results, &q);
                let rows = matched
                    .iter()
                    .map(|r| (r.kind.clone(), r.name.clone(), r.path.clone(), true))
                    .chain(
                        others
                            .iter()
                            .map(|r| (r.kind.clone(), r.name.clone(), r.path.clone(), false)),
                    )
                    .collect();
                (rows, matched.len())
            }
            None => (Vec::new(), 0),
        };

        if rows.is_empty() {
            let msg = if self.catalog.search_loading {
                "Buscando…"
            } else {
                "Nenhum resultado encontrado"
            };
            centered(p, rect.center().x, rect.top() + 60.0, msg);
            return CatalogAction::None;
        }

        let has_others = split > 0 && split < rows.len();
        let label = results_label(&q, rows.len(), split);
        text(
            p,
            pos2(rect.left(), rect.top() + 4.0),
            &label,
            font(13.0, 500),
            MUTED(),
        );

        let list = Rect::from_min_max(pos2(rect.left(), rect.top() + SEARCH_LIST_TOP), rect.max);
        let group_h = if has_others { SEARCH_GROUP_H } else { 0.0 };
        let content_h = rows.len() as f32 * SEARCH_ROW_H + group_h + SEARCH_LIST_PAD;
        self.explorer.content_h = content_h;
        self.explorer
            .handle_scroll(ui, list, (content_h - list.height()).max(0.0));

        let clipped = p.with_clip_rect(p.clip_rect().intersect(list));
        let cp = &clipped;
        let mut y = list.top() - self.explorer.scroll;
        let mut navigate = None;
        for (i, (kind, name, path, matched)) in rows.iter().enumerate() {
            if i == split && has_others {
                y += group_h;
                text(
                    cp,
                    pos2(list.left() + 4.0, y - group_h + 8.0),
                    "Outros resultados (por aproximação)",
                    font(12.0, 600),
                    MUTED(),
                );
            }
            let row = Rect::from_min_size(
                pos2(list.left(), y),
                vec2(list.width(), SEARCH_ROW_H - SEARCH_ROW_GAP),
            );
            y += SEARCH_ROW_H;
            if !list.intersects(row) {
                continue;
            }
            let resp = ui.interact(
                row.intersect(list),
                ui.scope_id().with(("srv-hit", i)),
                Sense::click(),
            );
            if resp.hovered() {
                p.rect_filled(row, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
            }
            let kw = text_width_p(cp, kind, font(10.0, 700));
            let badge = Rect::from_min_size(
                pos2(
                    row.left() + SEARCH_ROW_PAD,
                    row.center().y - SEARCH_BADGE_H / 2.0,
                ),
                vec2(kw + SEARCH_BADGE_PAD * 2.0, SEARCH_BADGE_H),
            );
            p.rect_filled(badge, CornerRadius::same(5), SURFACE_ELEVATED());
            text(
                cp,
                pos2(badge.left() + SEARCH_BADGE_PAD, badge.center().y - 7.0),
                kind,
                font(10.0, 700),
                if *matched { PRIMARY() } else { MUTED() },
            );
            let text_x = badge.right() + SEARCH_TEXT_GAP;
            text(
                cp,
                pos2(text_x, row.top() + 4.0),
                name,
                font(14.0, 600),
                if *matched { FOREGROUND() } else { MUTED() },
            );
            text(
                cp,
                pos2(text_x, row.top() + 22.0),
                path,
                font(11.0, 400),
                MUTED(),
            );
            if resp.clicked() {
                navigate = Some(path.clone());
            }
        }
        match navigate {
            Some(path) => CatalogAction::Open(path),
            None => CatalogAction::None,
        }
    }

    fn catalog_grid_draw(
        &mut self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        clip: Rect,
        entries: &[catalog::Entry],
        unit: &str,
    ) -> CatalogAction {
        if entries.is_empty() {
            self.explorer.content_h = 0.0;
            centered(
                p,
                clip.center().x,
                clip.center().y - 10.0,
                "Nenhum resultado encontrado",
            );
            return CatalogAction::None;
        }
        let GridMetrics {
            cols,
            card_w,
            card_h,
            content_h,
        } = grid_metrics(clip.width(), entries.len());
        let cover_h = card_w * CARD_COVER_RATIO;

        self.explorer.content_h = content_h;
        let max_scroll = (content_h - clip.height()).max(0.0);
        self.explorer.handle_scroll(ui, clip, max_scroll);

        let clipped = p.with_clip_rect(p.clip_rect().intersect(clip));
        let cp = &clipped;
        let mut navigate = None;
        for (i, entry) in entries.iter().enumerate() {
            let row = i / cols;
            let col = i % cols;
            let x = clip.left() + col as f32 * (card_w + CARD_GAP);
            let card = Rect::from_min_size(
                pos2(
                    x,
                    clip.top() + row as f32 * (card_h + CARD_GAP) - self.explorer.scroll,
                ),
                vec2(card_w, card_h),
            );
            if !clip.intersects(card) {
                continue;
            }
            self.catalog.ensure_cover(entry);
            // Recorte no `clip`: card rolado para fora não pode roubar o clique da barra de letras.
            let resp = ui.interact(
                card.intersect(clip),
                ui.scope_id().with(("catalog-card", entry.id, i)),
                Sense::click(),
            );
            let hovered = resp.hovered();
            cp.rect_filled(
                card,
                CornerRadius::same(RADIUS_CARD),
                if hovered { SECONDARY_HALF() } else { SURFACE() },
            );
            cp.rect_stroke(
                card,
                CornerRadius::same(RADIUS_CARD),
                Stroke::new(
                    1.0,
                    if hovered {
                        PRIMARY_THIRTY()
                    } else {
                        BORDER_HALF()
                    },
                ),
                StrokeKind::Inside,
            );
            let cover = Rect::from_min_size(card.min, vec2(card_w, cover_h));
            match self.catalog.covers.get(entry.id) {
                Some(tex) => draw_cover(cp, tex, cover),
                None => {
                    cp.rect_filled(
                        cover,
                        CornerRadius {
                            nw: RADIUS_CARD,
                            ne: RADIUS_CARD,
                            sw: 0,
                            se: 0,
                        },
                        SURFACE_ELEVATED(),
                    );
                    icons::draw(
                        cp,
                        Rect::from_center_size(cover.center(), vec2(CARD_ICON, CARD_ICON)),
                        Icon::Folder,
                        MUTED(),
                        2.0,
                    );
                }
            }
            let inner_w = card_w - CARD_PAD * 2.0;
            let max_chars = (inner_w / CARD_CHAR_W).max(8.0) as usize;
            text(
                cp,
                pos2(card.left() + CARD_PAD, card.top() + cover_h + CARD_TITLE_Y),
                &truncate(&entry.title, max_chars),
                font(13.0, 600),
                FOREGROUND(),
            );
            let mut meta = Vec::new();
            if let Some(year) = entry.year {
                meta.push(year.to_string());
            }
            if let Some(eps) = entry.episodes {
                meta.push(format!("{eps} {unit}"));
            }
            let meta = meta.join(" • ");
            text(
                cp,
                pos2(card.left() + CARD_PAD, card.top() + cover_h + CARD_META_Y),
                &truncate(&meta, max_chars + 4),
                font(11.0, 400),
                MUTED(),
            );
            if let Some(score) = entry.score {
                let score = format!("{score:.2}");
                let sw = text_width_p(cp, &score, font(11.0, 500));
                let sx = card.right() - CARD_PAD - sw;
                icons::draw(
                    cp,
                    Rect::from_min_size(
                        pos2(sx - CARD_STAR_GAP, card.top() + cover_h + CARD_STAR_Y),
                        vec2(CARD_STAR, CARD_STAR),
                    ),
                    Icon::Star,
                    WARNING(),
                    1.6,
                );
                text(
                    cp,
                    pos2(sx, card.top() + cover_h + CARD_META_Y),
                    &score,
                    font(11.0, 500),
                    MUTED(),
                );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grade_cabe_quatro_cartoes_numa_janela_larga() {
        // 800 de largura: (800 + 16) / 200 = 4 colunas, e o respiro entre elas sai da largura.
        let g = grid_metrics(800.0, 8);
        assert_eq!(g.cols, 4);
        assert_eq!(g.card_w, 188.0, "(800 - 3 * 16) / 4");
        assert_eq!(g.card_h, 188.0 * 1.5 + 62.0);
        assert_eq!(
            g.content_h,
            2.0 * (g.card_h + 16.0),
            "oito entradas em duas linhas"
        );
    }

    #[test]
    fn janela_estreita_fica_com_uma_coluna_e_o_cartao_encolhe() {
        let g = grid_metrics(150.0, 3);
        assert_eq!(g.cols, 1, "abaixo de CARD_MIN_W não cabe mais de uma");
        assert_eq!(g.card_w, 150.0, "uma coluna usa a largura toda");
        assert_eq!(g.content_h, 3.0 * (g.card_h + 16.0));
    }

    #[test]
    fn grade_sem_entrada_nao_ocupa_altura() {
        let g = grid_metrics(800.0, 0);
        assert_eq!(g.content_h, 0.0, "sem cartão não há o que rolar");
        assert_eq!(g.cols, 4, "as colunas continuam sendo as da largura");
    }

    #[test]
    fn rotulo_da_busca_conta_os_aproximados() {
        assert_eq!(
            results_label("re:zero", 5, 2),
            "5 resultados para \"re:zero\" — 2 casam e 3 são aproximados"
        );
        assert_eq!(
            results_label("re:zero", 3, 3),
            "3 resultados para \"re:zero\"",
            "todos casando, não há o que separar"
        );
    }
}
