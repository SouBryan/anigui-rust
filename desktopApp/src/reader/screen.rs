//! Interface do leitor de mangá: o overlay, a página única e a coluna contínua.
//!
//! Estado, carregamento e navegação continuam em `main.rs`; aqui fica só o desenho e a
//! leitura da entrada do usuário.

use crate::app::App;
use crate::catalog::links::{anilist_url, mal_url};
use crate::downloads::panel;
use crate::platform::browser;
use crate::reader::modes::{ReaderMode, ReaderNav, reader_half_nav};
use crate::reader::state::{Reader, ReaderStatus};
use crate::ui::format::format_size;
use crate::ui::icons::Icon;
use crate::ui::kit::{ButtonSpec, icon_button, text, text_width_p};
use crate::ui::pills::{PillSpec, reader_pill, reader_pill_anilist};
use crate::ui::theme::{BORDER, FOREGROUND, MUTED, PRIMARY, font};
use eframe::egui;
use eframe::egui::{Color32, CornerRadius, Rect, Sense, pos2, vec2};
/// Barra do "abrindo": centrada na área do leitor e um pouco maior que a do cartão de download,
/// porque aqui há a tela inteira sobrando.
pub(crate) fn loading_bar_rect(body: Rect) -> Rect {
    let w = (body.width() * 0.5).clamp(180.0, 380.0);
    Rect::from_center_size(body.center(), vec2(w, 8.0))
}

/// O "abrindo mangá" com a barra do arquivo que está descendo, no lugar do texto seco: mesma
/// linguagem do cartão de download (trilho de borda, preenchimento no acento, tamanho embaixo).
fn reader_loading(
    p: &egui::Painter,
    body: Rect,
    msg: &str,
    color: Color32,
    progress: Option<(u64, u64)>,
) {
    let Some((done, total)) = progress else {
        let x = body.center().x - text_width_p(p, msg, font(13.0, 500)) / 2.0;
        text(p, pos2(x, body.center().y), msg, font(13.0, 500), color);
        return;
    };
    let bar = loading_bar_rect(body);
    let lx = bar.center().x - text_width_p(p, msg, font(13.0, 500)) / 2.0;
    text(p, pos2(lx, bar.top() - 24.0), msg, font(13.0, 500), color);
    p.rect_filled(bar, CornerRadius::same(4), BORDER());
    let frac = panel::bar_frac(done, total);
    if frac > 0.0 {
        let cheio = Rect::from_min_size(bar.min, vec2(bar.width() * frac, bar.height()));
        p.rect_filled(cheio, CornerRadius::same(4), PRIMARY());
    }
    let detalhe = format!(
        "{} / {}",
        format_size(done as i64),
        format_size(total as i64)
    );
    let dx = bar.center().x - text_width_p(p, &detalhe, font(12.0, 400)) / 2.0;
    text(
        p,
        pos2(dx, bar.bottom() + 10.0),
        &detalhe,
        font(12.0, 400),
        MUTED(),
    );
}

/// Altura das pílulas da barra do leitor (FIT, modo, MAL) e o respiro entre elas.
const PILL_H: f32 = 24.0;
const PILL_GAP: f32 = 8.0;
/// Largura de uma pílula, e a da pílula do zoom, que é mais larga por causa da porcentagem.
const PILL_W: f32 = 44.0;
const ZOOM_PILL_W: f32 = 52.0;

impl App {
    pub(crate) fn reader_overlay(&mut self, ui: &mut egui::Ui, p: &egui::Painter, full: Rect) {
        let action = self.reader_draw(ui, p, full);
        self.apply_reader(ui.ctx(), action);
    }

