//! Desenho do explorador: o painel do acervo, a grade de cards, a tabela em lista e o
//! contêiner de capítulos. O estado do explorador (`ExplorerState`) mora aqui também; a
//! navegação entre telas continua em `main.rs`.

use std::collections::BTreeSet;

use crate::anitsu::DirectoryListing;
use crate::history::{History, Spot};

use super::*;

/// Estado do explorador: a pasta aberta, o que ela tem, o histórico de navegação, o que está
/// selecionado e o quanto a lista rolou. Catálogo, mangá e playlist desenham na mesma área,
/// então dividem `scroll` e `content_h` com o acervo.
pub struct ExplorerState {
    /// Grade de cards ou tabela em lista.
    pub view: View,
    /// Conteúdo da pasta aberta; `None` enquanto carrega ou quando a tela não é uma pasta.
    pub listing: Option<DirectoryListing>,
    /// Caminho remoto da pasta aberta (vazio = raiz do acervo).
    pub path: String,
    pub history: History,
    pub scroll: f32,
    pub content_h: f32,
    /// Larguras [nome, tamanho, modificado] arrastadas no cabeçalho da lista; `None` = padrão proporcional.
    pub table_cols: Option<[f32; 3]>,
    pub sidebar_scroll: f32,
    pub selected: BTreeSet<String>,
}

impl Default for ExplorerState {
    fn default() -> Self {
        Self {
            view: View::Grid,
            listing: None,
            path: String::new(),
            history: History::new(Spot::Folder(String::new())),
            scroll: 0.0,
            content_h: 0.0,
            table_cols: None,
            sidebar_scroll: 0.0,
            selected: BTreeSet::new(),
        }
    }
}

impl ExplorerState {
    pub(crate) fn new(view: View) -> Self {
        Self {
            view,
            ..Default::default()
        }
    }

    pub(crate) fn counts(&self) -> (usize, usize, i64) {
        match &self.listing {
            Some(l) => {
                let folders = l.files.iter().filter(|f| f.is_directory).count();
                let bytes: i64 = l
                    .files
                    .iter()
                    .filter(|f| !f.is_directory)
                    .map(|f| f.size.max(0))
                    .sum();
                (folders, l.files.len() - folders, bytes)
            }
            None => (0, 0, 0),
        }
    }

    pub(crate) fn selected_items(&self) -> Vec<playlist::Item> {
        let Some(listing) = &self.listing else {
            return Vec::new();
        };
        let mut items: Vec<playlist::Item> = listing
            .files
            .iter()
            .filter(|f| !f.is_directory && self.selected.contains(&f.name))
            .map(|f| playlist::Item {
                path: join_path(&self.path, &f.name),
                name: f.name.clone(),
                size: f.size,
            })
            .collect();
        items.sort_by(|a, b| natural_cmp(&a.name, &b.name));
        items
    }

    pub(crate) fn folder_items(&self) -> Vec<playlist::Item> {
        let Some(listing) = &self.listing else {
            return Vec::new();
        };
        let mut items: Vec<playlist::Item> = listing
            .files
            .iter()
            .filter(|f| !f.is_directory && is_media(&f.name))
            .map(|f| playlist::Item {
                path: join_path(&self.path, &f.name),
                name: f.name.clone(),
                size: f.size,
            })
            .collect();
        items.sort_by(|a, b| natural_cmp(&a.name, &b.name));
        items
    }

    /// Rolagem com a roda ou o botão do meio: devolve o valor novo, travado no que cabe, sem gravar.
    /// Quem só desenha usa esta forma e devolve o valor na ação da tela.
    pub(crate) fn scrolled(&self, ui: &egui::Ui, rect: Rect, max_scroll: f32) -> f32 {
        let mut scroll = self.scroll.clamp(0.0, max_scroll);
        if !ui.rect_contains_pointer(rect) {
            return scroll;
        }
        let (wheel, middle, delta) = ui.input(|i| {
            (
                i.smooth_scroll_delta.y,
                i.pointer.middle_down(),
                i.pointer.delta().y,
            )
        });
        if middle && delta != 0.0 {
            scroll = (scroll - delta).clamp(0.0, max_scroll);
        }
        if wheel != 0.0 {
            scroll = (scroll - wheel).clamp(0.0, max_scroll);
        }
        scroll
    }

    /// Roda do mouse e arrasto com o botão do meio (como no navegador).
    pub(crate) fn handle_scroll(&mut self, ui: &egui::Ui, rect: Rect, max_scroll: f32) {
        self.scroll = self.scrolled(ui, rect, max_scroll);
    }
}

