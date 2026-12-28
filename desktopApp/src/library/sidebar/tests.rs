use super::*;
use crate::anitsu::FileInfo;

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
