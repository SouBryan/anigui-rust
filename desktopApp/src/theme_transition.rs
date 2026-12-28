//! Revela o tema novo sob uma imagem temporária do quadro anterior.
use std::sync::{Arc, mpsc};

use eframe::egui::{self, Color32, Pos2, TextureHandle, pos2};

use crate::theme::{self, Mode};

#[derive(Default)]
pub struct Transition {
    pending: Option<Pending>,
    running: Option<Reveal>,
}

struct Pending {
    mode: Mode,
    origin: Pos2,
    requested: f64,
    receiver: mpsc::Receiver<Arc<egui::ColorImage>>,
}

struct Reveal {
    texture: TextureHandle,
    origin: Pos2,
    started: f64,
    dark: bool,
}

impl Transition {
    pub fn start(&mut self, ctx: &egui::Context, origin: Pos2, mode: Mode) {
        let (sender, receiver) = mpsc::channel();
        ctx.request_screenshot(move |image| {
            let _ = sender.send(image);
        });
        self.pending = Some(Pending {
            mode,
            origin,
            requested: ctx.input(|i| i.time),
            receiver,
        });
        ctx.request_repaint();
    }

    pub fn update(&mut self, ctx: &egui::Context, now: f64) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        let captured = pending.receiver.try_recv();
        if matches!(captured, Err(mpsc::TryRecvError::Empty)) && now - pending.requested < 0.15 {
            self.pending = Some(pending);
            ctx.request_repaint();
            return;
        }
        let Pending { mode, origin, .. } = pending;
        theme::set_mode(mode);
        ctx.set_visuals(theme::visuals());
        self.running = captured.ok().map(|image| Reveal {
            texture: ctx.load_texture("tema-anterior", image, egui::TextureOptions::LINEAR),
            origin,
            started: now,
            dark: matches!(mode, Mode::Dark | Mode::TwiceDark),
        });
    }

    pub fn finish(&mut self, ctx: &egui::Context) {
        // Fechar o formulário antes da captura também deve aplicar o tema salvo.
        if let Some(pending) = self.pending.take() {
            theme::set_mode(pending.mode);
            ctx.set_visuals(theme::visuals());
        }
        self.running = None;
    }

    pub fn paint(&mut self, ui: &egui::Ui, now: f64) {
        let Some(reveal) = &self.running else { return };
        let t = ((now - reveal.started) / 0.9) as f32;
        let rect = ui.max_rect();
        let size = rect.size() * ui.ctx().pixels_per_point();
        if t >= 1.0 || (size - reveal.texture.size_vec2()).abs().max_elem() > 1.0 {
            self.running = None;
            return;
        }
        ui.ctx().request_repaint();
        let center = reveal.origin;
        let farthest = (center - rect.min).max(rect.max - center).length();
        let radius = farthest * ease(t, 0.65, 0.25);
        let fade = ease(t, 0.42, 1.0);
        let tint = if reveal.dark {
            Color32::from_gray((255.0 * (1.0 - 0.65 * fade)) as u8)
        } else {
            Color32::WHITE
        };
        // Um anel texturizado cobre apenas a parte externa do círculo.
        const STEPS: u32 = 192;
        let mut mesh = egui::Mesh::with_texture(reveal.texture.id());
        for i in 0..=STEPS {
            let direction = egui::Vec2::angled(std::f32::consts::TAU * i as f32 / STEPS as f32);
            for distance in [radius, farthest + 4.0] {
                let pos = center + direction * distance;
                let uv = (pos - rect.min) / rect.size();
                mesh.vertices.push(egui::epaint::Vertex {
                    pos,
                    uv: pos2(uv.x, uv.y),
                    color: tint,
                });
            }
            if i > 0 {
                let k = 2 * i;
                mesh.add_triangle(k - 2, k - 1, k);
                mesh.add_triangle(k, k - 1, k + 1);
            }
        }
        let painter = ui.painter();
        if !reveal.dark {
            painter.add(mesh.clone());
            let extra = (255.0 * 0.8 * fade) as u8;
            for vertex in &mut mesh.vertices {
                vertex.color = Color32::from_rgb_additive(extra, extra, extra);
            }
        }
        painter.add(mesh);
    }
}

// Curvas CSS cubic-bezier(x1, 0, x2, 1). Inverta x para obter o tempo da curva.
fn ease(t: f32, x1: f32, x2: f32) -> f32 {
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..16 {
        let u = (lo + hi) * 0.5;
        let v = 1.0 - u;
        let x = 3.0 * v * u * (v * x1 + u * x2) + u * u * u;
        if x < t {
            lo = u;
        } else {
            hi = u;
        }
    }
    let u = (lo + hi) * 0.5;
    u * u * (3.0 - 2.0 * u)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_curva_da_transicao_comeca_e_termina_nos_extremos() {
        // A busca binária de 16 passos converge para os extremos, não acerta o zero exato.
        assert!(ease(0.0, 0.35, 1.0) < 1e-6);
        assert!(
            (ease(1.0, 0.35, 1.0) - 1.0).abs() < 1e-6,
            "o fim da curva é 1"
        );
        let meio = ease(0.5, 0.35, 1.0);
        assert!(
            meio > 0.0 && meio < 1.0,
            "o meio do caminho fica entre os extremos: {meio}"
        );
    }
}