impl App {
    pub(crate) fn browser_panel(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        draw_panel(p, rect, RADIUS_CARD);

        // Reserve a borda antes de pintar os fundos e registrar os cliques dos filhos.
        let rect = rect.shrink(if theme::is_twice() { 2.0 } else { 1.0 });
        let header_h = if rect.width() < 910.0 { 100.0 } else { 60.0 };
        let stacked = self.playlists.active.is_none()
            && rect.width()
                < if self.explorer.selected.is_empty() {
                    820.0
                } else {
                    1080.0
                };
        let footer_h = if stacked { 84.0 } else { 44.0 };
        let header_rect = Rect::from_min_size(rect.min, vec2(rect.width(), header_h));
        let footer_rect = Rect::from_min_size(
            pos2(rect.left(), rect.bottom() - footer_h),
            vec2(rect.width(), footer_h),
        );
        let body_rect = Rect::from_min_max(
            pos2(rect.left(), header_rect.bottom()),
            pos2(rect.right(), footer_rect.top()),
        );

        let search_anchor = self.browser_header(ui, p, header_rect);

        let show_sidebar = body_rect.width() >= 680.0;
        let explorer_rect = if show_sidebar {
            let sidebar_rect =
                Rect::from_min_size(body_rect.min, vec2(SIDEBAR_WIDTH, body_rect.height()));
            self.sidebar(ui, p, sidebar_rect);
            p.vline(
                sidebar_rect.right(),
                body_rect.top()..=body_rect.bottom(),
                Stroke::new(1.0, BORDER_HALF()),
            );
            Rect::from_min_max(
                pos2(sidebar_rect.right() + 1.0, body_rect.top()),
                body_rect.max,
            )
        } else {
            body_rect
        };

        if theme::is_twice() {
            paint_twice_background(p, explorer_rect);
        }
        self.explorer_content(ui, p, explorer_rect);
        self.explorer_footer(ui, p, footer_rect);

        // Popover de sugestões de busca por cima do conteúdo do explorador.
        if let Some(anchor) = search_anchor {
            self.search_popover(ui, p, anchor);
        }
        self.profile_menu_ui(ui, p);
        self.playlist_picker_ui(ui, p);
    }

    /// Executa o que o explorador pediu. Só aqui o estado muda.
    pub(crate) fn apply_explorer(&mut self, ctx: &egui::Context, action: ExplorerAction) {
        if let Some(height) = action.content_h {
            self.explorer.content_h = height;
        }
        if let Some(scroll) = action.scroll {
            self.explorer.scroll = scroll;
        }
        if let Some(cols) = action.table_cols {
            self.explorer.table_cols = Some(cols);
        }
        if let Some(lista) = action.select_all {
            self.explorer.selected = lista.into_iter().collect();
        }
        if let Some((name, marcado)) = action.select {
            if marcado {
                self.explorer.selected.insert(name);
            } else {
                self.explorer.selected.remove(&name);
            }
        }
        if action.clear_play {
            self.play_click = None;
        }
        if let Some(play) = action.play {
            self.play_click = Some(play);
        }
        if let Some(abrir) = action.folder_click {
            self.folder_click = Some(abrir);
        }
        if let Some((remote, name, size)) = action.download {
            self.start_download(ctx, remote, name, size);
        }
        if let Some((pos, target, now)) = action.menu {
            self.ctx_menu = Some((pos, target, now));
        }
        if let Some(name) = action.open_chapter {
            if let Some(source) = self.reader.container.as_ref().map(|c| c.source.clone()) {
                self.reader_open_inner(ctx, source, name);
            }
        }
        if let Some(target) = action.nav {
            self.go(ctx, target);
        }
    }

    pub(crate) fn explorer_scrollbar(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        let action = self.scrollbar_draw(ui, p, rect);
        self.apply_explorer(ui.ctx(), action);
    }

