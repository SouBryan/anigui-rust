use super::*;
use crate::test_support::entry;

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
