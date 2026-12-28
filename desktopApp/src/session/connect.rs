//! Tela de conexão: o cartão de login do Anitsu Cloud, que aparece enquanto não há acervo na
//! mão (carregando, aguardando o navegador, deslogado ou com erro).

use crate::app::{App, Phase};
use crate::ui::icons;
use crate::ui::icons::Icon;
use crate::ui::kit::{
    ButtonSpec, draw_panel, gradient_rect, primary_button, secondary_button, text, truncate,
};
use crate::ui::theme::{
    DESTRUCTIVE, FOREGROUND, MUTED, OVERLAY, PRIMARY, PRIMARY_70, RADIUS_CARD, WHITE, font,
};
use eframe::egui;
use eframe::egui::{Color32, CornerRadius, Rect, pos2, vec2};

/// Largura máxima do cartão, a folga que ele guarda da janela estreita e a altura fixa.
const CARD_W: f32 = 440.0;
const CARD_MARGIN: f32 = 32.0;
const CARD_H: f32 = 240.0;
/// Recuo do conteúdo dentro do cartão.
const CARD_PAD: f32 = 28.0;
/// Quadrado do logo (lado) e o lado do ícone dentro dele.
const TILE: f32 = 44.0;
const TILE_ICON: f32 = 22.0;
/// Distância do logo até o "Anitsu" e a altura do nome dentro do quadrado.
const TILE_GAP: f32 = 12.0;
const BRAND_Y: f32 = 6.0;
/// Alturas do título de estado, do recado embaixo e do link de login, contadas do topo do cartão.
const STATE_TITLE_Y: f32 = 94.0;
const STATE_NOTE_Y: f32 = 126.0;
const LINK_Y: f32 = 156.0;
/// Distância dos botões até o pé do cartão e a altura deles.
const BUTTON_Y: f32 = 64.0;
const BUTTON_H: f32 = 36.0;
/// Larguras dos botões: copiar o link, entrar, tentar de novo e o "Sair" ao lado.
const COPY_W: f32 = 160.0;
const LOGIN_W: f32 = 200.0;
const RETRY_W: f32 = 160.0;
const LOGOUT_W: f32 = 110.0;
const BUTTON_GAP: f32 = 12.0;

/// O cartão de login: centrado na janela, com largura máxima e uma folga nas janelas estreitas.
fn card_rect(full: Rect) -> Rect {
    Rect::from_center_size(
        full.center(),
        vec2(CARD_W.min(full.width() - CARD_MARGIN), CARD_H),
    )
}

/// O que o cartão pede: entrar, tentar de novo depois de um erro, ou esquecer a sessão.
enum ConnectAction {
    None,
    Login,
    Retry,
    Logout,
}

/// Título do estado e o recado embaixo dele.
fn card_note(p: &egui::Painter, card: Rect, title: &str, note: &str, color: Color32) {
    text(
        p,
        pos2(card.left() + CARD_PAD, card.top() + STATE_TITLE_Y),
        title,
        font(20.0, 600),
        FOREGROUND(),
    );
    text(
        p,
        pos2(card.left() + CARD_PAD, card.top() + STATE_NOTE_Y),
        note,
        font(14.0, 400),
        color,
    );
}

/// Botão no pé do cartão, a partir de `left`.
fn card_button(card: Rect, left: f32, width: f32) -> Rect {
    Rect::from_min_size(pos2(left, card.bottom() - BUTTON_Y), vec2(width, BUTTON_H))
}

/// Falha ao conectar: tentar de novo ou esquecer a sessão.
fn connect_error(ui: &mut egui::Ui, p: &egui::Painter, card: Rect, error: &str) -> ConnectAction {
    card_note(
        p,
        card,
        "Falha na conexão",
        &truncate(error, 48),
        DESTRUCTIVE(),
    );
    let retry = card_button(card, card.left() + CARD_PAD, RETRY_W);
    if primary_button(
        ui,
        p,
        ButtonSpec {
            rect: retry,
            id: ui.scope_id().with("retry"),
            enabled: true,
            tooltip: "Reconectar",
        },
        "Tentar de novo",
    )
    .clicked()
    {
        return ConnectAction::Retry;
    }
    if secondary_button(
        ui,
        p,
        ButtonSpec {
            rect: card_button(card, retry.right() + BUTTON_GAP, LOGOUT_W),
            id: ui.scope_id().with("error-logout"),
            enabled: true,
            tooltip: "Esquecer a sessão e entrar com outra conta",
        },
        "Sair",
    )
    .clicked()
    {
        return ConnectAction::Logout;
    }
    ConnectAction::None
}