    /// A barra de rolagem do explorador: só desenha e devolve a posição pedida pelo arraste.
    fn scrollbar_draw(&self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) -> ExplorerAction {
        let mut action = ExplorerAction::default();
        let view = rect.height();
        if self.explorer.content_h <= view + 1.0 || view <= 4.0 {
            return action;
        }
        let max_scroll = self.explorer.content_h - view;
        // A faixa de arraste cabe na margem de 16 px do explorador.
        let rect = rect.translate(vec2(14.0, 0.0));
        let track = Rect::from_min_max(
            pos2(rect.right() - 8.0, rect.top() + 2.0),
            pos2(rect.right() - 2.0, rect.bottom() - 2.0),
        );
        let thumb_h = (view / self.explorer.content_h * track.height())
            .clamp(30.0_f32.min(track.height()), track.height());
        let ratio = (self.explorer.scroll / max_scroll).clamp(0.0, 1.0);
        let thumb = Rect::from_min_size(
            pos2(
                track.left(),
                track.top() + ratio * (track.height() - thumb_h),
            ),
            vec2(track.width(), thumb_h),
        );
        let hit = Rect::from_min_max(pos2(rect.right() - 14.0, rect.top()), rect.max);
        let resp = ui.interact(
            hit,
            ui.scope_id().with("explorer-scrollbar"),
            Sense::click_and_drag(),
        );
        if (resp.dragged() || resp.clicked()) && track.height() > thumb_h {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                let rel = ((pos.y - track.top() - thumb_h * 0.5) / (track.height() - thumb_h))
                    .clamp(0.0, 1.0);
                action.scroll = Some(rel * max_scroll);
            }
        }
        let active = resp.hovered() || resp.dragged();
        p.rect_filled(
            track,
            CornerRadius::same(3),
            if active {
                SURFACE_ELEVATED()
            } else {
                SECONDARY_HALF()
            },
        );
        p.rect_filled(
            thumb,
            CornerRadius::same(3),
            if active { FOREGROUND() } else { MUTED() },
        );
        action
    }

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

    pub(crate) fn grid(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        clip: Rect,
        files: &[FileInfo],
    ) -> ExplorerAction {
        let grid = grid_metrics(clip.width());
        let content_h = grid_total_h(files.len(), grid) + 8.0;
        let scroll = self
            .explorer
            .scrolled(ui, clip, (content_h - clip.height()).max(0.0));
        let mut action = ExplorerAction {
            content_h: Some(content_h),
            scroll: Some(scroll),
            ..ExplorerAction::default()
        };

        let clipped = p.with_clip_rect(p.clip_rect().intersect(clip));
        let p = &clipped;
        let now = ui.input(|i| i.time);

        for (i, entry) in files.iter().enumerate() {
            let card = grid_card_rect(clip, i, grid, scroll);
            if !clip.intersects(card) {
                continue;
            }
            let is_selected = self.explorer.selected.contains(&entry.name);
            let hovered = ui.rect_contains_pointer(card.intersect(clip));
            let (card, check_hit, check_visual) = grid_hover_lift(card, hovered);

            let check_clicked = if hovered || is_selected {
                draw_checkbox(
                    ui,
                    p,
                    CheckSpec {
                        hit: check_hit,
                        visual: check_visual,
                        id: ui.scope_id().with(("card-chk", i)),
                        checked: is_selected,
                    },
                )
            } else {
                false
            };

            let card_hit = if hovered || is_selected {
                Rect::from_min_max(card.min, pos2(check_hit.left(), card.bottom()))
            } else {
                card
            };
            // Recorte no `clip`: card fora da área visível não pode roubar o clique do cabeçalho.
            let resp = ui.interact(
                card_hit.intersect(clip),
                ui.scope_id().with(("card", i)),
                Sense::click(),
            );

            if check_clicked {
                action.select = Some((entry.name.clone(), !is_selected));
            } else if resp.double_clicked() && !entry.is_directory {
                // Duplo clique em episódio: baixar (e cancela o play do primeiro clique).
                action.clear_play = true;
                action.download = Some((
                    join_path(&self.explorer.path, &entry.name),
                    entry.name.clone(),
                    entry.size,
                ));
            } else if resp.clicked() {
                let remote = join_path(&self.explorer.path, &entry.name);
                if entry.is_directory {
                    action.folder_click = Some((now, remote.clone(), entry.name.clone()));
                    action.nav = Some(remote);
                } else {
                    action.play = Some((now + PLAY_CLICK_DELAY, remote, entry.name.clone()));
                }
            }
            if resp.secondary_clicked() {
                let pos = ui
                    .input(|i| i.pointer.interact_pos())
                    .unwrap_or(card.center());
                let path = join_path(&self.explorer.path, &entry.name);
                action.menu = Some((
                    pos,
                    if entry.is_directory {
                        CtxTarget::Folder {
                            path,
                            name: entry.name.clone(),
                        }
                    } else {
                        CtxTarget::File {
                            remote: path,
                            name: entry.name.clone(),
                            size: entry.size,
                        }
                    },
                    now,
                ));
            }

            let state = CardState {
                hovered,
                selected: is_selected,
                focused: resp.has_focus(),
            };
            let spec = CardSpec {
                rect: card,
                check: check_visual,
                entry,
                index: i,
                state,
            };
            if theme::is_twice() {
                grid_card_twice(p, spec);
            } else {
                grid_card_plain(p, spec);
            }
        }

        action
    }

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

/// Alvo de clique padrão das linhas e do cartão: o checkbox e o botão de ação.
const HIT_BOX: f32 = 32.0;
/// Lado do desenho do checkbox, menor que a área do clique.
const CHK_VIS: f32 = 20.0;
/// Quadro do ícone dentro do cartão da grade e o recuo dele no canto.
const CARD_TILE: f32 = 48.0;
const CARD_PAD: f32 = 16.0;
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

