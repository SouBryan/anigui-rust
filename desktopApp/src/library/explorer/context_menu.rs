//! Menu do botão direito em arquivos e pastas.

use crate::app::App;
use crate::ui::icons;
use crate::ui::icons::Icon;
use crate::ui::kit::text;
use crate::ui::theme::{
    BORDER, FOREGROUND, MUTED, RADIUS_TABLE, SECONDARY_HALF, SHADOW, SURFACE, font,
};
use eframe::egui;
use eframe::egui::{CornerRadius, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

/// O que o menu de botão direito pede: fechar sem escolha ou a linha escolhida, com o alvo que já
/// estava aberto quando ele apareceu.
enum CtxAction {
    None,
    Close,
    Pick(CtxTarget, usize),
}

/// Alvo do menu de botão direito.
#[derive(Clone)]
pub(crate) enum CtxTarget {
    File {
        remote: String,
        name: String,
        size: i64,
    },
    Folder {
        path: String,
        name: String,
    },
}

impl App {
    /// Menu de botão direito em episódio ou pasta.
    pub(crate) fn ctx_menu_ui(&mut self, ui: &mut egui::Ui, p: &egui::Painter, full: Rect) {
        let action = self.ctx_menu_draw(ui, p, full);
        self.apply_ctx(ui.ctx(), action);
    }

    fn ctx_menu_draw(&mut self, ui: &mut egui::Ui, p: &egui::Painter, full: Rect) -> CtxAction {
        let Some((pos, target, opened)) = self.ctx_menu.clone() else {
            return CtxAction::None;
        };
        let rows: Vec<(&str, Icon)> = match &target {
            CtxTarget::File { .. } => vec![
                ("Baixar episódio", Icon::Download),
                ("Reproduzir no player", Icon::Play),
            ],
            CtxTarget::Folder { .. } => vec![
                ("Baixar a pasta", Icon::Download),
                ("Baixar somente pastas", Icon::Folder),
                ("Abrir pasta", Icon::ChevronRight),
            ],
        };
        let now = ui.input(|i| i.time);
        let w = 236.0;
        let row_h = 38.0;
        let h = 8.0 + row_h * rows.len() as f32 + 8.0;
        let panel = Rect::from_min_size(
            pos2(
                pos.x.min(full.right() - w - 8.0).max(full.left() + 8.0),
                pos.y.min(full.bottom() - h - 8.0).max(full.top() + 8.0),
            ),
            vec2(w, h),
        );
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let clicked = ui.input(|i| i.pointer.any_click());
        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
        // O clique que abre o menu é o mesmo que o fecharia: só fecha depois desse frame.
        if esc
            || (clicked
                && now - opened > 0.05
                && pointer.map(|q| !panel.contains(q)).unwrap_or(true))
        {
            return CtxAction::Close;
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
        let mut pick = None;
        for (i, (label, icon)) in rows.iter().enumerate() {
            let row = Rect::from_min_size(
                pos2(panel.left() + 8.0, panel.top() + 8.0 + i as f32 * row_h),
                vec2(w - 16.0, row_h - 2.0),
            );
            let resp = ui.interact(row, ui.scope_id().with(("ctx-row", i)), Sense::click());
            if resp.hovered() {
                p.rect_filled(row, CornerRadius::same(6), SECONDARY_HALF());
            }
            icons::draw(
                p,
                Rect::from_center_size(pos2(row.left() + 16.0, row.center().y), vec2(14.0, 14.0)),
                *icon,
                if resp.hovered() {
                    FOREGROUND()
                } else {
                    MUTED()
                },
                2.0,
            );
            text(
                p,
                pos2(row.left() + 34.0, row.center().y - 8.0),
                label,
                font(13.0, 500),
                FOREGROUND(),
            );
            if resp.clicked() {
                pick = Some(i);
            }
        }
        let Some(i) = pick else {
            return CtxAction::None;
        };
        CtxAction::Pick(target, i)
    }

    /// Quem age: fecha o menu e, quando houve escolha, faz o que a linha pede.
    fn apply_ctx(&mut self, ctx: &egui::Context, action: CtxAction) {
        match action {
            CtxAction::None => {}
            CtxAction::Close => self.ctx_menu = None,
            CtxAction::Pick(target, i) => {
                self.ctx_menu = None;
                match target {
                    CtxTarget::File { remote, name, size } => {
                        if i == 0 {
                            self.start_download(ctx, remote, name, size);
                        } else {
                            self.open_player(ctx, remote, name);
                        }
                    }
                    CtxTarget::Folder { path, name } => match i {
                        0 => self.start_folder_scan(ctx, path, name, false),
                        1 => self.start_folder_scan(ctx, path, name, true),
                        _ => self.go(ctx, path),
                    },
                }
            }
        }
    }
}
