use super::*;
use crate::cloud;
use crate::test_support::{app_de_teste, entrada_do_catalogo};

#[test]
fn busca_sem_resultado_cai_no_catalogo_local() {
    let mut app = app_de_teste();
    app.catalog.query = "naru".to_owned();
    app.catalog.anime.entries = Some(vec![entrada_do_catalogo("Naruto")]);
    app.catalog.search_loading = true;

    app.apply_searched(Err("fora do ar".to_owned()));

    assert!(!app.catalog.search_loading, "a busca terminou");
    assert!(app.rx.is_none());
    assert_eq!(
        app.catalog.hits,
        vec![entrada_do_catalogo("Naruto")],
        "o catálogo local cobre a consulta"
    );
    let guardado = app
        .catalog
        .search
        .as_ref()
        .expect("a tela precisa saber que não houve resultado");
    assert!(guardado.results.is_empty());
    assert_eq!(guardado.query, "naru");
}

#[test]
fn busca_do_servidor_manda_sobre_o_catalogo_local() {
    let mut app = app_de_teste();
    app.catalog.query = "naru".to_owned();
    app.catalog.anime.entries = Some(vec![entrada_do_catalogo("Naruto")]);
    app.catalog.hits = vec![entrada_do_catalogo("Naruto")];
    app.catalog.search_loading = true;

    app.apply_searched(Ok(SearchResponse {
        query: "naru".to_owned(),
        results: vec![cloud::SearchResult {
            name: "Naruto Shippuden".to_owned(),
            path: "Animes/Naruto Shippuden".to_owned(),
            kind: "anime".to_owned(),
        }],
    }));

    assert!(!app.catalog.search_loading);
    assert!(
        app.catalog.hits.is_empty(),
        "com resposta do servidor a busca local sai de cena"
    );
    assert_eq!(
        app.catalog.search.as_ref().map(|s| s.results.len()),
        Some(1)
    );
}
