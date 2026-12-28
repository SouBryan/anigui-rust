//! Cabeçalho do explorador: navegação (voltar, avançar, subir, recarregar), busca com
//! sugestões, abas de catálogo/mangás e o chip do perfil com o menu.

use super::*;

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
        if let Ok(img) = image::load_from_memory(include_bytes!("../assets/twice.png")) {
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

    /// Chip do perfil com avatar, nome e o clique que abre o menu da conta. Devolve o x livre à
    /// esquerda dele.
    fn header_profile(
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

    /// Caixa de busca com o campo, o atalho do Enter e o X de limpar. Deixa o retângulo dela no
    /// `search` do espaço, que ancora as sugestões e limita as migalhas.
    fn header_search(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        space: &mut HeaderSpace,
        action: &mut HeaderAction,
    ) {
        let (x, cy, neon) = (space.x, space.cy, space.neon);
        let mut rx = space.right;
        // Busca compacta.
        let search_w = search_width(x, rx);
        rx -= search_w;
        let search_rect =
            Rect::from_min_size(pos2(rx, cy - SEARCH_H / 2.0), vec2(search_w, SEARCH_H));
        let twice_s = theme::is_twice();
        let s_rad = if twice_s { 18 } else { RADIUS_CONTROL };
        if neon {
            twice_glow(
                p,
                search_rect.shrink(4.0),
                CornerRadius::same(s_rad),
                PRIMARY(),
                32,
            );
        }
        if twice_s {
            p.rect_filled(
                search_rect.translate(vec2(3.0, 3.0)),
                CornerRadius::same(s_rad),
                SHADOW(),
            );
        }
        p.rect_filled(
            search_rect,
            CornerRadius::same(s_rad),
            if twice_s { SURFACE() } else { SECONDARY_HALF() },
        );
        p.rect_stroke(
            search_rect,
            CornerRadius::same(s_rad),
            Stroke::new(
                if twice_s { 2.0 } else { 1.0 },
                if twice_s { BORDER() } else { BORDER_HALF() },
            ),
            StrokeKind::Inside,
        );
        icons::draw(
            p,
            Rect::from_min_size(
                pos2(search_rect.left() + 10.0, search_rect.center().y - 8.0),
                vec2(16.0, 16.0),
            ),
            Icon::Search,
            MUTED(),
            2.0,
        );
        let clear_space = if self.catalog.query.is_empty() {
            8.0
        } else {
            32.0
        };
        let edit_rect = Rect::from_min_size(
            pos2(search_rect.left() + 32.0, search_rect.top() + 7.0),
            vec2((search_rect.width() - 32.0 - clear_space).max(40.0), 22.0),
        );
        // O campo desenha o texto que está digitando; quem guarda é o apply.
        let mut query = self.catalog.query.clone();
        let edit_resp = ui.put(
            edit_rect,
            egui::TextEdit::singleline(&mut query)
                .hint_text("Buscar pastas…")
                .frame(egui::Frame::NONE)
                .font(font(14.0, 400))
                .text_color(FOREGROUND())
                .align(egui::Align2::LEFT_CENTER),
        );
        if edit_resp.has_focus() {
            p.rect_stroke(
                search_rect,
                CornerRadius::same(RADIUS_CONTROL),
                Stroke::new(1.0, PRIMARY()),
                StrokeKind::Inside,
            );
        }
        if edit_resp.has_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Enter))
            && !self.catalog.mangas_mode
        {
            action.open_search_page = true;
        }
        if edit_resp.changed() {
            action.query = Some(query);
        }
        if !self.catalog.query.is_empty() {
            let clear_r = Rect::from_min_size(
                pos2(search_rect.right() - 30.0, cy - 15.0),
                vec2(28.0, 30.0),
            );
            let clr = ui
                .interact(clear_r, ui.scope_id().with("search-clear"), Sense::click())
                .on_hover_text("Limpar busca");
            icons::draw(
                p,
                Rect::from_center_size(clear_r.center(), vec2(14.0, 14.0)),
                Icon::X,
                if clr.hovered() { FOREGROUND() } else { MUTED() },
                2.0,
            );
            if clr.clicked() {
                action.search_clear = true;
            }
        }
        space.search = search_rect;
    }

    /// Breadcrumb entre a navegação e a busca: a raiz (Acervo ou Playlists), o nome da playlist
    /// aberta e os segmentos do caminho, cada um clicável.
    fn header_crumbs(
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

    pub(crate) fn search_popover(&mut self, ui: &mut egui::Ui, p: &egui::Painter, anchor: Rect) {
        let action = self.popover_draw(ui, p, anchor);
        self.apply_header(ui.ctx(), action);
    }

    /// Sugestões abaixo da busca. Só lê estado e devolve o destino clicado.
    fn popover_draw(&self, ui: &mut egui::Ui, p: &egui::Painter, anchor: Rect) -> HeaderAction {
        let mut action = HeaderAction::default();
        if self.catalog.query.trim().is_empty() || self.catalog.search_page {
            return action;
        }
        // Servidor primeiro (o nome da pasta é o que existe); o catálogo local só no fallback.
        let rows: Vec<(String, String, String)> = if !self.catalog.hits.is_empty() {
            self.catalog
                .hits
                .iter()
                .take(6)
                .map(|e| (e.name.clone(), e.folder(), "catálogo".to_owned()))
                .collect()
        } else if let Some(results) = &self.catalog.search {
            let (matched, others) = split_hits(&results.results, self.catalog.query.trim());
            matched
                .iter()
                .chain(others.iter())
                .take(6)
                .map(|r| (r.name.clone(), r.path.clone(), r.kind.clone()))
                .collect()
        } else {
            Vec::new()
        };

        let pw = anchor.width().max(320.0);
        let px = (anchor.right() - pw).max(16.0);
        let py = anchor.bottom() + 6.0;

        if rows.is_empty() {
            // Sem resultado e sem busca em andamento: ainda no debounce, não abre painel.
            if !self.catalog.search_loading && self.catalog.search.is_none() {
                return action;
            }
            let panel = Rect::from_min_size(pos2(px, py), vec2(pw, 48.0));
            p.rect_filled(panel, CornerRadius::same(RADIUS_TABLE), SURFACE());
            p.rect_stroke(
                panel,
                CornerRadius::same(RADIUS_TABLE),
                Stroke::new(1.0, BORDER()),
                StrokeKind::Inside,
            );
            let msg = if self.catalog.search_loading {
                "Buscando…"
            } else {
                "Nenhum resultado. Enter abre a busca completa."
            };
            text(
                p,
                pos2(panel.left() + 14.0, panel.center().y - 9.0),
                msg,
                font(13.0, 400),
                MUTED(),
            );
            return action;
        }

        let panel = Rect::from_min_size(
            pos2(px, py),
            vec2(pw, SUGGEST_INSET * 2.0 + rows.len() as f32 * SUGGEST_ROW_H),
        );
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
        let mut navigate = None;
        for (i, (name, path, kind)) in rows.iter().enumerate() {
            let row = Rect::from_min_size(
                pos2(
                    panel.left() + SUGGEST_INSET,
                    panel.top() + SUGGEST_INSET + i as f32 * SUGGEST_ROW_H,
                ),
                vec2(panel.width() - SUGGEST_INSET * 2.0, SUGGEST_ROW_BOX_H),
            );
            let resp = ui.interact(row, ui.scope_id().with(("sr", i)), Sense::click());
            if resp.hovered() {
                p.rect_filled(row, CornerRadius::same(6), SECONDARY_HALF());
            }
            text(
                p,
                pos2(row.left() + 10.0, row.top() + 4.0),
                &truncate(name, 34),
                font(13.0, 500),
                FOREGROUND(),
            );
            text(
                p,
                pos2(row.left() + 10.0, row.top() + 21.0),
                &truncate(path, 38),
                font(11.0, 400),
                MUTED(),
            );
            let kw = text_width_p(p, kind, font(11.0, 500));
            text(
                p,
                pos2(row.right() - kw - 10.0, row.top() + 12.0),
                kind,
                font(11.0, 500),
                MUTED(),
            );
            if resp.clicked() {
                navigate = Some(path.clone());
            }
        }
        if let Some(target) = navigate {
            action.nav = Some(target);
        }
        action
    }
}

