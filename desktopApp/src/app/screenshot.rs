//! Capturas automáticas das imagens do README, comandadas por `ANIGUI_SHOT_*`.

use crate::app::App;
use crate::library::explorer::state::View;
use crate::settings::state::Modal;
use eframe::egui;

impl App {
    /// Tela inicial forçada por `ANIGUI_SHOT_STATE`.
    pub(crate) fn shot_state(&mut self, ctx: &egui::Context) {
        match std::env::var("ANIGUI_SHOT_STATE").as_deref() {
            Ok("list") => self.explorer.view = View::List,
            Ok("catalog") => {
                self.catalog.catalog_mode = true;
                self.playlists.active = None;
                self.catalog.load_catalog(ctx);
            }
            Ok("mangas") => {
                self.catalog.mangas_mode = true;
                self.catalog.catalog_mode = false;
                self.playlists.active = None;
                if let Ok(q) = std::env::var("ANIGUI_SHOT_QUERY") {
                    self.catalog.query = q;
                }
                self.catalog.load_mangas(ctx);
            }
            Ok("playlist") => {
                self.catalog.catalog_mode = false;
                self.playlists.active = self.playlists.store.playlists.first().map(|p| p.id);
            }
            Ok("search") => {
                self.catalog.query =
                    std::env::var("ANIGUI_SHOT_QUERY").unwrap_or_else(|_| "re:zero".to_owned());
                self.catalog.search_page = true;
                self.explorer.scroll = 0.0;
            }
            Ok("settings") => {
                self.settings.backup = Some(self.settings.current.clone());
                self.settings.modal = Some(Modal::Settings);
            }
            Ok("about") => self.settings.modal = Some(Modal::About),
            _ => {}
        }
    }

    /// Conta os quadros de `--smoke`, dispara a captura na hora marcada e fecha a janela no fim.
    pub(crate) fn capture(&mut self, ui: &mut egui::Ui) {
        if let Some(left) = self.frames_left.as_mut() {
            let shot_at = std::env::var("ANIGUI_SHOT_AT")
                .ok()
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(if self.demo { 120 } else { 240 });
            // Posição fixa no vídeo para a captura do player: quarenta quadros antes do disparo, para
            // a imagem cair no instante pedido sem depender de quanto o mpv andou até ali.
            if let Ok(secs) =
                std::env::var("ANIGUI_SHOT_SEEK").map(|v| v.parse::<f64>().unwrap_or(0.0))
                && *left == shot_at + 40
                && let Some(jogador) = &self.player.mpv
                && let Ok(p) = jogador.lock()
            {
                p.seek_exact(secs);
                // Congela no instante: com o vídeo correndo, o quadro da captura anda junto. A
                // imagem de documentação abre mão do congelamento (`ANIGUI_SHOT_PLAY=1`) para sair
                // com o player tocando, e não com o botão de play.
                if std::env::var_os("ANIGUI_SHOT_PLAY").is_none() {
                    p.set_pause(true);
                }
            }
            if *left == shot_at && !self.screenshot_sent {
                self.screenshot_sent = true;
                if std::env::var_os("ANIGUI_SCREENSHOT").is_some() {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Screenshot(
                            egui::ScreenshotCallback::new(|img| save_png(&img)),
                        ));
                }
            }
            if *left == 0 {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                *left -= 1;
                ui.ctx().request_repaint();
            }
        }
    }
}

/// Grava a captura no caminho de `ANIGUI_SCREENSHOT`.
fn save_png(img: &egui::ColorImage) {
    let Some(path) = std::env::var_os("ANIGUI_SCREENSHOT") else {
        return;
    };
    let mut rgba = Vec::with_capacity(img.width() * img.height() * 4);
    for px in &img.pixels {
        rgba.extend_from_slice(&px.to_array());
    }
    let (w, h) = (img.width() as u32, img.height() as u32);
    if let Err(e) = image::save_buffer(&path, &rgba, w, h, image::ExtendedColorType::Rgba8) {
        eprintln!("screenshot falhou: {e}");
    }
}
