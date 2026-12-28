//! Modais do app: configurações (tema, presença, aviso do acervo, player, caminhos) e sobre
//! (créditos e versão). O estado que eles editam mora em `SettingsState` (`settings.rs`).

use super::*;

/// Largura do card dos modais, antes do piso que o tamanho da janela impõe.
const MODAL_W: f32 = 520.0;
/// Altura de cada modal, também com piso pela janela.
const SETTINGS_H: f32 = 740.0;
/// Fim do corpo das configurações, medido do topo do card: é o que decide quanto dá para rolar.
const SETTINGS_BODY_END: f32 = 660.0;
const ABOUT_H: f32 = 470.0;
/// Margem interna do card: onde o texto encosta e quanto sobra para os campos.
const PAD: f32 = 24.0;
/// Altura dos campos de texto e dos chips de escolha.
const FIELD_H: f32 = 36.0;
const CHIP_H: f32 = 34.0;
/// Largura e altura dos botões do pé do modal: Cancelar, Salvar e Fechar. A altura é a mesma
/// dos campos.
const MODAL_BTN_W: f32 = 100.0;
const MODAL_BTN_H: f32 = 36.0;
/// Distância da base do card até o topo dos botões do pé.
const MODAL_FOOTER: f32 = 56.0;
/// Respiro entre o rótulo de um campo e o controle dele.
const MODAL_LABEL_GAP: f32 = 22.0;

/// O que o modal pediu, para aplicar depois de desenhar. Os campos de texto e os chips devolvem o
/// valor novo em vez de gravar em `settings.current`.
#[derive(Default)]
struct ModalAction {
    /// Texto novo de um campo, quando ele mudou.
    download_dir: Option<String>,
    download_layout: Option<String>,
    mpv_path: Option<String>,
    vlc_path: Option<String>,
    /// Threads por arquivo e downloads simultâneos, depois do menos e do mais.
    threads: Option<u32>,
    concurrency: Option<u32>,
    /// Tema escolhido e onde o clique caiu, para a transição sair do lugar certo.
    theme: Option<(String, Pos2)>,
    notice_period: Option<String>,
    presence: Option<bool>,
    presence_style: Option<String>,
    player: Option<String>,
    /// Botões do pé e o X do canto.
    cancel: bool,
    save: bool,
    /// O "Fechar" do sobre, que só fecha o modal.
    close: bool,
}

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
fn field_box(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    r: Rect,
    valor: &mut String,
    size: f32,
    pad: egui::Vec2,
) {
    p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
    p.rect_stroke(
        r,
        CornerRadius::same(RADIUS_CONTROL),
        Stroke::new(1.0, BORDER_HALF()),
        StrokeKind::Inside,
    );
    ui.put(
        r.shrink2(pad),
        egui::TextEdit::singleline(valor)
            .frame(egui::Frame::NONE)
            .font(font(size, 400))
            .text_color(FOREGROUND())
            .align(egui::Align2::LEFT_CENTER),
    );
}

/// Um chip de escolha de um grupo: onde cai, quem guarda o clique, o rótulo, se é o ativo e o
/// tamanho do texto.
#[derive(Clone, Copy)]
struct ChipSpec<'a> {
    rect: Rect,
    id: egui::Id,
    label: &'a str,
    active: bool,
    size: f32,
}