/// O que a linha pediu neste quadro.
/// O que os cliques do explorador pedem, para aplicar depois de desenhar. A grade, a lista, o
/// contêiner e a barra de rolagem usam o mesmo tipo: são a mesma tela em modos diferentes.
#[derive(Default)]
pub(crate) struct ExplorerAction {
    /// Altura do conteúdo, para a barra de rolagem.
    content_h: Option<f32>,
    /// Rolagem já travada no que cabe.
    scroll: Option<f32>,
    /// Larguras das colunas da lista, depois do arraste da divisória.
    table_cols: Option<[f32; 3]>,
    /// Marcar ou desmarcar um item pelo nome.
    select: Option<(String, bool)>,
    /// A seleção passa a ser exatamente esta lista (marcar todos ou desmarcar todos).
    select_all: Option<Vec<String>>,
    /// Cancelar o play pendente do primeiro clique: o duplo clique baixa em vez de tocar.
    clear_play: bool,
    /// Tocar: (quando, caminho remoto, nome).
    play: Option<(f64, String, String)>,
    /// Abrir pasta: (quando, caminho remoto, nome).
    folder_click: Option<(f64, String, String)>,
    /// Baixar: (caminho remoto, nome, tamanho).
    download: Option<(String, String, i64)>,
    /// Navegar para a pasta.
    nav: Option<String>,
    /// Menu de botão direito: (posição, alvo, quando).
    menu: Option<(Pos2, CtxTarget, f64)>,
    /// Capítulo a abrir, de dentro do contêiner.
    open_chapter: Option<String>,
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

/// Altura fixa de um cartão da grade.
const ROW_H: f32 = 82.0;

/// Divisão do acervo em grade, calculada uma vez por quadro.
#[derive(Clone, Copy)]
struct GridMetrics {
    cols: usize,
    gap: f32,
    row_gap: f32,
    top_pad: f32,
    card_w: f32,
}

/// Estado visual de um cartão num quadro.
#[derive(Clone, Copy)]
struct CardState {
    hovered: bool,
    selected: bool,
    focused: bool,
}

/// Um cartão da grade enquanto se desenha: onde ele cai, a marcação por cima, o que mostra, a posição
/// na grade (que escolhe a cor da pasta no tema TWICE) e o estado do rato.
#[derive(Clone, Copy)]
struct CardSpec<'a> {
    rect: Rect,
    check: Rect,
    entry: &'a FileInfo,
    index: usize,
    state: CardState,
}

/// O nome de uma entrada, do jeito que a tela em volta desenha: onde começa, a largura que tem, a
/// entrada, a fonte e a cor.
struct NameSpec<'a> {
    pos: Pos2,
    width: f32,
    entry: &'a FileInfo,
    font: FontId,
    color: Color32,
}

/// Colunas, respiros e largura do cartão para a largura disponível.
fn grid_metrics(width: f32) -> GridMetrics {
    let cols = columns_for_width(width);
    let twice = theme::is_twice();
    let gap = 18.0;
    let row_gap = if twice { 26.0 } else { 16.0 };
    let top_pad = if twice { 16.0 } else { 4.0 };
    let card_w = (width - gap * (cols as f32 - 1.0)) / cols as f32;
    GridMetrics {
        cols,
        gap,
        row_gap,
        top_pad,
        card_w,
    }
}

/// Altura que a grade ocupa, contando os respiros entre as linhas.
fn grid_total_h(n: usize, grid: GridMetrics) -> f32 {
    let rows = (n + grid.cols - 1) / grid.cols;
    grid.top_pad + rows as f32 * (ROW_H + grid.row_gap)
}

/// Retângulo do cartão `i`, deslocado pela rolagem.
fn grid_card_rect(clip: Rect, i: usize, grid: GridMetrics, scroll: f32) -> Rect {
    let row = i / grid.cols;
    let col = i % grid.cols;
    let x = clip.left() + col as f32 * (grid.card_w + grid.gap);
    let y = clip.top() + grid.top_pad + row as f32 * (ROW_H + grid.row_gap) - scroll;
    Rect::from_min_size(pos2(x, y), vec2(grid.card_w, ROW_H))
}

/// Com o rato em cima, o cartão e o checkbox sobem 4 pixels. Devolve o cartão, a área clicável do
/// checkbox e o desenho dele.
fn grid_hover_lift(card: Rect, hovered: bool) -> (Rect, Rect, Rect) {
    let check_hit = Rect::from_min_size(
        pos2(card.right() - 36.0, card.top() + 10.0),
        vec2(HIT_BOX, HIT_BOX),
    );
    let check_visual = Rect::from_center_size(check_hit.center(), vec2(CHK_VIS, CHK_VIS));
    if hovered {
        let up = vec2(0.0, -4.0);
        (
            card.translate(up),
            check_hit.translate(up),
            check_visual.translate(up),
        )
    } else {
        (card, check_hit, check_visual)
    }
}

