//! Barra lateral: a árvore de diretórios (Acervo e pastas), as playlists e os favoritos,
//! com rolagem própria. O estado de navegação e seleção fica em `main.rs`.

use super::*;

impl App {
    pub(crate) fn sidebar(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        let fav_header_h = 38.0;
        let fav_list_h = if self.favorites_open {
            if self.favorites.is_empty() {
                40.0
            } else {
                (self.favorites.len() as f32) * 34.0 + 8.0
            }
        } else {
            0.0
        };
        let fav_total_h = fav_header_h + fav_list_h;
        let pl_header_h = 38.0;
        let pl_list_h = if self.playlists.playlists.is_empty() {
            40.0
        } else {
            (self.playlists.playlists.len() as f32) * 34.0 + 8.0
        };
        let pl_total_h = pl_header_h + pl_list_h;
        // Árvore provisória: o núcleo ainda não mantém árvore recursiva em cache,
        // então montamos os nós com os segmentos do caminho atual + pastas da listagem corrente.
        let mut nodes: Vec<(usize, String, String, bool)> = Vec::new();
        nodes.push((0, "Acervo".to_owned(), String::new(), self.path.is_empty()));

        let mut acc = String::new();
        let mut depth = 1usize;
        for seg in self.path.split('/').filter(|s| !s.is_empty()) {
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(seg);
            let is_active = acc == self.path;
            nodes.push((depth, seg.to_owned(), acc.clone(), is_active));
            depth += 1;
        }

        if let Some(listing) = &self.listing {
            for f in listing.files.iter().filter(|f| f.is_directory) {
                nodes.push((depth, f.name.clone(), join_path(&self.path, &f.name), false));
            }
        }

        // Se as seções fixas deixarem pouco espaço, role toda a barra lateral.
        let visible = rect;
        let tree_h = nodes.len() as f32 * 34.0 + 44.0;
        let sections_h = pl_total_h + fav_total_h;
        let scroll_all = rect.height() - sections_h < 110.0
            || self.playlists.playlists.len() > 5
            || (self.favorites_open && self.favorites.len() > 5);
        let scroll_area = if scroll_all {
            rect
        } else {
            Rect::from_min_max(rect.min, rect.max - vec2(0.0, sections_h))
        };
        if ui.rect_contains_pointer(scroll_area) {
            self.sidebar_scroll -= ui.input(|i| i.smooth_scroll_delta.y);
        }
        let max_scroll = (tree_h + sections_h - visible.height()).max(0.0);
        self.sidebar_scroll = self.sidebar_scroll.clamp(0.0, max_scroll);
        let mut rect = visible;
        let tree_offset = if scroll_all {
            rect.max.y += max_scroll;
            rect = rect.translate(vec2(0.0, -self.sidebar_scroll));
            0.0
        } else {
            self.sidebar_scroll
        };
        let clipped = p.with_clip_rect(p.clip_rect().intersect(visible));
        let p = &clipped;
        let fav_rect = Rect::from_min_max(pos2(rect.left(), rect.bottom() - fav_total_h), rect.max);
        let pl_rect = Rect::from_min_max(
            pos2(rect.left(), fav_rect.top() - pl_total_h),
            pos2(rect.right(), fav_rect.top()),
        );
        let tree_rect = Rect::from_min_max(rect.min, pos2(rect.right(), pl_rect.top()));
        let tree_clip = p.with_clip_rect(p.clip_rect().intersect(tree_rect));
        let tp = &tree_clip;
        text(tp, pos2(tree_rect.left() + 14.0, tree_rect.top() + 12.0 - tree_offset), "DIRETÓRIOS", font(11.0, 600), MUTED());

        let mut nav_target = None;
        let mut fav_toggle = None;

        for (i, (level, label, node_path, active)) in nodes.iter().enumerate() {
            let y = tree_rect.top() + 34.0 + i as f32 * 34.0 - tree_offset;
            let row = Rect::from_min_size(pos2(tree_rect.left() + 8.0, y), vec2(tree_rect.width() - 16.0, 32.0));
            if !tp.clip_rect().intersects(row) {
                continue;
            }
            let indent = (*level as f32 * 14.0).min(70.0);
            let star_rect = Rect::from_min_size(pos2(row.right() - 28.0, row.top() + 2.0), vec2(28.0, 28.0));
            let item_hit = Rect::from_min_max(row.min, pos2(star_rect.left() - 2.0, row.bottom()));

            let resp = ui.interact(item_hit.intersect(tree_clip.clip_rect()), ui.scope_id().with(("tree", i)), Sense::click());
            let hovered = resp.hovered();

            if *active {
                tp.rect_filled(row, CornerRadius::same(RADIUS_CONTROL), PRIMARY_TEN());
                tp.rect_stroke(row, CornerRadius::same(RADIUS_CONTROL), Stroke::new(1.0, PRIMARY_THIRTY()), StrokeKind::Inside);
            } else if hovered {
                tp.rect_filled(row, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
            }
            draw_focus_ring(tp, row, RADIUS_CONTROL, resp.has_focus());

            let icon = if node_path.is_empty() { Icon::Home } else { Icon::Folder };
            let icon_color = if *active { PRIMARY() } else if hovered { FOREGROUND() } else { MUTED() };
            let text_color = FOREGROUND();

            icons::draw(
                tp,
                Rect::from_min_size(pos2(row.left() + 8.0 + indent, row.center().y - 8.0), vec2(16.0, 16.0)),
                icon,
                icon_color,
                2.0,
            );
            let max_chars = ((row.width() - indent - 64.0) / 7.2).max(8.0) as usize;
            text(
                tp,
                pos2(row.left() + 30.0 + indent, row.center().y - 8.0),
                &truncate(label, max_chars),
                font(13.0, if *active { 600 } else { 500 }),
                text_color,
            );

            if !node_path.is_empty() {
                let is_fav = self.is_favorite(node_path);
                let star_resp = ui
                    .interact(star_rect.intersect(tree_clip.clip_rect()), ui.scope_id().with(("tree-fav", i)), Sense::click())
                    .on_hover_text(if is_fav { "Remover dos favoritos" } else { "Adicionar aos favoritos" });
                if is_fav || hovered || star_resp.hovered() {
                    icons::draw(
                        tp,
                        Rect::from_center_size(star_rect.center(), vec2(14.0, 14.0)),
                        Icon::Star,
                        if is_fav { WARNING() } else if star_resp.hovered() { FOREGROUND() } else { MUTED() },
                        2.0,
                    );
                }
                if star_resp.clicked() {
                    fav_toggle = Some(node_path.clone());
                }
            }

            if resp.clicked() && !*active {
                nav_target = Some(node_path.clone());
            }
        }

        // Playlists: criar no "+", abrir no clique.
        p.hline(pl_rect.left()..=pl_rect.right(), pl_rect.top(), Stroke::new(1.0, BORDER_HALF()));
        text(p, pos2(pl_rect.left() + 14.0, pl_rect.top() + 12.0), "PLAYLISTS", font(11.0, 600), MUTED());
        let plus = Rect::from_min_size(pos2(pl_rect.right() - 36.0, pl_rect.top() + 5.0), vec2(28.0, 28.0));
        let plus_resp = ui.interact(plus.intersect(visible), ui.scope_id().with("pl-new"), Sense::click()).on_hover_text("Nova playlist");
        icons::draw(
            p,
            Rect::from_center_size(plus.center(), vec2(14.0, 14.0)),
            Icon::Plus,
            if plus_resp.hovered() { PRIMARY() } else { MUTED() },
            2.0,
        );
        if plus_resp.clicked() {
            let id = self.playlists.create("");
            let _ = playlist::save(&self.playlists);
            self.open_playlist(ui.ctx(), id);
        }

        if self.playlists.playlists.is_empty() {
            text(
                p,
                pos2(pl_rect.left() + 14.0, pl_rect.top() + 48.0),
                "Nenhuma playlist ainda",
                font(12.0, 400),
                MUTED(),
            );
        } else {
            let mut open = None;
            let mut remove = None;
            for (i, pl) in self.playlists.playlists.iter().enumerate() {
                let row = Rect::from_min_size(
                    pos2(pl_rect.left() + 8.0, pl_rect.top() + 38.0 + i as f32 * 34.0),
                    vec2(pl_rect.width() - 16.0, 32.0),
                );
                if !visible.intersects(row) {
                    continue;
                }
                let del_rect = Rect::from_min_size(pos2(row.right() - 28.0, row.top() + 2.0), vec2(28.0, 28.0));
                let hit = Rect::from_min_max(row.min, pos2(del_rect.left() - 2.0, row.bottom()));
                let resp = ui.interact(hit.intersect(visible), ui.scope_id().with(("pl-item", i)), Sense::click());
                let active = self.active_playlist == Some(pl.id);
                if active {
                    p.rect_filled(row, CornerRadius::same(RADIUS_CONTROL), PRIMARY_TEN());
                    p.rect_stroke(
                        row,
                        CornerRadius::same(RADIUS_CONTROL),
                        Stroke::new(1.0, PRIMARY_THIRTY()),
                        StrokeKind::Inside,
                    );
                } else if resp.hovered() {
                    p.rect_filled(row, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
                }
                icons::draw(
                    p,
                    Rect::from_center_size(pos2(row.left() + 17.0, row.center().y), vec2(14.0, 14.0)),
                    Icon::List,
                    if active { PRIMARY() } else { MUTED() },
                    2.0,
                );
                text(
                    p,
                    pos2(row.left() + 36.0, row.center().y - 8.0),
                    &truncate(&pl.name, 20),
                    font(13.0, if active { 600 } else { 500 }),
                    if active { FOREGROUND() } else { MUTED() },
                );
                // Lixeira no hover da linha: excluir playlist (pede confirmação).
                let del_resp = ui
                    .interact(del_rect.intersect(visible), ui.scope_id().with(("pl-rm", i)), Sense::click())
                    .on_hover_text("Excluir playlist");
                if resp.hovered() || del_resp.hovered() {
                    icons::draw(
                        p,
                        Rect::from_center_size(del_rect.center(), vec2(12.0, 12.0)),
                        Icon::X,
                        if del_resp.hovered() { DESTRUCTIVE() } else { MUTED() },
                        2.0,
                    );
                }
                if del_resp.clicked() {
                    remove = Some(pl.id);
                } else if resp.clicked() {
                    open = Some(pl.id);
                }
            }
            if let Some(id) = remove {
                self.pl_delete = Some(id);
            }
            if let Some(id) = open {
                self.open_playlist(ui.ctx(), id);
            }
        }

        // Seção colapsável de Favoritos.
        p.hline(fav_rect.left()..=fav_rect.right(), fav_rect.top(), Stroke::new(1.0, BORDER_HALF()));
        let fav_hdr = Rect::from_min_size(fav_rect.min, vec2(fav_rect.width(), fav_header_h));
        let hdr_resp = ui.interact(fav_hdr.intersect(visible), ui.scope_id().with("fav-toggle"), Sense::click());
        if hdr_resp.hovered() {
            p.rect_filled(fav_hdr, CornerRadius::ZERO, SECONDARY_HALF());
        }
        icons::draw(
            p,
            Rect::from_min_size(pos2(fav_hdr.left() + 14.0, fav_hdr.center().y - 7.0), vec2(14.0, 14.0)),
            Icon::Star,
            WARNING(),
            2.0,
        );
        text(p, pos2(fav_hdr.left() + 34.0, fav_hdr.center().y - 8.0), "Favoritos", font(13.0, 600), FOREGROUND());
        icons::draw(
            p,
            Rect::from_min_size(pos2(fav_hdr.right() - 26.0, fav_hdr.center().y - 7.0), vec2(14.0, 14.0)),
            if self.favorites_open { Icon::ChevronDown } else { Icon::ChevronRight },
            MUTED(),
            2.0,
        );
        if hdr_resp.clicked() {
            self.favorites_open = !self.favorites_open;
        }

        if self.favorites_open {
            if self.favorites.is_empty() {
                text(
                    p,
                    pos2(fav_rect.left() + 14.0, fav_hdr.bottom() + 10.0),
                    "Nenhum favorito ainda",
                    font(12.0, 400),
                    MUTED(),
                );
            } else {
                for (i, fav) in self.favorites.iter().enumerate() {
                    let row = Rect::from_min_size(
                        pos2(fav_rect.left() + 8.0, fav_hdr.bottom() + 4.0 + i as f32 * 34.0),
                        vec2(fav_rect.width() - 16.0, 32.0),
                    );
                    if !visible.intersects(row) {
                        continue;
                    }
                    let rm_rect = Rect::from_min_size(pos2(row.right() - 28.0, row.top() + 2.0), vec2(28.0, 28.0));
                    let hit = Rect::from_min_max(row.min, pos2(rm_rect.left() - 2.0, row.bottom()));
                    let resp = ui.interact(hit.intersect(visible), ui.scope_id().with(("fav-item", i)), Sense::click());
                    let active = fav == &self.path;
                    if active {
                        p.rect_filled(row, CornerRadius::same(RADIUS_CONTROL), PRIMARY_TEN());
                    } else if resp.hovered() {
                        p.rect_filled(row, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
                    }
                    icons::draw(
                        p,
                        Rect::from_min_size(pos2(row.left() + 8.0, row.center().y - 7.0), vec2(14.0, 14.0)),
                        Icon::Folder,
                        if active { PRIMARY() } else { MUTED() },
                        2.0,
                    );
                    let display = fav.rsplit('/').next().unwrap_or(fav);
                    text(
                        p,
                        pos2(row.left() + 28.0, row.center().y - 8.0),
                        &truncate(display, 20),
                        font(13.0, 500),
                        if active { FOREGROUND() } else { FOREGROUND() },
                    );
                    let rm_resp = ui
                        .interact(rm_rect.intersect(visible), ui.scope_id().with(("fav-rm", i)), Sense::click())
                        .on_hover_text("Remover favorito");
                    if resp.hovered() || rm_resp.hovered() {
                        icons::draw(
                            p,
                            Rect::from_center_size(rm_rect.center(), vec2(12.0, 12.0)),
                            Icon::X,
                            if rm_resp.hovered() { DESTRUCTIVE() } else { MUTED() },
                            2.0,
                        );
                    }
                    if rm_resp.clicked() {
                        fav_toggle = Some(fav.clone());
                    } else if resp.clicked() && !active {
                        nav_target = Some(fav.clone());
                    }
                }
            }
        }

        if let Some(p_fav) = fav_toggle {
            self.toggle_favorite(&p_fav);
        }
        if let Some(target) = nav_target {
            self.go(ui.ctx(), target);
        }
    }

}
