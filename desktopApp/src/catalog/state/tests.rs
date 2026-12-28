use super::*;
use crate::test_support::entry;

#[test]
fn catalogo_que_chega_substitui_o_anterior_e_limpa_o_progresso() {
    let mut st = CatalogState::default();
    st.anime.progress = Some((3, 6));
    st.anime.error = Some("rede caiu".to_owned());
    st.anime.apply(LoadMsg::Ready(vec![entry(
        1,
        "Bocchi the Rock",
        "Bocchi the Rock",
    )]));
    assert_eq!(st.anime.entries.as_ref().map(|e| e.len()), Some(1));
    assert!(
        st.anime.progress.is_none(),
        "a barra de progresso sai quando o catalogo chega"
    );
    assert!(
        st.anime.error.is_none(),
        "catalogo novo apaga o erro antigo"
    );
}

#[test]
fn erro_do_catalogo_para_o_progresso_e_fica_na_tela() {
    let mut st = CatalogState::default();
    st.anime.progress = Some((1, 6));
    st.anime.apply(LoadMsg::Failed("caiu".to_owned()));
    assert!(st.anime.progress.is_none());
    assert_eq!(st.anime.error.as_deref(), Some("caiu"));
    assert!(
        st.anime.entries.is_none(),
        "erro nao pode deixar catalogo pela metade"
    );
}

#[test]
fn mangas_que_chegam_invalidam_a_lista_filtrada() {
    let mut st = CatalogState {
        manga_filter_for: Some((String::new(), None, 0)),
        manga_filter: vec![entry(9, "velho", "velho")],
        ..CatalogState::default()
    };
    let (tx, rx) = std::sync::mpsc::channel();
    st.mangas.rx = Some(rx);
    tx.send(LoadMsg::Ready(vec![entry(1, "Toutosugite", "Toutosugite")]))
        .unwrap();
    st.poll_loads();
    assert!(
        st.manga_filter_for.is_none(),
        "filtro velho nao pode sobreviver a lista nova"
    );
    assert_eq!(st.mangas.entries.as_ref().map(|e| e.len()), Some(1));
}

#[test]
fn a_busca_local_usa_o_catalogo_e_para_em_400() {
    let mut st = CatalogState::default();
    assert!(
        st.search_hits_now().is_empty(),
        "sem catalogo nao ha o que buscar"
    );

    st.anime.entries = Some(vec![
        entry(1, "Bocchi the Rock", "Bocchi the Rock"),
        entry(2, "Bocchi the Rock 2", "Bocchi the Rock 2"),
        entry(3, "Naruto", "Naruto"),
    ]);
    st.query = "bocchi".to_owned();
    assert_eq!(st.search_hits_now().len(), 2);

    st.anime.entries = Some(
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

#[test]
fn a_carga_mostra_o_progresso_e_avisa_quando_a_thread_some() {
    let mut st = CatalogState::default();
    let (tx, rx) = std::sync::mpsc::channel();
    st.anime.rx = Some(rx);
    tx.send(LoadMsg::Progress(1, 6)).unwrap();
    tx.send(LoadMsg::Progress(2, 6)).unwrap();
    st.poll_loads();
    assert_eq!(st.anime.progress, Some((2, 6)), "vale o último aviso");

    drop(tx);
    st.poll_loads();
    assert!(st.anime.progress.is_none());
    assert_eq!(st.anime.error.as_deref(), Some("catálogo interrompido"));
    assert!(!st.anime.settled(), "dá para tentar de novo");
}
