//! Barra lateral: a árvore de diretórios (Acervo e pastas), as playlists e os favoritos,
//! com rolagem própria. O estado de navegação e seleção fica em `main.rs`.

use super::*;

impl App {
    pub(crate) fn sidebar(&mut self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) {
        let action = self.sidebar_draw(ui, p, rect);
        self.apply_sidebar(ui.ctx(), action);
    }

    /// Executa o que o desenho da barra pediu. Só aqui o estado muda.
    fn apply_sidebar(&mut self, ctx: &egui::Context, action: SidebarAction) {
        if let Some(scroll) = action.scroll {
            self.explorer.sidebar_scroll = scroll;
        }
        if action.toggle_favorites {
            self.favorites_open = !self.favorites_open;
        }
        if let Some(id) = action.delete_playlist {
            self.pl_delete = Some(id);
        }
        if action.new_playlist {
            let id = self.playlists.store.create("");
            self.playlists.save();
            self.open_playlist(ctx, id);
            // A linha nova só aparece no próximo quadro: sem isto a barra pode ficar parada
            // mostrando "Nenhuma playlist ainda" até o próximo evento.
            ctx.request_repaint();
        }
        if let Some(id) = action.open_playlist {
            self.open_playlist(ctx, id);
        }
        if let Some(path) = action.favorite {
            self.toggle_favorite(&path);
        }
        if let Some(target) = action.nav {
            self.go(ctx, target);
        }
    }

    /// A barra inteira: árvore, playlists e favoritos, com a rolagem própria. Só lê estado e devolve
    /// o que os cliques pediram.
    fn sidebar_draw(&self, ui: &mut egui::Ui, p: &egui::Painter, rect: Rect) -> SidebarAction {
        let heights = sidebar_heights(
            self.favorites_open,
            self.favorites.len(),
            self.playlists.store.playlists.len(),
        );
        let nodes = sidebar_nodes(&self.explorer.path, self.explorer.listing.as_ref());

        // Se as seções fixas deixarem pouco espaço, role toda a barra lateral.
        let visible = rect;
        let tree_h = nodes.len() as f32 * SIDEBAR_ROW_H + SIDEBAR_TREE_PAD;
        let sections_h = heights.total();
        let scroll_all = rect.height() - sections_h < 110.0
            || self.playlists.store.playlists.len() > 5
            || (self.favorites_open && self.favorites.len() > 5);
        let scroll_area = if scroll_all {
            rect
        } else {
            Rect::from_min_max(rect.min, rect.max - vec2(0.0, sections_h))
        };
        let mut scroll = self.explorer.sidebar_scroll;
        if ui.rect_contains_pointer(scroll_area) {
            scroll -= ui.input(|i| i.smooth_scroll_delta.y);
        }
        let max_scroll = (tree_h + sections_h - visible.height()).max(0.0);
        let scroll = scroll.clamp(0.0, max_scroll);
        let mut rect = visible;
        let tree_offset = if scroll_all {
            rect.max.y += max_scroll;
            rect = rect.translate(vec2(0.0, -scroll));
            0.0
        } else {
            scroll
        };
        let clipped = p.with_clip_rect(p.clip_rect().intersect(visible));
        let p = &clipped;
        let (tree_rect, pl_rect, fav_rect) = sidebar_section_rects(rect, &heights);
        let tree_clip = p.with_clip_rect(p.clip_rect().intersect(tree_rect));
        let tp = &tree_clip;
        text(
            tp,
            pos2(
                tree_rect.left() + SIDEBAR_SECTION_PAD,
                tree_rect.top() + SIDEBAR_SECTION_TOP - tree_offset,
            ),
            "DIRETÓRIOS",
            font(11.0, 600),
            MUTED(),
        );

        let mut action = self.sidebar_tree(
            ui,
            tp,
            TreeSpec {
                rect: tree_rect,
                offset: tree_offset,
                nodes: &nodes,
            },
        );
        action.merge(self.sidebar_playlists(ui, p, pl_rect, visible));
        // Os favoritos pintam depois da árvore, então o clique deles é o que vale.
        action.merge(self.sidebar_favorites(ui, p, fav_rect, visible));
        action.scroll = Some(scroll);

        action
    }