/// Linha de apoio do cartão: pasta ou tamanho, e a data.
fn card_meta(entry: &FileInfo, twice: bool) -> String {
    if entry.is_directory {
        format!(
            "{} • {}",
            if twice { "pasta" } else { "Folder" },
            format_date(&entry.modified)
        )
    } else {
        format!(
            "{} • {}",
            format_size(entry.size),
            format_date(&entry.modified)
        )
    }
}

/// Cartão do tema TWICE: pasta com aba colorida ou arquivo com tile neutro.
fn grid_card_twice(p: &egui::Painter, spec: CardSpec) {
    let CardSpec {
        rect: card,
        check: check_visual,
        entry,
        index: i,
        state,
    } = spec;
    let CardState {
        hovered,
        selected,
        focused,
    } = state;
    let card = if hovered {
        card.translate(vec2(-2.0, -2.0))
    } else {
        card
    };
    let off = if hovered {
        vec2(6.0, 6.0)
    } else {
        vec2(4.0, 4.0)
    };
    let (card_bg, title_fg, meta_fg, tile_bg) = if entry.is_directory {
        theme::twice_folder_palette(i)
    } else {
        (SURFACE(), FOREGROUND(), MUTED(), SURFACE_ELEVATED())
    };
    let card_rad = if entry.is_directory {
        CornerRadius {
            nw: 0,
            ne: 18,
            sw: 18,
            se: 18,
        }
    } else {
        CornerRadius::same(18)
    };
    let neon = theme::is_twice_dark();
    let outline = if selected {
        PRIMARY_THIRTY()
    } else if neon && hovered {
        theme::NEON_HOVER
    } else if neon && entry.is_directory && i % 3 != 1 {
        theme::APRICOT
    } else {
        BORDER()
    };
    if neon && (hovered || selected || card_bg == theme::APRICOT) {
        twice_glow(
            p,
            card,
            card_rad,
            if hovered { PRIMARY() } else { outline },
            34,
        );
    } else {
        p.rect_filled(card.translate(off), card_rad, SHADOW());
    }
    if entry.is_directory {
        let tab = Rect::from_min_size(
            pos2(card.left(), card.top() - 10.0),
            vec2(card.width() * 0.42, 12.0),
        );
        let tab_rad = CornerRadius {
            nw: 8,
            ne: 12,
            sw: 0,
            se: 0,
        };
        p.rect_filled(tab, tab_rad, card_bg);
        // Contorno apenas em volta da aba (esquerda, topo, direita) para unir com o corpo da pasta.
        p.rect_stroke(tab, tab_rad, Stroke::new(2.0, outline), StrokeKind::Inside);
    }
    p.rect_filled(card, card_rad, card_bg);
    p.rect_stroke(
        card,
        card_rad,
        Stroke::new(if selected { 3.0 } else { 2.0 }, outline),
        StrokeKind::Inside,
    );
    if entry.is_directory {
        // Cobre a linha interna entre a aba e o topo esquerdo do card.
        p.line_segment(
            [
                pos2(card.left() + 2.0, card.top() + 1.0),
                pos2(card.left() + card.width() * 0.42 - 2.0, card.top() + 1.0),
            ],
            Stroke::new(4.0, card_bg),
        );
    }
    draw_focus_ring(p, card, 18, focused);

    let tile = Rect::from_min_size(
        card.min + vec2(CARD_PAD, CARD_PAD),
        vec2(CARD_TILE, CARD_TILE),
    );
    p.rect_filled(tile, CornerRadius::same(RADIUS_TILE), tile_bg);
    p.rect_stroke(
        tile,
        CornerRadius::same(RADIUS_TILE),
        Stroke::new(2.0, BORDER()),
        StrokeKind::Inside,
    );
    let icon_color = if neon && !entry.is_directory {
        FOREGROUND()
    } else if entry.is_directory && i % 3 == 2 {
        WHITE()
    } else {
        Color32::from_rgb(0x2a, 0x0f, 0x22)
    };
    icons::draw(
        p,
        Rect::from_center_size(tile.center(), vec2(22.0, 22.0)),
        if entry.is_directory {
            Icon::Folder
        } else {
            Icon::File
        },
        icon_color,
        2.0,
    );
    if hovered || selected {
        paint_checkbox(p, check_visual, selected);
    }
    let nome = NameSpec {
        pos: pos2(card.left() + 81.0, card.top() + 19.0),
        width: card.width() - 115.0,
        entry,
        font: font(16.0, 700),
        color: title_fg,
    };
    explorer_entry_name(p, nome);
    text(
        p,
        pos2(card.left() + 81.0, card.top() + 43.0),
        &card_meta(entry, true),
        font(12.0, 600),
        meta_fg,
    );
}

