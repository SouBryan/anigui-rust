//! Estado das preferências na tela: o salvo, o que está sendo editado e o modal aberto.

use crate::settings::model::{Settings, save};
use crate::ui::{theme, transition};
use eframe::egui;
use eframe::egui::Pos2;

/// Estado das preferências: o que está salvo, o que o formulário está editando, o modal aberto
/// (configurações ou sobre) e a transição de tema que o modal dispara na hora.
pub(crate) struct SettingsState {
    pub(crate) current: Settings,
    /// Cópia do salvo quando o modal abriu: é para ela que o cancelar volta.
    pub(crate) backup: Option<Settings>,
    pub(crate) transition: transition::Transition,
    pub(crate) error: Option<String>,
    pub(crate) modal: Option<Modal>,
    /// "Apagar meus dados" já foi clicado uma vez e espera a confirmação.
    pub(crate) confirm_wipe: bool,
}

impl SettingsState {
    pub(crate) fn new(current: Settings) -> Self {
        Self {
            current,
            backup: None,
            transition: Default::default(),
            error: None,
            modal: None,
            confirm_wipe: false,
        }
    }

    /// Grava as preferências editadas, aplica o tema e fecha a janela. Falha fica em `error`.
    pub(crate) fn save(&mut self, ctx: &egui::Context) {
        let clamped = self.current.clone().clamped();
        if let Err(e) = std::fs::create_dir_all(&clamped.download_dir) {
            self.error = Some(format!("destino inválido: {e}"));
            return;
        }
        match save(&clamped) {
            Ok(()) => {
                theme::set_mode(theme::Mode::parse(&clamped.theme));
                ctx.set_visuals(theme::visuals());
                self.current = clamped;
                self.backup = None;
                self.error = None;
                self.modal = None;
                self.confirm_wipe = false;
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Cancelar: volta tudo o que estava salvo, tema incluído, e fecha o modal.
    pub(crate) fn cancel(&mut self, ctx: &egui::Context) {
        if let Some(backup) = self.backup.take() {
            // A troca pendente seria aplicada logo depois, por cima do tema que volta aqui.
            let trocou_tema = self.transition.discard() || backup.theme != self.current.theme;
            self.current = backup;
            if trocou_tema {
                theme::set_mode(theme::Mode::parse(&self.current.theme));
                ctx.set_visuals(theme::visuals());
            }
        }
        self.error = None;
        self.modal = None;
        self.confirm_wipe = false;
    }

    /// O tema é o único campo que se aplica na hora; os outros continuam rascunho até o salvar.
    /// Nada é gravado aqui: quem grava é o `save`, então o cancelar desfaz a troca.
    pub(crate) fn select_theme(&mut self, ctx: &egui::Context, value: &str, origin: Pos2) {
        if self.current.theme == value {
            return;
        }
        self.current.theme = value.to_owned();
        self.transition
            .start(ctx, origin, theme::Mode::parse(value));
    }
}

/// Janela aberta por cima do app.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Modal {
    Settings,
    About,
}

#[cfg(test)]
mod tests;