    /// Árvore de diretórios: uma linha por pasta, com a estrela de favorito e o item ativo marcado.
    /// Os cliques saem como ação para aplicar depois de desenhar.
    fn sidebar_tree(&self, ui: &mut egui::Ui, tp: &egui::Painter, spec: TreeSpec) -> SidebarAction {
        let TreeSpec {
            rect: tree_rect,
            offset: tree_offset,
            nodes,
        } = spec;
        let mut action = SidebarAction::default();

        for (i, node) in nodes.iter().enumerate() {
            let y = tree_rect.top() + SIDEBAR_ROW_H + i as f32 * SIDEBAR_ROW_H - tree_offset;
            let row = Rect::from_min_size(
                pos2(tree_rect.left() + SIDEBAR_ROW_INSET, y),
                vec2(
                    tree_rect.width() - SIDEBAR_ROW_INSET * 2.0,
                    SIDEBAR_ROW_BOX_H,
                ),
            );
            if !tp.clip_rect().intersects(row) {
                continue;
            }
            let indent = (node.level as f32 * SIDEBAR_INDENT).min(SIDEBAR_INDENT * 5.0);
            let star_rect = Rect::from_min_size(
                pos2(row.right() - SIDEBAR_HIT, row.top() + 2.0),
                vec2(SIDEBAR_HIT, SIDEBAR_HIT),
            );
            let item_hit = Rect::from_min_max(row.min, pos2(star_rect.left() - 2.0, row.bottom()));

            let resp = ui.interact(
                item_hit.intersect(tp.clip_rect()),
                ui.scope_id().with(("tree", i)),
                Sense::click(),
            );
            let hovered = resp.hovered();

            if node.active {
                tp.rect_filled(row, CornerRadius::same(RADIUS_CONTROL), PRIMARY_TEN());
                tp.rect_stroke(
                    row,
                    CornerRadius::same(RADIUS_CONTROL),
                    Stroke::new(1.0, PRIMARY_THIRTY()),
                    StrokeKind::Inside,
                );
            } else if hovered {
                tp.rect_filled(row, CornerRadius::same(RADIUS_CONTROL), SECONDARY_HALF());
            }
            draw_focus_ring(tp, row, RADIUS_CONTROL, resp.has_focus());

            let icon = if node.path.is_empty() {
                Icon::Home
            } else {
                Icon::Folder
            };
            let icon_color = if node.active {
                PRIMARY()
            } else if hovered {
                FOREGROUND()
            } else {
                MUTED()
            };
            let text_color = FOREGROUND();

            icons::draw(
                tp,
                Rect::from_min_size(
                    pos2(
                        row.left() + SIDEBAR_ROW_INSET + indent,
                        row.center().y - 8.0,
                    ),
                    vec2(16.0, 16.0),
                ),
                icon,
                icon_color,
                2.0,
            );
            let max_chars = ((row.width() - indent - 64.0) / 7.2).max(8.0) as usize;
            text(
                tp,
                pos2(row.left() + 30.0 + indent, row.center().y - 8.0),
                &truncate(&node.label, max_chars),
                font(13.0, if node.active { 600 } else { 500 }),
                text_color,
            );

            if !node.path.is_empty() {
                let is_fav = self.is_favorite(&node.path);
                let star_resp = ui
                    .interact(
                        star_rect.intersect(tp.clip_rect()),
                        ui.scope_id().with(("tree-fav", i)),
                        Sense::click(),
                    )
                    .on_hover_text(if is_fav {
                        "Remover dos favoritos"
                    } else {
                        "Adicionar aos favoritos"
                    });
                if is_fav || hovered || star_resp.hovered() {
                    icons::draw(
                        tp,
                        Rect::from_center_size(
                            star_rect.center(),
                            vec2(SIDEBAR_ICON, SIDEBAR_ICON),
                        ),
                        Icon::Star,
                        if is_fav {
                            WARNING()
                        } else if star_resp.hovered() {
                            FOREGROUND()
                        } else {
                            MUTED()
                        },
                        2.0,
                    );
                }
                if star_resp.clicked() {
                    action.favorite = Some(node.path.clone());
                }
            }

            if resp.clicked() && !node.active {
                action.nav = Some(node.path.clone());
            }
        }

        action
    }

