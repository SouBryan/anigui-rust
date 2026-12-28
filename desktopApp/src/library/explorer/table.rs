//! Conteúdo da pasta em lista, com colunas ajustáveis.

use crate::app::App;
use crate::cloud::types::FileInfo;
use crate::library::explorer::ExplorerAction;
use crate::library::explorer::context_menu::CtxTarget;
use crate::library::explorer::grid::{CHK_VIS, HIT_BOX, NameSpec, explorer_entry_name};
use crate::library::files::join_path;
use crate::library::measures::{drag_col, fit_table_cols};
use crate::player::playback::PLAY_CLICK_DELAY;
use crate::ui::format::{format_date, format_size};
use crate::ui::icons;
use crate::ui::icons::Icon;
use crate::ui::kit::{
    ButtonSpec, CheckSpec, draw_checkbox, draw_focus_ring, icon_button, paint_checkbox, text,
};
use crate::ui::theme::{
    BORDER, BORDER_HALF, BORDER_THIRD, FOREGROUND, MUTED, PRIMARY, RADIUS_TABLE, SECONDARY_HALF,
    SURFACE, font, is_twice_dark,
};
use eframe::egui;
use eframe::egui::{CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

/// Altura da faixa de títulos e de uma linha da lista.
const TABLE_HEAD_H: f32 = 44.5;

const TABLE_ROW_H: f32 = 49.0;

/// Largura das colunas fixas da lista: marcação e botão de ação.
#[derive(Clone, Copy)]
struct TableCols {
    check_w: f32,
    name_w: f32,
    size_w: f32,
    date_w: f32,
    action_w: f32,
}

/// A faixa de títulos da lista e o que ela precisa para se desenhar: a listagem (para o marcar
/// todos), o retângulo da faixa, as colunas e o recorte visível das divisórias.
#[derive(Clone, Copy)]
struct HeadSpec<'a> {
    files: &'a [FileInfo],
    rect: Rect,
    cols: TableCols,
    clip: Rect,
}

/// Uma linha da lista enquanto se desenha: onde ela cai, o que mostra e as colunas do quadro.
#[derive(Clone, Copy)]
struct RowSpec<'a> {
    row: Rect,
    entry: &'a FileInfo,
    /// Posição na lista, que também separa os ids de clique de cada linha.
    index: usize,
    cols: TableCols,
}

enum RowAction {
    None,
    /// Botão de ação numa pasta: abrir sem registrar o clique no caminho.
    Open,
    /// Clique numa pasta.
    OpenClick,
    /// Baixar o arquivo.
    Download,
    /// Reproduzir o arquivo, com o atraso do clique simples.
    Play,
    /// Menu de contexto na posição do rato.
    Menu(Pos2),
}

/// Altura total da lista.
fn table_height(n: usize) -> f32 {
    TABLE_HEAD_H + TABLE_ROW_H * n as f32
}

/// Colunas da lista: as duas fixas e as três que dividem o que sobra.
fn table_cols(pref: Option<[f32; 3]>, inner_w: f32) -> TableCols {
    let check_w = 48.0;
    let action_w = 72.0;
    let [name_w, size_w, date_w] = fit_table_cols(pref, inner_w, check_w, action_w);
    TableCols {
        check_w,
        name_w,
        size_w,
        date_w,
        action_w,
    }
}

/// Retângulo da linha `i`, logo abaixo da faixa de títulos.
fn table_row_rect(inner_left: f32, inner_w: f32, head_bottom: f32, i: usize) -> Rect {
    Rect::from_min_size(
        pos2(inner_left, head_bottom + i as f32 * TABLE_ROW_H),
        vec2(inner_w, TABLE_ROW_H),
    )
}

/// Coluna de tamanho: travessão para pasta, tamanho por extenso para arquivo.
fn table_size_label(entry: &FileInfo) -> String {
    if entry.is_directory {
        "—".to_owned()
    } else {
        format_size(entry.size)
    }
}

