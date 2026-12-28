//! Telas de anime e de mangá: letras, avisos de carga e a grade.

use crate::app::App;
use crate::catalog;
use crate::catalog::entry;
use crate::catalog::manga::filter_mangas;
use crate::ui::kit::{ButtonSpec, centered, secondary_button, text, text_width_p, truncate};
use crate::ui::theme::{FOREGROUND, PRIMARY, SECONDARY_HALF, WHITE, font};
use eframe::egui;
use eframe::egui::{CornerRadius, Rect, Sense, pos2, vec2};
impl App {
    pub(crate) fn catalog_content(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        if let Some((done, total)) = self.catalog.anime.progress {
            self.explorer.content_h = 0.0;
            centered(
                p,
                rect.center().x,
                rect.center().y - 10.0,
                &format!("Carregando catálogo… {done}/{total}"),
            );
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(250));
            return;
        }
        if let Some(err) = &self.catalog.anime.error {
            self.explorer.content_h = 0.0;
            let msg = format!("Catálogo indisponível: {}", truncate(err, 60));
            centered(p, rect.center().x, rect.center().y - 30.0, &msg);
            let btn = Rect::from_center_size(
                pos2(rect.center().x, rect.center().y + 16.0),
                vec2(150.0, 36.0),
            );
            if secondary_button(
                ui,
                p,
                ButtonSpec {
                    rect: btn,
                    id: ui.scope_id().with("catalog-retry"),
                    enabled: true,
                    tooltip: "Recarregar catálogo",
                },
                "Tentar de novo",
            )
            .clicked()
            {
                self.catalog.anime.error = None;
                self.catalog.load_catalog(ui.ctx());
            }
            return;
        }
        let Some(entries) = self.catalog.anime.entries.clone() else {
            centered(
                p,
                rect.center().x,
                rect.center().y - 10.0,
                "Catálogo indisponível",
            );
            return;
        };

        let bar = Rect::from_min_size(rect.min, vec2(rect.width(), 34.0));
        if let Some(value) = self.letter_bar(ui, p, bar, self.catalog.anime.letter) {
            self.catalog.anime.letter = value;
            self.explorer.scroll = 0.0;
        }

        let filtered: Vec<catalog::Entry> = entries
            .into_iter()
            .filter(|e| match self.catalog.anime.letter {
                None => true,
                Some(letter) => entry::initial_letter(&e.name) == Some(letter),
            })
            .collect();

        let grid = Rect::from_min_max(pos2(rect.left(), bar.bottom() + 10.0), rect.max);
        self.catalog_grid(ui, p, grid, &filtered, "eps");
    }

    /// Barra "Todos A–Z" das telas de catálogo. Devolve a letra escolhida quando houve clique.
    fn letter_bar(
        &mut self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        bar: Rect,
        selected: Option<char>,
    ) -> Option<Option<char>> {
        let clipped = p.with_clip_rect(p.clip_rect().intersect(bar));
        let bp = &clipped;
        let mut bx = bar.left();
        let mut pick: Option<Option<char>> = None;
        let mut buttons: Vec<(&str, Option<char>)> = vec![("Todos", None)];
        const LETTER_LABELS: [&str; 26] = [
            "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q",
            "R", "S", "T", "U", "V", "W", "X", "Y", "Z",
        ];
        for (i, label) in LETTER_LABELS.iter().enumerate() {
            buttons.push((label, Some((b'A' + i as u8) as char)));
        }
        for (label, value) in buttons {
            let w = if value.is_none() { 46.0 } else { 20.0 };
            let r = Rect::from_min_size(pos2(bx, bar.top() + 2.0), vec2(w, 28.0));
            if r.right() > bar.right() {
                break;
            }
            let resp = ui.interact(r, ui.scope_id().with(("letter", label)), Sense::click());
            let active = selected == value;
            if active {
                p.rect_filled(r, CornerRadius::same(6), PRIMARY());
            } else if resp.hovered() {
                p.rect_filled(r, CornerRadius::same(6), SECONDARY_HALF());
            }
            let tw = text_width_p(bp, label, font(11.0, if active { 600 } else { 500 }));
            text(
                bp,
                pos2(r.center().x - tw / 2.0, r.center().y - 8.0),
                label,
                font(11.0, if active { 600 } else { 500 }),
                if active { WHITE() } else { FOREGROUND() },
            );
            if resp.clicked() {
                pick = Some(value);
            }
            bx += w + 3.0;
        }
        pick
    }

    /// Catálogo de mangá: mesma grade do catálogo de anime, lendo a API própria. A contagem na
    /// tarja é de volumes, não de episódios.
    pub(crate) fn mangas_content(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        if let Some((done, total)) = self.catalog.mangas.progress {
            self.explorer.content_h = 0.0;
            centered(
                p,
                rect.center().x,
                rect.center().y - 10.0,
                &format!("Carregando mangás… {done}/{total}"),
            );
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(250));
            return;
        }
        if let Some(err) = &self.catalog.mangas.error {
            self.explorer.content_h = 0.0;
            let msg = format!("Catálogo de mangá indisponível: {}", truncate(err, 60));
            centered(p, rect.center().x, rect.center().y - 30.0, &msg);
            let btn = Rect::from_center_size(
                pos2(rect.center().x, rect.center().y + 16.0),
                vec2(150.0, 36.0),
            );
            if secondary_button(
                ui,
                p,
                ButtonSpec {
                    rect: btn,
                    id: ui.scope_id().with("mangas-retry"),
                    enabled: true,
                    tooltip: "Recarregar catálogo de mangá",
                },
                "Tentar de novo",
            )
            .clicked()
            {
                self.catalog.mangas.error = None;
                self.catalog.load_mangas(ui.ctx());
            }
            return;
        }
        if self.catalog.mangas.entries.is_none() {
            centered(
                p,
                rect.center().x,
                rect.center().y - 10.0,
                "Carregando mangás…",
            );
            self.catalog.load_mangas(ui.ctx());
            return;
        }

        let bar = Rect::from_min_size(rect.min, vec2(rect.width(), 34.0));
        if let Some(value) = self.letter_bar(ui, p, bar, self.catalog.mangas.letter) {
            self.catalog.mangas.letter = value;
            self.explorer.scroll = 0.0;
        }

        // Busca própria: a caixa do topo filtra este catálogo (não consulta o acervo) e a barra de
        // letras recorta por inicial. A lista é memoizada pela chave abaixo: refiltrar 1.016 entradas
        // a cada quadro é desperdício num app que repinta enquanto o mouse anda.
        let key = (
            self.catalog.query.trim().to_owned(),
            self.catalog.mangas.letter,
            self.catalog.mangas.entries.as_ref().map_or(0, Vec::len),
        );
        if self.catalog.manga_filter_for.as_ref() != Some(&key) {
            self.catalog.manga_filter = filter_mangas(
                self.catalog.mangas.entries.as_deref().unwrap_or(&[]),
                &key.0,
                key.1,
            );
            self.catalog.manga_filter_for = Some(key);
        }
        // `catalog_grid` precisa de `&mut self`: a lista sai e volta, sem clonar.
        let filtered = std::mem::take(&mut self.catalog.manga_filter);
        let grid = Rect::from_min_max(pos2(rect.left(), bar.bottom() + 10.0), rect.max);
        self.catalog_grid(ui, p, grid, &filtered, "vols");
        self.catalog.manga_filter = filtered;
    }
}