    /// Executa o que o leitor pediu. Só aqui o estado muda.
    fn apply_reader(&mut self, ctx: &egui::Context, action: ReaderAction) {
        if let Some(wheel) = action.zoom {
            self.reader_zoom_scale(wheel);
        }
        if let Some(pan) = action.pan {
            if let Some(reader) = &mut self.reader.current {
                reader.pan = pan;
            }
        }
        if let Some(rest) = action.webtoon {
            if let Some(reader) = &mut self.reader.current {
                reader.webtoon_scroll = rest.scroll;
                reader.webtoon_step = rest.step;
                reader.webtoon_anchor = None;
                // Igual ao modo paginado: chegar na página que falhou limpa a marca, e a pré-busca
                // pede ela de novo.
                if rest.index != reader.index {
                    reader.failed.remove(&rest.index);
                }
                reader.index = rest.index;
            }
        }
        if action.next_chapter {
            self.reader_next_chapter(ctx);
        }
        if let Some(index) = action.goto {
            self.reader_goto(ctx, index);
        }
        if action.open_mal {
            if let Some(id) = self.reader_mal_id() {
                if let Err(e) = browser::open_url(&mal_url(true, id)) {
                    self.player.error = Some(format!("abrir no MyAnimeList: {e}"));
                }
            }
        }
        if action.open_anilist {
            if let Some(id) = self.reader_anilist_id() {
                if let Err(e) = browser::open_url(&anilist_url(true, id)) {
                    self.player.error = Some(format!("abrir no AniList: {e}"));
                }
            }
        }
        if action.cycle_mode {
            self.reader_cycle_mode();
        }
        if action.toggle_fit {
            self.reader_toggle_fit();
        }
        if action.reset_zoom {
            self.reader_reset_zoom();
        }
        if action.close {
            self.reader.close();
        }
    }

    /// O overlay do leitor: barra de cima e a página ou a coluna contínua. Só lê estado e devolve o
    /// que os cliques pediram.
    fn reader_draw(&self, ui: &mut egui::Ui, p: &egui::Painter, full: Rect) -> ReaderAction {
        let mut action = ReaderAction::default();
        let Some(view) = self.reader.current.as_ref().map(ReaderView::of) else {
            return action;
        };
        p.rect_filled(full, CornerRadius::ZERO, Color32::from_rgb(9, 9, 12));

        let bar = Rect::from_min_size(full.min, vec2(full.width(), 46.0));
        self.reader_bar(ui, p, bar, &view, &mut action);

        let body = Rect::from_min_max(pos2(full.left(), bar.bottom()), full.max);
        if view.mode.is_webtoon() {
            self.reader_webtoon(ui, p, body, &view, &mut action);
        } else {
            self.reader_paged(ui, p, body, &view, &mut action);
        }

        action
    }

