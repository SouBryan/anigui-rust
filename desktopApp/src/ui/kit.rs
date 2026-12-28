//! Peças de desenho sem estado do App: painel, botões, checkbox, badge, cartão de confirmação
//! e o texto com medida. Tudo recebe o painter e o retângulo, nada lê o App.

use crate::ui::gallery::twice_glow;
use crate::ui::icons::Icon;
use crate::ui::theme::{
    BORDER, BORDER_HALF, DESTRUCTIVE, FOREGROUND, MUTED, OVERLAY, PRIMARY, PRIMARY_HALF,
    PRIMARY_HOVER, PRIMARY_TEN, PRIMARY_THIRTY, RADIUS_CARD, RADIUS_CHECKBOX, RADIUS_CONTROL,
    RADIUS_TABLE, SECONDARY_HALF, SHADOW, SURFACE, SURFACE_ELEVATED, WHITE, font,
};
use crate::ui::{icons, theme};
use eframe::egui;
use eframe::egui::{
    Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, pos2, vec2,
};

/// O que um botão precisa para existir: o retângulo, o id estável do clique, se ele responde e o
/// recado que o rato mostra. O conteúdo (ícone ou rótulo) vai à parte, porque muda de botão para
/// botão.
#[derive(Clone, Copy)]
pub(crate) struct ButtonSpec<'a> {
    pub(crate) rect: Rect,
    pub(crate) id: egui::Id,
    /// Botão desligado não recebe clique e é desenhado apagado.
    pub(crate) enabled: bool,
    pub(crate) tooltip: &'a str,
}

/// O que uma marcação precisa: a área do clique, o quadrado desenhado e quem guarda o estado.
#[derive(Clone, Copy)]
pub(crate) struct CheckSpec {
    pub(crate) hit: Rect,
    pub(crate) visual: Rect,
    pub(crate) id: egui::Id,
}

/// Fundo de um painel, no estilo do tema.
pub(crate) fn draw_panel(p: &egui::Painter, rect: Rect, radius: u8) {
    if theme::is_twice() {
        let r = radius.max(16);
        p.rect_filled(
            rect.translate(vec2(4.0, 4.0)),
            CornerRadius::same(r),
            SHADOW(),
        );
        p.rect_filled(rect, CornerRadius::same(r), SURFACE());
        p.rect_stroke(
            rect,
            CornerRadius::same(r),
            Stroke::new(2.0, BORDER()),
            StrokeKind::Inside,
        );
    } else {
        p.rect_filled(
            rect.translate(vec2(0.0, 2.0)),
            CornerRadius::same(radius),
            SHADOW(),
        );
        p.rect_filled(rect, CornerRadius::same(radius), SURFACE());
        p.rect_stroke(
            rect,
            CornerRadius::same(radius),
            Stroke::new(1.0, BORDER_HALF()),
            StrokeKind::Inside,
        );
    }
}

/// Fundo, sombra e contorno de um menu suspenso.
pub(crate) fn draw_popup(p: &egui::Painter, panel: Rect) {
    let radius = CornerRadius::same(RADIUS_TABLE);
    p.rect_filled(panel.translate(vec2(0.0, 4.0)), radius, SHADOW());
    p.rect_filled(panel, radius, SURFACE());
    p.rect_stroke(
        panel,
        radius,
        Stroke::new(1.0, BORDER()),
        StrokeKind::Inside,
    );
}

/// Clique fora do menu e do botão que o abriu, que é o que fecha um menu suspenso.
pub(crate) fn clicked_outside(ui: &egui::Ui, panel: Rect, anchor: Rect) -> bool {
    ui.input(|i| i.pointer.any_click())
        && ui
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|pos| !panel.contains(pos) && !anchor.contains(pos))
}

/// Anel de foco do teclado.
pub(crate) fn draw_focus_ring(p: &egui::Painter, rect: Rect, radius: u8, has_focus: bool) {
    if has_focus {
        p.rect_stroke(
            rect,
            CornerRadius::same(radius),
            Stroke::new(3.0, PRIMARY_HALF()),
            StrokeKind::Outside,
        );
    }
}

