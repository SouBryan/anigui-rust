//! Rodapé do explorador: contagens, seleção e botões de baixar.

use crate::app::App;
use crate::ui::format::format_size;
use crate::ui::icons::Icon;
use crate::ui::kit::{
    ButtonSpec, draw_badge, primary_button, secondary_button, text, text_width_p,
};
use crate::ui::theme::{BORDER_HALF, FOREGROUND, MUTED, RADIUS_CARD, SECONDARY_HALF, font};
use eframe::egui;
use eframe::egui::{CornerRadius, Rect, Stroke, pos2, vec2};
impl App {
    /// Barra de baixo do explorador: a contagem do que está aberto e as ações em lote.
    pub(crate) fn explorer_footer(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        p.rect_filled(
            rect,
            CornerRadius {
                nw: 0,
                ne: 0,
                sw: RADIUS_CARD,
                se: RADIUS_CARD,
            },
            SECONDARY_HALF(),
        );
        p.hline(
            rect.left()..=rect.right(),
            rect.top(),
            Stroke::new(1.0, BORDER_HALF()),
        );

        if let Some(id) = self.playlists.active {
            if let Some(pl) = self.playlists.store.get(id) {
                let cy = rect.center().y;
                let mut x = rect.left() + 14.0;
                x += draw_badge(
                    p,
                    pos2(x, cy - 15.0),
                    &pl.items.len().to_string(),
                    "episódios",
                    Icon::Play,
                ) + 10.0;
                let bytes: i64 = pl.items.iter().map(|i| i.size).sum();
                if bytes > 0 {
                    text(
                        p,
                        pos2(x, cy - 8.0),
                        &format_size(bytes),
                        font(12.0, 500),
                        MUTED(),
                    );
                }
                return;
            }
        }

        if let Some(container) = &self.reader.container {
            let cy = rect.center().y;
            let count = container.chapters.len().to_string();
            draw_badge(
                p,
                pos2(rect.left() + 14.0, cy - 15.0),
                &count,
                "capítulos",
                Icon::File,
            );
            return;
        }

        let stacked = rect.height() > 44.0;
        let mut x = self.footer_counts(p, rect, rect.top() + 22.0);
        if stacked {
            x = rect.left() + 14.0;
        }
        let cy = rect.bottom() - 22.0;

        // Selo de incompleto: o catálogo de mangá diz quantos volumes a série tem; a pasta aberta mostra
        // menos capítulos que isso.
        if let Some((have, want)) = self.manga_volume_gap() {
            x += draw_badge(
                p,
                pos2(x, cy - 15.0),
                &format!("{have}/{want}"),
                "volumes",
                Icon::Info,
            ) + 12.0;
        }

        self.footer_folder_buttons(ui, p, x, cy);
        self.footer_selection(ui, p, rect, cy, stacked);
    }

    /// Contagem da pasta aberta: pastas, arquivos e o tamanho somado. Devolve o x livre à direita.
    fn footer_counts(&self, p: &egui::Painter, rect: Rect, cy: f32) -> f32 {
        let (folders, files, bytes) = self.explorer.counts();
        let mut x = rect.left() + 14.0;

        x += draw_badge(
            p,
            pos2(x, cy - 15.0),
            &folders.to_string(),
            "pastas",
            Icon::Folder,
        ) + 8.0;
        x += draw_badge(
            p,
            pos2(x, cy - 15.0),
            &files.to_string(),
            "arquivos",
            Icon::File,
        ) + 12.0;
        if bytes > 0 {
            let bw = text_width_p(p, &format_size(bytes), font(12.0, 500));
            text(
                p,
                pos2(x, cy - 8.0),
                &format_size(bytes),
                font(12.0, 500),
                MUTED(),
            );
            x += bw + 12.0;
        }
        x
    }