    /// Barra de cima: título, contador e os controles de leitura.
    fn reader_bar(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        bar: Rect,
        view: &ReaderView,
        action: &mut ReaderAction,
    ) {
        p.rect_filled(bar, CornerRadius::ZERO, Color32::from_rgb(14, 14, 18));
        text(
            p,
            pos2(bar.left() + 18.0, bar.center().y - 9.0),
            &view.title,
            font(13.5, 600),
            FOREGROUND(),
        );
        text(
            p,
            pos2(bar.center().x, bar.center().y - 9.0),
            &view.counter,
            font(13.0, 500),
            MUTED(),
        );

        // Controles, da direita para a esquerda: fechar, zoom, encaixe e modo de leitura.
        let close = Rect::from_min_size(
            pos2(bar.right() - 46.0, bar.center().y - 15.0),
            vec2(30.0, 30.0),
        );
        let close_clicked = icon_button(
            ui,
            p,
            ButtonSpec {
                rect: close,
                id: ui.scope_id().with("reader-close"),
                enabled: true,
                tooltip: "Fechar (Esc)",
            },
            Icon::X,
            FOREGROUND(),
        )
        .clicked();
        let zoom_rect = Rect::from_min_size(
            pos2(
                close.left() - ZOOM_PILL_W - PILL_GAP,
                bar.center().y - PILL_H / 2.0,
            ),
            vec2(ZOOM_PILL_W, PILL_H),
        );
        let zoom_clicked = reader_pill(
            ui,
            p,
            PillSpec {
                rect: zoom_rect,
                id: ui.scope_id().with("reader-zoom"),
                active: view.zoom != 1.0,
                tooltip: "+ / - ampliam, 0 volta a 100%",
            },
            &format!("{}%", (view.zoom * 100.0).round() as i32),
        )
        .clicked();
        // No contínuo a coluna já acompanha a largura: o encaixe não tem o que alternar.
        let fit_rect = Rect::from_min_size(
            pos2(
                zoom_rect.left() - PILL_W - PILL_GAP,
                bar.center().y - PILL_H / 2.0,
            ),
            vec2(PILL_W, PILL_H),
        );
        let fit_clicked = !view.mode.is_webtoon()
            && reader_pill(
                ui,
                p,
                PillSpec {
                    rect: fit_rect,
                    id: ui.scope_id().with("reader-fit"),
                    active: view.fit_width,
                    tooltip: "Ajustar pela largura (F)",
                },
                "FIT",
            )
            .clicked();
        let mode_left = if view.mode.is_webtoon() {
            fit_rect.left()
        } else {
            fit_rect.left() - PILL_W - PILL_GAP
        };
        let mode_rect = Rect::from_min_size(
            pos2(mode_left, bar.center().y - PILL_H / 2.0),
            vec2(PILL_W, PILL_H),
        );
        let mode_clicked = reader_pill(
            ui,
            p,
            PillSpec {
                rect: mode_rect,
                id: ui.scope_id().with("reader-mode"),
                active: view.mode != ReaderMode::Ltr,
                tooltip: "Modo de leitura: LTR ocidental, RTL mangá, WEB coluna contínua",
            },
            view.mode.label(),
        )
        .clicked();
        // A série aberta pode ter par no MyAnimeList; quando não tem e veio do AniList, o mesmo
        // botão leva para lá, com a marca em vez do texto.
        let mal_id = self.reader_mal_id();
        let anilist_id = self.reader_anilist_id();
        let mal_rect = Rect::from_min_size(
            pos2(
                mode_rect.left() - PILL_W - PILL_GAP,
                bar.center().y - PILL_H / 2.0,
            ),
            vec2(PILL_W, PILL_H),
        );
        let mal_clicked = if mal_id.is_some() {
            reader_pill(
                ui,
                p,
                PillSpec {
                    rect: mal_rect,
                    id: ui.scope_id().with("reader-mal"),
                    active: false,
                    tooltip: "Abrir no MyAnimeList",
                },
                "MAL",
            )
            .clicked()
        } else if anilist_id.is_some() {
            reader_pill_anilist(
                ui,
                p,
                PillSpec {
                    rect: mal_rect,
                    id: ui.scope_id().with("reader-anilist"),
                    active: false,
                    tooltip: "Abrir no AniList",
                },
            )
            .clicked()
        } else {
            false
        };

        if mal_clicked {
            action.open_mal = mal_id.is_some();
            action.open_anilist = mal_id.is_none();
        }
        if mode_clicked {
            action.cycle_mode = true;
        }
        if fit_clicked {
            action.toggle_fit = true;
        }
        if zoom_clicked {
            action.reset_zoom = true;
        }
        if close_clicked {
            action.close = true;
        }
    }

