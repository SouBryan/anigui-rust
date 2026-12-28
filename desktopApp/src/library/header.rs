//! Cabeçalho do explorador: navegação (voltar, avançar, subir, recarregar), busca com
//! sugestões, abas de catálogo/mangás e o chip do perfil com o menu.

use crate::library::header::search::SEARCH_DEBOUNCE_S;
pub(crate) mod breadcrumbs;
pub(crate) mod profile_menu;
pub(crate) mod search;

use crate::app::App;
use crate::library::explorer::state::View;
use crate::ui::gallery::twice_glow;
use crate::ui::icons::Icon;
use crate::ui::kit::{ButtonSpec, draw_focus_ring, gradient_rect, icon_button, text, text_width_p};
use crate::ui::theme::{
    APRICOT, BORDER, BORDER_HALF, FOREGROUND, INK, MUTED, PRIMARY, PRIMARY_70, PRIMARY_TEN,
    PRIMARY_THIRTY, RADIUS_CONTROL, SECONDARY_HALF, SURFACE, SURFACE_ELEVATED, WHITE, font,
    is_twice_dark,
};
use crate::ui::{icons, theme};
use eframe::egui;
use eframe::egui::{Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
impl App {
    pub(crate) fn browser_header(
        &mut self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        rect: Rect,
    ) -> Option<Rect> {
        // O logo do TWICE é textura em cache e carrega antes de desenhar: o desenho só lê.
        self.ensure_twice_logo(ui.ctx());
        let (action, busca) = self.header_draw(ui, p, rect);
        self.apply_header(ui.ctx(), action);
        busca
    }

    fn ensure_twice_logo(&mut self, ctx: &egui::Context) {
        if !theme::is_twice() || self.twice_logo.is_some() {
            return;
        }
        if let Ok(img) = image::load_from_memory(include_bytes!("../../assets/twice.png")) {
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            self.twice_logo =
                Some(ctx.load_texture("twice-logo", color, egui::TextureOptions::LINEAR));
        }
    }

    /// Executa o que o cabeçalho pediu. Só aqui o estado muda.
    fn apply_header(&mut self, ctx: &egui::Context, action: HeaderAction) {
        if action.back {
            self.go_back(ctx);
        }
        if action.forward {
            self.go_forward(ctx);
        }
        if action.up {
            self.go_up(ctx);
        }
        if action.refresh {
            self.refresh(ctx);
        }
        if action.toggle_mangas {
            self.toggle_mangas(ctx);
        }
        if action.toggle_catalog {
            self.toggle_catalog(ctx);
        }
        if let Some(view) = action.view {
            self.explorer.view = view;
        }
        if action.clear_profile {
            self.profile_anchor = None;
            self.profile_menu = false;
        } else if let Some(anchor) = action.profile_anchor {
            self.profile_anchor = Some(anchor);
        }
        if let Some(open) = action.toggle_profile_menu {
            self.profile_menu = open;
        }
        if let Some(query) = action.query {
            self.catalog.query = query;
            self.catalog.search_at = ctx.input(|i| i.time) + SEARCH_DEBOUNCE_S;
            if self.catalog.query.trim().is_empty() {
                self.catalog.search = None;
                self.catalog.last_query.clear();
            }
        }
        if action.open_search_page {
            self.open_search_page(ctx);
        }
        if action.search_clear {
            self.catalog.query.clear();
            self.catalog.last_query.clear();
            self.catalog.search = None;
            self.catalog.hits.clear();
            self.catalog.search_page = false;
        }
        if action.exit_playlist {
            self.playlists.active = None;
        }
        if let Some(target) = action.nav {
            self.go(ctx, target);
        }
    }

    /// O cabeçalho inteiro: marca, navegação, abas, chip do perfil, busca e breadcrumb. Só lê estado
    /// e devolve o que os cliques pediram. Devolve também o retângulo da busca, que ancora as
    /// sugestões.
    fn header_draw(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        rect: Rect,
    ) -> (HeaderAction, Option<Rect>) {
        let mut action = HeaderAction::default();
        p.hline(
            rect.left()..=rect.right(),
            rect.bottom(),
            Stroke::new(1.0, BORDER_HALF()),
        );

        let neon = is_twice_dark();
        let stacked = rect.height() > HEADER_STACKED_H;
        let linha_marca = rect.top() + 30.0;
        let x = self.header_brand(p, rect.left() + HEADER_PAD, linha_marca, neon);

        // Navegação na mesma linha da marca, ou empilhada embaixo quando a janela é baixa.
        let (x, linha_nav) = if stacked {
            (rect.left() + 12.0, rect.bottom() - 24.0)
        } else {
            p.vline(
                x,
                (linha_marca - 12.0)..=(linha_marca + 12.0),
                Stroke::new(1.0, BORDER_HALF()),
            );
            (x + 12.0, linha_marca)
        };
        let x = self.header_nav(ui, p, x, linha_nav, &mut action);

        let rx = self.header_profile(ui, p, rect.right() - HEADER_PAD, linha_marca, &mut action);
        let rx = if self.playlists.active.is_none() {
            self.header_modes(
                ui,
                p,
                ModesSpec {
                    right: rx,
                    cy: linha_marca,
                    neon,
                },
                &mut action,
            )
        } else {
            rx
        };

        // Empilhado, a busca usa a linha de baixo inteira.
        let rx = if stacked {
            rect.right() - HEADER_PAD
        } else {
            rx
        };
        let mut space = HeaderSpace {
            rect,
            x,
            right: rx,
            cy: linha_nav,
            neon,
            search: Rect::ZERO,
        };
        self.header_search(ui, p, &mut space, &mut action);
        self.header_crumbs(ui, p, &space, &mut action);
        (action, Some(space.search))
    }

    /// Marca do app: a nuvem com AniGUI, ou o logo do TWICE com a tag da galeria. Devolve o x
    /// livre à direita dela.
    fn header_brand(&self, p: &egui::Painter, x: f32, cy: f32, neon: bool) -> f32 {
        let mut x = x;
        if theme::is_twice() {
            if let Some(tex) = &self.twice_logo {
                let logo_r = Rect::from_min_size(pos2(x, cy - 15.0), vec2(34.0, 30.0));
                p.image(
                    tex.id(),
                    logo_r,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    WHITE(),
                );
                x += 34.0 + 8.0;
            }
            x += text(
                p,
                pos2(x, cy - 11.0),
                "anigui",
                font(20.0, if neon { 800 } else { 700 }),
                FOREGROUND(),
            );
            x += 8.0;
            let tag_w = text_width_p(p, "galeria", font(11.0, 700)) + 16.0;
            let tag_r = Rect::from_min_size(pos2(x, cy - 10.0), vec2(tag_w, 20.0));
            if neon {
                twice_glow(p, tag_r.shrink(1.0), CornerRadius::same(10), APRICOT, 16);
            }
            p.rect_filled(
                tag_r,
                CornerRadius::same(10),
                Color32::from_rgb(0xfc, 0xc8, 0x9b),
            );
            p.rect_stroke(
                tag_r,
                CornerRadius::same(10),
                Stroke::new(1.5, BORDER()),
                StrokeKind::Inside,
            );
            text(
                p,
                pos2(tag_r.left() + 8.0, tag_r.center().y - 6.5),
                "galeria",
                font(11.0, 700),
                INK,
            );
            x += tag_w + 12.0;
        } else {
            let logo = Rect::from_min_size(
                pos2(x, cy - HEADER_CTRL_H / 2.0),
                vec2(HEADER_CTRL_H, HEADER_CTRL_H),
            );
            gradient_rect(p, logo, 10, PRIMARY(), PRIMARY_70());
            icons::draw(
                p,
                Rect::from_center_size(logo.center(), vec2(18.0, 18.0)),
                Icon::Cloud,
                WHITE(),
                2.0,
            );
            x += HEADER_CTRL_H + 10.0;
            x += text(p, pos2(x, cy - 10.0), "Ani", font(18.0, 700), FOREGROUND());
            x += text(p, pos2(x, cy - 10.0), "GUI", font(18.0, 700), PRIMARY());
            x += 14.0;
        }

        x
    }

    /// Voltar, avançar, subir e recarregar: o histórico guarda a tela inteira (pasta, playlist,
    /// catálogo, busca). Devolve o x livre à direita deles.
    fn header_nav(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        x: f32,
        cy: f32,
        action: &mut HeaderAction,
    ) -> f32 {
        let mut x = x;
        // O histórico guarda a tela inteira (pasta, playlist, catálogo, busca).
        let can_back = self.explorer.history.can_back();
        let can_fwd = self.explorer.history.can_forward();
        let can_up = !self.explorer.path.is_empty();

        let back_r = Rect::from_min_size(
            pos2(x, cy - HEADER_CTRL_H / 2.0),
            vec2(HEADER_CTRL_H, HEADER_CTRL_H),
        );
        if icon_button(
            ui,
            p,
            ButtonSpec {
                rect: back_r,
                id: ui.scope_id().with("nav-back"),
                enabled: can_back,
                tooltip: "Voltar",
            },
            Icon::ArrowLeft,
            FOREGROUND(),
        )
        .clicked()
        {
            action.back = true;
        }
        x += NAV_STEP;

        let fwd_r = Rect::from_min_size(
            pos2(x, cy - HEADER_CTRL_H / 2.0),
            vec2(HEADER_CTRL_H, HEADER_CTRL_H),
        );
        if icon_button(
            ui,
            p,
            ButtonSpec {
                rect: fwd_r,
                id: ui.scope_id().with("nav-fwd"),
                enabled: can_fwd,
                tooltip: "Avançar",
            },
            Icon::ArrowRight,
            FOREGROUND(),
        )
        .clicked()
        {
            action.forward = true;
        }
        x += NAV_STEP;

        let up_r = Rect::from_min_size(
            pos2(x, cy - HEADER_CTRL_H / 2.0),
            vec2(HEADER_CTRL_H, HEADER_CTRL_H),
        );
        if icon_button(
            ui,
            p,
            ButtonSpec {
                rect: up_r,
                id: ui.scope_id().with("nav-up"),
                enabled: can_up,
                tooltip: "Subir um nível",
            },
            Icon::ArrowUp,
            FOREGROUND(),
        )
        .clicked()
        {
            action.up = true;
        }
        x += NAV_STEP;

        let ref_r = Rect::from_min_size(
            pos2(x, cy - HEADER_CTRL_H / 2.0),
            vec2(HEADER_CTRL_H, HEADER_CTRL_H),
        );
        if icon_button(
            ui,
            p,
            ButtonSpec {
                rect: ref_r,
                id: ui.scope_id().with("nav-refresh"),
                enabled: !self.demo && self.session.value.is_some(),
                tooltip: "Atualizar",
            },
            Icon::RefreshCw,
            FOREGROUND(),
        )
        .clicked()
        {
            action.refresh = true;
        }
        x += 44.0;

        x
    }

    /// Abas de mangás e catálogo e o toggle grade/lista entre elas. Travadas no modo catálogo,
    /// e escondidas em playlist. Devolve o x livre à esquerda delas.
    fn header_modes(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        spec: ModesSpec,
        action: &mut HeaderAction,
    ) -> f32 {
        let ModesSpec { right, cy, neon } = spec;
        let mut rx = right;
        // Mangás: catálogo de mangá, servido pela API própria.
        rx -= 84.0;
        let mag_btn = Rect::from_min_size(
            pos2(rx, cy - HEADER_CTRL_H / 2.0),
            vec2(80.0, HEADER_CTRL_H),
        );
        let mag_resp = ui
            .interact(mag_btn, ui.scope_id().with("btn-mangas"), Sense::click())
            .on_hover_text("Catálogo de mangá");
        if self.catalog.mangas_mode {
            p.rect_filled(mag_btn, CornerRadius::same(RADIUS_CONTROL), PRIMARY_TEN());
            p.rect_stroke(
                mag_btn,
                CornerRadius::same(RADIUS_CONTROL),
                Stroke::new(1.0, PRIMARY_THIRTY()),
                StrokeKind::Inside,
            );
        } else if mag_resp.hovered() {
            p.rect_filled(
                mag_btn,
                CornerRadius::same(RADIUS_CONTROL),
                SECONDARY_HALF(),
            );
        }
        draw_focus_ring(p, mag_btn, RADIUS_CONTROL, mag_resp.has_focus());
        let mlabel = "Mangás";
        let mw = text_width_p(p, mlabel, font(12.0, 600));
        text(
            p,
            pos2(mag_btn.center().x - mw / 2.0, cy - 8.0),
            mlabel,
            font(12.0, 600),
            if self.catalog.mangas_mode {
                PRIMARY()
            } else {
                FOREGROUND()
            },
        );
        if mag_resp.clicked() {
            action.toggle_mangas = true;
        }
        rx -= 8.0;

        // Catálogo: troca a navegação por pastas pela visão de catálogo.
        rx -= 96.0;
        let cat_btn = Rect::from_min_size(
            pos2(rx, cy - HEADER_CTRL_H / 2.0),
            vec2(92.0, HEADER_CTRL_H),
        );
        let cat_resp = ui
            .interact(cat_btn, ui.scope_id().with("btn-catalog"), Sense::click())
            .on_hover_text("Modo catálogo");
        if self.catalog.catalog_mode {
            p.rect_filled(cat_btn, CornerRadius::same(RADIUS_CONTROL), PRIMARY_TEN());
            p.rect_stroke(
                cat_btn,
                CornerRadius::same(RADIUS_CONTROL),
                Stroke::new(1.0, PRIMARY_THIRTY()),
                StrokeKind::Inside,
            );
        } else if cat_resp.hovered() {
            p.rect_filled(
                cat_btn,
                CornerRadius::same(RADIUS_CONTROL),
                SECONDARY_HALF(),
            );
        }
        draw_focus_ring(p, cat_btn, RADIUS_CONTROL, cat_resp.has_focus());
        let clabel = "Catálogo";
        let cw = text_width_p(p, clabel, font(12.0, 600));
        text(
            p,
            pos2(cat_btn.center().x - cw / 2.0, cy - 8.0),
            clabel,
            font(12.0, 600),
            if self.catalog.catalog_mode {
                PRIMARY()
            } else {
                FOREGROUND()
            },
        );
        if cat_resp.clicked() {
            action.toggle_catalog = true;
        }
        rx -= HEADER_GAP;

        // Toggle grade / lista (32x32 dentro de container 76x40).
        rx -= 76.0;
        let toggle_box = Rect::from_min_size(pos2(rx, cy - 20.0), vec2(76.0, 40.0));
        let twice = theme::is_twice();
        let box_rad = if twice { 20 } else { RADIUS_CONTROL };
        let btn_rad = if twice { 16 } else { RADIUS_CONTROL };
        p.rect_filled(
            toggle_box,
            CornerRadius::same(box_rad),
            if twice { SURFACE() } else { SURFACE_ELEVATED() },
        );
        if twice {
            p.rect_stroke(
                toggle_box,
                CornerRadius::same(box_rad),
                Stroke::new(2.0, BORDER()),
                StrokeKind::Inside,
            );
        }
        let (grid_btn, list_btn) = view_toggle_buttons(toggle_box);
        let locked = self.catalog.catalog_mode || self.catalog.mangas_mode;
        let grid_resp = ui
            .interact(grid_btn, ui.scope_id().with("view-grid"), Sense::click())
            .on_hover_text(if locked {
                "Grade travada no modo catálogo"
            } else {
                "Modo Grade"
            });
        let list_resp = ui
            .interact(list_btn, ui.scope_id().with("view-list"), Sense::click())
            .on_hover_text(if locked {
                "Lista indisponível no modo catálogo"
            } else {
                "Modo Lista"
            });
        if !locked && grid_resp.clicked() {
            action.view = Some(View::Grid);
        }
        if !locked && list_resp.clicked() {
            action.view = Some(View::List);
        }
        // A grade/lista marcada já reflete o clique deste quadro, como antes.
        let shown_view = if locked {
            View::Grid
        } else {
            action.view.unwrap_or(self.explorer.view)
        };
        for (btn_rect, active, icon, resp) in [
            (grid_btn, shown_view == View::Grid, Icon::Grid, &grid_resp),
            (list_btn, shown_view == View::List, Icon::List, &list_resp),
        ] {
            if active {
                if neon {
                    twice_glow(
                        p,
                        btn_rect.shrink(1.0),
                        CornerRadius::same(btn_rad),
                        PRIMARY(),
                        18,
                    );
                }
                p.rect_filled(btn_rect, CornerRadius::same(btn_rad), PRIMARY());
            } else if resp.hovered() {
                p.rect_filled(btn_rect, CornerRadius::same(btn_rad), SECONDARY_HALF());
            }
            draw_focus_ring(p, btn_rect, btn_rad, resp.has_focus());
            icons::draw(
                p,
                Rect::from_center_size(btn_rect.center(), vec2(16.0, 16.0)),
                icon,
                if active {
                    WHITE()
                } else if twice {
                    MUTED()
                } else {
                    FOREGROUND()
                },
                2.0,
            );
        }
        rx -= HEADER_GAP;

        rx
    }
}

/// Margem lateral do cabeçalho: a esquerda da marca e a direita dos botões.
const HEADER_PAD: f32 = 16.0;
/// Altura dos controles da linha do cabeçalho: botões, logo, abas, chip do perfil e os alvos
/// do breadcrumb. Todos centrados na linha, por isto a metade aparece nos desenhos.
const HEADER_CTRL_H: f32 = 32.0;
/// Passo entre os botões de navegação: 32 de botão e 4 de respiro.
const NAV_STEP: f32 = 36.0;
/// Espaço entre os grupos da direita do cabeçalho: perfil, abas, toggle de visão e busca.
const HEADER_GAP: f32 = 12.0;
/// Altura a partir da qual o cabeçalho empilha a navegação embaixo da marca em vez de dividir a
/// mesma linha.
const HEADER_STACKED_H: f32 = 60.0;

/// Onde as abas de modo (mangás, catálogo, grade/lista) caem: a borda direita livre, a linha da marca
/// e o tema. Fica separado do `HeaderSpace` porque essas abas vivem na linha da marca, não na da
/// busca.
#[derive(Clone, Copy)]
struct ModesSpec {
    right: f32,
    cy: f32,
    neon: bool,
}

/// O espaço do cabeçalho num quadro: onde a linha vive, a faixa livre entre a navegação e a busca e
/// o retângulo que a busca ocupou — que as migalhas usam para não invadir a caixa.
#[derive(Clone, Copy)]
struct HeaderSpace {
    /// O cabeçalho inteiro, a faixa onde as migalhas desenham.
    rect: Rect,
    /// Onde a busca começa.
    x: f32,
    /// Onde ela pode terminar, antes de encolher pela largura calculada.
    right: f32,
    /// A linha em que a busca e as migalhas vivem.
    cy: f32,
    /// Tema TWICE escuro, que troca o contorno por brilho.
    neon: bool,
    /// O retângulo da busca: preenchido por `header_search`, lido por `header_crumbs`.
    search: Rect,
}

/// O que os cliques do cabeçalho pedem, para aplicar depois de desenhar. Só a barra de busca mexe
/// no meio do desenho (o `TextEdit` precisa do buffer), e mesmo ela devolve o texto em vez de
/// gravar.
#[derive(Default)]
struct HeaderAction {
    back: bool,
    forward: bool,
    up: bool,
    refresh: bool,
    toggle_mangas: bool,
    toggle_catalog: bool,
    /// Grade ou lista, quando o toggle de visão foi clicado.
    view: Option<View>,
    /// Menu da conta aberto ou fechado pelo clique no chip.
    toggle_profile_menu: Option<bool>,
    /// Onde o chip do perfil ficou: ancora o menu da conta.
    profile_anchor: Option<Rect>,
    /// Não há perfil para mostrar: o chip some e o menu fecha.
    clear_profile: bool,
    /// Texto novo da busca.
    query: Option<String>,
    /// Enter com o campo em foco: abre a busca completa.
    open_search_page: bool,
    /// X da busca.
    search_clear: bool,
    /// O clique na raiz do breadcrumb sai da playlist aberta.
    exit_playlist: bool,
    /// Pasta ou tela a abrir.
    nav: Option<String>,
}

/// Os dois botões de visão dentro do container que os agrupa: grade à esquerda, lista ao lado.
fn view_toggle_buttons(box_rect: Rect) -> (Rect, Rect) {
    let grid = Rect::from_min_size(box_rect.min + vec2(4.0, 4.0), vec2(32.0, 32.0));
    (grid, grid.translate(vec2(36.0, 0.0)))
}

#[cfg(test)]
mod tests;
