//! Modais do app: configurações (tema, presença, aviso do acervo, player, caminhos) e sobre
//! (créditos e versão). O estado que eles editam mora em `SettingsState` (`state`).

use crate::app::App;
use crate::settings::state::Modal;
use crate::ui::icons::Icon;
use crate::ui::kit::{ButtonSpec, draw_panel, icon_button};
use crate::ui::theme::{MUTED, OVERLAY, RADIUS_CARD};
use eframe::egui;
use eframe::egui::{CornerRadius, Pos2, Rect, pos2, vec2};

/// Largura do card dos modais, antes do piso que o tamanho da janela impõe.
const MODAL_W: f32 = 520.0;
/// Altura de cada modal, também com piso pela janela.
const SETTINGS_H: f32 = 814.0;
const ABOUT_H: f32 = 470.0;
/// Margem interna do card: onde o texto encosta e quanto sobra para os campos.
pub(crate) const PAD: f32 = 24.0;
/// Largura e altura dos botões do pé do modal: Cancelar, Salvar e Fechar. A altura é a mesma
/// dos campos.
pub(crate) const MODAL_BTN_W: f32 = 100.0;
pub(crate) const MODAL_BTN_H: f32 = 36.0;

/// O que o modal pediu, para aplicar depois de desenhar. Os campos de texto e os chips devolvem o
/// valor novo em vez de gravar em `settings.current`.
#[derive(Default)]
pub(crate) struct ModalAction {
    /// Texto novo de um campo, quando ele mudou.
    pub(crate) download_dir: Option<String>,
    pub(crate) download_layout: Option<String>,
    pub(crate) mpv_path: Option<String>,
    pub(crate) vlc_path: Option<String>,
    /// Threads por arquivo e downloads simultâneos, depois do menos e do mais.
    pub(crate) threads: Option<u32>,
    pub(crate) concurrency: Option<u32>,
    /// Tema escolhido e onde o clique caiu, para a transição sair do lugar certo.
    pub(crate) theme: Option<(String, Pos2)>,
    pub(crate) notice_period: Option<String>,
    pub(crate) presence: Option<bool>,
    pub(crate) presence_style: Option<String>,
    pub(crate) player: Option<String>,
    /// Clique em "Apagar meus dados".
    pub(crate) wipe: bool,
    /// Botões do pé e o X do canto.
    pub(crate) cancel: bool,
    pub(crate) save: bool,
    /// O "Fechar" do sobre, que só fecha o modal.
    pub(crate) close: bool,
}

/// Card do modal, centrado e encolhido para caber na janela.
pub(crate) fn modal_card(modal: Modal, full: Rect) -> Rect {
    let w = MODAL_W.min(full.width() - 32.0);
    let h = match modal {
        Modal::Settings => SETTINGS_H,
        Modal::About => ABOUT_H,
    }
    .min(full.height() - 40.0);
    Rect::from_center_size(full.center(), vec2(w, h))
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
        if action.wipe {
            if self.settings.confirm_wipe {
                self.downloads.stop_all();
                crate::platform::wipe::request();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                self.settings.confirm_wipe = true;
            }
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
}

#[cfg(test)]
mod tests;