    /// Playlists: criar no "+", abrir no clique, excluir no X (que pede confirmação).
    fn sidebar_playlists(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        pl_rect: Rect,
        visible: Rect,
    ) -> SidebarAction {
        let mut action = SidebarAction::default();
        // Playlists: criar no "+", abrir no clique.
        p.hline(
            pl_rect.left()..=pl_rect.right(),
            pl_rect.top(),
            Stroke::new(1.0, BORDER_HALF()),
        );
        text(
            p,
            pos2(
                pl_rect.left() + SIDEBAR_SECTION_PAD,
                pl_rect.top() + SIDEBAR_SECTION_TOP,
            ),
            "PLAYLISTS",
            font(11.0, 600),
            MUTED(),
        );
        let plus = Rect::from_min_size(
            pos2(pl_rect.right() - 36.0, pl_rect.top() + 5.0),
            vec2(SIDEBAR_HIT, SIDEBAR_HIT),
        );
        let plus_resp = ui
            .interact(
                plus.intersect(visible),
                ui.scope_id().with("pl-new"),
                Sense::click(),
            )
            .on_hover_text("Nova playlist");
        icons::draw(
            p,
            Rect::from_center_size(plus.center(), vec2(SIDEBAR_ICON, SIDEBAR_ICON)),
            Icon::Plus,
            if plus_resp.hovered() {
                PRIMARY()
            } else {
                MUTED()
            },
            2.0,
        );
        if plus_resp.clicked() {
            action.new_playlist = true;
        }

        if self.playlists.store.playlists.is_empty() {
            text(
                p,
                pos2(pl_rect.left() + SIDEBAR_SECTION_PAD, pl_rect.top() + 48.0),
                "Nenhuma playlist ainda",
                font(12.0, 400),
                MUTED(),
            );
        } else {
            let mut open = None;
            let mut remove = None;
            for (i, pl) in self.playlists.store.playlists.iter().enumerate() {
                let row = sidebar_row_rect(pl_rect, pl_rect.top() + SIDEBAR_HEADER_H, i);
                if !visible.intersects(row) {
                    continue;
                }
                let active = self.playlists.active == Some(pl.id);
                let line = RowLine {
                    rect: row,
                    clip: visible,
                    id: ui.scope_id().with(("pl-item", i)),
                    x_id: ui.scope_id().with(("pl-rm", i)),
                    x_tooltip: "Excluir playlist",
                    active,
                    outline: true,
                    radius: RADIUS_CONTROL,
                    x_offset: vec2(-SIDEBAR_HIT, 2.0),
                    x_size: SIDEBAR_HIT,
                    x_icon: SIDEBAR_ICON_SM,
                };
                let hit = line.show(ui, p, || {
                    icons::draw(
                        p,
                        Rect::from_center_size(
                            pos2(row.left() + 17.0, row.center().y),
                            vec2(SIDEBAR_ICON, SIDEBAR_ICON),
                        ),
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
                });
                // O X pede confirmação antes de excluir.
                if hit.x {
                    remove = Some(pl.id);
                } else if hit.row {
                    open = Some(pl.id);
                }
            }
            action.delete_playlist = remove;
            action.open_playlist = open;
        }

        action
    }

    /// Favoritos: cabeçalho que recolhe a seção e as pastas marcadas com a estrela.
    fn sidebar_favorites(
        &self,
        ui: &mut egui::Ui,
        p: &egui::Painter,
        fav_rect: Rect,
        visible: Rect,
    ) -> SidebarAction {
        let mut action = SidebarAction::default();

        // Seção colapsável de Favoritos.
        p.hline(
            fav_rect.left()..=fav_rect.right(),
            fav_rect.top(),
            Stroke::new(1.0, BORDER_HALF()),
        );
        let fav_hdr = Rect::from_min_size(fav_rect.min, vec2(fav_rect.width(), SIDEBAR_HEADER_H));
        let hdr_resp = ui.interact(
            fav_hdr.intersect(visible),
            ui.scope_id().with("fav-toggle"),
            Sense::click(),
        );
        if hdr_resp.hovered() {
            p.rect_filled(fav_hdr, CornerRadius::ZERO, SECONDARY_HALF());
        }
        icons::draw(
            p,
            Rect::from_min_size(
                pos2(fav_hdr.left() + 14.0, fav_hdr.center().y - 7.0),
                vec2(SIDEBAR_ICON, SIDEBAR_ICON),
            ),
            Icon::Star,
            WARNING(),
            2.0,
        );
        text(
            p,
            pos2(fav_hdr.left() + 34.0, fav_hdr.center().y - 8.0),
            "Favoritos",
            font(13.0, 600),
            FOREGROUND(),
        );
        icons::draw(
            p,
            Rect::from_min_size(
                pos2(fav_hdr.right() - 26.0, fav_hdr.center().y - 7.0),
                vec2(SIDEBAR_ICON, SIDEBAR_ICON),
            ),
            if self.favorites_open {
                Icon::ChevronDown
            } else {
                Icon::ChevronRight
            },
            MUTED(),
            2.0,
        );
        if hdr_resp.clicked() {
            action.toggle_favorites = true;
        }

        if self.favorites_open {
            if self.favorites.is_empty() {
                text(
                    p,
                    pos2(
                        fav_rect.left() + SIDEBAR_SECTION_PAD,
                        fav_hdr.bottom() + 10.0,
                    ),
                    "Nenhum favorito ainda",
                    font(12.0, 400),
                    MUTED(),
                );
            } else {
                for (i, fav) in self.favorites.iter().enumerate() {
                    let row = sidebar_row_rect(fav_rect, fav_hdr.bottom() + 4.0, i);
                    if !visible.intersects(row) {
                        continue;
                    }
                    let active = fav == &self.explorer.path;
                    let line = RowLine {
                        rect: row,
                        clip: visible,
                        id: ui.scope_id().with(("fav-item", i)),
                        x_id: ui.scope_id().with(("fav-rm", i)),
                        x_tooltip: "Remover favorito",
                        active,
                        outline: false,
                        radius: RADIUS_CONTROL,
                        x_offset: vec2(-SIDEBAR_HIT, 2.0),
                        x_size: SIDEBAR_HIT,
                        x_icon: SIDEBAR_ICON_SM,
                    };
                    let hit = line.show(ui, p, || {
                        icons::draw(
                            p,
                            Rect::from_min_size(
                                pos2(row.left() + SIDEBAR_ROW_INSET, row.center().y - 7.0),
                                vec2(SIDEBAR_ICON, SIDEBAR_ICON),
                            ),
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
                            FOREGROUND(),
                        );
                    });
                    if hit.x {
                        action.favorite = Some(fav.clone());
                    } else if hit.row && !active {
                        action.nav = Some(fav.clone());
                    }
                }
            }
        }

        action
    }
}

/// Passo entre linhas das três listas da barra lateral. A caixa clicável dentro do passo é
/// um pouco menor: SIDEBAR_ROW_BOX_H.
const SIDEBAR_ROW_H: f32 = 34.0;
/// Altura da caixa clicável da linha, dentro do passo de 34 px.
const SIDEBAR_ROW_BOX_H: f32 = 32.0;
/// Recuo lateral das linhas, dos dois lados.
const SIDEBAR_ROW_INSET: f32 = 8.0;
/// Lado da alça de clique dos botões da ponta da linha: estrela, X e o "+".
const SIDEBAR_HIT: f32 = 28.0;
/// Recuo do título de uma seção fixa e dos seus avisos de lista vazia.
const SIDEBAR_SECTION_PAD: f32 = 14.0;
/// Distância do topo da seção até o título dela.
const SIDEBAR_SECTION_TOP: f32 = 12.0;
/// Lado do ícone das linhas e dos botões da ponta.
const SIDEBAR_ICON: f32 = 14.0;
/// Lado do X de excluir, um pouco menor que o ícone da linha.
const SIDEBAR_ICON_SM: f32 = 12.0;
/// Recuo de um nível da árvore de diretórios; o total para em cinco níveis.
const SIDEBAR_INDENT: f32 = 14.0;
/// Altura do cabeçalho de uma seção fixa (PLAYLISTS, Favoritos).
const SIDEBAR_HEADER_H: f32 = 38.0;
/// Espaço entre o título DIRETÓRIOS e a primeira linha da árvore.
const SIDEBAR_TREE_PAD: f32 = 44.0;
/// Altura reservada quando a lista está vazia, para o aviso caber.
const SIDEBAR_EMPTY_H: f32 = 40.0;
/// Respiro embaixo da última linha de playlists e favoritos.
const SIDEBAR_LIST_PAD: f32 = 8.0;

/// O que os cliques da barra pedem, guardado para aplicar depois de desenhar: mexer nas listas no
/// meio do laço que as percorre não compila.
#[derive(Default)]
struct SidebarAction {
    /// Pasta a abrir.
    nav: Option<String>,
    /// Pasta para marcar ou desmarcar como favorita.
    favorite: Option<String>,
    /// Criar uma playlist vazia e abrir (o "+").
    new_playlist: bool,
    /// Playlist a abrir.
    open_playlist: Option<u64>,
    /// Playlist cuja exclusão foi pedida: o X abre a confirmação.
    delete_playlist: Option<u64>,
    /// Abrir ou recolher a seção de favoritos.
    toggle_favorites: bool,
    /// Rolagem da barra, já travada no que cabe.
    scroll: Option<f32>,
}

impl SidebarAction {
    /// Junta o que outra seção pediu. Quem entra por último vence nos campos que duas seções
    /// disputam: os favoritos pintam por cima da árvore, então o clique deles é o que vale.
    fn merge(&mut self, other: Self) {
        self.nav = other.nav.or(self.nav.take());
        self.favorite = other.favorite.or(self.favorite.take());
        self.new_playlist |= other.new_playlist;
        self.open_playlist = other.open_playlist.or(self.open_playlist);
        self.delete_playlist = other.delete_playlist.or(self.delete_playlist);
        self.toggle_favorites |= other.toggle_favorites;
        self.scroll = other.scroll.or(self.scroll);
    }
}

/// A caixa clicável da linha `i` de uma seção da barra: recuo lateral dos dois lados, o passo fixo
/// e, em `first_y`, onde a linha zero começa.
fn sidebar_row_rect(section: Rect, first_y: f32, i: usize) -> Rect {
    Rect::from_min_size(
        pos2(
            section.left() + SIDEBAR_ROW_INSET,
            first_y + i as f32 * SIDEBAR_ROW_H,
        ),
        vec2(section.width() - SIDEBAR_ROW_INSET * 2.0, SIDEBAR_ROW_BOX_H),
    )
}

/// Uma linha da árvore de diretórios: recuo, rótulo, caminho e se é a pasta aberta.
struct TreeRow {
    level: usize,
    label: String,
    path: String,
    active: bool,
}

/// A árvore de diretórios num quadro: a faixa dela, quanto já rolou e as linhas a desenhar.
#[derive(Clone, Copy)]
struct TreeSpec<'a> {
    rect: Rect,
    offset: f32,
    nodes: &'a [TreeRow],
}

