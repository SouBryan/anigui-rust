//! Botões em pílula do leitor e botões redondos do player.

use crate::ui::icons;
use crate::ui::icons::Icon;
use crate::ui::kit::{ButtonSpec, text, text_width_p};
use crate::ui::theme::{FOREGROUND, MUTED, PRIMARY_HALF, WHITE, font};
use eframe::egui;
use eframe::egui::{Color32, CornerRadius, Rect, Sense, pos2, vec2};

/// Etiqueta do cabeçalho do leitor (modo, encaixe, zoom) e a do AniList: mesmo fundo redondo, com o
/// texto ou a marca por cima.
#[derive(Clone, Copy)]
pub(crate) struct PillSpec<'a> {
    pub(crate) rect: Rect,
    pub(crate) id: egui::Id,
    /// Ligada (o modo em uso) pinta o fundo com o acento e o texto forte; desligada fica em cinza.
    pub(crate) active: bool,
    pub(crate) tooltip: &'a str,
}

/// Etiqueta clicável do cabeçalho do leitor, com o texto por cima do fundo.
pub(crate) fn reader_pill(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    spec: PillSpec,
    label: &str,
) -> egui::Response {
    let PillSpec {
        rect,
        id,
        active,
        tooltip,
    } = spec;
    let resp = ui.interact(rect, id, Sense::click()).on_hover_text(tooltip);
    let bg = if active {
        PRIMARY_HALF()
    } else if resp.hovered() {
        Color32::from_rgb(28, 28, 36)
    } else {
        Color32::from_rgb(20, 20, 26)
    };
    p.rect_filled(rect, CornerRadius::same(6), bg);
    let w = text_width_p(p, label, font(11.5, 600));
    let color = if active { FOREGROUND() } else { MUTED() };
    text(
        p,
        pos2(rect.center().x - w / 2.0, rect.center().y - 7.0),
        label,
        font(11.5, 600),
        color,
    );
    resp
}

/// Pílula com a marca do AniList no lugar do texto: mesmo fundo, mesmo tamanho e mesma cor da do
/// MAL, para as duas se lerem como o mesmo botão.
pub(crate) fn reader_pill_anilist(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    spec: PillSpec,
) -> egui::Response {
    let PillSpec {
        rect, id, tooltip, ..
    } = spec;
    let resp = ui.interact(rect, id, Sense::click()).on_hover_text(tooltip);
    let bg = if resp.hovered() {
        Color32::from_rgb(28, 28, 36)
    } else {
        Color32::from_rgb(20, 20, 26)
    };
    p.rect_filled(rect, CornerRadius::same(6), bg);
    let marca = Rect::from_center_size(rect.center(), vec2(15.0, 15.0));
    icons::draw_anilist(p, ui.ctx(), marca, MUTED());
    resp
}

/// Botão do player: 44x44, ícone branco e realce redondo de 10% no hover.
pub(crate) fn player_button(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    spec: ButtonSpec,
    icon: Icon,
    size: f32,
) -> egui::Response {
    let ButtonSpec {
        rect,
        id,
        enabled,
        tooltip,
    } = spec;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let resp = ui.interact(rect, id, sense).on_hover_text(tooltip);
    if enabled && resp.hovered() {
        p.circle_filled(rect.center(), 20.0, Color32::from_white_alpha(26));
    }
    let color = if !enabled {
        Color32::from_white_alpha(70)
    } else if resp.hovered() {
        WHITE()
    } else {
        Color32::from_white_alpha(235)
    };
    icons::draw(
        p,
        Rect::from_center_size(rect.center(), vec2(size, size)),
        icon,
        color,
        2.0,
    );
    resp
}

/// Número dentro do ícone circular (o "10" de voltar/avançar).
pub(crate) fn player_num(p: &egui::Painter, rect: Rect, label: &str) {
    let tw = text_width_p(p, label, font(7.0, 700));
    text(
        p,
        pos2(rect.center().x - tw / 2.0, rect.center().y - 4.5),
        label,
        font(7.0, 700),
        WHITE(),
    );
}
