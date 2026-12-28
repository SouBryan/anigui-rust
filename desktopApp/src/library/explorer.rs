//! Explorador do acervo: o painel, a rolagem e o que cada clique pede.

pub(crate) mod container;
pub(crate) mod context_menu;
pub(crate) mod grid;
pub(crate) mod state;
pub(crate) mod table;

use crate::app::{App, Phase};
use crate::library::explorer::context_menu::CtxTarget;
use crate::library::explorer::state::View;
use crate::ui::gallery::paint_twice_background;
use crate::ui::icons::Icon;
use crate::ui::kit::{ButtonSpec, centered, draw_panel, secondary_button};
use crate::ui::theme::{
    BORDER_HALF, FOREGROUND, MUTED, RADIUS_CARD, SECONDARY_HALF, SIDEBAR_WIDTH, SURFACE_ELEVATED,
};
use crate::ui::{icons, theme};
use eframe::egui;
use eframe::egui::{CornerRadius, Pos2, Rect, Sense, Stroke, pos2, vec2};

impl App {
    /// O explorador inteiro: cabeçalho, conteúdo e rodapé.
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
    fn apply_explorer(&mut self, ctx: &egui::Context, action: ExplorerAction) {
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
        if let Some(name) = action.open_chapter
            && let Some(source) = self.reader.container.as_ref().map(|c| c.source.clone())
        {
            self.reader_open_inner(ctx, source, name);
        }
        if let Some(target) = action.nav {
            self.go(ctx, target);
        }
    }

    fn explorer_scrollbar(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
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
        if (resp.dragged() || resp.clicked())
            && track.height() > thumb_h
            && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
        {
            let rel = ((pos.y - track.top() - thumb_h * 0.5) / (track.height() - thumb_h))
                .clamp(0.0, 1.0);
            action.scroll = Some(rel * max_scroll);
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

impl App {
    fn explorer_content(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        let inner = rect.shrink(16.0);
        if inner.width() <= 40.0 || inner.height() <= 40.0 {
            return;
        }

        match &self.phase {
            Phase::Loading => {
                self.explorer.content_h = 0.0;
                centered(p, inner.center().x, inner.center().y - 10.0, "Carregando…");
                return;
            }
            Phase::Error(e) => {
                self.explorer.content_h = 0.0;
                let msg = format!("Falhou: {e}");
                centered(p, inner.center().x, inner.center().y - 30.0, &msg);
                let btn = Rect::from_center_size(
                    pos2(inner.center().x, inner.center().y + 18.0),
                    vec2(160.0, 36.0),
                );
                if secondary_button(
                    ui,
                    p,
                    ButtonSpec {
                        rect: btn,
                        id: ui.scope_id().with("inline-retry"),
                        enabled: true,
                        tooltip: "Recarregar pasta",
                    },
                    "Tentar de novo",
                )
                .clicked()
                {
                    self.refresh(ui.ctx());
                }
                return;
            }
            _ => {}
        }

        if self.playlists.active.is_some() {
            self.playlist_view(ui, p, inner);
            self.pl_cover_picker_ui(ui, p);
            self.explorer_scrollbar(ui, p, inner);
            return;
        }
        if self.catalog.search_page {
            self.search_results(ui, p, inner);
            self.explorer_scrollbar(ui, p, inner);
            return;
        }
        if self.catalog.catalog_mode {
            self.catalog_content(ui, p, inner);
            self.explorer_scrollbar(ui, p, inner);
            return;
        }
        if self.catalog.mangas_mode {
            self.mangas_content(ui, p, inner);
            self.explorer_scrollbar(ui, p, inner);
            return;
        }
        if self.reader.container.is_some() {
            self.container_view(ui, p, inner);
            self.explorer_scrollbar(ui, p, inner);
            return;
        }

        if let Some(listing) = self.explorer.listing.take() {
            if listing.files.is_empty() {
                self.explorer.content_h = 0.0;
                icons::draw(
                    p,
                    Rect::from_center_size(
                        pos2(inner.center().x, inner.center().y - 24.0),
                        vec2(32.0, 32.0),
                    ),
                    Icon::Folder,
                    MUTED(),
                    2.0,
                );
                centered(
                    p,
                    inner.center().x,
                    inner.center().y + 4.0,
                    "Esta pasta está vazia",
                );
            } else {
                let action = match self.explorer.view {
                    View::Grid => self.grid(ui, p, inner, &listing.files),
                    View::List => self.table(ui, p, inner, &listing.files),
                };
                self.apply_explorer(ui.ctx(), action);
            }
            self.explorer.listing = Some(listing);
        }
        self.explorer_scrollbar(ui, p, inner);
    }
}
