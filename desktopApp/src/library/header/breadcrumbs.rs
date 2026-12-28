//! Caminho da pasta em migalhas clicáveis.

use crate::app::App;
use crate::library::header::{HEADER_CTRL_H, HeaderAction, HeaderSpace};
use crate::ui::kit::{draw_focus_ring, text, text_width_p, truncate};
use crate::ui::theme::{BORDER, FOREGROUND, MUTED, PRIMARY, RADIUS_CONTROL, font};
use eframe::egui;
use eframe::egui::{Rect, Sense, pos2, vec2};

/// Um passo do caminho atual: o rótulo que aparece e o destino que o clique abre.
#[derive(Debug, PartialEq)]
struct Crumb {
    label: String,
    target: String,
}

/// Segmentos do caminho, do mais raso ao mais fundo, cada um com o destino que ele abre.
fn crumb_trail(path: &str) -> Vec<Crumb> {
    let mut out = Vec::new();
    let mut acc = String::new();
    for seg in path.split('/').filter(|s| !s.is_empty()) {
        if !acc.is_empty() {
            acc.push('/');
        }
        acc.push_str(seg);
        out.push(Crumb {
            label: seg.to_owned(),
            target: acc.clone(),
        });
    }
    out
}

impl App {
    /// Breadcrumb entre a navegação e a busca: a raiz (Acervo ou Playlists), o nome da playlist
    /// aberta e os segmentos do caminho, cada um clicável.
    pub(crate) fn header_crumbs(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        space: &HeaderSpace,
        action: &mut HeaderAction,
    ) {
        let (x, cy, rect, search_rect) = (space.x, space.cy, space.rect, space.search);
        // Caminho atual / Breadcrumb no espaço restante entre nav e busca.
        let crumb_max_x = search_rect.left() - 12.0;
        if crumb_max_x > x + 40.0 {
            let crumb_clip = p.with_clip_rect(p.clip_rect().intersect(Rect::from_min_max(
                pos2(x, rect.top()),
                pos2(crumb_max_x, rect.bottom()),
            )));
            let cp = &crumb_clip;
            let in_playlist = self.playlists.active.is_some();
            let root_label = if in_playlist { "Playlists" } else { "Acervo" };
            let root_w = text_width_p(cp, root_label, font(14.0, 500));
            let root_hit = Rect::from_min_size(
                pos2(x, cy - HEADER_CTRL_H / 2.0),
                vec2(root_w + 12.0, HEADER_CTRL_H),
            );
            let root_resp = ui.interact(
                root_hit.intersect(cp.clip_rect()),
                ui.scope_id().with("crumb-root"),
                Sense::click(),
            );
            let root_color = if !in_playlist && self.explorer.path.is_empty() {
                FOREGROUND()
            } else if root_resp.hovered() {
                PRIMARY()
            } else {
                MUTED()
            };
            text(
                cp,
                pos2(x + 6.0, cy - 9.0),
                root_label,
                font(14.0, 500),
                root_color,
            );
            draw_focus_ring(cp, root_hit, RADIUS_CONTROL, root_resp.has_focus());
            if root_resp.clicked() && (in_playlist || !self.explorer.path.is_empty()) {
                action.exit_playlist = true;
                action.nav = Some(String::new());
            }
            let mut cx = root_hit.right() + 2.0;
            if in_playlist {
                let name = self
                    .playlists
                    .active
                    .and_then(|id| self.playlists.store.get(id))
                    .map(|p| p.name.clone())
                    .unwrap_or_default();
                text(cp, pos2(cx, cy - 9.0), "/", font(14.0, 400), BORDER());
                cx += text_width_p(cp, "/", font(14.0, 400)) + 6.0;
                text(
                    cp,
                    pos2(cx, cy - 9.0),
                    &truncate(&name, 28),
                    font(14.0, 500),
                    FOREGROUND(),
                );
            }
            let mut navigate = None;
            for crumb in crumb_trail(&self.explorer.path)
                .iter()
                .filter(|_| !in_playlist)
            {
                if cx + 20.0 > crumb_max_x {
                    break;
                }
                let sep_w = text(cp, pos2(cx, cy - 9.0), "/", font(14.0, 400), BORDER());
                cx += sep_w + 6.0;
                let tw = text_width_p(cp, &crumb.label, font(14.0, 500));
                let hit = Rect::from_min_size(
                    pos2(cx, cy - HEADER_CTRL_H / 2.0),
                    vec2(tw + 8.0, HEADER_CTRL_H),
                );
                // O texto é recortado no crumb_max_x, mas o retângulo de clique não: sem este
                // intersect o último segmento come o clique da caixa de busca ao lado.
                let hit = hit.intersect(cp.clip_rect());
                let resp = ui.interact(
                    hit,
                    ui.scope_id().with(("hdr-crumb", crumb.target.clone())),
                    Sense::click(),
                );
                let is_last = crumb.target == self.explorer.path;
                let col = if is_last {
                    FOREGROUND()
                } else if resp.hovered() {
                    PRIMARY()
                } else {
                    MUTED()
                };
                text(
                    cp,
                    pos2(cx + 4.0, cy - 9.0),
                    &crumb.label,
                    font(14.0, 500),
                    col,
                );
                draw_focus_ring(cp, hit, RADIUS_CONTROL, resp.has_focus());
                if resp.clicked() && !is_last {
                    navigate = Some(crumb.target.clone());
                }
                cx += tw + 10.0;
            }
            if let Some(target) = navigate {
                action.nav = Some(target);
            }
        }
    }
}

#[cfg(test)]
mod tests;