/// Botão só com ícone.
pub(crate) fn icon_button(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    spec: ButtonSpec,
    icon: Icon,
    color: Color32,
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
    let resp = ui
        .interact(rect.intersect(p.clip_rect()), id, sense)
        .on_hover_text(tooltip);
    if enabled && resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), SURFACE_ELEVATED());
    }
    draw_focus_ring(p, rect, RADIUS_CONTROL, enabled && resp.has_focus());
    let draw_color = if !enabled {
        Color32::from_rgba_premultiplied(color.r() / 2, color.g() / 2, color.b() / 2, 128)
    } else if resp.hovered() {
        PRIMARY()
    } else {
        color
    };
    icons::draw(
        p,
        Rect::from_center_size(rect.center(), vec2(16.0, 16.0)),
        icon,
        draw_color,
        2.0,
    );
    resp
}

/// Botão de destaque.
pub(crate) fn primary_button(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    spec: ButtonSpec,
    label: &str,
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
    let bg = if !enabled {
        PRIMARY_HALF()
    } else if resp.hovered() {
        PRIMARY_HOVER()
    } else {
        PRIMARY()
    };
    let fg = if enabled {
        WHITE()
    } else {
        Color32::from_rgba_premultiplied(128, 128, 128, 128)
    };
    let twice = theme::is_twice();
    let rad = if twice { 18 } else { RADIUS_CONTROL };
    let draw_rect = if twice && enabled && resp.hovered() {
        rect.translate(vec2(-1.0, -1.0))
    } else {
        rect
    };
    let bg = if twice && !enabled {
        SURFACE_ELEVATED()
    } else {
        bg
    };
    let fg = if twice && !enabled { MUTED() } else { fg };
    if theme::is_twice_dark() && enabled {
        twice_glow(
            p,
            draw_rect,
            CornerRadius::same(rad),
            PRIMARY(),
            if resp.hovered() { 32 } else { 18 },
        );
    } else if twice && enabled {
        let off = if resp.hovered() {
            vec2(5.0, 5.0)
        } else {
            vec2(3.0, 3.0)
        };
        p.rect_filled(draw_rect.translate(off), CornerRadius::same(rad), SHADOW());
    }
    p.rect_filled(draw_rect, CornerRadius::same(rad), bg);
    if twice {
        p.rect_stroke(
            draw_rect,
            CornerRadius::same(rad),
            Stroke::new(
                if enabled { 2.0 } else { 1.5 },
                if enabled { BORDER() } else { BORDER_HALF() },
            ),
            StrokeKind::Inside,
        );
    }
    draw_focus_ring(p, draw_rect, rad, enabled && resp.has_focus());
    let tw = text_width_p(p, label, font(14.0, if twice { 700 } else { 500 }));
    text(
        p,
        pos2(draw_rect.center().x - tw / 2.0, draw_rect.center().y - 9.0),
        label,
        font(14.0, if twice { 700 } else { 500 }),
        fg,
    );
    resp
}

/// Botão comum.
pub(crate) fn secondary_button(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    spec: ButtonSpec,
    label: &str,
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
    let twice = theme::is_twice();
    let rad = if twice { 16 } else { RADIUS_CONTROL };
    let bg = if enabled && resp.hovered() {
        SURFACE_ELEVATED()
    } else if twice {
        SURFACE()
    } else {
        SECONDARY_HALF()
    };
    if theme::is_twice_dark() && enabled {
        twice_glow(
            p,
            rect,
            CornerRadius::same(rad),
            PRIMARY(),
            if resp.hovered() { 32 } else { 18 },
        );
    } else if twice && enabled {
        p.rect_filled(
            rect.translate(vec2(3.0, 3.0)),
            CornerRadius::same(rad),
            SHADOW(),
        );
    }
    p.rect_filled(rect, CornerRadius::same(rad), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(rad),
        Stroke::new(
            if twice { 2.0 } else { 1.0 },
            if twice { BORDER() } else { BORDER_HALF() },
        ),
        StrokeKind::Inside,
    );
    draw_focus_ring(p, rect, rad, enabled && resp.has_focus());
    let tw = text_width_p(p, label, font(14.0, if twice { 700 } else { 500 }));
    text(
        p,
        pos2(rect.center().x - tw / 2.0, rect.center().y - 9.0),
        label,
        font(14.0, if twice { 700 } else { 500 }),
        if enabled { FOREGROUND() } else { MUTED() },
    );
    resp
}

