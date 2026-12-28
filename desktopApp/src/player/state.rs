//! Estado do player na tela.

use crate::player::mpv::Player;
use crate::player::tracks::Chapter;
use eframe::egui;
use std::sync::{Arc, Mutex};

/// Açúcar para a UI: mantém o player compartilhado com o PaintCallback.
pub type SharedPlayer = Arc<Mutex<Player>>;

/// Estado do player embutido: o handle do mpv, o que está tocando e o que a interface mostra.
pub struct PlayerState {
    pub mpv: Option<SharedPlayer>,
    pub title: String,
    pub remote: Option<String>,
    pub error: Option<String>,
    pub hidden: bool,
    pub fullscreen: bool,
    /// Instante do último movimento do mouse: é o que faz os controles aparecerem e sumirem.
    pub controls_at: f64,
    pub volume_drag: bool,
    pub volume_at: f64,
    pub volume_hint_at: f64,
    pub vol_keys: crate::player::volume::VolumeKeys,
    /// O que está tocando é só áudio (tem volume próprio nas configurações).
    pub audio: bool,
    pub sub_pos: f64,
    pub chapters: Vec<Chapter>,
    /// Para qual arquivo e com que duração as trilhas foram lidas.
    pub chapters_for: (String, f64),
    pub video_aspect: f64,
    /// Menu de trilhas aberto, se algum.
    pub track_menu: Option<String>,
    /// Proxy local que injeta o Cookie da sessão nos pedidos do mpv.
    pub proxy: Option<crate::player::proxy::ProxyHandle>,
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
    pub fn set_fullscreen(&mut self, ctx: &egui::Context, on: bool) {
        self.fullscreen = on;
        self.controls_at = ctx.input(|i| i.time);
        self.track_menu = None;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(on));
    }

    /// Fecha: sai do fullscreen e para o mpv (`stop` descarrega o arquivo, então o vídeo não
    /// continua carregando em fundo com o card escondido).
    pub fn close(&mut self, ctx: &egui::Context) {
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
