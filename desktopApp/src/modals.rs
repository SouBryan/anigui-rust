//! Modais do app: configurações (tema, presença, aviso do acervo, player, caminhos) e sobre
//! (créditos e versão). Os campos que eles editam continuam em `settings.rs` e `main.rs`.

use super::*;

/// Largura do card dos modais, antes do piso que o tamanho da janela impõe.
const MODAL_W: f32 = 520.0;
/// Altura de cada modal, também com piso pela janela.
const SETTINGS_H: f32 = 692.0;
const ABOUT_H: f32 = 470.0;
/// Margem interna do card: onde o texto encosta e quanto sobra para os campos.
const PAD: f32 = 24.0;
/// Altura dos campos de texto e dos chips de escolha.
const FIELD_H: f32 = 36.0;
const CHIP_H: f32 = 34.0;

/// Card do modal, centrado e encolhido para caber na janela.
fn modal_card(modal: Modal, full: Rect) -> Rect {
    let w = MODAL_W.min(full.width() - 32.0);
    let h = match modal {
        Modal::Settings => SETTINGS_H,
        Modal::About => ABOUT_H,
    }
    .min(full.height() - 40.0);
    Rect::from_center_size(full.center(), vec2(w, h))
}

/// Largura de uma das duas colunas das configurações.
fn two_cols(card: Rect) -> f32 {
    (card.width() - 60.0) / 2.0
}

/// Largura de uma das três colunas das configurações.
fn three_cols(card: Rect) -> f32 {
    (card.width() - 68.0) / 3.0
}

/// Campo de texto com moldura: o destino dos downloads e os caminhos dos players.
fn field_box(ui: &mut egui::Ui, p: &egui::Painter, r: Rect, valor: &mut String, size: f32, pad: egui::Vec2) {
    p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
    p.rect_stroke(r, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, BORDER_HALF()), StrokeKind::Inside);
    ui.put(
        r.shrink2(pad),
        egui::TextEdit::singleline(valor)
            .frame(egui::Frame::NONE)
            .font(font(size, 400))
            .text_color(FOREGROUND())
            .align(egui::Align2::LEFT_CENTER),
    );
}

/// Chip de escolha de um grupo: preenchido quando é o ativo, contornado quando não. O tema tem
/// desenho próprio na Galeria TWICE, por isso não passa por aqui.
fn chip(ui: &mut egui::Ui, p: &egui::Painter, r: Rect, id: egui::Id, label: &str, active: bool, size: f32) -> egui::Response {
    let resp = ui.interact(r, id, Sense::click());
    if active {
        p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), PRIMARY());
    } else {
        p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
        p.rect_stroke(r, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, BORDER_HALF()), StrokeKind::Inside);
    }
    let tw = text_width_p(p, label, font(size, 500));
    text(
        p,
        pos2(r.center().x - tw / 2.0, r.center().y - (size - 4.0)),
        label,
        font(size, 500),
        if active { WHITE() } else { FOREGROUND() },
    );
    resp
}

/// Créditos do legado e do Rust, um parágrafo por nome. Devolve o y livre embaixo.
fn about_credits(p: &egui::Painter, card: Rect) -> f32 {
    let mut y = card.top() + 86.0;
    let width = card.width() - 48.0;
    text(p, pos2(card.left() + PAD, y), "Créditos:", font(15.0, 700), FOREGROUND());
    y += 26.0;

    text(p, pos2(card.left() + PAD, y), "AniGUI Legado:", font(13.0, 700), PRIMARY());
    y += 20.0;
    for line in [
        "Mahakali — Primeira Ideia, Streaming e desenvolvimento das primeiras versões.",
        "ViniciusXL & ZLKing — Sistema de busca, integração com a JikanAPI e renovação de sessão.",
        "KingVegeta — Sistema de Login, Interface e Modo Catálogo.",
    ] {
        y += paragraph(p, pos2(card.left() + PAD, y), width, line, font(12.0, 400), FOREGROUND()) + 6.0;
    }
    y += 6.0;
    text(p, pos2(card.left() + PAD, y), "AniGUI Rust:", font(13.0, 700), PRIMARY());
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
    text(p, pos2(start + pw + 16.0, y), suffix, font(12.0, 500), MUTED());
}