/// Botão do aviso: fundo, hover e foco vêm dos botões padrão, para o visual valer igual nos quatro
/// temas. O ícone e o rótulo entram por cima porque os botões do app não têm ícone.
pub(crate) fn notice_button(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    spec: ButtonSpec,
    icon: Icon,
    label: &str,
    primary: bool,
) -> egui::Response {
    let ButtonSpec { rect, .. } = spec;
    let resp = if primary {
        primary_button(ui, p, spec, "")
    } else {
        secondary_button(ui, p, spec, "")
    };
    let twice = theme::is_twice();
    let f = font(12.0, if twice { 700 } else { 500 });
    let fg = if primary { WHITE() } else { FOREGROUND() };
    let gap = 6.0;
    let iw = 14.0;
    let x = rect.center().x - (iw + gap + text_width_p(p, label, f.clone())) / 2.0;
    icons::draw(
        p,
        Rect::from_center_size(pos2(x + iw / 2.0, rect.center().y), vec2(iw, iw)),
        icon,
        fg,
        1.8,
    );
    text(p, pos2(x + iw + gap, rect.center().y - 8.0), label, f, fg);
    resp
}

pub(crate) fn draw_badge(
    p: &egui::Painter,
    pos: Pos2,
    count: &str,
    label: &str,
    icon: Icon,
) -> f32 {
    let w = 12.0
        + 12.0
        + 6.0
        + text_width_p(p, count, font(12.0, 600))
        + 4.0
        + text_width_p(p, label, font(12.0, 500))
        + 12.0;
    let r = Rect::from_min_size(pos, vec2(w, 30.0));
    p.rect_filled(r, CornerRadius::same(15), SURFACE_ELEVATED());
    icons::draw(
        p,
        Rect::from_min_size(pos2(r.left() + 12.0, r.center().y - 6.0), vec2(12.0, 12.0)),
        icon,
        MUTED(),
        1.6,
    );
    let tx = r.left() + 12.0 + 12.0 + 6.0;
    let cw = text(
        p,
        pos2(tx, r.center().y - 8.0),
        count,
        font(12.0, 600),
        FOREGROUND(),
    );
    text(
        p,
        pos2(tx + cw + 4.0, r.center().y - 8.0),
        label,
        font(12.0, 500),
        MUTED(),
    );
    w
}

/// Área clicável de uma caixa de marcar. Devolve o clique.
pub(crate) fn draw_checkbox(ui: &mut egui::Ui, p: &egui::Painter, spec: CheckSpec) -> bool {
    let CheckSpec { hit, visual, id } = spec;
    let resp = ui.interact(hit.intersect(p.clip_rect()), id, Sense::click());
    draw_focus_ring(p, visual, RADIUS_CHECKBOX, resp.has_focus());
    resp.clicked()
}

/// Desenha a caixa de marcar.
pub(crate) fn paint_checkbox(p: &egui::Painter, visual: Rect, checked: bool) {
    if checked {
        p.rect_filled(visual, CornerRadius::same(RADIUS_CHECKBOX), PRIMARY());
        icons::draw(
            p,
            Rect::from_center_size(visual.center(), vec2(14.0, 14.0)),
            Icon::Check,
            WHITE(),
            2.2,
        );
    } else {
        p.rect_filled(visual, CornerRadius::same(RADIUS_CHECKBOX), SURFACE());
        p.rect_stroke(
            visual,
            CornerRadius::same(RADIUS_CHECKBOX),
            Stroke::new(2.0, BORDER()),
            StrokeKind::Inside,
        );
    }
}

