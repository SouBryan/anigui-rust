//! Campo de busca do cabeçalho e as sugestões abaixo dele.

use crate::app::App;
use crate::catalog::entry::split_hits;
use crate::library::header::{HeaderAction, HeaderSpace};
use crate::ui::gallery::twice_glow;
use crate::ui::icons::Icon;
use crate::ui::kit::{text, text_width_p, truncate};
use crate::ui::theme::{
    BORDER, BORDER_HALF, FOREGROUND, MUTED, PRIMARY, RADIUS_CONTROL, RADIUS_TABLE, SECONDARY_HALF,
    SHADOW, SURFACE, font,
};
use crate::ui::{icons, theme};
use eframe::egui;
use eframe::egui::{CornerRadius, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

/// Altura da caixa de busca.
const SEARCH_H: f32 = 36.0;

/// Passo entre as sugestões da busca, e a altura da caixa clicável dentro dele.
const SUGGEST_ROW_H: f32 = 44.0;

const SUGGEST_ROW_BOX_H: f32 = 40.0;

/// Respiro lateral das sugestões e o recuo do primeiro item no painel.
const SUGGEST_INSET: f32 = 8.0;

/// Espaço que a busca cede para a navegação à esquerda e os botões à direita.
const SEARCH_RESERVED: f32 = 140.0;

/// Teto e piso da caixa de busca.
const SEARCH_MIN_W: f32 = 150.0;

const SEARCH_MAX_W: f32 = 250.0;

/// Espera entre a última tecla e a busca: o texto digitado só vira consulta depois disto.
pub(crate) const SEARCH_DEBOUNCE_S: f64 = 0.35;

/// Largura da caixa de busca: o que sobra entre a navegação e os botões da direita, com piso e teto
/// para não sumir em janela estreita nem engolir o breadcrumb em janela larga.
fn search_width(left: f32, right: f32) -> f32 {
    (right - left - SEARCH_RESERVED).clamp(SEARCH_MIN_W, SEARCH_MAX_W)
}

impl App {
    /// Caixa de busca com o campo, o atalho do Enter e o X de limpar. Deixa o retângulo dela no
    /// `search` do espaço, que ancora as sugestões e limita as migalhas.
    pub(super) fn header_search(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        space: &mut HeaderSpace,
        action: &mut HeaderAction,
    ) {
        let (x, cy, neon) = (space.x, space.cy, space.neon);
        let mut rx = space.right;
        // Busca compacta.
        let search_w = search_width(x, rx);
        rx -= search_w;
        let search_rect =
            Rect::from_min_size(pos2(rx, cy - SEARCH_H / 2.0), vec2(search_w, SEARCH_H));
        let twice_s = theme::is_twice();
        let s_rad = if twice_s { 18 } else { RADIUS_CONTROL };
        if neon {
            twice_glow(
                p,
                search_rect.shrink(4.0),
                CornerRadius::same(s_rad),
                PRIMARY(),
                32,
            );
        }
        if twice_s {
            p.rect_filled(
                search_rect.translate(vec2(3.0, 3.0)),
                CornerRadius::same(s_rad),
                SHADOW(),
            );
        }
        p.rect_filled(
            search_rect,
            CornerRadius::same(s_rad),
            if twice_s { SURFACE() } else { SECONDARY_HALF() },
        );
        p.rect_stroke(
            search_rect,
            CornerRadius::same(s_rad),
            Stroke::new(
                if twice_s { 2.0 } else { 1.0 },
                if twice_s { BORDER() } else { BORDER_HALF() },
            ),
            StrokeKind::Inside,
        );
        icons::draw(
            p,
            Rect::from_min_size(
                pos2(search_rect.left() + 10.0, search_rect.center().y - 8.0),
                vec2(16.0, 16.0),
            ),
            Icon::Search,
            MUTED(),
            2.0,
        );
        let clear_space = if self.catalog.query.is_empty() {
            8.0
        } else {
            32.0
        };
        let edit_rect = Rect::from_min_size(
            pos2(search_rect.left() + 32.0, search_rect.top() + 7.0),
            vec2((search_rect.width() - 32.0 - clear_space).max(40.0), 22.0),
        );
        // O campo desenha o texto que está digitando; quem guarda é o apply.
        let mut query = self.catalog.query.clone();
        let edit_resp = ui.put(
            edit_rect,
            egui::TextEdit::singleline(&mut query)
                .hint_text("Buscar pastas…")
                .frame(egui::Frame::NONE)
                .font(font(14.0, 400))
                .text_color(FOREGROUND())
                .align(egui::Align2::LEFT_CENTER),
        );
        if edit_resp.has_focus() {
            p.rect_stroke(
                search_rect,
                CornerRadius::same(RADIUS_CONTROL),
                Stroke::new(1.0, PRIMARY()),
                StrokeKind::Inside,
            );
        }
        // O egui tira o foco do campo no mesmo quadro do Enter: aqui `has_focus()` já é falso.
        if edit_resp.lost_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Enter))
            && !self.catalog.mangas_mode
        {
            action.open_search_page = true;
        }
        if edit_resp.changed() {
            action.query = Some(query);
        }
        if !self.catalog.query.is_empty() {
            let clear_r = Rect::from_min_size(
                pos2(search_rect.right() - 30.0, cy - 15.0),
                vec2(28.0, 30.0),
            );
            let clr = ui
                .interact(clear_r, ui.scope_id().with("search-clear"), Sense::click())
                .on_hover_text("Limpar busca");
            icons::draw(
                p,
                Rect::from_center_size(clear_r.center(), vec2(14.0, 14.0)),
                Icon::X,
                if clr.hovered() { FOREGROUND() } else { MUTED() },
                2.0,
            );
            if clr.clicked() {
                action.search_clear = true;
            }
        }
        space.search = search_rect;
    }

    /// Sugestões embaixo da caixa de busca.
    pub(crate) fn search_popover(&mut self, ui: &mut egui::Ui, p: &egui::Painter, anchor: Rect) {
        let action = self.popover_draw(ui, p, anchor);
        self.apply_header(ui.ctx(), action);
    }

    /// Sugestões abaixo da busca. Só lê estado e devolve o destino clicado.
    fn popover_draw(&self, ui: &mut egui::Ui, p: &egui::Painter, anchor: Rect) -> HeaderAction {
        let mut action = HeaderAction::default();
        if self.catalog.query.trim().is_empty() || self.catalog.search_page {
            return action;
        }
        // Servidor primeiro (o nome da pasta é o que existe); o catálogo local só no fallback.
        let rows: Vec<(String, String, String)> = if !self.catalog.hits.is_empty() {
            self.catalog
                .hits
                .iter()
                .take(6)
                .map(|e| (e.name.clone(), e.folder(), "catálogo".to_owned()))
                .collect()
        } else if let Some(results) = &self.catalog.search {
            let (matched, others) = split_hits(&results.results, self.catalog.query.trim());
            matched
                .iter()
                .chain(others.iter())
                .take(6)
                .map(|r| (r.name.clone(), r.path.clone(), r.kind.clone()))
                .collect()
        } else {
            Vec::new()
        };

        let pw = anchor.width().max(320.0);
        let px = (anchor.right() - pw).max(16.0);
        let py = anchor.bottom() + 6.0;

        if rows.is_empty() {
            // Sem resultado e sem busca em andamento: ainda no debounce, não abre painel.
            if !self.catalog.search_loading && self.catalog.search.is_none() {
                return action;
            }
            let panel = Rect::from_min_size(pos2(px, py), vec2(pw, 48.0));
            p.rect_filled(panel, CornerRadius::same(RADIUS_TABLE), SURFACE());
            p.rect_stroke(
                panel,
                CornerRadius::same(RADIUS_TABLE),
                Stroke::new(1.0, BORDER()),
                StrokeKind::Inside,
            );
            let msg = if self.catalog.search_loading {
                "Buscando…"
            } else {
                "Nenhum resultado. Enter abre a busca completa."
            };
            text(
                p,
                pos2(panel.left() + 14.0, panel.center().y - 9.0),
                msg,
                font(13.0, 400),
                MUTED(),
            );
            return action;
        }

        let panel = Rect::from_min_size(
            pos2(px, py),
            vec2(pw, SUGGEST_INSET * 2.0 + rows.len() as f32 * SUGGEST_ROW_H),
        );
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
        let mut navigate = None;
        for (i, (name, path, kind)) in rows.iter().enumerate() {
            let row = Rect::from_min_size(
                pos2(
                    panel.left() + SUGGEST_INSET,
                    panel.top() + SUGGEST_INSET + i as f32 * SUGGEST_ROW_H,
                ),
                vec2(panel.width() - SUGGEST_INSET * 2.0, SUGGEST_ROW_BOX_H),
            );
            let resp = ui.interact(row, ui.scope_id().with(("sr", i)), Sense::click());
            if resp.hovered() {
                p.rect_filled(row, CornerRadius::same(6), SECONDARY_HALF());
            }
            text(
                p,
                pos2(row.left() + 10.0, row.top() + 4.0),
                &truncate(name, 34),
                font(13.0, 500),
                FOREGROUND(),
            );
            text(
                p,
                pos2(row.left() + 10.0, row.top() + 21.0),
                &truncate(path, 38),
                font(11.0, 400),
                MUTED(),
            );
            let kw = text_width_p(p, kind, font(11.0, 500));
            text(
                p,
                pos2(row.right() - kw - 10.0, row.top() + 12.0),
                kind,
                font(11.0, 500),
                MUTED(),
            );
            if resp.clicked() {
                navigate = Some(path.clone());
            }
        }
        if let Some(target) = navigate {
            action.nav = Some(target);
        }
        action
    }
}

#[cfg(test)]
mod tests;