impl App {
    fn select_theme(&mut self, ctx: &egui::Context, value: &str, origin: Pos2) {
        if self.settings.theme == value {
            return;
        }
        // O tema é imediato. Os demais campos do formulário ainda são rascunhos.
        let mut saved = self.settings_backup.as_ref().unwrap_or(&self.settings).clone();
        saved.theme = value.to_owned();
        if let Err(error) = settings::save(&saved) {
            self.settings_error = Some(error);
            return;
        }
        self.settings_backup = Some(saved);
        self.settings.theme = value.to_owned();
        self.theme_transition.start(ctx, origin, theme::Mode::parse(value));
    }

    fn close_modal(&mut self) {
        if let Some(backup) = self.settings_backup.take() {
            self.settings = backup;
        }
        self.settings_error = None;
        self.modal = None;
    }

    /// Fundo escurecido, card, botão de fechar e o corpo do modal escolhido.
    pub(crate) fn other_modal(&mut self, ui: &mut egui::Ui, p: &egui::Painter, full: Rect, modal: Modal) {
        p.rect_filled(full, CornerRadius::ZERO, OVERLAY());
        let card = modal_card(modal, full);
        draw_panel(p, card, RADIUS_CARD);

        let close_btn = Rect::from_min_size(pos2(card.right() - 48.0, card.top() + 16.0), vec2(32.0, 32.0));
        if icon_button(ui, p, close_btn, ui.scope_id().with("modal-close-x"), Icon::X, MUTED(), true, "Fechar").clicked() {
            self.close_modal();
            return;
        }

        match modal {
            Modal::Settings => self.settings_modal(ui, p, card),
            Modal::About => self.about_modal(ui, p, card),
        }
    }

    /// Configurações, de cima para baixo, na ordem em que o formulário é preenchido.
    fn settings_modal(&mut self, ui: &mut egui::Ui, p: &egui::Painter, card: Rect) {
        text(p, pos2(card.left() + PAD, card.top() + 20.0), "Configurações", font(20.0, 600), FOREGROUND());
        let mut y = card.top() + 64.0;
        y = self.settings_dest(ui, p, card, y);
        y = self.settings_limits(ui, p, card, y);
        y = self.settings_themes(ui, p, card, y);
        y = self.settings_notice(ui, p, card, y);
        y = self.settings_presence(ui, p, card, y);
        y = self.settings_player(ui, p, card, y);
        let y = self.settings_paths(ui, p, card, y);

        if let Some(err) = &self.settings_error {
            text(p, pos2(card.left() + PAD, y), &truncate(err, 60), font(12.0, 400), DESTRUCTIVE());
        }

        let cancel_btn = Rect::from_min_size(pos2(card.right() - 236.0, card.bottom() - 56.0), vec2(100.0, 36.0));
        if secondary_button(ui, p, cancel_btn, ui.scope_id().with("settings-cancel"), "Cancelar", true, "Descartar").clicked() {
            self.close_modal();
        }
        let save_btn = Rect::from_min_size(pos2(card.right() - 124.0, card.bottom() - 56.0), vec2(100.0, 36.0));
        if primary_button(ui, p, save_btn, ui.scope_id().with("settings-save"), "Salvar", true, "Salvar preferências").clicked() {
            self.save_settings(ui.ctx());
        }
    }