/// Árvore provisória: o núcleo ainda não mantém árvore recursiva em cache, então os nós saem dos
/// segmentos do caminho atual mais as pastas da listagem corrente.
fn sidebar_nodes(path: &str, listing: Option<&DirectoryListing>) -> Vec<TreeRow> {
    let mut rows = vec![TreeRow {
        level: 0,
        label: "Acervo".to_owned(),
        path: String::new(),
        active: path.is_empty(),
    }];
    let mut acc = String::new();
    let mut level = 1usize;
    for seg in path.split('/').filter(|s| !s.is_empty()) {
        if !acc.is_empty() {
            acc.push('/');
        }
        acc.push_str(seg);
        rows.push(TreeRow {
            level,
            label: seg.to_owned(),
            path: acc.clone(),
            active: acc == path,
        });
        level += 1;
    }
    if let Some(listing) = listing {
        for f in listing.files.iter().filter(|f| f.is_directory) {
            rows.push(TreeRow {
                level,
                label: f.name.clone(),
                path: join_path(path, &f.name),
                active: false,
            });
        }
    }
    rows
}

/// Altura das duas seções fixas embaixo da árvore: o cabeçalho está sempre lá, a lista só quando
/// tem o que mostrar ou está aberta (favoritos recolhem, playlists não).
struct SidebarHeights {
    favorites: f32,
    playlists: f32,
}