/// Cartão do tema padrão: pasta com tile em gradiente, arquivo com tile elevado.
fn grid_card_plain(p: &egui::Painter, spec: CardSpec) {
    let CardSpec {
        rect: card,
        check: check_visual,
        entry,
        state,
        ..
    } = spec;
    let CardState {
        hovered,
        selected,
        focused,
    } = state;
    p.rect_filled(
        card.translate(vec2(0.0, 1.0)),
        CornerRadius::same(RADIUS_CARD),
        SHADOW(),
    );
    p.rect_filled(
        card,
        CornerRadius::same(RADIUS_CARD),
        if hovered || selected {
            SECONDARY_HALF()
        } else {
            SURFACE()
        },
    );
    p.rect_stroke(
        card,
        CornerRadius::same(RADIUS_CARD),
        Stroke::new(
            1.0,
            if selected {
                PRIMARY()
            } else if hovered {
                PRIMARY_THIRTY()
            } else {
                BORDER_HALF()
            },
        ),
        StrokeKind::Inside,
    );
    draw_focus_ring(p, card, RADIUS_CARD, focused);

    let tile = Rect::from_min_size(
        card.min + vec2(CARD_PAD, CARD_PAD),
        vec2(CARD_TILE, CARD_TILE),
    );
    if entry.is_directory {
        gradient_rect(p, tile, RADIUS_TILE, PRIMARY(), PRIMARY_70());
    } else {
        p.rect_filled(tile, CornerRadius::same(RADIUS_TILE), SURFACE_ELEVATED());
    }
    icons::draw(
        p,
        Rect::from_center_size(tile.center(), vec2(22.0, 22.0)),
        if entry.is_directory {
            Icon::Folder
        } else {
            Icon::File
        },
        if entry.is_directory { WHITE() } else { MUTED() },
        2.0,
    );

    // Redesenha o checkbox por cima do fundo do card quando visível.
    if hovered || selected {
        paint_checkbox(p, check_visual, selected);
    }

    let nome = NameSpec {
        pos: pos2(card.left() + 81.0, card.top() + 19.0),
        width: card.width() - 115.0,
        entry,
        font: font(16.0, 600),
        color: if hovered { PRIMARY() } else { FOREGROUND() },
    };
    explorer_entry_name(p, nome);
    text(
        p,
        pos2(card.left() + 81.0, card.top() + 43.0),
        &card_meta(entry, false),
        font(12.0, 400),
        MUTED(),
    );
}

fn explorer_entry_name(p: &egui::Painter, spec: NameSpec) {
    let NameSpec {
        pos,
        width,
        entry,
        font: file_font,
        color,
    } = spec;
    if entry.is_directory && is_twice_dark() {
        const SIZE: f32 = 17.0;
        let format = egui::TextFormat {
            font_id: FontId::new(SIZE, egui::FontFamily::Name("bricolage-800".into())),
            color,
            extra_letter_spacing: -0.02 * SIZE,
            line_height: Some(1.2 * SIZE),
            ..Default::default()
        };
        let mut job = egui::text::LayoutJob::simple_format(entry.name.clone(), format);
        job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(0.0));
        p.galley(pos, p.layout_job(job), color);
    } else {
        let max_chars = (width / 8.5).max(10.0) as usize;
        text(p, pos, &truncate(&entry.name, max_chars), file_font, color);
    }
}

/// O que o menu de botão direito pede: fechar sem escolha ou a linha escolhida, com o alvo que já
/// estava aberto quando ele apareceu.
enum CtxAction {
    None,
    Close,
    Pick(CtxTarget, usize),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn arquivo(nome: &str, size: i64) -> FileInfo {
        FileInfo {
            name: nome.to_owned(),
            is_directory: false,
            size,
            modified: "2026-12-16T03:00:00Z".to_owned(),
            extension: Some("mkv".to_owned()),
        }
    }

    fn pasta(nome: &str) -> FileInfo {
        FileInfo {
            name: nome.to_owned(),
            is_directory: true,
            size: 0,
            modified: "2026-11-04T03:00:00Z".to_owned(),
            extension: None,
        }
    }

    #[test]
    fn a_grade_divide_a_largura_entre_as_colunas() {
        let larga = grid_metrics(1296.0);
        assert_eq!(larga.cols, 3);
        assert_eq!(larga.card_w, (1296.0 - larga.gap * 2.0) / 3.0);
        // Três colunas mais dois respiros preenchem a largura toda.
        assert_eq!(larga.card_w * 3.0 + larga.gap * 2.0, 1296.0);

        let media = grid_metrics(700.0);
        assert_eq!(media.cols, 2);

        let estreita = grid_metrics(500.0);
        assert_eq!(estreita.cols, 1);
        assert_eq!(estreita.card_w, 500.0, "uma coluna ocupa tudo, sem respiro");
    }

