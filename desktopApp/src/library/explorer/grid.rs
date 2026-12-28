//! Conteúdo da pasta em cards.

use crate::app::App;
use crate::cloud::types::FileInfo;
use crate::library::explorer::ExplorerAction;
use crate::library::explorer::context_menu::CtxTarget;
use crate::library::files::join_path;
use crate::library::measures::columns_for_width;
use crate::player::playback::PLAY_CLICK_DELAY;
use crate::ui::format::{format_date, format_size};
use crate::ui::gallery::twice_glow;
use crate::ui::icons::Icon;
use crate::ui::kit::{
    CheckSpec, draw_checkbox, draw_focus_ring, gradient_rect, paint_checkbox, text, truncate,
};
use crate::ui::theme::{
    BORDER, BORDER_HALF, FOREGROUND, MUTED, PRIMARY, PRIMARY_70, PRIMARY_THIRTY, RADIUS_CARD,
    RADIUS_TILE, SECONDARY_HALF, SHADOW, SURFACE, SURFACE_ELEVATED, WHITE, font, is_twice_dark,
};
use crate::ui::{icons, theme};
use eframe::egui;
use eframe::egui::{
    Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, pos2, vec2,
};

/// Alvo de clique padrão das linhas e do cartão: o checkbox e o botão de ação.
pub(crate) const HIT_BOX: f32 = 32.0;

/// Lado do desenho do checkbox, menor que a área do clique.
pub(crate) const CHK_VIS: f32 = 20.0;

/// Quadro do ícone dentro do cartão da grade e o recuo dele no canto.
const CARD_TILE: f32 = 48.0;

const CARD_PAD: f32 = 16.0;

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
pub(crate) struct NameSpec<'a> {
    pub(crate) pos: Pos2,
    pub(crate) width: f32,
    pub(crate) entry: &'a FileInfo,
    pub(crate) font: FontId,
    pub(crate) color: Color32,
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

pub(crate) fn explorer_entry_name(p: &egui::Painter, spec: NameSpec) {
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

impl App {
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
}

#[cfg(test)]
mod tests;