impl App {
    pub(crate) fn table(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        clip: Rect,
        files: &[FileInfo],
    ) -> ExplorerAction {
        let height = table_height(files.len());
        let scroll = self
            .explorer
            .scrolled(ui, clip, (height - clip.height()).max(0.0));
        let mut action = ExplorerAction {
            content_h: Some(height),
            scroll: Some(scroll),
            ..ExplorerAction::default()
        };
        let outer = Rect::from_min_size(
            pos2(clip.left(), clip.top() - scroll),
            vec2(clip.width(), height),
        );
        let clipped = p.with_clip_rect(p.clip_rect().intersect(clip));
        let p = &clipped;

        let radius = CornerRadius::same(RADIUS_TABLE);
        let outline = if is_twice_dark() {
            p.rect_filled(outer, radius, SURFACE());
            BORDER()
        } else {
            BORDER_HALF()
        };
        p.rect_stroke(outer, radius, Stroke::new(1.0, outline), StrokeKind::Inside);

        let inner_left = outer.left() + 1.0;
        let inner_w = outer.right() - 1.0 - inner_left;
        let cols = table_cols(self.explorer.table_cols, inner_w);
        let head = Rect::from_min_size(pos2(inner_left, outer.top()), vec2(inner_w, TABLE_HEAD_H));
        self.table_head(
            ui,
            p,
            HeadSpec {
                files,
                rect: head,
                cols,
                clip,
            },
            &mut action,
        );

        let now = ui.input(|i| i.time);

        for (i, entry) in files.iter().enumerate() {
            let row = table_row_rect(inner_left, inner_w, head.bottom(), i);
            if !clip.intersects(row) {
                continue;
            }
            match self.table_row(
                ui,
                p,
                RowSpec {
                    row,
                    entry,
                    index: i,
                    cols,
                },
                &mut action,
            ) {
                RowAction::None => {}
                RowAction::Open => action.nav = Some(join_path(&self.explorer.path, &entry.name)),
                RowAction::OpenClick => {
                    let remote = join_path(&self.explorer.path, &entry.name);
                    action.folder_click = Some((now, remote.clone(), entry.name.clone()));
                    action.nav = Some(remote);
                }
                RowAction::Download => {
                    action.download = Some((
                        join_path(&self.explorer.path, &entry.name),
                        entry.name.clone(),
                        entry.size,
                    ))
                }
                RowAction::Play => {
                    action.play = Some((
                        now + PLAY_CLICK_DELAY,
                        join_path(&self.explorer.path, &entry.name),
                        entry.name.clone(),
                    ))
                }
                RowAction::Menu(pos) => {
                    action.menu = Some((
                        pos,
                        if entry.is_directory {
                            CtxTarget::Folder {
                                path: join_path(&self.explorer.path, &entry.name),
                                name: entry.name.clone(),
                            }
                        } else {
                            CtxTarget::File {
                                remote: join_path(&self.explorer.path, &entry.name),
                                name: entry.name.clone(),
                                size: entry.size,
                            }
                        },
                        now,
                    ));
                }
            }
        }

        action
    }

    /// Faixa de títulos da lista: marcar todos, nome das colunas e as divisórias arrastáveis.
    fn table_head(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        spec: HeadSpec,
        action: &mut ExplorerAction,
    ) {
        let HeadSpec {
            files,
            rect: head,
            cols,
            clip,
        } = spec;
        let all_selected = !files.is_empty()
            && files
                .iter()
                .all(|f| self.explorer.selected.contains(&f.name));
        let hdr_chk_hit = Rect::from_min_size(
            pos2(head.left() + 8.0, head.center().y - HIT_BOX / 2.0),
            vec2(HIT_BOX, HIT_BOX),
        );
        let hdr_chk_vis = Rect::from_center_size(hdr_chk_hit.center(), vec2(CHK_VIS, CHK_VIS));
        if draw_checkbox(
            ui,
            p,
            CheckSpec {
                hit: hdr_chk_hit,
                visual: hdr_chk_vis,
                id: ui.scope_id().with("tbl-chk-all"),
                checked: all_selected,
            },
        ) {
            action.select_all = Some(if all_selected {
                Vec::new()
            } else {
                files.iter().map(|f| f.name.clone()).collect()
            });
        }
        paint_checkbox(p, hdr_chk_vis, all_selected);

        let headers = [
            ("Nome", cols.name_w),
            ("Tamanho", cols.size_w),
            ("Modificado", cols.date_w),
            ("Ações", cols.action_w),
        ];
        let mut hx = head.left() + cols.check_w;
        for (label, cw) in headers {
            text(
                p,
                pos2(hx + 8.0, head.center().y - 9.0),
                label,
                font(14.0, 500),
                MUTED(),
            );
            hx += cw;
        }
        p.hline(
            head.left()..=head.right(),
            head.bottom(),
            Stroke::new(1.0, BORDER_THIRD()),
        );

        // Divisórias arrastáveis (estilo Explorer): 8 px sobre a borda, cursor de resize.
        // A última (Modificado|Ações) fica fixa: a largura de Ações vem da direita.
        let widths = [cols.name_w, cols.size_w, cols.date_w];
        let mut bx = head.left() + cols.check_w;
        for i in 0..2 {
            bx += widths[i];
            let hit = Rect::from_min_size(pos2(bx - 4.0, head.top()), vec2(8.0, head.height()))
                .intersect(clip);
            let resp = ui.interact(hit, ui.scope_id().with(("col-resize", i)), Sense::drag());
            if resp.hovered() || resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            let dx = resp.drag_delta().x;
            if resp.dragged() && dx != 0.0 {
                action.table_cols = Some(drag_col(widths, i, dx));
            }
        }
    }

