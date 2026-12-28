//! Tela de conexão: o cartão de login do Anitsu Cloud, que aparece enquanto não há acervo na
//! mão (carregando, aguardando o navegador, deslogado ou com erro).

use super::*;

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

impl App {
    pub(crate) fn connect_modal(&mut self, ui: &mut egui::Ui, p: &egui::Painter, full: Rect) {
        let action = self.connect_draw(ui, p, full);
        self.apply_connect(ui.ctx(), action);
    }

    fn connect_draw(&mut self, ui: &mut egui::Ui, p: &egui::Painter, full: Rect) -> ConnectAction {
        p.rect_filled(full, CornerRadius::ZERO, OVERLAY());
        let card = card_rect(full);
        draw_panel(p, card, RADIUS_CARD);

        let tile = Rect::from_min_size(card.min + vec2(CARD_PAD, CARD_PAD), vec2(TILE, TILE));
        gradient_rect(p, tile, RADIUS_TILE, PRIMARY(), PRIMARY_70());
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
                text(
                    p,
                    pos2(card.left() + CARD_PAD, card.top() + STATE_TITLE_Y),
                    "Conectando ao acervo",
                    font(20.0, 600),
                    FOREGROUND(),
                );
                text(
                    p,
                    pos2(card.left() + CARD_PAD, card.top() + STATE_NOTE_Y),
                    "Carregando sessão salva e listagem inicial…",
                    font(14.0, 400),
                    MUTED(),
                );
            }
            Phase::LoggingIn => {
                text(
                    p,
                    pos2(card.left() + CARD_PAD, card.top() + STATE_TITLE_Y),
                    "Aguardando autorização",
                    font(20.0, 600),
                    FOREGROUND(),
                );
                text(
                    p,
                    pos2(card.left() + CARD_PAD, card.top() + STATE_NOTE_Y),
                    "Conclua o login com Discord no navegador.",
                    font(14.0, 400),
                    MUTED(),
                );
                // Navegador que não abre não pode travar o login: o link fica aqui para copiar.
                if let Some(url) = self.session.url.clone() {
                    text(
                        p,
                        pos2(card.left() + CARD_PAD, card.top() + LINK_Y),
                        &truncate(&url, 52),
                        font(11.0, 400),
                        MUTED(),
                    );
                    let btn = Rect::from_min_size(
                        pos2(card.left() + CARD_PAD, card.bottom() - BUTTON_Y),
                        vec2(COPY_W, BUTTON_H),
                    );
                    if primary_button(
                        ui,
                        p,
                        ButtonSpec {
                            rect: btn,
                            id: ui.scope_id().with("copy-login"),
                            enabled: true,
                            tooltip: "Copiar o link de login",
                        },
                        "Copiar link",
                    )
                    .clicked()
                    {
                        ui.ctx().copy_text(url);
                    }
                }
            }
            Phase::LoggedOut => {
                let note = self.session.note.clone();
                text(
                    p,
                    pos2(card.left() + CARD_PAD, card.top() + STATE_TITLE_Y),
                    "Entre para acessar o acervo",
                    font(20.0, 600),
                    FOREGROUND(),
                );
                match &note {
                    Some(n) => {
                        text(
                            p,
                            pos2(card.left() + CARD_PAD, card.top() + STATE_NOTE_Y),
                            &truncate(n, 52),
                            font(14.0, 400),
                            DESTRUCTIVE(),
                        );
                    }
                    None => {
                        text(
                            p,
                            pos2(card.left() + CARD_PAD, card.top() + STATE_NOTE_Y),
                            "O login abre no navegador do sistema via Discord.",
                            font(14.0, 400),
                            MUTED(),
                        );
                    }
                }
                let btn = Rect::from_min_size(
                    pos2(card.left() + CARD_PAD, card.bottom() - BUTTON_Y),
                    vec2(LOGIN_W, BUTTON_H),
                );
                if primary_button(
                    ui,
                    p,
                    ButtonSpec {
                        rect: btn,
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
            }
            Phase::Error(e) => {
                let err = e.clone();
                text(
                    p,
                    pos2(card.left() + CARD_PAD, card.top() + STATE_TITLE_Y),
                    "Falha na conexão",
                    font(20.0, 600),
                    FOREGROUND(),
                );
                text(
                    p,
                    pos2(card.left() + CARD_PAD, card.top() + STATE_NOTE_Y),
                    &truncate(&err, 48),
                    font(14.0, 400),
                    DESTRUCTIVE(),
                );
                let btn = Rect::from_min_size(
                    pos2(card.left() + CARD_PAD, card.bottom() - BUTTON_Y),
                    vec2(RETRY_W, BUTTON_H),
                );
                if primary_button(
                    ui,
                    p,
                    ButtonSpec {
                        rect: btn,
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
                let out = Rect::from_min_size(
                    pos2(btn.right() + BUTTON_GAP, card.bottom() - BUTTON_Y),
                    vec2(LOGOUT_W, BUTTON_H),
                );
                if secondary_button(
                    ui,
                    p,
                    ButtonSpec {
                        rect: out,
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
            }
            Phase::Ready => {}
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
mod tests {
    use super::*;

    #[test]
    fn cartao_fica_centrado_com_a_largura_maxima_na_janela_larga() {
        let full = Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0));
        let card = card_rect(full);
        assert_eq!(card.width(), CARD_W);
        assert_eq!(card.height(), CARD_H);
        assert_eq!(
            card.center(),
            full.center(),
            "o cartão fica no meio da janela"
        );
    }

    #[test]
    fn janela_estreita_guarda_a_folga_do_cartao() {
        let full = Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 800.0));
        let card = card_rect(full);
        assert_eq!(
            card.width(),
            300.0 - CARD_MARGIN,
            "o cartão cabe com a folga dos dois lados"
        );
        assert_eq!(card.left(), CARD_MARGIN / 2.0);
        assert_eq!(card.right(), full.width() - CARD_MARGIN / 2.0);
    }
}