    /// Uma página por vez: encaixa na janela (ou na largura), arrasta quando passa da tela e vira
    /// clicando numa metade — invertida em RTL.
    fn reader_paged(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        body: Rect,
        view: &ReaderView,
        action: &mut ReaderAction,
    ) {
        // Encaixe: `FIT` usa a largura toda (a altura pede arrasto); o normal cabe inteiro na janela
        // e nunca amplia além do tamanho original.
        let fit_scale = |size: egui::Vec2| {
            let fit = if view.fit_width {
                body.width() / size.x
            } else {
                (body.width() / size.x).min(body.height() / size.y).min(1.0)
            };
            size * (fit * view.zoom)
        };
        let scaled = view.texture.as_ref().map(|tex| fit_scale(tex.size_vec2()));
        if let (Some(tex), Some(scaled)) = (&view.texture, scaled) {
            p.with_clip_rect(p.clip_rect().intersect(body)).image(
                tex.id(),
                Rect::from_center_size(body.center() + view.pan, scaled),
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        } else if let Some(err) = &view.error {
            let x = body.center().x - text_width_p(p, err, font(13.0, 500)) / 2.0;
            text(
                p,
                pos2(x, body.center().y),
                err,
                font(13.0, 500),
                Color32::from_rgb(220, 120, 120),
            );
        } else {
            reader_loading(p, body, "Abrindo mangá…", MUTED(), view.loading);
        }

        // Ctrl+roda (ou gesto de zoom) amplia; roda sozinha não mexe em nada.
        let wheel = ui.input(|i| i.zoom_delta());
        if (wheel - 1.0).abs() > 0.001 {
            action.zoom = Some(wheel);
        }
        // Arrastar move a página ampliada; clicar numa metade vira (invertido em RTL).
        let area = ui.interact(
            body,
            ui.scope_id().with("reader-body"),
            Sense::click_and_drag(),
        );
        if area.dragged() {
            let moved = clamp_pan(
                view.pan + area.drag_delta(),
                scaled.unwrap_or(body.size()),
                body.size(),
            );
            action.pan = Some(moved);
        }
        if area.clicked() {
            let left = area
                .interact_pointer_pos()
                .map(|pos| pos.x < body.center().x)
                .unwrap_or(false);
            match reader_half_nav(view.mode, left) {
                ReaderNav::Prev => action.goto = Some(view.index.saturating_sub(1)),
                ReaderNav::Next if view.index >= view.pages.saturating_sub(1) => {
                    action.next_chapter = true
                }
                ReaderNav::Next => action.goto = Some(view.index + 1),
                ReaderNav::First => action.goto = Some(0),
                ReaderNav::Last => action.goto = Some(view.pages.saturating_sub(1)),
            }
        }
    }

    /// Coluna contínua: as páginas empilham na largura da janela e a rolagem substitui a virada.
    /// Página ainda não decodificada vira bloco vazio, para o layout não pular quando ela chega.
    fn reader_webtoon(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        body: Rect,
        view: &ReaderView,
        action: &mut ReaderAction,
    ) {
        if view.pages == 0 {
            let (msg, color) = match &view.error {
                Some(err) => (err.as_str(), Color32::from_rgb(220, 120, 120)),
                None => ("Abrindo mangá…", MUTED()),
            };
            reader_loading(p, body, msg, color, view.loading);
            return;
        }
        let width = body.width() * view.zoom;
        let (tops, heights) = webtoon_layout(view.pages, width, &view.ratios);
        let total = tops[view.pages - 1] + heights[view.pages - 1];
        let max_scroll = (total - body.height()).max(0.0);
        // Roda do mouse rola (é o gesto do contínuo); Ctrl+roda continua ampliando.
        let (wheel, zoom) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
        if (zoom - 1.0).abs() > 0.001 {
            action.zoom = Some(zoom);
        }
        let area = ui.interact(body, ui.scope_id().with("reader-body"), Sense::drag());
        let mut scroll = match view.anchor {
            Some(anchor) => tops[anchor.min(view.pages - 1)],
            None => view.scroll - wheel,
        };
        if area.dragged() {
            scroll -= area.drag_delta().y;
        }
        let scroll = scroll.clamp(0.0, max_scroll);

        let left = body.center().x - width / 2.0;
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let clipped = p.with_clip_rect(p.clip_rect().intersect(body));
        for index in 0..view.pages {
            let rect = Rect::from_min_size(
                pos2(left, body.top() + tops[index] - scroll),
                vec2(width, heights[index]),
            );
            if !body.intersects(rect) {
                continue;
            }
            match view.cache.get(&index) {
                Some(tex) => clipped.image(tex.id(), rect, uv, Color32::WHITE),
                None => {
                    clipped.rect_filled(rect, CornerRadius::same(4), Color32::from_rgb(18, 18, 24))
                }
            };
        }

        // O contador segue a página que ocupa o centro da janela: é o que se está lendo.
        let index = webtoon_page_at(&tops, scroll + body.height() * 0.5);
        action.webtoon = Some(WebtoonRest {
            scroll,
            step: body.height(),
            index,
        });
    }
}

/// Altura de cada página na coluna contínua: `largura × proporção`. Página ainda não decodificada
/// usa a proporção da primeira que já chegou (ou 1,4), então o layout não pula quando ela chega.
pub(crate) fn webtoon_layout(
    pages: usize,
    width: f32,
    ratios: &std::collections::HashMap<usize, f32>,
) -> (Vec<f32>, Vec<f32>) {
    let fallback = ratios
        .get(&0)
        .copied()
        .or_else(|| ratios.values().next().copied())
        .unwrap_or(1.4);
    let mut tops = Vec::with_capacity(pages);
    let mut heights = Vec::with_capacity(pages);
    let mut y = 0.0;
    for index in 0..pages {
        let height = width * ratios.get(&index).copied().unwrap_or(fallback);
        tops.push(y);
        heights.push(height);
        y += height;
    }
    (tops, heights)
}

/// Página que ocupa o centro da janela — é ela que o contador e o Rich Presence mostram.
pub(crate) fn webtoon_page_at(tops: &[f32], focus: f32) -> usize {
    if tops.is_empty() {
        return 0;
    }
    let mut page = 0;
    for index in 0..tops.len() {
        if tops[index] <= focus {
            page = index;
        } else {
            break;
        }
    }
    page
}

/// Arrasto preso à imagem: nunca sobra vazio além da borda quando a página é maior que a janela.
pub(crate) fn clamp_pan(pan: egui::Vec2, image: egui::Vec2, body: egui::Vec2) -> egui::Vec2 {
    let limit = ((image - body) / 2.0).max(egui::Vec2::ZERO);
    egui::vec2(
        pan.x.clamp(-limit.x, limit.x),
        pan.y.clamp(-limit.y, limit.y),
    )
}

/// O que os cliques do leitor pedem, para aplicar depois de desenhar.
#[derive(Default)]
struct ReaderAction {
    /// Fator de zoom pedido pelo Ctrl+roda (ou pelo gesto de zoom).
    zoom: Option<f32>,
    /// Onde a página ampliada ficou depois do arrasto.
    pan: Option<egui::Vec2>,
    /// Onde a coluna contínua parou.
    webtoon: Option<WebtoonRest>,
    /// Página a abrir.
    goto: Option<usize>,
    /// Última página e mais uma: passa para o próximo capítulo.
    next_chapter: bool,
    /// LTR, RTL ou coluna contínua.
    cycle_mode: bool,
    /// Encaixar pela largura.
    toggle_fit: bool,
    /// Voltar o zoom para 100%.
    reset_zoom: bool,
    /// Abrir a série no MyAnimeList.
    open_mal: bool,
    /// Abrir a série no AniList (quando ela não tem par no MyAnimeList).
    open_anilist: bool,
    /// Fechar o leitor.
    close: bool,
}

/// Onde a coluna contínua parou: a rolagem, a altura de uma tela e a página no centro.
struct WebtoonRest {
    scroll: f32,
    step: f32,
    index: usize,
}

/// Retrato do leitor para o desenho: só o que o overlay mostra, com o contador e o erro já
/// formatados. O `Reader` inteiro não serve porque o desenho não deve mexer nele.
struct ReaderView {
    title: String,
    texture: Option<egui::TextureHandle>,
    cache: std::collections::HashMap<usize, egui::TextureHandle>,
    ratios: std::collections::HashMap<usize, f32>,
    counter: String,
    error: Option<String>,
    mode: ReaderMode,
    zoom: f32,
    pan: egui::Vec2,
    fit_width: bool,
    index: usize,
    pages: usize,
    scroll: f32,
    anchor: Option<usize>,
    /// Arquivo do capítulo descendo, quando ainda não há página para mostrar.
    loading: Option<(u64, u64)>,
}

impl ReaderView {
    fn of(reader: &Reader) -> Self {
        Self {
            title: reader.title.clone(),
            texture: reader.texture.clone(),
            cache: reader.cache.clone(),
            ratios: reader.ratios.clone(),
            counter: if reader.pages.is_empty() {
                "carregando…".to_owned()
            } else {
                format!("{} / {}", reader.index + 1, reader.pages.len())
            },
            error: match &reader.status {
                ReaderStatus::Failed(e) => Some(e.clone()),
                _ => None,
            },
            mode: reader.mode,
            zoom: reader.zoom,
            pan: reader.pan,
            fit_width: reader.fit_width,
            index: reader.index,
            pages: reader.pages.len(),
            scroll: reader.webtoon_scroll,
            anchor: reader.webtoon_anchor,
            loading: reader.loading,
        }
    }
}

#[cfg(test)]
mod tests;