/// Chip de escolha de um grupo: preenchido quando é o ativo, contornado quando não. O tema tem
/// desenho próprio na Galeria TWICE, por isso não passa por aqui.
fn chip(ui: &mut egui::Ui, p: &egui::Painter, spec: ChipSpec) -> egui::Response {
    let ChipSpec {
        rect: r,
        id,
        label,
        active,
        size,
    } = spec;
    let resp = ui.interact(r, id, Sense::click());
    if active {
        p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), PRIMARY());
    } else {
        p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
        p.rect_stroke(
            r,
            CornerRadius::same(RADIUS_CONTROL),
            Stroke::new(1.0, BORDER_HALF()),
            StrokeKind::Inside,
        );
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
    /// Fundo escurecido, card, botão de fechar e o corpo do modal escolhido.
    pub(crate) fn other_modal(
        &mut self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        full: Rect,
        modal: Modal,
    ) {
        let action = self.modal_draw(ui, p, full, modal);
        self.apply_modal(ui.ctx(), action);
    }

    /// Executa o que o modal pediu. Só aqui as preferências mudam.
    fn apply_modal(&mut self, ctx: &egui::Context, action: ModalAction) {
        if let Some(value) = action.download_dir {
            self.settings.current.download_dir = value;
        }
        if let Some(value) = action.download_layout {
            self.settings.current.download_layout = value;
        }
        if let Some(value) = action.mpv_path {
            self.settings.current.mpv_path = value;
        }
        if let Some(value) = action.vlc_path {
            self.settings.current.vlc_path = value;
        }
        if let Some(value) = action.threads {
            self.settings.current.threads = value;
        }
        if let Some(value) = action.concurrency {
            self.settings.current.concurrency = value;
        }
        if let Some((value, origin)) = action.theme {
            self.settings.select_theme(ctx, &value, origin);
        }
        if let Some(value) = action.notice_period {
            self.settings.current.acervo_notice_period = value;
        }
        if let Some(value) = action.presence {
            self.settings.current.discord_presence = value;
        }
        if let Some(value) = action.presence_style {
            self.settings.current.discord_presence_style = value;
        }
        if let Some(value) = action.player {
            self.settings.current.player = value;
        }
        if action.cancel {
            self.settings.cancel(ctx);
        }
        if action.save {
            self.settings.save(ctx);
        }
        if action.close {
            self.settings.modal = None;
        }
    }

    /// Fundo escurecido, card, botão de fechar e o corpo do modal escolhido. Só lê estado e devolve
    /// o que os cliques pediram.
    fn modal_draw(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        full: Rect,
        modal: Modal,
    ) -> ModalAction {
        let mut action = ModalAction::default();
        p.rect_filled(full, CornerRadius::ZERO, OVERLAY());
        let card = modal_card(modal, full);
        draw_panel(p, card, RADIUS_CARD);

        let close_btn = Rect::from_min_size(
            pos2(card.right() - 48.0, card.top() + 16.0),
            vec2(32.0, 32.0),
        );
        if icon_button(
            ui,
            p,
            ButtonSpec {
                rect: close_btn,
                id: ui.scope_id().with("modal-close-x"),
                enabled: true,
                tooltip: "Fechar",
            },
            Icon::X,
            MUTED(),
        )
        .clicked()
        {
            action.cancel = true;
            return action;
        }

        match modal {
            Modal::Settings => self.settings_modal(ui, p, card, &mut action),
            Modal::About => self.about_modal(ui, p, card, &mut action),
        }

        action
    }

    /// Configurações, de cima para baixo, na ordem em que o formulário é preenchido.
    fn settings_modal(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        card: Rect,
        action: &mut ModalAction,
    ) {
        text(
            p,
            pos2(card.left() + PAD, card.top() + 20.0),
            "Configurações",
            font(20.0, 600),
            FOREGROUND(),
        );
        self.settings_footer(ui, p, card, action);

        // O corpo rola quando a janela é baixa demais; título e botões ficam fixos.
        let body = Rect::from_min_max(
            pos2(card.left(), card.top() + 56.0),
            pos2(card.right(), card.bottom() - 64.0),
        );
        let scroll_id = ui.scope_id().with("settings-scroll");
        let max_scroll = (card.top() + SETTINGS_BODY_END - body.bottom()).max(0.0);
        let wheel = ui.input(|i| i.smooth_scroll_delta.y);
        let scroll = (ui.data(|d| d.get_temp::<f32>(scroll_id)).unwrap_or(0.0) - wheel)
            .clamp(0.0, max_scroll);
        ui.data_mut(|d| d.insert_temp(scroll_id, scroll));
        let mut body_ui = ui.new_child(egui::UiBuilder::new().max_rect(body));
        body_ui.set_clip_rect(body.intersect(ui.clip_rect()));
        let ui = &mut body_ui;
        let p = &p.with_clip_rect(p.clip_rect().intersect(body));
        if max_scroll > 0.0 {
            let thumb = body.height() * body.height() / (body.height() + max_scroll);
            let top = body.top() + (body.height() - thumb) * scroll / max_scroll;
            p.rect_filled(
                Rect::from_min_size(pos2(card.right() - 10.0, top), vec2(4.0, thumb)),
                CornerRadius::same(2),
                BORDER(),
            );
        }
        let card = card.translate(vec2(0.0, -scroll));

        let mut y = card.top() + 64.0;
        y = self.settings_dest(ui, p, card, y, action);
        y = self.settings_layout(ui, p, card, y, action);
        y = self.settings_limits(ui, p, card, y, action);
        y = self.settings_themes(ui, p, card, y, action);
        y = self.settings_notice(ui, p, card, y, action);
        y = self.settings_presence(ui, p, card, y, action);
        y = self.settings_player(ui, p, card, y, action);
        let y = self.settings_paths(ui, p, card, y, action);

        if let Some(err) = &self.settings.error {
            text(
                p,
                pos2(card.left() + PAD, y),
                &truncate(err, 60),
                font(12.0, 400),
                DESTRUCTIVE(),
            );
        }
    }

    /// Cancelar e Salvar, presos ao pé do card.
    fn settings_footer(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        card: Rect,
        action: &mut ModalAction,
    ) {
        let cancel_btn = Rect::from_min_size(
            pos2(card.right() - 236.0, card.bottom() - MODAL_FOOTER),
            vec2(MODAL_BTN_W, MODAL_BTN_H),
        );
        if secondary_button(
            ui,
            p,
            ButtonSpec {
                rect: cancel_btn,
                id: ui.scope_id().with("settings-cancel"),
                enabled: true,
                tooltip: "Descartar",
            },
            "Cancelar",
        )
        .clicked()
        {
            action.cancel = true;
        }
        let save_btn = Rect::from_min_size(
            pos2(card.right() - 124.0, card.bottom() - MODAL_FOOTER),
            vec2(MODAL_BTN_W, MODAL_BTN_H),
        );
        if primary_button(
            ui,
            p,
            ButtonSpec {
                rect: save_btn,
                id: ui.scope_id().with("settings-save"),
                enabled: true,
                tooltip: "Salvar preferências",
            },
            "Salvar",
        )
        .clicked()
        {
            action.save = true;
        }
    }

    /// Onde os downloads vão parar.
    fn settings_dest(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        card: Rect,
        y: f32,
        action: &mut ModalAction,
    ) -> f32 {
        text(
            p,
            pos2(card.left() + PAD, y),
            "Destino dos downloads",
            font(13.0, 500),
            FOREGROUND(),
        );
        let r = Rect::from_min_size(
            pos2(card.left() + PAD, y + MODAL_LABEL_GAP),
            vec2(card.width() - PAD * 2.0, FIELD_H),
        );
        // O campo desenha o texto que está digitando; quem guarda é o apply.
        let mut dir = self.settings.current.download_dir.clone();
        field_box(ui, p, r, &mut dir, 13.0, vec2(10.0, 7.0));
        if dir != self.settings.current.download_dir {
            action.download_dir = Some(dir);
        }
        y + 74.0
    }

    /// Quantas pastas cada download cria dentro do destino.
    fn settings_layout(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        card: Rect,
        y: f32,
        action: &mut ModalAction,
    ) -> f32 {
        text(
            p,
            pos2(card.left() + PAD, y),
            "Organização dos downloads",
            font(13.0, 500),
            FOREGROUND(),
        );
        let lw = three_cols(card);
        for (i, (label, value, tip)) in [
            ("Pasta do anime", "anime", "Naruto/01.mkv"),
            (
                "Como no acervo",
                "acervo",
                "Naruto/Temporada 1/[Grupo] Naruto/01.mkv",
            ),
            (
                "Sem pasta",
                "flat",
                "01.mkv solto no destino; pasta baixada inteira mantém as subpastas",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect::from_min_size(
                pos2(
                    card.left() + PAD + i as f32 * (lw + 10.0),
                    y + MODAL_LABEL_GAP,
                ),
                vec2(lw, CHIP_H),
            );
            let active = self.settings.current.download_layout == value;
            let id = ui.scope_id().with(("download-layout", value));
            if chip(
                ui,
                p,
                ChipSpec {
                    rect: r,
                    id,
                    label,
                    active,
                    size: 12.0,
                },
            )
            .on_hover_text(tip)
            .clicked()
            {
                action.download_layout = Some(value.to_owned());
            }
        }
        y + 66.0
    }

    /// Threads por arquivo e downloads simultâneos, com menos e mais em cada um.
    fn settings_limits(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        card: Rect,
        y: f32,
        action: &mut ModalAction,
    ) -> f32 {
        let col_w = two_cols(card);
        for (i, (label, value, min, slot)) in [
            (
                "Threads por arquivo",
                self.settings.current.threads,
                1u32,
                &mut action.threads,
            ),
            (
                "Downloads simultâneos",
                self.settings.current.concurrency,
                1u32,
                &mut action.concurrency,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let x = card.left() + PAD + i as f32 * (col_w + 12.0);
            text(p, pos2(x, y), label, font(13.0, 500), FOREGROUND());
            let box_r = Rect::from_min_size(pos2(x, y + MODAL_LABEL_GAP), vec2(col_w, FIELD_H));
            p.rect_filled(box_r, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
            p.rect_stroke(
                box_r,
                CornerRadius::same(RADIUS_CONTROL),
                Stroke::new(1.0, BORDER_HALF()),
                StrokeKind::Inside,
            );
            text(
                p,
                pos2(box_r.left() + 12.0, box_r.center().y - 9.0),
                &value.to_string(),
                font(14.0, 500),
                FOREGROUND(),
            );
            let minus = Rect::from_min_size(
                pos2(box_r.right() - 64.0, box_r.top() + 4.0),
                vec2(28.0, 28.0),
            );
            let plus = Rect::from_min_size(
                pos2(box_r.right() - 34.0, box_r.top() + 4.0),
                vec2(28.0, 28.0),
            );
            for (rect, sym, delta) in [(minus, "-", -1i32), (plus, "+", 1)] {
                let resp = ui.interact(rect, ui.scope_id().with(("step", i, sym)), Sense::click());
                if resp.hovered() {
                    p.rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), SURFACE_ELEVATED());
                }
                let sw = text_width_p(p, sym, font(14.0, 600));
                text(
                    p,
                    pos2(rect.center().x - sw / 2.0, rect.center().y - 9.0),
                    sym,
                    font(14.0, 600),
                    FOREGROUND(),
                );
                if resp.clicked() {
                    *slot = Some((value as i32 + delta).clamp(min as i32, 4) as u32);
                }
            }
        }
        y + 70.0
    }

    /// Tema: os dois padrão e as duas variantes da Galeria TWICE.
    fn settings_themes(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        card: Rect,
        y: f32,
        action: &mut ModalAction,
    ) -> f32 {
        text(
            p,
            pos2(card.left() + PAD, y),
            "Tema",
            font(13.0, 500),
            FOREGROUND(),
        );
        let themes = [
            ("Escuro", "dark"),
            ("Claro", "light"),
            ("TWICE", "twice"),
            ("TWICE escuro", "twice-dark"),
        ];
        let pw = (card.width() - PAD * 2.0 + 10.0) / themes.len() as f32 - 10.0;
        for (i, (label, value)) in themes.into_iter().enumerate() {
            let r = Rect::from_min_size(
                pos2(
                    card.left() + PAD + i as f32 * (pw + 10.0),
                    y + MODAL_LABEL_GAP,
                ),
                vec2(pw, CHIP_H),
            );
            let active = self.settings.current.theme == value;
            let resp = ui.interact(r, ui.scope_id().with(("theme", value)), Sense::click());
            let rad = if theme::is_twice() {
                17
            } else {
                RADIUS_CONTROL
            };
            if active {
                p.rect_filled(r, CornerRadius::same(rad), PRIMARY());
                if theme::is_twice() {
                    p.rect_stroke(
                        r,
                        CornerRadius::same(rad),
                        Stroke::new(2.0, BORDER()),
                        StrokeKind::Inside,
                    );
                }
            } else {
                p.rect_filled(
                    r,
                    CornerRadius::same(rad),
                    if theme::is_twice() {
                        SURFACE()
                    } else {
                        SECONDARY_HALF()
                    },
                );
                p.rect_stroke(
                    r,
                    CornerRadius::same(rad),
                    Stroke::new(
                        if theme::is_twice() { 2.0 } else { 1.0 },
                        if theme::is_twice() {
                            BORDER()
                        } else {
                            BORDER_HALF()
                        },
                    ),
                    StrokeKind::Inside,
                );
            }
            let tw = text_width_p(p, label, font(13.0, 500));
            text(
                p,
                pos2(r.center().x - tw / 2.0, r.center().y - 9.0),
                label,
                font(13.0, 500),
                if active { WHITE() } else { FOREGROUND() },
            );
            if resp.clicked() {
                action.theme = Some((
                    value.to_owned(),
                    resp.interact_pointer_pos().unwrap_or(r.center()),
                ));
            }
        }
        y + 66.0
    }

    /// De quanto em quanto tempo o aviso para abrir o acervo volta.
    fn settings_notice(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        card: Rect,
        y: f32,
        action: &mut ModalAction,
    ) -> f32 {
        text(
            p,
            pos2(card.left() + PAD, y),
            "Aviso do acervo",
            font(13.0, 500),
            FOREGROUND(),
        );
        let nw = three_cols(card);
        for (i, (label, value)) in [
            ("1 semana", "week"),
            ("2 semanas", "fortnight"),
            ("1 mês", "month"),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect::from_min_size(
                pos2(
                    card.left() + PAD + i as f32 * (nw + 10.0),
                    y + MODAL_LABEL_GAP,
                ),
                vec2(nw, CHIP_H),
            );
            let active = self.settings.current.acervo_notice_period == value;
            let id = ui.scope_id().with(("acervo-notice", value));
            if chip(
                ui,
                p,
                ChipSpec {
                    rect: r,
                    id,
                    label,
                    active,
                    size: 12.0,
                },
            )
            .clicked()
            {
                action.notice_period = Some(value.to_owned());
            }
        }
        y + 66.0
    }

    /// Discord Rich Presence (ligado por padrão) e o estilo do cartão.
    fn settings_presence(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        card: Rect,
        y: f32,
        action: &mut ModalAction,
    ) -> f32 {
        let col_w = two_cols(card);
        text(
            p,
            pos2(card.left() + PAD, y),
            "Discord Rich Presence",
            font(13.0, 500),
            FOREGROUND(),
        );
        for (i, (label, value)) in [("Ligado", true), ("Desligado", false)]
            .into_iter()
            .enumerate()
        {
            let r = Rect::from_min_size(
                pos2(
                    card.left() + PAD + i as f32 * (col_w + 12.0),
                    y + MODAL_LABEL_GAP,
                ),
                vec2(col_w, CHIP_H),
            );
            let active = self.settings.current.discord_presence == value;
            let id = ui.scope_id().with(("discord-rpc", value));
            if chip(
                ui,
                p,
                ChipSpec {
                    rect: r,
                    id,
                    label,
                    active,
                    size: 13.0,
                },
            )
            .clicked()
            {
                action.presence = Some(value);
            }
        }
        // Com a marca do AniGUI ou só o que está tocando.
        for (i, (label, value)) in [("AniGUI", "app"), ("Genérico", "generico")]
            .into_iter()
            .enumerate()
        {
            let r = Rect::from_min_size(
                pos2(card.left() + PAD + i as f32 * (col_w + 12.0), y + 60.0),
                vec2(col_w, CHIP_H),
            );
            let active = self.settings.current.discord_presence_style == value;
            let id = ui.scope_id().with(("discord-style", value));
            if chip(
                ui,
                p,
                ChipSpec {
                    rect: r,
                    id,
                    label,
                    active,
                    size: 13.0,
                },
            )
            .clicked()
            {
                action.presence_style = Some(value.to_owned());
            }
        }
        y + 106.0
    }

    /// Player: embutido (libmpv) ou executáveis externos.
    fn settings_player(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        card: Rect,
        y: f32,
        action: &mut ModalAction,
    ) -> f32 {
        text(
            p,
            pos2(card.left() + PAD, y),
            "Player",
            font(13.0, 500),
            FOREGROUND(),
        );
        let pw = three_cols(card);
        for (i, (label, value)) in [
            ("Embutido", "embedded"),
            ("MPV externo", "mpv"),
            ("VLC", "vlc"),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect::from_min_size(
                pos2(
                    card.left() + PAD + i as f32 * (pw + 10.0),
                    y + MODAL_LABEL_GAP,
                ),
                vec2(pw, CHIP_H),
            );
            let active = self.settings.current.player == value;
            let id = ui.scope_id().with(("player", value));
            if chip(
                ui,
                p,
                ChipSpec {
                    rect: r,
                    id,
                    label,
                    active,
                    size: 12.0,
                },
            )
            .clicked()
            {
                action.player = Some(value.to_owned());
            }
        }
        y + 66.0
    }

    /// Caminhos dos executáveis externos (vazio = procurar no PATH).
    fn settings_paths(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        card: Rect,
        y: f32,
        action: &mut ModalAction,
    ) -> f32 {
        let col_w = two_cols(card);
        for (i, (label, value, slot)) in [
            (
                "Executável do MPV (vazio = PATH)",
                self.settings.current.mpv_path.clone(),
                &mut action.mpv_path,
            ),
            (
                "Executável do VLC (vazio = padrão)",
                self.settings.current.vlc_path.clone(),
                &mut action.vlc_path,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let x = card.left() + PAD + i as f32 * (col_w + 12.0);
            text(p, pos2(x, y), label, font(11.0, 500), MUTED());
            let r = Rect::from_min_size(pos2(x, y + 18.0), vec2(col_w, CHIP_H));
            let original = value.clone();
            let mut buf = value;
            field_box(ui, p, r, &mut buf, 12.0, vec2(8.0, 6.0));
            if buf != original {
                *slot = Some(buf);
            }
        }
        y + 62.0
    }

    /// Sobre: marca, versão, créditos e a assinatura do Anitsu Cloud.
    fn about_modal(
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
        assert!(
            modal_card(Modal::About, janela).height()
                < modal_card(Modal::Settings, janela).height()
        );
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
