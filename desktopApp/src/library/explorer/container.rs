//! Capítulos de um contêiner listados como arquivos.

use crate::app::App;
use crate::library::explorer::ExplorerAction;
use crate::ui::icons;
use crate::ui::icons::Icon;
use crate::ui::kit::text;
use crate::ui::theme::{BORDER_HALF, FOREGROUND, MUTED, RADIUS_CONTROL, SECONDARY_HALF, font};
use eframe::egui;
use eframe::egui::{CornerRadius, Rect, Sense, Stroke, pos2, vec2};

impl App {
    /// Lista os capítulos do contêiner aberto.
    pub(crate) fn container_view(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        let action = self.container_draw(ui, p, rect);
        self.apply_explorer(ui.ctx(), action);
    }

    /// Capítulos guardados no contêiner aberto: só desenha e devolve o capítulo clicado.
    fn container_draw(&self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) -> ExplorerAction {
        let mut action = ExplorerAction::default();
        let Some(container) = self.reader.container.as_ref() else {
            return action;
        };
        let header_h = 58.0;
        let row_h = 44.0;
        let height = header_h + container.chapters.len() as f32 * row_h + 8.0;
        let scroll = self
            .explorer
            .scrolled(ui, rect, (height - rect.height()).max(0.0));
        action.content_h = Some(height);
        action.scroll = Some(scroll);
        let outer = Rect::from_min_size(
            pos2(rect.left(), rect.top() - scroll),
            vec2(rect.width(), height),
        );

        text(
            p,
            pos2(outer.left(), outer.top()),
            &container.title,
            font(15.0, 600),
            FOREGROUND(),
        );
        let count = container.chapters.len();
        let hint = format!("{count} capítulos dentro deste arquivo — clique para abrir");
        text(
            p,
            pos2(outer.left(), outer.top() + 22.0),
            &hint,
            font(12.0, 400),
            MUTED(),
        );
        p.hline(
            outer.left()..=outer.right(),
            outer.top() + header_h - 8.0,
            Stroke::new(1.0, BORDER_HALF()),
        );

        for (index, name) in container.chapters.iter().enumerate() {
            let row = Rect::from_min_size(
                pos2(outer.left(), outer.top() + header_h + index as f32 * row_h),
                vec2(outer.width(), row_h - 2.0),
            );
            if !rect.intersects(row) {
                continue;
            }
            let resp = ui.interact(
                row.intersect(rect),
                ui.scope_id().with(("container-row", index)),
                Sense::click(),
            );
            if resp.hovered() {
                p.rect_filled(row, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
            }
            icons::draw(
                p,
                Rect::from_min_size(
                    pos2(row.left() + 6.0, row.center().y - 9.0),
                    vec2(18.0, 18.0),
                ),
                Icon::File,
                MUTED(),
                2.0,
            );
            text(
                p,
                pos2(row.left() + 34.0, row.center().y - 9.0),
                name,
                font(14.5, 500),
                FOREGROUND(),
            );
            if resp.clicked() {
                action.open_chapter = Some(name.clone());
            }
        }
        action
    }
}
