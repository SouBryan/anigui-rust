//! Menu de áudio, legenda e velocidade.

use crate::app::App;
use crate::player::style::{player_accent, player_panel, player_panel_border};
use crate::player::{state, tracks};
use crate::ui::icons;
use crate::ui::icons::Icon;
use crate::ui::kit::{text, text_width_p, truncate};
use crate::ui::theme::{MUTED, WHITE, font};
use eframe::egui;
use eframe::egui::{Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

/// Largura do menu da engrenagem e altura de cada linha dele.
const MENU_W: f32 = 320.0;

const MENU_ROW_H: f32 = 50.0;

/// Recuo do conteudo dentro da linha do menu.
const MENU_PAD: f32 = 20.0;

/// Respiro entre o painel do menu e a borda do video.
const MENU_MARGIN: f32 = 8.0;

/// Uma linha do menu da engrenagem: o que mostra, o valor à direita, se está marcada, se está
/// desabilitada e o que o clique pede.
struct MenuRow {
    label: String,
    value: String,
    selected: bool,
    disabled: bool,
    act: MenuAction,
}

/// Onde o menu cai: acima da engrenagem, alinhado à direita dela e preso dentro da área do vídeo,
/// com 8 px de respiro nas bordas.
fn menu_panel(anchor: Rect, bounds: Rect, rows: usize) -> Rect {
    let h = rows as f32 * MENU_ROW_H;
    let x = (anchor.right() - MENU_W).clamp(
        bounds.left() + MENU_MARGIN,
        (bounds.right() - MENU_W - MENU_MARGIN).max(bounds.left() + MENU_MARGIN),
    );
    let y = (anchor.top() - h).clamp(
        bounds.top() + MENU_MARGIN,
        (bounds.bottom() - h - MENU_MARGIN).max(bounds.top() + MENU_MARGIN),
    );
    Rect::from_min_size(pos2(x, y), vec2(MENU_W, h))
}

/// O que o menu da engrenagem pediu, para o `apply` executar.
#[derive(Clone, Copy, Default)]
pub(crate) enum MenuAction {
    /// Nada foi clicado.
    #[default]
    Nada,
    /// A engrenagem: abre o menu raiz ou fecha o que estiver aberto.
    Alternar,
    /// Voltar do submenu para o menu raiz.
    Voltar,
    /// Abrir um submenu: "audio", "sub" ou "speed".
    Abrir(&'static str),
    /// Escolher um valor do submenu: id da faixa, ou -1 para desativar, ou a velocidade.
    Escolher(f64),
    /// Episódio anterior, que só existe no menu raiz.
    Anterior,
    /// Clique fora do menu.
    Fechar,
}

/// O menu da engrenagem num quadro: de quem ler as trilhas, o nível aberto e onde ele cabe (o
/// retângulo da engrenagem ancora o cartão, o do vídeo o prende dentro da tela).
#[derive(Clone, Copy)]
pub(crate) struct MenuSpec<'a> {
    pub(crate) player: &'a state::SharedPlayer,
    pub(crate) kind: &'a str,
    pub(crate) anchor: Rect,
    pub(crate) bounds: Rect,
}

impl App {
    /// Executa o que o menu da engrenagem pediu.
    pub(crate) fn apply_player_menu(
        &mut self,
        ctx: &egui::Context,
        player: &state::SharedPlayer,
        menu: MenuAction,
    ) {
        match menu {
            MenuAction::Nada => {}
            MenuAction::Alternar => {
                self.player.track_menu = match self.player.track_menu.as_deref() {
                    Some("player") => None,
                    _ => Some("player".to_owned()),
                };
            }
            MenuAction::Voltar => self.player.track_menu = Some("player".to_owned()),
            MenuAction::Abrir(target) => self.player.track_menu = Some(target.to_owned()),
            MenuAction::Anterior => {
                self.player.track_menu = None;
                self.queue_step(ctx, -1);
            }
            MenuAction::Escolher(value) => {
                // O menu está aberto na faixa que pediu o valor: o título aberto diz qual é.
                let kind = self.player.track_menu.clone().unwrap_or_default();
                if let Ok(pl) = player.lock() {
                    if kind == "speed" {
                        pl.set_speed(value);
                    } else if value < 0.0 {
                        pl.disable_track(&kind);
                    } else {
                        pl.set_track(&kind, value as i64);
                    }
                }
                self.player.track_menu = Some("player".to_owned());
            }
            MenuAction::Fechar => self.player.track_menu = None,
        }
    }

    /// Menu da engrenagem no desenho do player de referência: cartão de 320 px colado acima da
    /// barra, linhas de 50 px, valor em cinza à direita e a lista de opções no lugar das linhas.
    /// Menu da engrenagem: o nível aberto (`player` é a raiz), o painel e as linhas. Só lê estado e
    /// devolve o que o clique pediu.
    pub(crate) fn player_menu_ui(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        spec: MenuSpec,
    ) -> MenuAction {
        let MenuSpec {
            player,
            kind,
            anchor,
            bounds,
        } = spec;
        let (tracks, speed) = match player.lock() {
            Ok(pl) => (pl.tracks(), pl.speed()),
            Err(_) => (Vec::new(), 1.0),
        };
        let rows = self.menu_rows(kind, &tracks, speed);
        let panel = menu_panel(anchor, bounds, rows.len());
        p.rect_filled(panel, CornerRadius::same(8), player_panel());
        p.rect_stroke(
            panel,
            CornerRadius::same(8),
            Stroke::new(1.0, player_panel_border()),
            StrokeKind::Inside,
        );

        let mut clicado: Option<MenuAction> = None;
        for (i, row) in rows.iter().enumerate() {
            let rect = Rect::from_min_size(
                pos2(panel.left(), panel.top() + i as f32 * MENU_ROW_H),
                vec2(MENU_W, MENU_ROW_H),
            );
            if self.menu_row_draw(ui, p, row, rect, ui.scope_id().with(("pm", kind, i))) {
                clicado = Some(row.act);
            }
        }

        if ui.input(|i| i.pointer.any_click())
            && ui
                .input(|i| i.pointer.interact_pos())
                .is_some_and(|pos| !panel.contains(pos) && !anchor.contains(pos))
        {
            return MenuAction::Fechar;
        }

        clicado.unwrap_or(MenuAction::Nada)
    }

    /// As linhas do nível aberto: a raiz (áudio, legendas, velocidade e o episódio anterior) ou o
    /// submenu das faixas. `speed` e as faixas vêm do mpv, lidas uma vez pelo chamador.
    fn menu_rows(&self, kind: &str, tracks: &[tracks::Track], speed: f64) -> Vec<MenuRow> {
        let current = |k: &str| {
            tracks
                .iter()
                .find(|t| t.kind == k && t.selected)
                .map(|t| t.label())
                .unwrap_or_else(|| "Nenhum".to_owned())
        };
        let sub_title = match kind {
            "audio" => Some("Áudio"),
            "sub" => Some("Legendas/CC"),
            "speed" => Some("Velocidade"),
            _ => None,
        };

        let mut rows: Vec<MenuRow> = Vec::new();
        let Some(title) = sub_title else {
            for (label, value, target) in [
                ("Áudio".to_owned(), current("audio"), "audio"),
                ("Legendas/CC".to_owned(), current("sub"), "sub"),
                (
                    "Velocidade de reprodução".to_owned(),
                    format!("{speed}x"),
                    "speed",
                ),
            ] {
                rows.push(MenuRow {
                    label,
                    value,
                    selected: false,
                    disabled: false,
                    act: MenuAction::Abrir(target),
                });
            }
            // O player de referência não tem botão de episódio anterior; aqui a ação mora no menu
            // para não perder o recurso da fila.
            if self.queue_pos > 0 {
                rows.push(MenuRow {
                    label: "Episódio anterior".to_owned(),
                    value: String::new(),
                    selected: false,
                    disabled: false,
                    act: MenuAction::Anterior,
                });
            }
            return rows;
        };

        rows.push(MenuRow {
            label: title.to_owned(),
            value: String::new(),
            selected: false,
            disabled: false,
            act: MenuAction::Voltar,
        });
        match kind {
            "speed" => {
                for s in [0.5, 0.75, 1.0, 1.25, 1.5, 2.0] {
                    rows.push(MenuRow {
                        label: format!("{s}x"),
                        value: String::new(),
                        selected: (speed - s).abs() < 0.01,
                        disabled: false,
                        act: MenuAction::Escolher(s),
                    });
                }
            }
            _ => {
                if kind == "sub" {
                    rows.push(MenuRow {
                        label: "Desativadas".to_owned(),
                        value: String::new(),
                        selected: !tracks.iter().any(|t| t.kind == "sub" && t.selected),
                        disabled: false,
                        act: MenuAction::Escolher(-1.0),
                    });
                }
                for t in tracks.iter().filter(|t| t.kind == kind) {
                    rows.push(MenuRow {
                        label: t.label(),
                        value: String::new(),
                        selected: t.selected,
                        disabled: false,
                        act: MenuAction::Escolher(t.id as f64),
                    });
                }
                if rows.len() == 1 {
                    rows.push(MenuRow {
                        label: "Nenhuma faixa disponível".to_owned(),
                        value: String::new(),
                        selected: false,
                        disabled: true,
                        act: MenuAction::Escolher(-2.0),
                    });
                }
            }
        }
        rows
    }

    /// Uma linha do menu: fundo do hover, rótulo (com a seta do voltar), valor à direita, o chevron
    /// do submenu e o check do escolhido. Devolve `true` quando a linha foi clicada.
    fn menu_row_draw(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        row: &MenuRow,
        rect: Rect,
        id: egui::Id,
    ) -> bool {
        let resp = ui.interact(rect, id, Sense::click());
        if resp.hovered() {
            p.rect_filled(rect, CornerRadius::ZERO, Color32::from_white_alpha(14));
        }
        let cy = rect.center().y;
        let tx = if matches!(row.act, MenuAction::Voltar) {
            icons::draw(
                p,
                Rect::from_center_size(pos2(rect.left() + MENU_PAD, cy), vec2(16.0, 16.0)),
                Icon::ArrowLeft,
                MUTED(),
                2.0,
            );
            rect.left() + 44.0
        } else {
            rect.left() + MENU_PAD
        };
        let label_color = if row.disabled { MUTED() } else { WHITE() };
        text(
            p,
            pos2(tx, cy - 9.0),
            &truncate(&row.label, 34),
            font(14.0, 500),
            label_color,
        );
        if !row.value.is_empty() {
            let v = truncate(&row.value, 24);
            let vw = text_width_p(p, &v, font(14.0, 400));
            text(
                p,
                pos2(rect.right() - MENU_PAD * 2.0 - vw, cy - 9.0),
                &v,
                font(14.0, 400),
                Color32::from_rgb(0xbb, 0xbb, 0xbb),
            );
        }
        if matches!(row.act, MenuAction::Abrir(_)) {
            icons::draw(
                p,
                Rect::from_center_size(pos2(rect.right() - 26.0, cy), vec2(16.0, 16.0)),
                Icon::ChevronRight,
                Color32::from_rgb(0xbb, 0xbb, 0xbb),
                2.0,
            );
        }
        if row.selected {
            icons::draw(
                p,
                Rect::from_center_size(pos2(rect.right() - 22.0, cy), vec2(16.0, 16.0)),
                Icon::Check,
                player_accent(),
                2.0,
            );
        }
        resp.clicked() && !row.disabled
    }
}

#[cfg(test)]
mod tests;