    /// Os dois botões da pasta aberta: mandar a pasta inteira para a playlist ou streamar em sequência.
    fn footer_folder_buttons(&mut self, ui: &mut egui::Ui, p: &egui::Painter, x: f32, cy: f32) {
        // Pasta inteira para a playlist ou streaming direto em sequência.
        let folder_items = self.explorer.folder_items();
        let folder_btn = Rect::from_min_size(pos2(x, cy - 16.0), vec2(150.0, 32.0));
        if secondary_button(
            ui,
            p,
            ButtonSpec {
                rect: folder_btn,
                id: ui.scope_id().with("pl-add-folder"),
                enabled: !folder_items.is_empty(),
                tooltip: "Adicionar todos os vídeos desta pasta à playlist",
            },
            "Adicionar pasta",
        )
        .clicked()
        {
            self.playlists.picker_anchor = Some(folder_btn);
            self.add_to_playlist(folder_items.clone());
        }
        if self.explorer.selected.is_empty() && !folder_items.is_empty() {
            let stream_btn =
                Rect::from_min_size(pos2(folder_btn.right() + 8.0, cy - 16.0), vec2(138.0, 32.0));
            if secondary_button(
                ui,
                p,
                ButtonSpec {
                    rect: stream_btn,
                    id: ui.scope_id().with("folder-stream"),
                    enabled: true,
                    tooltip: "Reproduzir todos os episódios desta pasta em sequência",
                },
                "Streamar pasta",
            )
            .clicked()
            {
                self.queue = folder_items;
                self.queue_pos = 0;
                self.play_queue_current(ui.ctx());
            }
        }
    }

    /// Ações dos itens marcados, à direita: baixar em lote, adicionar à playlist e limpar a seleção.
    fn footer_selection(
        &mut self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        rect: Rect,
        cy: f32,
        stacked: bool,
    ) {
        // Ações de seleção à direita (download em lote ainda não existe no núcleo: botão desabilitado).
        let sel_count = self.explorer.selected.len();
        let mut rx = rect.right() - 14.0;
        let dl_w = 160.0;
        rx -= dl_w;
        let dl_rect = Rect::from_min_size(pos2(rx, cy - 18.0), vec2(dl_w, 36.0));
        let dl_tip = if sel_count > 0 {
            "Baixar os marcados: entram na fila de downloads"
        } else {
            "Marque itens no checkbox para baixar em lote"
        };
        if primary_button(
            ui,
            p,
            ButtonSpec {
                rect: dl_rect,
                id: ui.scope_id().with("bulk-dl"),
                enabled: sel_count > 0,
                tooltip: dl_tip,
            },
            "Baixar selecionados",
        )
        .clicked()
        {
            let items = self.explorer.selected_items();
            for item in items {
                self.start_download(ui.ctx(), item.path, item.name, item.size);
            }
        }

        if sel_count > 0 {
            let items = self.explorer.selected_items();

            rx -= 8.0;
            let add_w = 168.0;
            rx -= add_w;
            let add_rect = Rect::from_min_size(pos2(rx, cy - 16.0), vec2(add_w, 32.0));
            if secondary_button(
                ui,
                p,
                ButtonSpec {
                    rect: add_rect,
                    id: ui.scope_id().with("pl-add-selected"),
                    enabled: true,
                    tooltip: "Adicionar os marcados à playlist",
                },
                "Adicionar à playlist",
            )
            .clicked()
            {
                self.playlists.picker_anchor = Some(add_rect);
                self.add_to_playlist(items);
            }

            rx -= 8.0;
            let clr_w = 72.0;
            rx -= clr_w;
            let clr_rect = Rect::from_min_size(pos2(rx, cy - 16.0), vec2(clr_w, 32.0));
            if secondary_button(
                ui,
                p,
                ButtonSpec {
                    rect: clr_rect,
                    id: ui.scope_id().with("bulk-clear"),
                    enabled: true,
                    tooltip: "Limpar seleção",
                },
                "Limpar",
            )
            .clicked()
            {
                self.explorer.selected.clear();
            }
            let sel_label = if sel_count == 1 {
                "1 selecionado".to_owned()
            } else {
                format!("{sel_count} selecionados")
            };
            let sw = text_width_p(p, &sel_label, font(12.0, 500));
            let label_right = if stacked {
                rect.right() - 14.0
            } else {
                rx - 12.0
            };
            text(
                p,
                pos2(label_right - sw, rect.top() + 14.0),
                &sel_label,
                font(12.0, 500),
                FOREGROUND(),
            );
        }
    }
}
