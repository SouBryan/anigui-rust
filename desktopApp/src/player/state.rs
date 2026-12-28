//! Estado do player na tela.

use crate::player::mpv::Player;
use crate::player::tracks::Chapter;
use eframe::egui;
use std::sync::{Arc, Mutex};

/// Açúcar para a UI: mantém o player compartilhado com o PaintCallback.
pub(crate) type SharedPlayer = Arc<Mutex<Player>>;

/// Estado do player embutido: o handle do mpv, o que está tocando e o que a interface mostra.
pub(crate) struct PlayerState {
    pub(crate) mpv: Option<SharedPlayer>,
    pub(crate) title: String,
    pub(crate) remote: Option<String>,
    pub(crate) error: Option<String>,
    pub(crate) hidden: bool,
    pub(crate) fullscreen: bool,
    /// Instante do último movimento do mouse: é o que faz os controles aparecerem e sumirem.
    pub(crate) controls_at: f64,
    pub(crate) volume_drag: bool,
    pub(crate) volume_at: f64,
    pub(crate) volume_hint_at: f64,
    pub(crate) vol_keys: crate::player::volume::VolumeKeys,
    /// O que está tocando é só áudio (tem volume próprio nas configurações).
    pub(crate) audio: bool,
    pub(crate) sub_pos: f64,
    pub(crate) chapters: Vec<Chapter>,
    /// Para qual arquivo e com que duração as trilhas foram lidas.
    pub(crate) chapters_for: (String, f64),
    pub(crate) video_aspect: f64,
    /// Menu de trilhas aberto, se algum.
    pub(crate) track_menu: Option<String>,
    /// Proxy local que injeta o Cookie da sessão nos pedidos do mpv.
    pub(crate) proxy: Option<crate::player::proxy::ProxyHandle>,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            mpv: None,
            title: String::new(),
            remote: None,
            error: None,
            hidden: true,
            fullscreen: false,
            controls_at: 0.0,
            volume_drag: false,
            volume_at: 0.0,
            volume_hint_at: 0.0,
            vol_keys: crate::player::volume::VolumeKeys::default(),
            audio: false,
            sub_pos: 100.0,
            chapters: Vec::new(),
            chapters_for: (String::new(), 0.0),
            video_aspect: 16.0 / 9.0,
            track_menu: None,
            proxy: None,
        }
    }
}

impl PlayerState {
    /// Entra ou sai da tela cheia.
    pub(crate) fn set_fullscreen(&mut self, ctx: &egui::Context, on: bool) {
        self.fullscreen = on;
        self.controls_at = ctx.input(|i| i.time);
        self.track_menu = None;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
        // No Windows, a janela OpenGL que cobre o monitor exatamente sai da composição e vai direto para
        // a tela, e o monitor pisca preto nessa troca. Um pixel a mais na altura, que cai fora da tela,
        // evita a troca.
        #[cfg(target_os = "windows")]
        if on && let Some(monitor) = ctx.input(|i| i.viewport().monitor_size) {
            let pixel = 1.0 / ctx.pixels_per_point();
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(
                monitor + egui::vec2(0.0, pixel),
            ));
        }
    }

    /// Fecha: sai do fullscreen e para o mpv (`stop` descarrega o arquivo, então o vídeo não
    /// continua carregando em fundo com o card escondido).
    pub(crate) fn close(&mut self, ctx: &egui::Context) {
        if self.fullscreen {
            self.set_fullscreen(ctx, false);
        }
        if let Some(handle) = &self.mpv
            && let Ok(pl) = handle.lock()
        {
            pl.stop();
        }
        self.hidden = true;
        self.track_menu = None;
    }
}

#[cfg(test)]
mod tests;