    #[test]
    fn a_altura_conta_as_linhas_cheias_e_a_ultima_pela_metade() {
        let grid = grid_metrics(1296.0);
        let linha = ROW_H + grid.row_gap;

        assert_eq!(
            grid_total_h(0, grid),
            grid.top_pad,
            "sem itens, só o respiro do topo"
        );
        assert_eq!(
            grid_total_h(3, grid),
            grid.top_pad + linha,
            "três itens, uma linha"
        );
        assert_eq!(
            grid_total_h(4, grid),
            grid.top_pad + linha * 2.0,
            "o quarto abre a segunda linha"
        );
        assert_eq!(grid_total_h(9, grid), grid.top_pad + linha * 3.0);
    }

    #[test]
    fn cada_cartao_cai_na_sua_coluna_e_linha() {
        let clip = Rect::from_min_size(pos2(10.0, 100.0), vec2(1296.0, 600.0));
        let grid = grid_metrics(clip.width());

        let primeiro = grid_card_rect(clip, 0, grid, 0.0);
        assert_eq!(primeiro.min, pos2(10.0, 100.0 + grid.top_pad));
        assert_eq!(primeiro.size(), vec2(grid.card_w, ROW_H));

        let segunda_coluna = grid_card_rect(clip, 1, grid, 0.0);
        assert_eq!(
            segunda_coluna.left() - primeiro.left(),
            grid.card_w + grid.gap
        );

        let segunda_linha = grid_card_rect(clip, grid.cols, grid, 0.0);
        assert_eq!(segunda_linha.top() - primeiro.top(), ROW_H + grid.row_gap);

        let rolado = grid_card_rect(clip, 0, grid, 40.0);
        assert_eq!(
            rolado.top(),
            primeiro.top() - 40.0,
            "a rolagem sobe o cartão"
        );
    }

    #[test]
    fn o_cartao_sob_o_rato_sobe_e_leva_o_checkbox() {
        let card = Rect::from_min_size(pos2(100.0, 200.0), vec2(400.0, ROW_H));

        let (parado, check_hit, check_visual) = grid_hover_lift(card, false);
        assert_eq!(parado, card);
        assert_eq!(check_hit.min, pos2(card.right() - 36.0, card.top() + 10.0));
        assert_eq!(check_hit.size(), vec2(32.0, 32.0));
        assert_eq!(
            check_visual.size(),
            vec2(20.0, 20.0),
            "o desenho é menor que a área do clique"
        );
        assert_eq!(check_visual.center(), check_hit.center());

        let (hover, check_hit_hover, check_visual_hover) = grid_hover_lift(card, true);
        assert_eq!(hover.top(), card.top() - 4.0, "o cartão sobe 4 pixels");
        assert_eq!(
            check_hit_hover.top(),
            check_hit.top() - 4.0,
            "o checkbox acompanha"
        );
        assert_eq!(check_visual_hover.center().y, check_visual.center().y - 4.0);
        assert_eq!(hover.bottom(), card.bottom() - 4.0);
    }

    #[test]
    fn a_linha_de_apoio_diz_pasta_ou_tamanho_e_a_data() {
        let data_pasta = format_date("2026-11-04T03:00:00Z");
        assert_eq!(
            card_meta(&pasta("Animes"), false),
            format!("Folder • {data_pasta}")
        );
        assert_eq!(
            card_meta(&pasta("Animes"), true),
            format!("pasta • {data_pasta}")
        );

        let data_arquivo = format_date("2026-12-16T03:00:00Z");
        let tamanho = format_size(123456789);
        assert_eq!(
            card_meta(&arquivo("a.mkv", 123456789), false),
            format!("{tamanho} • {data_arquivo}")
        );
        assert_eq!(
            card_meta(&arquivo("a.mkv", 123456789), true),
            format!("{tamanho} • {data_arquivo}"),
            "arquivo não muda o rótulo entre os temas"
        );
    }

    #[test]
    fn a_altura_da_lista_e_a_faixa_de_titulos_mais_as_linhas() {
        assert_eq!(table_height(0), TABLE_HEAD_H);
        assert_eq!(table_height(1) - table_height(0), TABLE_ROW_H);
        assert_eq!(table_height(7), TABLE_HEAD_H + 7.0 * TABLE_ROW_H);
    }

    #[test]
    fn as_linhas_da_lista_encostam_uma_na_outra() {
        let primeira = table_row_rect(21.0, 900.0, 60.0, 0);
        assert_eq!(primeira.min, pos2(21.0, 60.0));
        assert_eq!(primeira.size(), vec2(900.0, TABLE_ROW_H));
        assert_eq!(
            table_row_rect(21.0, 900.0, 60.0, 1).top() - primeira.top(),
            TABLE_ROW_H
        );
        assert_eq!(
            table_row_rect(21.0, 900.0, 60.0, 3).top(),
            60.0 + 3.0 * TABLE_ROW_H
        );
    }

