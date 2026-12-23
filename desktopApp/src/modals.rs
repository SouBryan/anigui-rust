//! Modais do app: configurações (tema, presença, aviso do acervo, player, caminhos) e sobre
//! (créditos e versão). Os campos que eles editam continuam em `settings.rs` e `main.rs`.

use super::*;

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

    pub(crate) fn other_modal(&mut self, ui: &mut egui::Ui, p: &egui::Painter, full: Rect, modal: Modal) {
        p.rect_filled(full, CornerRadius::ZERO, OVERLAY());
        let w = 520.0_f32.min(full.width() - 32.0);
        let h = match modal {
            Modal::Settings => 692.0_f32.min(full.height() - 40.0),
            Modal::About => 470.0_f32.min(full.height() - 40.0),
        };
        let card = Rect::from_center_size(full.center(), vec2(w, h));
        draw_panel(p, card, RADIUS_CARD);

        let close_btn = Rect::from_min_size(pos2(card.right() - 48.0, card.top() + 16.0), vec2(32.0, 32.0));
        if icon_button(ui, p, close_btn, ui.scope_id().with("modal-close-x"), Icon::X, MUTED(), true, "Fechar").clicked() {
            self.close_modal();
            return;
        }

        match modal {
            Modal::Settings => {
                text(p, pos2(card.left() + 24.0, card.top() + 20.0), "Configurações", font(20.0, 600), FOREGROUND());
                let mut y = card.top() + 64.0;

                text(p, pos2(card.left() + 24.0, y), "Destino dos downloads", font(13.0, 500), FOREGROUND());
                y += 22.0;
                let dest_box = Rect::from_min_size(pos2(card.left() + 24.0, y), vec2(card.width() - 48.0, 36.0));
                p.rect_filled(dest_box, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
                p.rect_stroke(dest_box, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, BORDER_HALF()), StrokeKind::Inside);
                ui.put(
                    dest_box.shrink2(vec2(10.0, 7.0)),
                    egui::TextEdit::singleline(&mut self.settings.download_dir)
                        .frame(egui::Frame::NONE)
                        .font(font(13.0, 400))
                        .text_color(FOREGROUND())
                        .align(egui::Align2::LEFT_CENTER),
                );
                y += 52.0;

                let col_w = (card.width() - 60.0) / 2.0;
                for (i, (label, value, min)) in [
                    ("Threads por arquivo", &mut self.settings.threads, 1u32),
                    ("Downloads simultâneos", &mut self.settings.concurrency, 1u32),
                ]
                .into_iter()
                .enumerate()
                {
                    let x = card.left() + 24.0 + i as f32 * (col_w + 12.0);
                    text(p, pos2(x, y), label, font(13.0, 500), FOREGROUND());
                    let box_r = Rect::from_min_size(pos2(x, y + 22.0), vec2(col_w, 36.0));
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
                y += 70.0;

                // Temas padrão e variantes da Galeria TWICE.
                text(p, pos2(card.left() + 24.0, y), "Tema", font(13.0, 500), FOREGROUND());
                let theme_w = (card.width() - 60.0) / 2.0;
                let themes = [
                    ("Escuro", "dark"),
                    ("Claro", "light"),
                    ("TWICE", "twice"),
                    ("TWICE escuro", "twice-dark"),
                ];
                let pw = (card.width() - 48.0 + 10.0) / themes.len() as f32 - 10.0;
                for (i, (label, value)) in themes.into_iter().enumerate() {
                    let r = Rect::from_min_size(pos2(card.left() + 24.0 + i as f32 * (pw + 10.0), y + 22.0), vec2(pw, 34.0));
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
                y += 66.0;

                // De quanto em quanto tempo o aviso para abrir o acervo volta.
                text(p, pos2(card.left() + 24.0, y), "Aviso do acervo", font(13.0, 500), FOREGROUND());
                let nw = (card.width() - 68.0) / 3.0;
                for (i, (label, value)) in
                    [("1 semana", "week"), ("2 semanas", "fortnight"), ("1 mês", "month")].into_iter().enumerate()
                {
                    let r = Rect::from_min_size(pos2(card.left() + 24.0 + i as f32 * (nw + 10.0), y + 22.0), vec2(nw, 34.0));
                    let active = self.settings.acervo_notice_period == value;
                    let resp = ui.interact(r, ui.scope_id().with(("acervo-notice", value)), Sense::click());
                    if active {
                        p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), PRIMARY());
                    } else {
                        p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
                        p.rect_stroke(r, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, BORDER_HALF()), StrokeKind::Inside);
                    }
                    let tw = text_width_p(p, label, font(12.0, 500));
                    text(p, pos2(r.center().x - tw / 2.0, r.center().y - 8.0), label, font(12.0, 500), if active { WHITE() } else { FOREGROUND() });
                    if resp.clicked() {
                        self.settings.acervo_notice_period = value.to_owned();
                    }
                }
                y += 66.0;

                // Discord Rich Presence (ligado por padrão).
                text(p, pos2(card.left() + 24.0, y), "Discord Rich Presence", font(13.0, 500), FOREGROUND());
                for (i, (label, value)) in [("Ligado", true), ("Desligado", false)].into_iter().enumerate() {
                    let r = Rect::from_min_size(pos2(card.left() + 24.0 + i as f32 * (theme_w + 12.0), y + 22.0), vec2(theme_w, 34.0));
                    let active = self.settings.discord_presence == value;
                    let resp = ui.interact(r, ui.scope_id().with(("discord-rpc", value)), Sense::click());
                    if active {
                        p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), PRIMARY());
                    } else {
                        p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
                        p.rect_stroke(r, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, BORDER_HALF()), StrokeKind::Inside);
                    }
                    let tw = text_width_p(p, label, font(13.0, 500));
                    text(p, pos2(r.center().x - tw / 2.0, r.center().y - 9.0), label, font(13.0, 500), if active { WHITE() } else { FOREGROUND() });
                    if resp.clicked() {
                        self.settings.discord_presence = value;
                    }
                }
                y += 46.0;

                // Estilo do cartão: com a marca do AniGUI ou só o que está tocando.
                for (i, (label, value)) in [("AniGUI", "app"), ("Genérico", "generico")].into_iter().enumerate() {
                    let r = Rect::from_min_size(pos2(card.left() + 24.0 + i as f32 * (theme_w + 12.0), y + 14.0), vec2(theme_w, 34.0));
                    let active = self.settings.discord_presence_style == value;
                    let resp = ui.interact(r, ui.scope_id().with(("discord-style", value)), Sense::click());
                    if active {
                        p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), PRIMARY());
                    } else {
                        p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
                        p.rect_stroke(r, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, BORDER_HALF()), StrokeKind::Inside);
                    }
                    let tw = text_width_p(p, label, font(13.0, 500));
                    text(p, pos2(r.center().x - tw / 2.0, r.center().y - 9.0), label, font(13.0, 500), if active { WHITE() } else { FOREGROUND() });
                    if resp.clicked() {
                        self.settings.discord_presence_style = value.to_owned();
                    }
                }
                y += 60.0;

                // Player: embutido (libmpv) ou executáveis externos.
                text(p, pos2(card.left() + 24.0, y), "Player", font(13.0, 500), FOREGROUND());
                let pw = (card.width() - 68.0) / 3.0;
                for (i, (label, value)) in [("Embutido", "embedded"), ("MPV externo", "mpv"), ("VLC", "vlc")].into_iter().enumerate() {
                    let r = Rect::from_min_size(pos2(card.left() + 24.0 + i as f32 * (pw + 10.0), y + 22.0), vec2(pw, 34.0));
                    let active = self.settings.player == value;
                    let resp = ui.interact(r, ui.scope_id().with(("player", value)), Sense::click());
                    if active {
                        p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), PRIMARY());
                    } else {
                        p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
                        p.rect_stroke(r, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, BORDER_HALF()), StrokeKind::Inside);
                    }
                    let tw = text_width_p(p, label, font(12.0, 500));
                    text(p, pos2(r.center().x - tw / 2.0, r.center().y - 8.0), label, font(12.0, 500), if active { WHITE() } else { FOREGROUND() });
                    if resp.clicked() {
                        self.settings.player = value.to_owned();
                    }
                }
                y += 66.0;

                // Caminhos dos executáveis externos (vazio = procurar no PATH).
                for (i, (label, value)) in [
                    ("Executável do MPV (vazio = PATH)", &mut self.settings.mpv_path),
                    ("Executável do VLC (vazio = padrão)", &mut self.settings.vlc_path),
                ]
                .into_iter()
                .enumerate()
                {
                    let x = card.left() + 24.0 + i as f32 * (theme_w + 12.0);
                    text(p, pos2(x, y), label, font(11.0, 500), MUTED());
                    let r = Rect::from_min_size(pos2(x, y + 18.0), vec2(theme_w, 34.0));
                    p.rect_filled(r, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
                    p.rect_stroke(r, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, BORDER_HALF()), StrokeKind::Inside);
                    ui.put(
                        r.shrink2(vec2(8.0, 6.0)),
                        egui::TextEdit::singleline(value)
                            .frame(egui::Frame::NONE)
                            .font(font(12.0, 400))
                            .text_color(FOREGROUND())
                            .align(egui::Align2::LEFT_CENTER),
                    );
                }
                y += 62.0;

                if let Some(err) = &self.settings_error {
                    text(p, pos2(card.left() + 24.0, y), &truncate(err, 60), font(12.0, 400), DESTRUCTIVE());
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
            Modal::About => {
                let mut bx = card.left() + 24.0;
                bx += text(p, pos2(bx, card.top() + 20.0), "Ani", font(22.0, 700), FOREGROUND());
                text(p, pos2(bx, card.top() + 20.0), "GUI", font(22.0, 700), PRIMARY());
                text(p, pos2(card.left() + 24.0, card.top() + 50.0), &format!("v{}", env!("CARGO_PKG_VERSION")), font(12.0, 500), MUTED());

                let mut y = card.top() + 86.0;
                let width = card.width() - 48.0;
                text(p, pos2(card.left() + 24.0, y), "Créditos:", font(15.0, 700), FOREGROUND());
                y += 26.0;

                text(p, pos2(card.left() + 24.0, y), "AniGUI Legado:", font(13.0, 700), PRIMARY());
                y += 20.0;
                for line in [
                    "Mahakali — Primeira Ideia, Streaming e desenvolvimento das primeiras versões.",
                    "ViniciusXL & ZLKing — Sistema de busca, integração com a JikanAPI e renovação de sessão.",
                    "KingVegeta — Sistema de Login, Interface e Modo Catálogo.",
                ] {
                    y += paragraph(p, pos2(card.left() + 24.0, y), width, line, font(12.0, 400), FOREGROUND()) + 6.0;
                }
                y += 6.0;
                text(p, pos2(card.left() + 24.0, y), "AniGUI Rust:", font(13.0, 700), PRIMARY());
                y += 20.0;
                y += paragraph(
                    p,
                    pos2(card.left() + 24.0, y),
                    width,
                    "Bryan_ — Cliente nativo em Rust: login Discord, downloads paralelos com retomada, player libmpv embutido e players externos.",
                    font(12.0, 400),
                    FOREGROUND(),
                ) + 14.0;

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

                let ok_btn = Rect::from_min_size(pos2(card.right() - 124.0, card.bottom() - 56.0), vec2(100.0, 36.0));
                if primary_button(ui, p, ok_btn, ui.scope_id().with("about-ok"), "Fechar", true, "Fechar").clicked() {
                    self.modal = None;
                }
            }
        }
    }
}
