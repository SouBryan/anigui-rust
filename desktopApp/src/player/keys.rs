//! Atalhos de teclado do player.

use crate::app::App;
use crate::player::state;
use eframe::egui;

impl App {
    /// Teclado do player: espaço, setas, Esc, F, M e o volume que sobe segurando a seta.
    pub(crate) fn player_keys(
        &mut self,
        ui: &mut egui::Ui,
        player: &state::SharedPlayer,
        fullscreen: bool,
        now: f64,
    ) {
        let (space, left, right, esc, f, m) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Space),
                i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
                i.key_pressed(egui::Key::Escape),
                i.key_pressed(egui::Key::F),
                i.key_pressed(egui::Key::M),
            )
        });
        if let Ok(pl) = player.lock() {
            if space {
                pl.toggle_pause();
            }
            if left {
                pl.skip(-10.0);
            }
            if right {
                pl.skip(10.0);
            }
            if m {
                pl.toggle_mute();
            }
        }
        if f {
            self.player.set_fullscreen(ui.ctx(), !fullscreen);
        }
        if esc && fullscreen {
            self.player.set_fullscreen(ui.ctx(), false);
        }
        // Volume pelas setas: toque = 5%; segurando mais de 1 s, 10% a cada 0,25 s.
        let (up_pressed, down_pressed, up_held, down_held) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::ArrowDown),
                i.key_down(egui::Key::ArrowUp),
                i.key_down(egui::Key::ArrowDown),
            )
        });
        let dir = if up_pressed {
            1.0
        } else if down_pressed {
            -1.0
        } else {
            0.0
        };
        let held = if self.player.vol_keys.dir > 0.0 {
            up_held
        } else {
            down_held
        };
        let current = player.lock().map(|p| p.volume()).unwrap_or(70.0);
        if let Some(v) = self.player.vol_keys.step(dir, held, now, current) {
            self.apply_player_volume(&player, v, now);
        }
        if self.player.vol_keys.pressed_at > 0.0 {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(150));
        }
    }
}
