//! Seletores de capa e de "adicionar à playlist".

use crate::app::App;
use crate::catalog;
use crate::playlist::model::Playlist;
use crate::ui::icons;
use crate::ui::icons::Icon;
use crate::ui::images::draw_cover;
use crate::ui::kit::{
    ButtonSpec, clicked_outside, draw_popup, secondary_button, text, truncate, truncate_w,
};
use crate::ui::theme::{
    DESTRUCTIVE, FOREGROUND, MUTED, PRIMARY, SECONDARY_HALF, SURFACE_ELEVATED, font,
};
use eframe::egui;
use eframe::egui::{Color32, CornerRadius, Rect, Sense, pos2, vec2};

/// Passo das linhas do seletor de capa e o recuo lateral dele.
const COVER_ROW_H: f32 = 44.0;

const COVER_PAD: f32 = 8.0;

/// Recuo lateral das linhas do seletor de playlists.
const PICK_PAD: f32 = 6.0;

/// Largura do seletor de capa.
const COVER_PANEL_W: f32 = 300.0;

/// Até quatro animes da playlist com capa no catálogo, na ordem em que aparecem nela.
fn cover_options(pl: &Playlist, catalog: &[catalog::Entry]) -> Vec<catalog::Entry> {
    let mut picks: Vec<catalog::Entry> = Vec::new();
    for item in &pl.items {
        let found = catalog
            .iter()
            .find(|e| !e.image.is_empty() && e.holds(&item.path));
        if let Some(e) = found {
            if !picks.iter().any(|q| q.id == e.id) {
                picks.push(e.clone());
            }
            if picks.len() == 4 {
                break;
            }
        }
    }
    picks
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

/// Uma linha do seletor de playlists. `accent` pinta ícone e texto; sem ele, as cores de sempre.
fn pick_row(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    row: Rect,
    id: egui::Id,
    icon: Icon,
    label: &str,
    accent: Option<Color32>,
) -> bool {
    let resp = ui.interact(row, id, Sense::click());
    if resp.hovered() {
        p.rect_filled(row, CornerRadius::same(6), SECONDARY_HALF());
    }
    icons::draw(
        p,
        Rect::from_center_size(pos2(row.left() + 16.0, row.center().y), vec2(13.0, 13.0)),
        icon,
        accent.unwrap_or(MUTED()),
        2.0,
    );
    text(
        p,
        pos2(row.left() + 32.0, row.center().y - 8.0),
        label,
        font(13.0, 500),
        accent.unwrap_or(FOREGROUND()),
    );
    resp.clicked()
}

impl App {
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
        if action.pick_file
            && let Some(id) = self.playlists.active
        {
            self.pick_cover_file(id);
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

        let picks = cover_options(pl, self.catalog.anime.entries.as_deref().unwrap_or(&[]));
        action.covers.extend(picks.iter().cloned());

        let custom = pl.cover.is_some();
        let w = COVER_PANEL_W;
        let h = 30.0
            + picks.len() as f32 * COVER_ROW_H
            + 8.0
            + 40.0
            + if custom { 40.0 } else { 0.0 }
            + 26.0;
        let max_x = (ui.clip_rect().right() - 8.0).max(anchor.left() + w);
        let x = (anchor.right() + 12.0).min(max_x - w).max(anchor.left());
        let panel = Rect::from_min_size(pos2(x, anchor.top()), vec2(w, h));

        if clicked_outside(ui, panel, anchor) {
            action.close = true;
            return action;
        }

        draw_popup(p, panel);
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
            let spec = format!("anime:{}", e.id);
            let selected = pl.cover.as_deref() == Some(spec.as_str());
            if self.cover_option(ui, p, row, e, selected) {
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

    /// Uma linha do seletor de capa: miniatura e título. Devolve o clique.
    fn cover_option(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        row: Rect,
        e: &catalog::Entry,
        selected: bool,
    ) -> bool {
        let resp = ui.interact(
            row,
            ui.scope_id().with(("pl-cover-pick", e.id)),
            Sense::click(),
        );
        if resp.hovered() {
            p.rect_filled(row, CornerRadius::same(6), SECONDARY_HALF());
        }
        let thumb = Rect::from_min_size(pos2(row.left() + 4.0, row.top() + 4.0), vec2(28.0, 32.0));
        match self.catalog.covers.get(e.id) {
            Some(tex) => draw_cover(p, tex, thumb),
            None => {
                p.rect_filled(thumb, CornerRadius::same(4), SURFACE_ELEVATED());
            }
        }
        let label = truncate_w(p, &e.title, font(12.0, 500), COVER_PANEL_W - 92.0);
        text(
            p,
            pos2(thumb.right() + 8.0, row.center().y - 8.0),
            &label,
            font(12.0, 500),
            if selected { PRIMARY() } else { FOREGROUND() },
        );
        resp.clicked()
    }

    /// Seletor de "adicionar à playlist".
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

        if clicked_outside(ui, panel, anchor) {
            action.close = true;
            action.drop_pending = true;
            return action;
        }

        draw_popup(p, panel);

        let mut chosen = None;
        for (i, pl) in self.playlists.store.playlists.iter().take(6).enumerate() {
            let row = Rect::from_min_size(
                pos2(
                    panel.left() + PICK_PAD,
                    panel.top() + 8.0 + i as f32 * row_h,
                ),
                vec2(w - PICK_PAD * 2.0, row_h),
            );
            let id = ui.scope_id().with(("pl-pick", i));
            let clicked = pick_row(ui, p, row, id, Icon::List, &truncate(&pl.name, 28), None);
            if clicked {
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
        let id = ui.scope_id().with("pl-pick-new");
        let create = pick_row(
            ui,
            p,
            new_row,
            id,
            Icon::Plus,
            "Nova playlist",
            Some(PRIMARY()),
        );

        if chosen.is_some() || create {
            action.target = chosen;
            action.create_new = create;
        }
        action
    }
}

#[cfg(test)]
mod tests;