impl App {
    /// Cartão de conexão, com o que os botões dele fazem.
    pub(crate) fn connect_modal(&mut self, ui: &mut egui::Ui, p: &egui::Painter, full: Rect) {
        let action = self.connect_draw(ui, p, full);
        self.apply_connect(ui.ctx(), action);
    }

    fn connect_draw(&self, ui: &mut egui::Ui, p: &egui::Painter, full: Rect) -> ConnectAction {
        p.rect_filled(full, CornerRadius::ZERO, OVERLAY());
        let card = card_rect(full);
        draw_panel(p, card, RADIUS_CARD);

        let tile = Rect::from_min_size(card.min + vec2(CARD_PAD, CARD_PAD), vec2(TILE, TILE));
        gradient_rect(p, tile, PRIMARY(), PRIMARY_70());
        icons::draw(
            p,
            Rect::from_center_size(tile.center(), vec2(TILE_ICON, TILE_ICON)),
            Icon::Cloud,
            WHITE(),
            2.0,
        );
        let mut bx = tile.right() + TILE_GAP;
        bx += text(
            p,
            pos2(bx, tile.top() + BRAND_Y),
            "Anitsu",
            font(24.0, 700),
            WHITE(),
        );
        text(
            p,
            pos2(bx, tile.top() + BRAND_Y),
            " Cloud",
            font(24.0, 700),
            PRIMARY(),
        );

        match &self.phase {
            Phase::Loading => {
                card_note(
                    p,
                    card,
                    "Conectando ao acervo",
                    "Carregando sessão salva e listagem inicial…",
                    MUTED(),
                );
                ConnectAction::None
            }
            Phase::LoggingIn => {
                self.connect_waiting(ui, p, card);
                ConnectAction::None
            }
            Phase::LoggedOut => self.connect_logged_out(ui, p, card),
            Phase::Error(e) => connect_error(ui, p, card, e),
            Phase::Ready => ConnectAction::None,
        }
    }

    /// Esperando o login no navegador.
    fn connect_waiting(&self, ui: &mut egui::Ui, p: &egui::Painter, card: Rect) {
        card_note(
            p,
            card,
            "Aguardando autorização",
            "Conclua o login com Discord no navegador.",
            MUTED(),
        );
        // Navegador que não abre não pode travar o login: o link fica aqui para copiar.
        if let Some(url) = &self.session.url {
            text(
                p,
                pos2(card.left() + CARD_PAD, card.top() + LINK_Y),
                &truncate(url, 52),
                font(11.0, 400),
                MUTED(),
            );
            if primary_button(
                ui,
                p,
                ButtonSpec {
                    rect: card_button(card, card.left() + CARD_PAD, COPY_W),
                    id: ui.scope_id().with("copy-login"),
                    enabled: true,
                    tooltip: "Copiar o link de login",
                },
                "Copiar link",
            )
            .clicked()
            {
                ui.ctx().copy_text(url.clone());
            }
        }
    }

    /// Sem sessão: o convite, ou o motivo de a anterior não valer mais, e o botão de entrar.
    fn connect_logged_out(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        card: Rect,
    ) -> ConnectAction {
        let title = "Entre para acessar o acervo";
        match &self.session.note {
            Some(note) => card_note(p, card, title, &truncate(note, 52), DESTRUCTIVE()),
            None => card_note(
                p,
                card,
                title,
                "O login abre no navegador do sistema via Discord.",
                MUTED(),
            ),
        }
        if primary_button(
            ui,
            p,
            ButtonSpec {
                rect: card_button(card, card.left() + CARD_PAD, LOGIN_W),
                id: ui.scope_id().with("login"),
                enabled: true,
                tooltip: "Abrir login no navegador",
            },
            "Entrar com Discord",
        )
        .clicked()
        {
            return ConnectAction::Login;
        }
        ConnectAction::None
    }

    /// Quem age. O "Copiar link" não passa por aqui: ele só escreve na área de transferência.
    fn apply_connect(&mut self, ctx: &egui::Context, action: ConnectAction) {
        match action {
            ConnectAction::None => {}
            ConnectAction::Login => self.login_start(ctx),
            ConnectAction::Retry => self.load_start(ctx),
            ConnectAction::Logout => self.logout(),
        }
    }
}

#[cfg(test)]
mod tests;