    /// Uma linha da lista: marcação, ícone, nome, tamanho, data e o botão de ação.
    fn table_row(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        spec: RowSpec,
        action: &mut ExplorerAction,
    ) -> RowAction {
        let RowSpec {
            row,
            entry,
            index: i,
            cols,
        } = spec;
        let is_selected = self.explorer.selected.contains(&entry.name);
        let chk_hit = Rect::from_min_size(
            pos2(row.left() + 8.0, row.center().y - HIT_BOX / 2.0),
            vec2(HIT_BOX, HIT_BOX),
        );
        let chk_vis = Rect::from_center_size(chk_hit.center(), vec2(CHK_VIS, CHK_VIS));
        let act_btn = Rect::from_min_size(
            pos2(
                row.right() - cols.action_w + 16.0,
                row.center().y - HIT_BOX / 2.0,
            ),
            vec2(HIT_BOX, HIT_BOX),
        );
        let row_hit = Rect::from_min_max(
            pos2(chk_hit.right(), row.top()),
            pos2(act_btn.left(), row.bottom()),
        );
        let clip = p.clip_rect();

        // Recorte no `clip`: linha fora da área visível não pode roubar o clique do cabeçalho.
        let resp = ui.interact(
            row_hit.intersect(clip),
            ui.scope_id().with(("row", i)),
            Sense::click(),
        );
        let hovered = ui.rect_contains_pointer(row.intersect(clip));
        if hovered || is_selected {
            p.rect_filled(row, CornerRadius::same(0), SECONDARY_HALF());
        }
        if i > 0 {
            p.hline(
                row.left()..=row.right(),
                row.top(),
                Stroke::new(1.0, BORDER_THIRD()),
            );
        }
        draw_focus_ring(p, row, 0, resp.has_focus());

        if draw_checkbox(
            ui,
            p,
            CheckSpec {
                hit: chk_hit,
                visual: chk_vis,
                id: ui.scope_id().with(("tbl-chk", i)),
                checked: is_selected,
            },
        ) {
            action.select = Some((entry.name.clone(), !is_selected));
        }
        paint_checkbox(p, chk_vis, is_selected);

        icons::draw(
            p,
            Rect::from_min_size(
                pos2(row.left() + cols.check_w + 8.0, row.center().y - 10.0),
                vec2(20.0, 20.0),
            ),
            if entry.is_directory {
                Icon::Folder
            } else {
                Icon::File
            },
            if entry.is_directory {
                PRIMARY()
            } else {
                MUTED()
            },
            2.0,
        );
        let nome = NameSpec {
            pos: pos2(row.left() + cols.check_w + 38.0, row.center().y - 11.0),
            width: cols.name_w - 44.0,
            entry,
            font: font(16.0, 500),
            color: FOREGROUND(),
        };
        explorer_entry_name(p, nome);
        text(
            p,
            pos2(
                row.left() + cols.check_w + cols.name_w + 8.0,
                row.center().y - 9.0,
            ),
            &table_size_label(entry),
            font(14.0, 400),
            MUTED(),
        );
        text(
            p,
            pos2(
                row.left() + cols.check_w + cols.name_w + cols.size_w + 8.0,
                row.center().y - 9.0,
            ),
            &format_date(&entry.modified),
            font(14.0, 400),
            MUTED(),
        );

        let act_icon = if entry.is_directory {
            Icon::ChevronRight
        } else {
            Icon::Download
        };
        let act_tip = if entry.is_directory {
            "Abrir pasta"
        } else {
            "Baixar arquivo"
        };
        let act_resp = icon_button(
            ui,
            p,
            ButtonSpec {
                rect: act_btn,
                id: ui.scope_id().with(("tbl-act", i)),
                enabled: true,
                tooltip: act_tip,
            },
            act_icon,
            MUTED(),
        );

        if act_resp.clicked() {
            // Botão de ação: baixar arquivo ou abrir pasta.
            return if entry.is_directory {
                RowAction::Open
            } else {
                RowAction::Download
            };
        }
        if resp.double_clicked() && !entry.is_directory {
            action.clear_play = true;
            return RowAction::Download;
        }
        if resp.clicked() {
            return if entry.is_directory {
                RowAction::OpenClick
            } else {
                RowAction::Play
            };
        }
        if resp.secondary_clicked() {
            let pos = ui
                .input(|i| i.pointer.interact_pos())
                .unwrap_or(row.center());
            return RowAction::Menu(pos);
        }
        RowAction::None
    }
}

#[cfg(test)]
mod tests;
