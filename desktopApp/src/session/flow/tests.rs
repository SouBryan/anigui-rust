use super::*;
use crate::library::demo::demo_listing;
use crate::test_support::app_de_teste;

#[test]
fn conta_sem_acesso_sai_do_loop_em_tres_tentativas() {
    let sem_acesso = cloud::Error::Status {
        status: 403,
        detail: "sem acesso".to_owned(),
    };
    assert_eq!(load_step(&sem_acesso, 1), LoadStep::Retry);
    assert_eq!(load_step(&sem_acesso, 2), LoadStep::Retry);
    assert_eq!(load_step(&sem_acesso, AUTH_ATTEMPTS), LoadStep::Denied);

    let vencido = cloud::Error::Status {
        status: 401,
        detail: "token".to_owned(),
    };
    assert_eq!(load_step(&vencido, 1), LoadStep::Retry);
    assert_eq!(load_step(&vencido, AUTH_ATTEMPTS), LoadStep::Denied);

    // Servidor fora ou rede caída não podem derrubar a sessão do usuário.
    let fora = cloud::Error::Status {
        status: 503,
        detail: "fora do ar".to_owned(),
    };
    assert_eq!(load_step(&fora, 1), LoadStep::Fail);
    assert_eq!(load_step(&fora, AUTH_ATTEMPTS), LoadStep::Fail);
    assert_eq!(
        load_step(&cloud::Error::Cancelled, AUTH_ATTEMPTS),
        LoadStep::Fail
    );
}

#[test]
fn sessao_salva_sem_refresh_token_pede_login() {
    // Sem isso o app ficava no "Tentar de novo" para sempre com um vault quebrado.
    match session_client(serde_json::json!({ "access_token": "a" })) {
        Err(Failure::Session(_)) => {}
        Err(Failure::Unauthorized(e) | Failure::Other(e)) => {
            panic!("deveria pedir login, veio erro de rede: {e}")
        }
        Ok(_) => panic!("sessão sem refresh_token não deveria montar cliente"),
    }
}

#[test]
fn login_concluido_adota_a_listagem_e_reseta_a_tela() {
    let ctx = egui::Context::default();
    let mut app = app_de_teste();
    app.phase = Phase::Loading;
    app.explorer.scroll = 120.0;
    app.explorer.selected.insert("Animes/antigo.mkv".to_owned());
    app.session.note = Some("nota velha".to_owned());
    app.session.url = Some("http://login".to_owned());

    app.apply_loaded(
        &ctx,
        Loaded {
            session: serde_json::json!({"user": {"id": "u1"}}),
            listing: demo_listing(),
            path: "Animes".to_owned(),
            avatar: None,
            discord_name: Some("Bryan_".to_owned()),
        },
    );

    assert!(
        matches!(&app.phase, Phase::Ready),
        "o login concluído libera a tela"
    );
    assert_eq!(app.explorer.path, "Animes");
    assert!(app.explorer.listing.is_some());
    assert_eq!(app.explorer.scroll, 0.0, "a tela volta ao topo");
    assert!(
        app.explorer.selected.is_empty(),
        "a seleção da sessão anterior não sobrevive"
    );
    assert!(
        app.session.note.is_none(),
        "nota do login anterior sai de cena"
    );
    assert!(app.session.url.is_none());
    assert!(app.session.value.is_some());
    assert_eq!(app.session.discord_name.as_deref(), Some("Bryan_"));
}

#[test]
fn token_recusado_sem_cofre_mais_novo_pede_login() {
    let ctx = egui::Context::default();
    let mut app = app_de_teste();
    app.phase = Phase::Ready;
    app.explorer.listing = Some(demo_listing());
    app.rx = Some(std::sync::mpsc::channel().1);

    app.apply_session_expired(&ctx, "token vencido".to_owned());

    assert!(app.rx.is_none(), "o canal da carga antiga é descartado");
    assert!(app.explorer.listing.is_none());
    assert_eq!(app.session.note.as_deref(), Some("token vencido"));
    assert!(matches!(&app.phase, Phase::LoggedOut));
}

