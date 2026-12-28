//! Janela "Sobre".

use crate::app::App;
use crate::settings::form::MODAL_FOOTER;
use crate::settings::modals::{MODAL_BTN_H, MODAL_BTN_W, ModalAction, PAD};
use crate::ui::icons;
use crate::ui::icons::Icon;
use crate::ui::kit::{ButtonSpec, paragraph, primary_button, text, text_width_p};
use crate::ui::theme::{FOREGROUND, MUTED, PRIMARY, font};
use eframe::egui;
use eframe::egui::{Rect, pos2, vec2};

/// Créditos do legado e do Rust, um parágrafo por nome. Devolve o y livre embaixo.
fn about_credits(p: &egui::Painter, card: Rect) -> f32 {
    let mut y = card.top() + 86.0;
    let width = card.width() - PAD * 2.0;
    text(
        p,
        pos2(card.left() + PAD, y),
        "Créditos:",
        font(15.0, 700),
        FOREGROUND(),
    );
    y += 26.0;

    text(
        p,
        pos2(card.left() + PAD, y),
        "AniGUI Legado:",
        font(13.0, 700),
        PRIMARY(),
    );
    y += 20.0;
    for line in [
        "Mahakali — Primeira Ideia, Streaming e desenvolvimento das primeiras versões.",
        "ViniciusXL & ZLKing — Sistema de busca, integração com a JikanAPI e renovação de sessão.",
        "KingVegeta — Sistema de Login, Interface e Modo Catálogo.",
    ] {
        y += paragraph(
            p,
            pos2(card.left() + PAD, y),
            width,
            line,
            font(12.0, 400),
            FOREGROUND(),
        ) + 6.0;
    }
    y += 6.0;
    text(
        p,
        pos2(card.left() + PAD, y),
        "AniGUI Rust:",
        font(13.0, 700),
        PRIMARY(),
    );
    y += 20.0;
    y += paragraph(
        p,
        pos2(card.left() + PAD, y),
        width,
        "Bryan_ — Cliente nativo em Rust: login Discord, downloads paralelos com retomada, player libmpv embutido e players externos.",
        font(12.0, 400),
        FOREGROUND(),
    ) + 14.0;
    y
}

/// Assinatura do Anitsu Cloud no pé dos créditos.
fn about_footer(p: &egui::Painter, card: Rect, y: f32) {
    let prefix = "Anitsu Cloud feito com ";
    let suffix = " por Skap";
    let pw = text_width_p(p, prefix, font(12.0, 500));
    let sw = text_width_p(p, suffix, font(12.0, 500));
    let start = card.center().x - (pw + 16.0 + sw) / 2.0;
    text(p, pos2(start, y), prefix, font(12.0, 500), MUTED());
    icons::draw(
        p,
        Rect::from_min_size(pos2(start + pw + 2.0, y + 1.0), vec2(12.0, 12.0)),
        Icon::Heart,
        PRIMARY(),
        1.6,
    );
    text(
        p,
        pos2(start + pw + 16.0, y),
        suffix,
        font(12.0, 500),
        MUTED(),
    );
}

impl App {
    /// Sobre: marca, versão, créditos e a assinatura do Anitsu Cloud.
    pub(crate) fn about_modal(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        card: Rect,
        action: &mut ModalAction,
    ) {
        let mut bx = card.left() + PAD;
        bx += text(
            p,
            pos2(bx, card.top() + 20.0),
            "Ani",
            font(22.0, 700),
            FOREGROUND(),
        );
        text(
            p,
            pos2(bx, card.top() + 20.0),
            "GUI",
            font(22.0, 700),
            PRIMARY(),
        );
        text(
            p,
            pos2(card.left() + PAD, card.top() + 50.0),
            &format!("v{}", env!("CARGO_PKG_VERSION")),
            font(12.0, 500),
            MUTED(),
        );

        let y = about_credits(p, card);
        about_footer(p, card, y);

        let ok_btn = Rect::from_min_size(
            pos2(card.right() - 124.0, card.bottom() - MODAL_FOOTER),
            vec2(MODAL_BTN_W, MODAL_BTN_H),
        );
        if primary_button(
            ui,
            p,
            ButtonSpec {
                rect: ok_btn,
                id: ui.scope_id().with("about-ok"),
                enabled: true,
                tooltip: "Fechar",
            },
            "Fechar",
        )
        .clicked()
        {
            action.close = true;
        }
    }
}
