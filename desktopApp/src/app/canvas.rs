//! Disposição dos painéis na janela e o que aparece por cima deles.

use crate::app::{App, Phase};
use crate::ui::gallery::paint_twice_background;
use crate::ui::kit::{draw_panel, text, truncate};
use crate::ui::theme;
use crate::ui::theme::{BACKGROUND, DESTRUCTIVE, RADIUS_TABLE, TRANSFER_PANEL_WIDTH, font};
use eframe::egui::{self, CornerRadius, Rect, Sense, pos2, vec2};

/// Onde ficam o explorador e o painel de transferências: lado a lado em janela larga, empilhados
/// em janela estreita. Cada um com 16 px de margem.
fn layout_rects(full: Rect) -> (Rect, Rect) {
    if full.width() < 960.0 {
        let transfer_h = 200.0_f32.min((full.height() - 48.0) * 0.35).max(140.0);
        let b = Rect::from_min_max(
            pos2(full.left() + 16.0, full.top() + 16.0),
            pos2(
                full.right() - 16.0,
                (full.bottom() - 16.0 - transfer_h - 16.0).max(full.top() + 200.0),
            ),
        );
        let t = Rect::from_min_max(
            pos2(full.left() + 16.0, b.bottom() + 16.0),
            pos2(full.right() - 16.0, full.bottom() - 16.0),
        );
        return (b, t);
    }
    let transfer_w = if full.width() >= 1120.0 {
        TRANSFER_PANEL_WIDTH
    } else {
        280.0
    };
    let b = Rect::from_min_max(
        pos2(full.left() + 16.0, full.top() + 16.0),
        pos2(
            full.right() - 16.0 - transfer_w - 16.0,
            full.bottom() - 16.0,
        ),
    );
    let t = Rect::from_min_max(
        pos2(b.right() + 16.0, full.top() + 16.0),
        pos2(full.right() - 16.0, full.bottom() - 16.0),
    );
    (b, t)
}

impl App {
    /// O cartão de conexão cobre a tela agora?
    pub(crate) fn show_connect_modal(&self) -> bool {
        self.explorer.listing.is_none() && !matches!(self.phase, Phase::Ready)
    }

    /// Desenha a área principal da janela.
    pub(crate) fn canvas(&mut self, ui: &mut egui::Ui) {
        let painter = ui.painter().clone();
        let full = ui.max_rect();
        if theme::is_twice() {
            paint_twice_background(&painter, full);
        } else {
            painter.rect_filled(full, CornerRadius::ZERO, BACKGROUND());
        }

        self.reader_keys(ui);

        // Player aberto também é overlay: sem isto, clicar fora do card navega por acidente.
        let has_overlay = self.overlay_open();
        let (browser_rect, transfer_rect) = layout_rects(full);

        ui.add_enabled_ui(!has_overlay, |ui| {
            self.browser_panel(ui, &painter, browser_rect);
            self.transfer_panel(ui, &painter, transfer_rect);
        });

        if !has_overlay {
            self.notices(ui, &painter, browser_rect);
        }

        self.overlays(ui, &painter, full);
        self.player_toast(ui, &painter, full);
    }

    /// Tem alguma coisa por cima do explorador? Com overlay aberto, o que está embaixo não recebe
    /// clique nem tecla.
    fn overlay_open(&self) -> bool {
        let player_open = self.player.mpv.is_some() && !self.player.hidden;
        self.show_connect_modal()
            || self.settings.modal.is_some()
            || self.downloads.confirm.is_some()
            || self.pl_delete.is_some()
            || player_open
            || self.reader.current.is_some()
    }

    /// Overlays, na ordem em que empilham: conexão, outro modal, player, leitor, confirmação e o
    /// menu de botão direito por cima de tudo.
    fn overlays(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, full: Rect) {
        if self.show_connect_modal() {
            self.connect_modal(ui, painter, full);
        } else if let Some(modal) = self.settings.modal {
            self.other_modal(ui, painter, full, modal);
        }
        self.player_overlay(ui, painter, full);
        self.reader_overlay(ui, painter, full);
        self.pending_confirm(ui, painter, full);
        self.ctx_menu_ui(ui, painter, full);
    }

    /// Recado de erro do player, no pé da janela: um clique dispensa.
    fn player_toast(&mut self, ui: &mut egui::Ui, painter: &egui::Painter, full: Rect) {
        if let Some(err) = self.player.error.clone() {
            let r = Rect::from_center_size(
                pos2(full.center().x, full.bottom() - 30.0),
                vec2((full.width() - 80.0).min(760.0), 40.0),
            );
            draw_panel(painter, r, RADIUS_TABLE);
            text(
                painter,
                pos2(r.left() + 14.0, r.center().y - 9.0),
                &truncate(&err, 96),
                font(12.0, 400),
                DESTRUCTIVE(),
            );
            if ui
                .interact(r, ui.scope_id().with("player-toast"), Sense::click())
                .clicked()
            {
                self.player.error = None;
            }
        }
    }
}

#[cfg(test)]
mod tests;
