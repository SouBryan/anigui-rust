//! Tela de conexão: o cartão de login do Anitsu Cloud, que aparece enquanto não há acervo na
//! mão (carregando, aguardando o navegador, deslogado ou com erro).

use super::*;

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
        let card = Rect::from_center_size(full.center(), vec2(440.0_f32.min(full.width() - 32.0), 240.0));
        draw_panel(p, card, RADIUS_CARD);

        let tile = Rect::from_min_size(card.min + vec2(28.0, 28.0), vec2(44.0, 44.0));
        gradient_rect(p, tile, RADIUS_TILE, PRIMARY(), PRIMARY_70());
        icons::draw(p, Rect::from_center_size(tile.center(), vec2(22.0, 22.0)), Icon::Cloud, WHITE(), 2.0);
        let mut bx = tile.right() + 12.0;
        bx += text(p, pos2(bx, tile.top() + 6.0), "Anitsu", font(24.0, 700), WHITE());
        text(p, pos2(bx, tile.top() + 6.0), " Cloud", font(24.0, 700), PRIMARY());

        match &self.phase {
            Phase::Loading => {
                text(p, pos2(card.left() + 28.0, card.top() + 94.0), "Conectando ao acervo", font(20.0, 600), FOREGROUND());
                text(p, pos2(card.left() + 28.0, card.top() + 126.0), "Carregando sessão salva e listagem inicial…", font(14.0, 400), MUTED());
            }
            Phase::LoggingIn => {
                text(p, pos2(card.left() + 28.0, card.top() + 94.0), "Aguardando autorização", font(20.0, 600), FOREGROUND());
                text(p, pos2(card.left() + 28.0, card.top() + 126.0), "Conclua o login com Discord no navegador.", font(14.0, 400), MUTED());
                // Navegador que não abre não pode travar o login: o link fica aqui para copiar.
                if let Some(url) = self.session.url.clone() {
                    text(p, pos2(card.left() + 28.0, card.top() + 156.0), &truncate(&url, 52), font(11.0, 400), MUTED());
                    let btn = Rect::from_min_size(pos2(card.left() + 28.0, card.bottom() - 64.0), vec2(160.0, 36.0));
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
                    ).clicked() {
                        ui.ctx().copy_text(url);
                    }
                }
            }
            Phase::LoggedOut => {
                let note = self.session.note.clone();
                text(p, pos2(card.left() + 28.0, card.top() + 94.0), "Entre para acessar o acervo", font(20.0, 600), FOREGROUND());
                match &note {
                    Some(n) => {
                        text(p, pos2(card.left() + 28.0, card.top() + 126.0), &truncate(n, 52), font(14.0, 400), DESTRUCTIVE());
                    }
                    None => {
                        text(p, pos2(card.left() + 28.0, card.top() + 126.0), "O login abre no navegador do sistema via Discord.", font(14.0, 400), MUTED());
                    }
                }
                let btn = Rect::from_min_size(pos2(card.left() + 28.0, card.bottom() - 64.0), vec2(200.0, 36.0));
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
                ).clicked() {
                    return ConnectAction::Login;
                }
            }
            Phase::Error(e) => {
                let err = e.clone();
                text(p, pos2(card.left() + 28.0, card.top() + 94.0), "Falha na conexão", font(20.0, 600), FOREGROUND());
                text(p, pos2(card.left() + 28.0, card.top() + 126.0), &truncate(&err, 48), font(14.0, 400), DESTRUCTIVE());
                let btn = Rect::from_min_size(pos2(card.left() + 28.0, card.bottom() - 64.0), vec2(160.0, 36.0));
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
                ).clicked() {
                    return ConnectAction::Retry;
                }
                let out = Rect::from_min_size(pos2(btn.right() + 12.0, card.bottom() - 64.0), vec2(110.0, 36.0));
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
                ).clicked() {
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
