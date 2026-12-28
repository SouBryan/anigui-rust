
use super::*;

fn entry(id: i64, name: &str, title: &str) -> Entry {
    Entry {
        id,
        name: name.to_owned(),
        title: title.to_owned(),
        ..Entry::default()
    }
}

#[test]
fn normalize_ignores_punctuation_and_case() {
    assert_eq!(normalize("Re:Zero"), "rezero");
    assert_eq!(normalize("re zero"), "rezero");
    assert_eq!(normalize("Re-Zero kara Hajimeru"), "rezerokarahajimeru");
}

#[test]
fn search_prefers_exact_over_fuzzy_noise() {
    let entries = vec![
        entry(1, "Radiant", "Radiant"),
        entry(2, "Re-Kan", "Re-Kan"),
        entry(
            3,
            "Re-Zero kara Hajimeru Isekai Seikatsu",
            "Re:Zero kara Hajimeru Isekai Seikatsu",
        ),
        entry(4, "Naruto", "Naruto"),
    ];
    let hits = search(&entries, "re:zero");
    assert_eq!(hits.first().map(|e| e.id), Some(3));
    assert!(
        hits.iter().all(|e| e.id == 3),
        "Ruído do servidor não deve voltar: {hits:?}"
    );
    assert_eq!(search(&entries, "naruto").first().map(|e| e.id), Some(4));
    assert!(search(&entries, "zero").iter().any(|e| e.id == 3));
}

#[test]
fn matches_filters_server_noise() {
    assert!(matches("Re-Zero kara Hajimeru", "re:zero"));
    assert!(matches("Re:ZERO -Starting Life", "re:zero"));
    assert!(!matches("Radiant", "re:zero"));
    assert!(!matches("Ragnastrike Angels", "re zero"));
    assert!(matches("Naruto Shippuuden", "naruto shipp"));
}

#[test]
fn normalize_folds_latin_accents_and_preserves_kana() {
    assert_eq!(normalize("Pokémon"), "pokemon");
    assert_eq!(normalize("Tōkyō Ghoul"), "tokyoghoul");
    assert_eq!(normalize("Coração"), "coracao");
    assert_ne!(normalize("が"), normalize("か"));
    assert_eq!(initial_letter("Éclair"), Some('E'));
    assert_eq!(initial_letter("Ōkami-san"), Some('O'));

    let entries = vec![entry(10, "Pokémon", "Pokémon")];
    assert_eq!(search(&entries, "Pokemon").first().map(|e| e.id), Some(10));
    assert!(matches("Tōkyō Ghoul", "tokyo"));
}

#[test]
fn folder_joins_path_name() {
    let e = Entry {
        path: "Animes/Letra R".into(),
        name: "Re-Zero".into(),
        ..Entry::default()
    };
    assert_eq!(e.folder(), "Animes/Letra R/Re-Zero");
}
#[test]
fn catalogo_que_chega_substitui_o_anterior_e_limpa_o_progresso() {
    let mut st = CatalogState::default();
    st.progress = Some((3, 6));
    st.error = Some("rede caiu".to_owned());
    st.apply_catalog(Msg::CatalogReady(vec![entry(
        1,
        "Bocchi the Rock",
        "Bocchi the Rock",
    )]));
    assert_eq!(st.entries.as_ref().map(|e| e.len()), Some(1));
    assert!(
        st.progress.is_none(),
        "a barra de progresso sai quando o catalogo chega"
    );
    assert!(st.error.is_none(), "catalogo novo apaga o erro antigo");
}

#[test]
fn erro_do_catalogo_para_o_progresso_e_fica_na_tela() {
    let mut st = CatalogState::default();
    st.progress = Some((1, 6));
    st.apply_catalog(Msg::CatalogFailed("caiu".to_owned()));
    assert!(st.progress.is_none());
    assert_eq!(st.error.as_deref(), Some("caiu"));
    assert!(
        st.entries.is_none(),
        "erro nao pode deixar catalogo pela metade"
    );
}

#[test]
fn mangas_que_chegam_invalidam_a_lista_filtrada() {
    let mut st = CatalogState::default();
    st.manga_filter_for = Some((String::new(), None, 0));
    st.manga_filter = vec![entry(9, "velho", "velho")];
    st.apply_mangas(Msg::MangaReady(vec![entry(
        1,
        "Toutosugite",
        "Toutosugite",
    )]));
    assert!(
        st.manga_filter_for.is_none(),
        "filtro velho nao pode sobreviver a lista nova"
    );
    assert_eq!(st.manga_entries.as_ref().map(|e| e.len()), Some(1));
}

#[test]
fn a_busca_local_usa_o_catalogo_e_para_em_400() {
    let mut st = CatalogState::default();
    assert!(
        st.search_hits_now().is_empty(),
        "sem catalogo nao ha o que buscar"
    );

    st.entries = Some(vec![
        entry(1, "Bocchi the Rock", "Bocchi the Rock"),
        entry(2, "Bocchi the Rock 2", "Bocchi the Rock 2"),
        entry(3, "Naruto", "Naruto"),
    ]);
    st.query = "bocchi".to_owned();
    assert_eq!(st.search_hits_now().len(), 2);

    st.entries = Some(
        (0..450)
            .map(|i| entry(i, &format!("Bocchi {i}"), "Bocchi"))
            .collect(),
    );
    assert_eq!(
        st.search_hits_now().len(),
        400,
        "a pagina de busca nao lista o catalogo inteiro"
    );
}