    /// Onde os downloads vão parar.
    fn settings_dest(&mut self, ui: &mut egui::Ui, p: &egui::Painter, card: Rect, y: f32) -> f32 {
        text(p, pos2(card.left() + PAD, y), "Destino dos downloads", font(13.0, 500), FOREGROUND());
        let r = Rect::from_min_size(pos2(card.left() + PAD, y + 22.0), vec2(card.width() - 48.0, FIELD_H));
        field_box(ui, p, r, &mut self.settings.download_dir, 13.0, vec2(10.0, 7.0));
        y + 74.0
    }

    /// Threads por arquivo e downloads simultâneos, com menos e mais em cada um.
    fn settings_limits(&mut self, ui: &mut egui::Ui, p: &egui::Painter, card: Rect, y: f32) -> f32 {
        let col_w = two_cols(card);
        for (i, (label, value, min)) in [
            ("Threads por arquivo", &mut self.settings.threads, 1u32),
            ("Downloads simultâneos", &mut self.settings.concurrency, 1u32),
        ]
        .into_iter()
        .enumerate()
        {
            let x = card.left() + PAD + i as f32 * (col_w + 12.0);
            text(p, pos2(x, y), label, font(13.0, 500), FOREGROUND());
            let box_r = Rect::from_min_size(pos2(x, y + 22.0), vec2(col_w, FIELD_H));
            p.rect_filled(box_r, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
            p.rect_stroke(box_r, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, BORDER_HALF()), StrokeKind::Inside);
            text(p, pos2(box_r.left() + 12.0, box_r.center().y - 9.0), &value.to_string(), font(14.0, 500), FOREGROUND());
            let minus = Rect::from_min_size(pos2(box_r.right() - 64.0, box_r.top() + 4.0), vec2(28.0, 28.0));
            let plus = Rect::from_min_size(pos2(box_r.right() - 34.0, box_r.top() + 4.0), vec2(28.0, 28.0));
            for (rect, sym, delta) in [(minus, "-", -1i32), (plus, "+", 1)] {
                let resp = ui.interact(rect, ui.scope_id().with(("step", i, sym)), Sense::click());
                if resp.hovered() {
                    p.rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), SURFACE_ELEVATED());
                }
                let sw = text_width_p(p, sym, font(14.0, 600));
                text(p, pos2(rect.center().x - sw / 2.0, rect.center().y - 9.0), sym, font(14.0, 600), FOREGROUND());
                if resp.clicked() {
                    *value = (*value as i32 + delta).clamp(min as i32, 4) as u32;
                }
            }
        }
        y + 70.0
    }

    /// Tema: os dois padrão e as duas variantes da Galeria TWICE.
    fn settings_themes(&mut self, ui: &mut egui::Ui, p: &egui::Painter, card: Rect, y: f32) -> f32 {
        text(p, pos2(card.left() + PAD, y), "Tema", font(13.0, 500), FOREGROUND());
        let themes = [
            ("Escuro", "dark"),
            ("Claro", "light"),
            ("TWICE", "twice"),
            ("TWICE escuro", "twice-dark"),
        ];
        let pw = (card.width() - 48.0 + 10.0) / themes.len() as f32 - 10.0;
        for (i, (label, value)) in themes.into_iter().enumerate() {
            let r = Rect::from_min_size(pos2(card.left() + PAD + i as f32 * (pw + 10.0), y + 22.0), vec2(pw, CHIP_H));
            let active = self.settings.theme == value;
            let resp = ui.interact(r, ui.scope_id().with(("theme", value)), Sense::click());
            let rad = if theme::is_twice() { 17 } else { RADIUS_CONTROL };
            if active {
                p.rect_filled(r, CornerRadius::same(rad), PRIMARY());
                if theme::is_twice() {
                    p.rect_stroke(r, CornerRadius::same(rad), Stroke::new(2.0, BORDER()), StrokeKind::Inside);
                }
            } else {
                p.rect_filled(r, CornerRadius::same(rad), if theme::is_twice() { SURFACE() } else { SECONDARY_HALF() });
                p.rect_stroke(r, CornerRadius::same(rad), Stroke::new(if theme::is_twice() { 2.0 } else { 1.0 }, if theme::is_twice() { BORDER() } else { BORDER_HALF() }), StrokeKind::Inside);
            }
            let tw = text_width_p(p, label, font(13.0, 500));
            text(p, pos2(r.center().x - tw / 2.0, r.center().y - 9.0), label, font(13.0, 500), if active { WHITE() } else { FOREGROUND() });
            if resp.clicked() {
                self.select_theme(ui.ctx(), value, resp.interact_pointer_pos().unwrap_or(r.center()));
            }
        }
        y + 66.0
    }

    /// De quanto em quanto tempo o aviso para abrir o acervo volta.
    fn settings_notice(&mut self, ui: &mut egui::Ui, p: &egui::Painter, card: Rect, y: f32) -> f32 {
        text(p, pos2(card.left() + PAD, y), "Aviso do acervo", font(13.0, 500), FOREGROUND());
        let nw = three_cols(card);
        for (i, (label, value)) in [("1 semana", "week"), ("2 semanas", "fortnight"), ("1 mês", "month")]
            .into_iter()
            .enumerate()
        {
            let r = Rect::from_min_size(pos2(card.left() + PAD + i as f32 * (nw + 10.0), y + 22.0), vec2(nw, CHIP_H));
            let active = self.settings.acervo_notice_period == value;
            let id = ui.scope_id().with(("acervo-notice", value));
            if chip(ui, p, r, id, label, active, 12.0).clicked() {
                self.settings.acervo_notice_period = value.to_owned();
            }
        }
        y + 66.0
    }

    /// Discord Rich Presence (ligado por padrão) e o estilo do cartão.
    fn settings_presence(&mut self, ui: &mut egui::Ui, p: &egui::Painter, card: Rect, y: f32) -> f32 {
        let col_w = two_cols(card);
        text(p, pos2(card.left() + PAD, y), "Discord Rich Presence", font(13.0, 500), FOREGROUND());
        for (i, (label, value)) in [("Ligado", true), ("Desligado", false)].into_iter().enumerate() {
            let r = Rect::from_min_size(pos2(card.left() + PAD + i as f32 * (col_w + 12.0), y + 22.0), vec2(col_w, CHIP_H));
            let active = self.settings.discord_presence == value;
            let id = ui.scope_id().with(("discord-rpc", value));
            if chip(ui, p, r, id, label, active, 13.0).clicked() {
                self.settings.discord_presence = value;
            }
        }
        // Com a marca do AniGUI ou só o que está tocando.
        for (i, (label, value)) in [("AniGUI", "app"), ("Genérico", "generico")].into_iter().enumerate() {
            let r = Rect::from_min_size(pos2(card.left() + PAD + i as f32 * (col_w + 12.0), y + 60.0), vec2(col_w, CHIP_H));
            let active = self.settings.discord_presence_style == value;
            let id = ui.scope_id().with(("discord-style", value));
            if chip(ui, p, r, id, label, active, 13.0).clicked() {
                self.settings.discord_presence_style = value.to_owned();
            }
        }
        y + 106.0
    }

    /// Player: embutido (libmpv) ou executáveis externos.
    fn settings_player(&mut self, ui: &mut egui::Ui, p: &egui::Painter, card: Rect, y: f32) -> f32 {
        text(p, pos2(card.left() + PAD, y), "Player", font(13.0, 500), FOREGROUND());
        let pw = three_cols(card);
        for (i, (label, value)) in [("Embutido", "embedded"), ("MPV externo", "mpv"), ("VLC", "vlc")]
            .into_iter()
            .enumerate()
        {
            let r = Rect::from_min_size(pos2(card.left() + PAD + i as f32 * (pw + 10.0), y + 22.0), vec2(pw, CHIP_H));
            let active = self.settings.player == value;
            let id = ui.scope_id().with(("player", value));
            if chip(ui, p, r, id, label, active, 12.0).clicked() {
                self.settings.player = value.to_owned();
            }
        }
        y + 66.0
    }

    /// Caminhos dos executáveis externos (vazio = procurar no PATH).
    fn settings_paths(&mut self, ui: &mut egui::Ui, p: &egui::Painter, card: Rect, y: f32) -> f32 {
        let col_w = two_cols(card);
        for (i, (label, value)) in [
            ("Executável do MPV (vazio = PATH)", &mut self.settings.mpv_path),
            ("Executável do VLC (vazio = padrão)", &mut self.settings.vlc_path),
        ]
        .into_iter()
        .enumerate()
        {
            let x = card.left() + PAD + i as f32 * (col_w + 12.0);
            text(p, pos2(x, y), label, font(11.0, 500), MUTED());
            let r = Rect::from_min_size(pos2(x, y + 18.0), vec2(col_w, CHIP_H));
            field_box(ui, p, r, value, 12.0, vec2(8.0, 6.0));
        }
        y + 62.0
    }

    /// Sobre: marca, versão, créditos e a assinatura do Anitsu Cloud.
    fn about_modal(&mut self, ui: &mut egui::Ui, p: &egui::Painter, card: Rect) {
        let mut bx = card.left() + PAD;
        bx += text(p, pos2(bx, card.top() + 20.0), "Ani", font(22.0, 700), FOREGROUND());
        text(p, pos2(bx, card.top() + 20.0), "GUI", font(22.0, 700), PRIMARY());
        text(
            p,
            pos2(card.left() + PAD, card.top() + 50.0),
            &format!("v{}", env!("CARGO_PKG_VERSION")),
            font(12.0, 500),
            MUTED(),
        );

        let y = about_credits(p, card);
        about_footer(p, card, y);

        let ok_btn = Rect::from_min_size(pos2(card.right() - 124.0, card.bottom() - 56.0), vec2(100.0, 36.0));
        if primary_button(ui, p, ok_btn, ui.scope_id().with("about-ok"), "Fechar", true, "Fechar").clicked() {
            self.modal = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full(w: f32, h: f32) -> Rect {
        Rect::from_min_size(Pos2::ZERO, vec2(w, h))
    }

    #[test]
    fn o_card_cabe_na_janela_e_fica_centrado() {
        let janela = full(1296.0, 886.0);
        let card = modal_card(Modal::Settings, janela);
        assert_eq!(card.width(), MODAL_W);
        assert_eq!(card.height(), SETTINGS_H);
        assert_eq!(card.center(), janela.center());
    }

    #[test]
    fn janela_pequena_encolhe_o_card_sem_estourar() {
        let janela = full(400.0, 500.0);
        for modal in [Modal::Settings, Modal::About] {
            let card = modal_card(modal, janela);
            assert!(janela.contains_rect(card), "o card não cabe em 400x500");
        }
        assert_eq!(modal_card(Modal::Settings, janela).height(), 460.0);
        assert_eq!(modal_card(Modal::About, janela).height(), 460.0);
    }

    #[test]
    fn o_sobre_e_mais_baixo_que_as_configuracoes() {
        let janela = full(1296.0, 886.0);
        assert!(modal_card(Modal::About, janela).height() < modal_card(Modal::Settings, janela).height());
    }

    #[test]
    fn as_colunas_dividem_a_largura_util_do_card() {
        let card = modal_card(Modal::Settings, full(1296.0, 886.0));
        // Duas colunas com 12 de respiro entre elas ocupam a largura do card menos as margens.
        assert_eq!(two_cols(card) * 2.0 + 12.0, card.width() - 48.0);
        // Três colunas com 10 de respiro entre elas ocupam a mesma faixa.
        assert_eq!(three_cols(card) * 3.0 + 20.0, card.width() - 48.0);
    }
}
