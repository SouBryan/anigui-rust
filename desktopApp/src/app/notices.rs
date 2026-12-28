//! Avisos no canto do explorador: estrela no GitHub e visita ao acervo.

use crate::app::App;
use crate::platform::{browser, json_cache};
use crate::ui::icons::Icon;
use crate::ui::kit::{ButtonSpec, draw_panel, notice_button, text, truncate_w};
use crate::ui::theme;
use crate::ui::theme::{FOREGROUND, MUTED, RADIUS_CARD, font};
use crate::{config, settings};
use eframe::egui::{self, Rect, pos2, vec2};

/// Texto e medidas do aviso de estrela: card estreito no canto de cima do explorador.
const STAR_NOTICE_URL: &str = "https://github.com/SouBryan/anigui-rust";

const STAR_NOTICE_TITLE: &str = "Deixe uma estrela no GitHub";

const STAR_NOTICE_BODY: &str = "Mostre seu apoio para o AniGUI continuar.";

const STAR_NOTICE_W: f32 = 300.0;

const STAR_NOTICE_H: f32 = 100.0;

/// Altura da primeira fileira do conteúdo (cabeçalho da tabela ou barra A–Z da grade).
const STAR_NOTICE_CONTENT_ROW: f32 = 44.0;

/// Aviso de inatividade do acervo: mesmo card, com um botão só e duas linhas de explicação.
const ACERVO_NOTICE_TITLE: &str = "Não fique inativo!";

const ACERVO_NOTICE_LINE_1: &str = "O AniGUI não conta como acesso ao acervo.";

const ACERVO_NOTICE_LINE_2: &str = "Abra no navegador com o Discord a cada 2 meses.";

const ACERVO_NOTICE_H: f32 = 112.0;

/// Espaço entre um aviso e o outro quando os dois aparecem juntos.
const NOTICE_GAP: f32 = 10.0;

/// Topo do primeiro aviso: abaixo do cabeçalho do explorador (que dobra de altura em janela
/// estreita) e da primeira fileira do conteúdo, para não tapar os títulos nem a barra A–Z.
fn notice_top(panel: Rect) -> f32 {
    let header_h = if panel.width() < 910.0 { 100.0 } else { 60.0 };
    panel.top() + header_h + STAR_NOTICE_CONTENT_ROW + 12.0
}

/// Card de aviso: largura fixa, encostado na borda direita do explorador.
fn notice_rect(panel: Rect, top: f32, height: f32) -> Rect {
    let w = STAR_NOTICE_W.min((panel.width() - 32.0).max(220.0));
    Rect::from_min_size(pos2(panel.right() - 16.0 - w, top), vec2(w, height))
}

/// Único botão do aviso do acervo, na largura do card.
fn acervo_notice_button(card: Rect) -> Rect {
    Rect::from_min_size(
        pos2(card.left() + 14.0, card.bottom() - 12.0 - 30.0),
        vec2(card.width() - 28.0, 30.0),
    )
}

/// Quanto tempo o aviso do acervo fica escondido depois do clique, em segundos.
fn acervo_notice_period_secs(period: &str) -> i64 {
    match period {
        "week" => 7 * 86_400,
        "month" => 30 * 86_400,
        _ => 14 * 86_400,
    }
}

/// O aviso do acervo já pode voltar? Compara o relógio do sistema com o último clique, então vale
/// mesmo com o PC desligado ou o AniGUI fechado no meio do período.
fn acervo_notice_due(last: i64, period: &str, now: i64) -> bool {
    now - last >= acervo_notice_period_secs(period)
}

/// Os dois botões na fileira de baixo do card: fechar à esquerda, dar estrela à direita.
fn star_notice_buttons(card: Rect) -> (Rect, Rect) {
    let h = 30.0;
    let w = (card.width() - 28.0 - 8.0) / 2.0;
    let y = card.bottom() - 12.0 - h;
    let close = Rect::from_min_size(pos2(card.left() + 14.0, y), vec2(w, h));
    let star = Rect::from_min_size(pos2(close.right() + 8.0, y), vec2(w, h));
    (close, star)
}