/// Corta o texto em `max` caracteres, com reticências.
pub(crate) fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_owned();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Corta pelo pixel medido: em fonte proporcional a contagem de caracteres erra e esconde o fim útil.
pub(crate) fn truncate_w(p: &egui::Painter, s: &str, f: FontId, max_w: f32) -> String {
    if text_width_p(p, s, f.clone()) <= max_w {
        return s.to_owned();
    }
    let mut out = String::new();
    for ch in s.chars() {
        out.push(ch);
        if text_width_p(p, &out, f.clone()) + text_width_p(p, "…", f.clone()) > max_w {
            out.pop();
            break;
        }
    }
    out.push('…');
    out
}

/// Texto centralizado em `x`.
pub(crate) fn centered(p: &egui::Painter, cx: f32, y: f32, msg: &str) {
    let w = text_width_p(p, msg, font(16.0, 400));
    text(p, pos2(cx - w / 2.0, y), msg, font(16.0, 400), MUTED());
}

/// Cartão de confirmação centrado: `Some(true)` confirmou, `Some(false)` cancelou.
pub(crate) fn confirm_card(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    full: Rect,
    title: &str,
    body: &str,
    ok: &str,
) -> Option<bool> {
    p.rect_filled(full, CornerRadius::ZERO, OVERLAY());
    let card = Rect::from_center_size(
        full.center(),
        vec2(480.0_f32.min(full.width() - 32.0), 208.0),
    );
    draw_panel(p, card, RADIUS_CARD);
    text(
        p,
        pos2(card.left() + 24.0, card.top() + 22.0),
        title,
        font(18.0, 600),
        FOREGROUND(),
    );
    paragraph(
        p,
        pos2(card.left() + 24.0, card.top() + 54.0),
        card.width() - 48.0,
        body,
        font(13.0, 400),
        MUTED(),
    );
    let by = card.bottom() - 24.0 - 36.0;
    let cancel = Rect::from_min_size(pos2(card.right() - 24.0 - 200.0, by), vec2(96.0, 36.0));
    let accept = Rect::from_min_size(pos2(card.right() - 24.0 - 96.0, by), vec2(96.0, 36.0));
    if secondary_button(
        ui,
        p,
        ButtonSpec {
            rect: cancel,
            id: ui.scope_id().with("conf-no"),
            enabled: true,
            tooltip: "Voltar",
        },
        "Cancelar",
    )
    .clicked()
    {
        return Some(false);
    }
    if primary_button(
        ui,
        p,
        ButtonSpec {
            rect: accept,
            id: ui.scope_id().with("conf-yes"),
            enabled: true,
            tooltip: ok,
        },
        ok,
    )
    .clicked()
    {
        return Some(true);
    }
    None
}

/// Retângulo com gradiente na diagonal.
pub(crate) fn gradient_rect(p: &egui::Painter, r: Rect, from: Color32, to: Color32) {
    let blend = |a: u8, b: u8| ((a as u16 + b as u16) / 2) as u8;
    let mid = Color32::from_rgba_premultiplied(
        blend(from.r(), to.r()),
        blend(from.g(), to.g()),
        blend(from.b(), to.b()),
        255,
    );
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(r.left_top(), from);
    mesh.colored_vertex(r.right_top(), mid);
    mesh.colored_vertex(r.right_bottom(), to);
    mesh.colored_vertex(r.left_bottom(), mid);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(2, 3, 0);
    let shape = egui::Shape::mesh(mesh);
    let clip = p.clip_rect();
    p.with_clip_rect(clip.intersect(r)).add(shape);
}