/// Margem lateral do cabeçalho: a esquerda da marca e a direita dos botões.
const HEADER_PAD: f32 = 16.0;
/// Altura dos controles da linha do cabeçalho: botões, logo, abas, chip do perfil e os alvos
/// do breadcrumb. Todos centrados na linha, por isto a metade aparece nos desenhos.
const HEADER_CTRL_H: f32 = 32.0;
/// Passo entre os botões de navegação: 32 de botão e 4 de respiro.
const NAV_STEP: f32 = 36.0;
/// Altura da caixa de busca.
const SEARCH_H: f32 = 36.0;
/// Espaço entre os grupos da direita do cabeçalho: perfil, abas, toggle de visão e busca.
const HEADER_GAP: f32 = 12.0;
/// Passo entre as sugestões da busca, e a altura da caixa clicável dentro dele.
const SUGGEST_ROW_H: f32 = 44.0;
const SUGGEST_ROW_BOX_H: f32 = 40.0;
/// Respiro lateral das sugestões e o recuo do primeiro item no painel.
const SUGGEST_INSET: f32 = 8.0;
/// Altura a partir da qual o cabeçalho empilha a navegação embaixo da marca em vez de dividir a
/// mesma linha.
const HEADER_STACKED_H: f32 = 60.0;
/// Espaço que a busca cede para a navegação à esquerda e os botões à direita.
const SEARCH_RESERVED: f32 = 140.0;
/// Teto e piso da caixa de busca.
const SEARCH_MIN_W: f32 = 150.0;
const SEARCH_MAX_W: f32 = 250.0;
/// Espera entre a última tecla e a busca: o texto digitado só vira consulta depois disto.
const SEARCH_DEBOUNCE_S: f64 = 0.35;
/// Largura máxima do nome no chip do perfil, antes de cortar com reticências.
const PROFILE_NAME_W: f32 = 110.0;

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