    #[test]
    fn a_coluna_de_tamanho_da_lista_diz_travessao_para_pasta() {
        assert_eq!(table_size_label(&pasta("Animes")), "—");
        assert_eq!(
            table_size_label(&arquivo("a.mkv", 123456789)),
            format_size(123456789)
        );
    }

    #[test]
    fn as_colunas_fixas_saem_do_que_sobra() {
        let cols = table_cols(None, 1000.0);
        assert_eq!(cols.check_w, 48.0);
        assert_eq!(cols.action_w, 72.0);
        // As três colunas elásticas mais as duas fixas preenchem a largura interna.
        assert_eq!(
            cols.name_w + cols.size_w + cols.date_w + cols.check_w + cols.action_w,
            1000.0
        );

        // O que veio do arrasto é respeitado no tamanho e na data; o nome fica com o resto.
        let arrastadas = table_cols(Some([1.0, 120.0, 150.0]), 1000.0);
        assert_eq!((arrastadas.size_w, arrastadas.date_w), (120.0, 150.0));
        assert_eq!(arrastadas.name_w, 1000.0 - 48.0 - 72.0 - 120.0 - 150.0);
    }
    /// Explorador com uma pasta aberta: é o que as contas e os itens de playlist olham.
    fn pasta_aberta(files: Vec<FileInfo>) -> ExplorerState {
        ExplorerState {
            listing: Some(DirectoryListing {
                path: "Animes/Letra B".to_owned(),
                parent: None,
                files,
            }),
            path: "Animes/Letra B".to_owned(),
            ..ExplorerState::default()
        }
    }

    #[test]
    fn a_contagem_separa_pastas_de_arquivos_e_nao_soma_byte_de_pasta() {
        let st = pasta_aberta(vec![
            pasta("Bocchi"),
            arquivo("a.mkv", 100),
            arquivo("b.mkv", 20),
        ]);
        assert_eq!(st.counts(), (1, 2, 120));
        assert_eq!(
            ExplorerState::default().counts(),
            (0, 0, 0),
            "sem listagem nao ha o que contar"
        );
    }

    #[test]
    fn os_itens_da_pasta_pegam_so_midia_e_ordenam_por_numero() {
        let st = pasta_aberta(vec![
            arquivo("Ep 10.mkv", 10),
            arquivo("Ep 2.mkv", 20),
            arquivo("capa.jpg", 5),
            pasta("Extras"),
        ]);
        let items = st.folder_items();
        let nomes: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(nomes, ["Ep 2.mkv", "Ep 10.mkv"]);
        assert_eq!(items[0].path, "Animes/Letra B/Ep 2.mkv");
    }

    #[test]
    fn a_selecao_devolve_so_arquivo_marcado_e_ignora_pasta() {
        let mut st = pasta_aberta(vec![
            arquivo("a.mkv", 1),
            arquivo("b.mkv", 2),
            pasta("Extras"),
        ]);
        st.selected.insert("b.mkv".to_owned());
        st.selected.insert("Extras".to_owned());
        let items = st.selected_items();
        let nomes: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(nomes, ["b.mkv"], "pasta marcada nao vira item de playlist");
    }

    #[test]
    fn a_rolagem_trava_no_fim_da_lista() {
        let ctx = egui::Context::default();
        let mut st = ExplorerState {
            scroll: 500.0,
            ..ExplorerState::default()
        };
        let mut out = ctx.run_ui(Default::default(), |ui| {
            st.handle_scroll(ui, Rect::NOTHING, 120.0)
        });
        out.textures_delta.clear();
        assert_eq!(
            st.scroll, 120.0,
            "sem isso a lista fica com espaco vazio embaixo"
        );

        let mut em_cima = ExplorerState {
            scroll: -30.0,
            ..ExplorerState::default()
        };
        let mut out = ctx.run_ui(Default::default(), |ui| {
            em_cima.handle_scroll(ui, Rect::NOTHING, 120.0)
        });
        out.textures_delta.clear();
        assert_eq!(em_cima.scroll, 0.0);
    }

    #[test]
    fn a_rolagem_de_quem_so_desenha_devolve_o_valor_e_nao_grava() {
        let ctx = egui::Context::default();
        let st = ExplorerState {
            scroll: 500.0,
            ..ExplorerState::default()
        };
        let mut out = ctx.run_ui(Default::default(), |ui| {
            assert_eq!(
                st.scrolled(ui, Rect::NOTHING, 120.0),
                120.0,
                "já vem travada no que cabe"
            );
        });
        out.textures_delta.clear();
        assert_eq!(st.scroll, 500.0, "quem só desenha não mexe no estado");
    }
}