impl App {
    /// Os avisos do canto do explorador, empilhados: primeiro o da estrela (uma vez só) e depois o
    /// do acervo, que volta a cada período configurado.
    pub(crate) fn notices(&mut self, ui: &mut egui::Ui, p: &egui::Painter, panel: Rect) {
        let mut top = notice_top(panel);
        if !self.settings.current.star_notice_hidden {
            self.star_notice(ui, p, notice_rect(panel, top, STAR_NOTICE_H));
            top += STAR_NOTICE_H + NOTICE_GAP;
        }
        let due = acervo_notice_due(
            self.settings.current.acervo_notice_last,
            &self.settings.current.acervo_notice_period,
            json_cache::now(),
        );
        if due {
            self.acervo_notice(ui, p, notice_rect(panel, top, ACERVO_NOTICE_H));
        }
    }

    /// Aviso para dar estrela no GitHub: um card no canto de cima do explorador, com um botão que
    /// abre o repositório e outro que só fecha. Qualquer um dos dois desliga o aviso para sempre.
    fn star_notice(&mut self, ui: &mut egui::Ui, p: &egui::Painter, card: Rect) {
        draw_panel(p, card, RADIUS_CARD);
        let font_title = font(13.0, if theme::is_twice() { 700 } else { 600 });
        let font_body = font(12.0, 400);
        let inner = card.width() - 28.0;
        let title = truncate_w(p, STAR_NOTICE_TITLE, font_title.clone(), inner);
        text(
            p,
            pos2(card.left() + 14.0, card.top() + 12.0),
            &title,
            font_title,
            FOREGROUND(),
        );
        let body = truncate_w(p, STAR_NOTICE_BODY, font_body.clone(), inner);
        text(
            p,
            pos2(card.left() + 14.0, card.top() + 34.0),
            &body,
            font_body,
            MUTED(),
        );

        let (close, star) = star_notice_buttons(card);
        let closed = notice_button(
            ui,
            p,
            ButtonSpec {
                rect: close,
                id: ui.scope_id().with("star-notice-close"),
                enabled: true,
                tooltip: "Fechar, já dei uma estrela",
            },
            Icon::Heart,
            "Já dei",
            false,
        )
        .clicked();
        let starred = notice_button(
            ui,
            p,
            ButtonSpec {
                rect: star,
                id: ui.scope_id().with("star-notice-star"),
                enabled: true,
                tooltip: "Abrir o repositório no GitHub",
            },
            Icon::Star,
            "Dar estrela",
            true,
        )
        .clicked();
        if starred && let Err(e) = browser::open_url(STAR_NOTICE_URL) {
            self.player.error = Some(format!("abrir o GitHub: {e}"));
        }
        if closed || starred {
            self.settings.current.star_notice_hidden = true;
            let _ = settings::save(&self.settings.current);
        }
    }

    /// Aviso de inatividade do acervo: um botão abre o site no navegador e o aviso só volta depois
    /// do período configurado.
    fn acervo_notice(&mut self, ui: &mut egui::Ui, p: &egui::Painter, card: Rect) {
        draw_panel(p, card, RADIUS_CARD);
        let font_title = font(13.0, if theme::is_twice() { 700 } else { 600 });
        let font_body = font(11.0, 400);
        let inner = card.width() - 28.0;
        let title = truncate_w(p, ACERVO_NOTICE_TITLE, font_title.clone(), inner);
        text(
            p,
            pos2(card.left() + 14.0, card.top() + 10.0),
            &title,
            font_title,
            FOREGROUND(),
        );
        for (i, line) in [ACERVO_NOTICE_LINE_1, ACERVO_NOTICE_LINE_2]
            .into_iter()
            .enumerate()
        {
            let line = truncate_w(p, line, font_body.clone(), inner);
            let y = card.top() + 30.0 + i as f32 * 14.0;
            text(
                p,
                pos2(card.left() + 14.0, y),
                &line,
                font_body.clone(),
                MUTED(),
            );
        }
        let open = notice_button(
            ui,
            p,
            ButtonSpec {
                rect: acervo_notice_button(card),
                id: ui.scope_id().with("acervo-notice-open"),
                enabled: true,
                tooltip: "Abrir o acervo no navegador",
            },
            Icon::Cloud,
            "Abrir o acervo",
            true,
        )
        .clicked();
        if open {
            if let Err(e) = browser::open_url(config::site_url()) {
                self.player.error = Some(format!("abrir o acervo: {e}"));
            }
            self.settings.current.acervo_notice_last = json_cache::now();
            let _ = settings::save(&self.settings.current);
        }
    }
}

#[cfg(test)]
mod tests;