/// Escreve uma linha e devolve a largura dela.
pub(crate) fn text(p: &egui::Painter, pos: Pos2, s: &str, f: FontId, color: Color32) -> f32 {
    let galley = p.layout_no_wrap(s.to_owned(), f, color);
    let w = galley.size().x;
    p.galley(pos, galley, color);
    w
}

/// Largura de uma linha sem desenhar.
pub(crate) fn text_width_p(p: &egui::Painter, s: &str, f: FontId) -> f32 {
    p.layout_no_wrap(s.to_owned(), f, Color32::WHITE).size().x
}

/// Texto com quebra de linha; devolve a altura ocupada.
pub(crate) fn paragraph(
    p: &egui::Painter,
    pos: Pos2,
    width: f32,
    s: &str,
    f: FontId,
    color: Color32,
) -> f32 {
    let galley = p.layout(s.to_owned(), f, color, width);
    let h = galley.size().y;
    p.galley(pos, galley, color);
    h
}

/// Uma linha de lista com o X de excluir na direita: o fundo de hover, o fundo marcado da linha
/// ativa e o glifo do X, que só aparece quando a linha ou ele estão sob o rato. O conteúdo da linha
/// (ícone, texto, colunas) vai no `content`, desenhado entre o fundo e o X.
pub(crate) struct RowLine<'a> {
    pub(crate) rect: Rect,
    /// Recorte da lista: a parte da linha fora dele não pinta nem recebe clique.
    pub(crate) clip: Rect,
    pub(crate) id: egui::Id,
    pub(crate) x_id: egui::Id,
    pub(crate) x_tooltip: &'a str,
    /// Linha aberta ou atual: fundo marcado, no lugar do fundo de hover.
    pub(crate) active: bool,
    /// Contorno em volta, além do fundo marcado.
    pub(crate) outline: bool,
    pub(crate) radius: u8,
    /// Alça do X: deslocamento a partir do canto superior direito da linha, lado da alça e lado do
    /// glifo.
    pub(crate) x_offset: egui::Vec2,
    pub(crate) x_size: f32,
    pub(crate) x_icon: f32,
}

/// O que os cliques da linha pediram neste quadro.
pub(crate) struct RowHit {
    /// Clique na linha, fora do X.
    pub(crate) row: bool,
    /// Clique no X.
    pub(crate) x: bool,
}

impl RowLine<'_> {
    pub(crate) fn show(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        content: impl FnOnce(),
    ) -> RowHit {
        let x = Rect::from_min_size(
            pos2(
                self.rect.right() + self.x_offset.x,
                self.rect.top() + self.x_offset.y,
            ),
            vec2(self.x_size, self.x_size),
        );
        // O X tem área própria: o clique nele não vale como clique na linha.
        let hit = Rect::from_min_max(self.rect.min, pos2(x.left() - 2.0, self.rect.bottom()));
        let resp = ui.interact(hit.intersect(self.clip), self.id, Sense::click());
        if self.active {
            p.rect_filled(self.rect, CornerRadius::same(self.radius), PRIMARY_TEN());
            if self.outline {
                p.rect_stroke(
                    self.rect,
                    CornerRadius::same(self.radius),
                    Stroke::new(1.0, PRIMARY_THIRTY()),
                    StrokeKind::Inside,
                );
            }
        } else if resp.hovered() {
            p.rect_filled(self.rect, CornerRadius::same(self.radius), SECONDARY_HALF());
        }
        content();
        let x_resp = ui
            .interact(x.intersect(self.clip), self.x_id, Sense::click())
            .on_hover_text(self.x_tooltip);
        if resp.hovered() || x_resp.hovered() {
            icons::draw(
                p,
                Rect::from_center_size(x.center(), vec2(self.x_icon, self.x_icon)),
                Icon::X,
                if x_resp.hovered() {
                    DESTRUCTIVE()
                } else {
                    MUTED()
                },
                2.0,
            );
        }
        RowHit {
            row: resp.clicked(),
            x: x_resp.clicked(),
        }
    }
}
