//! Chip do perfil e o menu que ele abre.

use crate::app::App;
use crate::library::header::{HEADER_CTRL_H, HEADER_GAP, HeaderAction};
use crate::session::profile::display_name;
use crate::settings::state::Modal;
use crate::ui::icons;
use crate::ui::icons::Icon;
use crate::ui::kit::{draw_focus_ring, text, text_width_p, truncate_w};
use crate::ui::theme::{
    BORDER, BORDER_HALF, DESTRUCTIVE, FOREGROUND, PRIMARY, RADIUS_TABLE, SECONDARY_HALF, SHADOW,
    SURFACE, SURFACE_ELEVATED, WHITE, font,
};
use eframe::egui;
use eframe::egui::{CornerRadius, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

/// Largura máxima do nome no chip do perfil, antes de cortar com reticências.
const PROFILE_NAME_W: f32 = 110.0;

/// Largura do chip do perfil: o avatar, o respiro e o nome, que para de crescer no teto.
fn profile_pill_width(name_w: f32) -> f32 {
    44.0 + name_w.min(PROFILE_NAME_W)
}

/// O que o menu da conta pede: abrir as configurações (guardando o que está salvo), abrir o Sobre,
/// sair, ou só fechar por um clique fora.
enum ProfileAction {
    None,
    Close,
    Settings,
    About,
    Logout,
}

impl App {
    /// Chip do perfil com avatar, nome e o clique que abre o menu da conta. Devolve o x livre à
    /// esquerda dele.
    pub(crate) fn header_profile(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        rx: f32,
        cy: f32,
        action: &mut HeaderAction,
    ) -> f32 {
        let mut rx = rx;
        let profile_name = self
            .session
            .discord_name
            .clone()
            .or_else(|| self.session.value.as_ref().map(display_name));
        let avatar_tex = self.session.avatar.as_ref().map(|t| t.id());
        if let Some(name) = profile_name {
            let short = truncate_w(p, &name, font(12.0, 500), PROFILE_NAME_W);
            let pill_w = profile_pill_width(text_width_p(p, &short, font(12.0, 500)));
            rx -= pill_w;
            let pill = Rect::from_min_size(
                pos2(rx, cy - HEADER_CTRL_H / 2.0),
                vec2(pill_w, HEADER_CTRL_H),
            );
            let resp = ui
                .interact(pill, ui.scope_id().with("profile"), Sense::click())
                .on_hover_text("Conta: configurações, sobre e sair");
            p.rect_filled(pill, CornerRadius::same(16), SURFACE_ELEVATED());
            if resp.hovered() || self.profile_menu {
                p.rect_stroke(
                    pill,
                    CornerRadius::same(16),
                    Stroke::new(1.0, BORDER()),
                    StrokeKind::Inside,
                );
            }
            draw_focus_ring(p, pill, 16, resp.has_focus());
            let av = Rect::from_center_size(pos2(pill.left() + 16.0, cy), vec2(24.0, 24.0));
            if let Some(id) = avatar_tex {
                p.image(
                    id,
                    av,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    WHITE(),
                );
            } else {
                p.circle_filled(av.center(), 12.0, SECONDARY_HALF());
                let initial = short
                    .chars()
                    .next()
                    .unwrap_or('?')
                    .to_uppercase()
                    .to_string();
                let iw = text_width_p(p, &initial, font(12.0, 600));
                text(
                    p,
                    pos2(av.center().x - iw / 2.0, av.center().y - 8.0),
                    &initial,
                    font(12.0, 600),
                    FOREGROUND(),
                );
            }
            text(
                p,
                pos2(pill.left() + 32.0, cy - 8.0),
                &short,
                font(12.0, 500),
                FOREGROUND(),
            );
            if resp.clicked() {
                action.toggle_profile_menu = Some(!self.profile_menu);
            }
            action.profile_anchor = Some(pill);
            rx -= 4.0;
        } else {
            action.clear_profile = true;
        }

        rx -= HEADER_GAP;

        rx
    }

    /// Menu da conta (Configurações, Sobre, Sair), no estilo do legado.
    pub(crate) fn profile_menu_ui(&mut self, ui: &mut egui::Ui, p: &egui::Painter) {
        let action = self.profile_menu_draw(ui, p);
        self.apply_profile(action);
    }

    fn profile_menu_draw(&mut self, ui: &mut egui::Ui, p: &egui::Painter) -> ProfileAction {
        let Some(anchor) = self.profile_anchor else {
            return ProfileAction::None;
        };
        if !self.profile_menu {
            return ProfileAction::None;
        }
        let items = [
            (Icon::Settings, "Configurações", false),
            (Icon::Info, "Sobre", false),
            (Icon::ArrowLeft, "Logout", true),
        ];
        let w = 210.0;
        let row_h = 42.0;
        let sep = 1.0;
        let h = 8.0 + row_h * 2.0 + sep + row_h + 8.0;
        let x = (anchor.right() - w).max(12.0);
        let panel = Rect::from_min_size(pos2(x, anchor.bottom() + 6.0), vec2(w, h));

        let pointer = ui.input(|i| i.pointer.interact_pos());
        let clicked_any = ui.input(|i| i.pointer.any_click());
        if clicked_any
            && pointer
                .map(|pos| !panel.contains(pos) && !anchor.contains(pos))
                .unwrap_or(false)
        {
            return ProfileAction::Close;
        }

        p.rect_filled(
            panel.translate(vec2(0.0, 4.0)),
            CornerRadius::same(RADIUS_TABLE),
            SHADOW(),
        );
        p.rect_filled(panel, CornerRadius::same(RADIUS_TABLE), SURFACE());
        p.rect_stroke(
            panel,
            CornerRadius::same(RADIUS_TABLE),
            Stroke::new(1.0, BORDER()),
            StrokeKind::Inside,
        );

        let mut action = None;
        for (i, (icon, label, danger)) in items.iter().enumerate() {
            let y = panel.top()
                + 8.0
                + match i {
                    0 => 0.0,
                    1 => row_h,
                    _ => row_h * 2.0 + sep,
                };
            let row = Rect::from_min_size(pos2(panel.left() + 6.0, y), vec2(w - 12.0, row_h));
            let resp = ui.interact(row, ui.scope_id().with(("profile-row", i)), Sense::click());
            if resp.hovered() {
                p.rect_filled(row, CornerRadius::same(6), SECONDARY_HALF());
            }
            let color = if *danger {
                if resp.hovered() {
                    DESTRUCTIVE()
                } else {
                    PRIMARY()
                }
            } else if *label == "Sobre" && self.settings.modal == Some(Modal::About) {
                PRIMARY()
            } else {
                FOREGROUND()
            };
            icons::draw(
                p,
                Rect::from_center_size(pos2(row.left() + 20.0, row.center().y), vec2(16.0, 16.0)),
                *icon,
                color,
                2.0,
            );
            text(
                p,
                pos2(row.left() + 40.0, row.center().y - 9.0),
                label,
                font(14.0, 500),
                color,
            );
            if resp.clicked() {
                action = Some(i);
            }
            if i == 1 {
                p.hline(
                    panel.left() + 12.0..=panel.right() - 12.0,
                    panel.top() + 8.0 + row_h * 2.0 + sep / 2.0,
                    Stroke::new(1.0, BORDER_HALF()),
                );
            }
        }

        match action {
            Some(0) => ProfileAction::Settings,
            Some(1) => ProfileAction::About,
            Some(2) => ProfileAction::Logout,
            _ => ProfileAction::None,
        }
    }

    /// Quem age: todo item fecha o menu, e só um deles faz mais que isso.
    fn apply_profile(&mut self, action: ProfileAction) {
        if !matches!(action, ProfileAction::None) {
            self.profile_menu = false;
        }
        match action {
            ProfileAction::None | ProfileAction::Close => {}
            ProfileAction::Settings => {
                self.settings.backup = Some(self.settings.current.clone());
                self.settings.error = None;
                self.settings.modal = Some(Modal::Settings);
            }
            ProfileAction::About => self.settings.modal = Some(Modal::About),
            ProfileAction::Logout => self.logout(),
        }
    }
}

#[cfg(test)]
mod tests;
