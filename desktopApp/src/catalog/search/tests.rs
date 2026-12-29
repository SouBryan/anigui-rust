use super::*;
use crate::app::Phase;
use crate::app::messages::Msg;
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

#[test]
fn enter_durante_a_carga_da_pasta_nao_perde_a_pasta() {
    let ctx = egui::Context::default();
    let mut app = app_de_teste();
    app.demo = false;
    // Sem `refresh_token` a busca falha antes de chegar à rede.
    app.session.value = Some(serde_json::json!({"access_token": "a"}));
    app.phase = Phase::Loading;
    let (tx, rx) = std::sync::mpsc::channel();
    app.rx = Some(rx);
    app.catalog.query = "naru".to_owned();

    app.open_search_page(&ctx);
    let busca = app.catalog.search_rx.take().expect("a busca começou");
    let resposta = busca.recv().expect("a busca respondeu");
    app.apply_searched(resposta);
    assert!(tx.send(Msg::LoggedOut).is_ok(), "a pasta ainda é esperada");

    assert!(app.catalog.search_page);
    assert!(!app.catalog.search_loading);
    assert_eq!(
        app.catalog.last_query, "naru",
        "a espera da digitação não repete a busca"
    );
}

#[test]
fn busca_que_morre_sem_responder_nao_fica_presa() {
    let mut app = app_de_teste();
    app.catalog.search_loading = true;
    app.catalog.search_rx = Some(std::sync::mpsc::channel().1);

    app.poll_search();

    assert!(!app.catalog.search_loading);
    assert!(app.catalog.search_rx.is_none());
}