/// Largura da caixa de busca: o que sobra entre a navegação e os botões da direita, com piso e teto
/// para não sumir em janela estreita nem engolir o breadcrumb em janela larga.
fn search_width(left: f32, right: f32) -> f32 {
    (right - left - SEARCH_RESERVED).clamp(SEARCH_MIN_W, SEARCH_MAX_W)
}

/// Largura do chip do perfil: o avatar, o respiro e o nome, que para de crescer no teto.
fn profile_pill_width(name_w: f32) -> f32 {
    44.0 + name_w.min(PROFILE_NAME_W)
}

/// Os dois botões de visão dentro do container que os agrupa: grade à esquerda, lista ao lado.
fn view_toggle_buttons(box_rect: Rect) -> (Rect, Rect) {
    let grid = Rect::from_min_size(box_rect.min + vec2(4.0, 4.0), vec2(32.0, 32.0));
    (grid, grid.translate(vec2(36.0, 0.0)))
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
mod tests {
    use super::*;

    #[test]
    fn o_caminho_vira_uma_faixa_de_migalhas_com_destino_por_segmento() {
        let trail = crumb_trail("Animes/Naruto/Temporada 1");
        assert_eq!(
            trail,
            [
                Crumb {
                    label: "Animes".to_owned(),
                    target: "Animes".to_owned()
                },
                Crumb {
                    label: "Naruto".to_owned(),
                    target: "Animes/Naruto".to_owned()
                },
                Crumb {
                    label: "Temporada 1".to_owned(),
                    target: "Animes/Naruto/Temporada 1".to_owned()
                },
            ]
        );
    }

    #[test]
    fn no_acervo_a_faixa_e_vazia_e_a_barra_sobrando_nao_cria_migalha() {
        assert!(crumb_trail("").is_empty());
        assert_eq!(crumb_trail("/").len(), 0);
        assert_eq!(
            crumb_trail("Animes/").len(),
            1,
            "barra no fim não abre segmento vazio"
        );
        assert_eq!(crumb_trail("Animes/").len(), crumb_trail("Animes").len());
    }

    #[test]
    fn a_busca_fica_entre_o_piso_e_o_teto() {
        assert_eq!(
            search_width(0.0, 1000.0),
            SEARCH_MAX_W,
            "janela larga não estica a busca"
        );
        assert_eq!(
            search_width(0.0, 200.0),
            SEARCH_MIN_W,
            "janela estreita não some com ela"
        );
        assert_eq!(
            search_width(100.0, 440.0),
            200.0,
            "no meio do intervalo a busca cede o que sobra"
        );
    }

    #[test]
    fn o_chip_do_perfil_para_de_crescer_no_teto_do_nome() {
        assert_eq!(profile_pill_width(30.0), 74.0);
        assert_eq!(profile_pill_width(200.0), 44.0 + PROFILE_NAME_W);
    }

    #[test]
    fn os_dois_botoes_de_visao_ficam_lado_a_lado_dentro_do_container() {
        let caixa = Rect::from_min_size(pos2(10.0, 20.0), vec2(76.0, 40.0));
        let (grade, lista) = view_toggle_buttons(caixa);
        assert_eq!(
            grade.min,
            pos2(14.0, 24.0),
            "4 px de respiro dentro do container"
        );
        assert_eq!(grade.size(), vec2(32.0, 32.0));
        assert_eq!(lista.left(), grade.right() + 4.0);
        assert!(caixa.contains_rect(grade) && caixa.contains_rect(lista));
    }
}