impl SidebarHeights {
    fn total(&self) -> f32 {
        self.favorites + self.playlists
    }
}

fn sidebar_heights(favorites_open: bool, favorites: usize, playlists: usize) -> SidebarHeights {
    let favorites_list = if favorites_open {
        if favorites == 0 {
            SIDEBAR_EMPTY_H
        } else {
            favorites as f32 * SIDEBAR_ROW_H + SIDEBAR_LIST_PAD
        }
    } else {
        0.0
    };
    let playlists_list = if playlists == 0 {
        SIDEBAR_EMPTY_H
    } else {
        playlists as f32 * SIDEBAR_ROW_H + SIDEBAR_LIST_PAD
    };
    SidebarHeights {
        favorites: SIDEBAR_HEADER_H + favorites_list,
        playlists: SIDEBAR_HEADER_H + playlists_list,
    }
}

/// Onde ficam a árvore, as playlists e os favoritos dentro da barra já deslocada pela rolagem: as
/// seções fixas encostam embaixo e a árvore fica com o que sobrar.
fn sidebar_section_rects(rect: Rect, heights: &SidebarHeights) -> (Rect, Rect, Rect) {
    let favorites = Rect::from_min_max(
        pos2(rect.left(), rect.bottom() - heights.favorites),
        rect.max,
    );
    let playlists = Rect::from_min_max(
        pos2(rect.left(), favorites.top() - heights.playlists),
        pos2(rect.right(), favorites.top()),
    );
    let tree = Rect::from_min_max(rect.min, pos2(rect.right(), playlists.top()));
    (tree, playlists, favorites)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> FileInfo {
        FileInfo {
            name: name.to_owned(),
            is_directory: true,
            size: 0,
            modified: String::new(),
            extension: None,
        }
    }

    fn listing(path: &str, nomes: &[&str]) -> DirectoryListing {
        DirectoryListing {
            path: path.to_owned(),
            parent: None,
            files: nomes.iter().map(|n| folder(n)).collect(),
        }
    }

    #[test]
    fn arvore_mostra_o_acervo_o_caminho_atual_e_as_pastas_da_pasta() {
        let l = listing("Animes/Naruto", &["Temporada 1", "Temporada 2"]);
        let rows = sidebar_nodes("Animes/Naruto", Some(&l));

        let rotulos: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(
            rotulos,
            ["Acervo", "Animes", "Naruto", "Temporada 1", "Temporada 2"]
        );
        assert_eq!(
            rows.iter().map(|r| r.level).collect::<Vec<_>>(),
            [0, 1, 2, 3, 3]
        );
        assert_eq!(
            rows.iter().map(|r| r.path.as_str()).collect::<Vec<_>>(),
            [
                "",
                "Animes",
                "Animes/Naruto",
                "Animes/Naruto/Temporada 1",
                "Animes/Naruto/Temporada 2"
            ]
        );
        assert_eq!(
            rows.iter().filter(|r| r.active).count(),
            1,
            "só a pasta aberta fica marcada"
        );
        assert!(rows[2].active, "a última pasta do caminho é a ativa");
    }

    #[test]
    fn no_acervo_a_arvore_tem_so_a_raiz_e_as_pastas_do_topo() {
        let rows = sidebar_nodes("", Some(&listing("", &["Animes", "Mangas"])));
        assert_eq!(rows.len(), 3);
        assert!(rows[0].active && rows[0].path.is_empty());
        assert_eq!(rows[1].path, "Animes");
        assert_eq!(rows[1].level, 1);
        assert_eq!(
            sidebar_nodes("", None).len(),
            1,
            "sem listagem carregada fica só o Acervo"
        );
    }

    #[test]
    fn altura_das_secoes_segue_o_conteudo_e_o_recolhimento() {
        let vazio = sidebar_heights(true, 0, 0);
        assert_eq!(vazio.favorites, SIDEBAR_HEADER_H + SIDEBAR_EMPTY_H);
        assert_eq!(vazio.playlists, SIDEBAR_HEADER_H + SIDEBAR_EMPTY_H);

        let recolhido = sidebar_heights(false, 3, 2);
        assert_eq!(
            recolhido.favorites, SIDEBAR_HEADER_H,
            "recolhido só ocupa o cabeçalho"
        );
        assert_eq!(
            recolhido.playlists,
            SIDEBAR_HEADER_H + 2.0 * SIDEBAR_ROW_H + SIDEBAR_LIST_PAD
        );

        let aberto = sidebar_heights(true, 3, 0);
        assert_eq!(
            aberto.favorites,
            SIDEBAR_HEADER_H + 3.0 * SIDEBAR_ROW_H + SIDEBAR_LIST_PAD
        );
        assert_eq!(aberto.total(), aberto.favorites + aberto.playlists);
    }

    #[test]
    fn secoes_fixas_encostam_embaixo_e_a_arvore_fica_com_o_resto() {
        let rect = Rect::from_min_size(pos2(10.0, 20.0), vec2(200.0, 600.0));
        let heights = sidebar_heights(true, 2, 3);
        let (tree, playlists, favorites) = sidebar_section_rects(rect, &heights);

        assert_eq!(
            favorites.bottom(),
            rect.bottom(),
            "favoritos no pé da barra"
        );
        assert_eq!(playlists.bottom(), favorites.top(), "playlists logo acima");
        assert_eq!(tree.top(), rect.top());
        assert_eq!(tree.bottom(), playlists.top(), "a árvore fica com o meio");
        assert_eq!(tree.height() + heights.total(), rect.height());
        assert_eq!((tree.left(), tree.right()), (rect.left(), rect.right()));
    }

    #[test]
    fn o_que_os_favoritos_pedem_vence_a_arvore() {
        // A mesma pasta pode estar na árvore e nos favoritos, e o clique dos favoritos vale.
        let mut action = SidebarAction {
            nav: Some("Animes".to_owned()),
            favorite: Some("Animes".to_owned()),
            ..Default::default()
        };
        action.merge(SidebarAction {
            nav: Some("Mangas".to_owned()),
            ..Default::default()
        });
        assert_eq!(
            action.nav.as_deref(),
            Some("Mangas"),
            "quem entra depois vence"
        );
        assert_eq!(
            action.favorite.as_deref(),
            Some("Animes"),
            "o que o outro não pediu fica"
        );
    }

    #[test]
    fn secoes_diferentes_somam_pedidos_diferentes() {
        let mut action = SidebarAction {
            nav: Some("Animes".to_owned()),
            delete_playlist: Some(7),
            ..Default::default()
        };
        action.merge(SidebarAction {
            new_playlist: true,
            scroll: Some(12.0),
            ..Default::default()
        });
        action.merge(SidebarAction {
            toggle_favorites: true,
            open_playlist: Some(3),
            ..Default::default()
        });

        assert_eq!(action.nav.as_deref(), Some("Animes"));
        assert_eq!(action.delete_playlist, Some(7));
        assert!(action.new_playlist && action.toggle_favorites);
        assert_eq!(action.open_playlist, Some(3));
        assert_eq!(action.scroll, Some(12.0));
    }
}