#[test]
fn falha_401_pede_login_e_o_resto_vira_erro_na_tela() {
    let ctx = egui::Context::default();
    let mut app = app_de_teste();
    app.phase = Phase::Ready;
    app.explorer.listing = Some(demo_listing());

    app.apply_failed(
        &ctx,
        cloud::Error::Status {
            status: 401,
            detail: "Unauthorized".to_owned(),
        }
        .into(),
    );

    assert!(
        matches!(&app.phase, Phase::LoggedOut),
        "401 é token vencido: volta para o login"
    );
    assert!(app.explorer.listing.is_none());

    let sessao = serde_json::json!({"access_token": "a"});
    let mut app = app_de_teste();
    app.phase = Phase::Ready;
    app.session.value = Some(sessao.clone());

    app.apply_failed(&ctx, Failure::Other("HTTP 500".to_owned()));

    match &app.phase {
        Phase::Error(e) => assert_eq!(e, "HTTP 500"),
        _ => panic!("500 é falha de carga, não logout"),
    }
    assert_eq!(app.session.value, Some(sessao), "só o 401 derruba a sessão");
}

#[test]
fn sair_da_conta_tira_da_tela_o_que_era_dela() {
    let mut app = app_de_teste();
    app.phase = Phase::Ready;
    app.session.value = Some(serde_json::json!({"user": {"id": "u1"}}));
    app.session.discord_name = Some("Bryan_".to_owned());
    app.explorer.listing = Some(demo_listing());
    app.explorer.path = "Animes".to_owned();
    app.explorer.history.push(Spot::Folder("Animes".to_owned()));
    app.explorer.selected.insert("Animes/01.mkv".to_owned());
    app.catalog.query = "naruto".to_owned();
    app.catalog.search_page = true;
    app.profile_menu = true;

    app.forget_session();

    assert!(matches!(&app.phase, Phase::LoggedOut));
    assert!(app.session.value.is_none());
    assert!(app.session.discord_name.is_none());
    assert!(app.explorer.listing.is_none());
    assert!(app.explorer.path.is_empty());
    assert!(!app.explorer.history.can_back(), "o histórico recomeça");
    assert!(app.explorer.selected.is_empty());
    assert!(app.catalog.query.is_empty());
    assert!(!app.catalog.search_page);
    assert!(!app.profile_menu);
}

#[test]
fn o_que_termina_depois_de_sair_nao_traz_a_conta_de_volta() {
    let ctx = egui::Context::default();
    let mut app = app_de_teste();
    app.phase = Phase::Ready;
    app.session.value = Some(serde_json::json!({"access_token": "a"}));
    let (pasta, rx) = std::sync::mpsc::channel();
    app.rx = Some(rx);
    let (renovacao, rx) = std::sync::mpsc::channel();
    app.session.rx = Some(rx);
    let (_mapa, rx) = std::sync::mpsc::channel();
    app.scan_rx = Some(rx);
    app.downloads.plan = Some("Naruto".to_owned());
    app.catalog.search_loading = true;

    app.forget_session();
    let _ = pasta.send(Msg::Loaded(Loaded {
        session: serde_json::json!({"access_token": "a"}),
        listing: demo_listing(),
        path: "Animes".to_owned(),
        avatar: None,
        discord_name: None,
    }));
    let _ = renovacao.send(Ok(serde_json::json!({"access_token": "b"})));
    app.poll(&ctx);

    assert!(app.session.value.is_none());
    assert!(matches!(&app.phase, Phase::LoggedOut));
    assert!(app.scan_rx.is_none(), "a pasta mapeada não entra na fila");
    assert!(app.downloads.plan.is_none());
    assert!(!app.catalog.search_loading);
}
