use super::*;

#[test]
fn cada_tipo_de_cartao_sai_pela_sua_application() {
    let lendo = State::Reading {
        title: "Capitulo 32.cbz".into(),
        series: Some("5-toubun no Hanayome".into()),
        page: 0,
        pages: 20,
        start: 1,
        cover: None,
        link: None,
    };
    let vendo = State::Watching {
        title: "Bad Girl".into(),
        episode: Some("Episódio 01".into()),
        cover: None,
        start: Some(1),
        end: Some(2),
        audio: false,
        link: None,
    };

    // Estilo do AniGUI: tudo pela mesma Application.
    assert_eq!(app_id(&lendo, false), crate::config::discord_client_id());
    assert_eq!(app_id(&vendo, false), crate::config::discord_client_id());

    // Genérico: mangá (lendo ou navegando) tem app própria; o resto sai pela de anime.
    assert_eq!(
        app_id(&lendo, true),
        crate::config::discord_client_id_generic_manga()
    );
    assert_eq!(
        app_id(&State::Idle(IdleArea::Mangas), true),
        crate::config::discord_client_id_generic_manga()
    );
    assert_eq!(
        app_id(&vendo, true),
        crate::config::discord_client_id_generic()
    );
    assert_eq!(
        app_id(&State::Idle(IdleArea::Acervo), true),
        crate::config::discord_client_id_generic()
    );
}

#[test]
fn cartao_leva_o_botao_do_myanimelist_quando_a_serie_tem_id() {
    let lendo = State::Reading {
        title: "Capitulo 32.cbz".into(),
        series: Some("5-toubun no Hanayome".into()),
        page: 7,
        pages: 20,
        start: 1_700_000_000,
        cover: None,
        link: Some("https://myanimelist.net/manga/103851".into()),
    };
    let cartao = activity(&lendo, 0, true);
    // É o que vai no pacote: o Discord desenha a partir daqui.
    let json = serde_json::to_string(&cartao).unwrap();
    let botao = cartao
        .buttons
        .expect("cartão de leitura devia ter botão")
        .remove(0);
    assert_eq!(botao.label, "Ver no MyAnimeList");
    assert_eq!(botao.url, "https://myanimelist.net/manga/103851");

    assert!(json.contains("\"buttons\""), "pacote sem buttons: {json}");
    assert!(
        json.contains("myanimelist.net/manga/103851"),
        "url fora do pacote: {json}"
    );

    // Assistindo também leva, junto da barra de progresso.
    let vendo = State::Watching {
        title: "Bad Girl".into(),
        episode: Some("Episódio 01".into()),
        cover: None,
        start: Some(1_700_000_000),
        end: Some(1_700_001_400),
        audio: false,
        link: Some("https://myanimelist.net/anime/47917".into()),
    };
    assert_eq!(
        activity(&vendo, 0, false).buttons.expect("devia ter botão")[0].url,
        "https://myanimelist.net/anime/47917"
    );

    // Sem par no MAL, nenhum botão é inventado.
    let sem_id = State::Reading {
        title: "Capitulo 32.cbz".into(),
        series: None,
        page: 0,
        pages: 20,
        start: 1_700_000_000,
        cover: None,
        link: None,
    };
    assert!(activity(&sem_id, 0, true).buttons.is_none());
}

#[test]
fn leitura_mostra_a_serie_em_cima_e_o_capitulo_embaixo() {
    // Caso real: arquivo `Capitulo 32.cbz` dentro de `5-toubun no Hanayome (2017)`.
    assert_eq!(
        reading_lines("Capitulo 32.cbz", Some("5-toubun no Hanayome"), 7, 20),
        (
            "5-toubun no Hanayome".to_owned(),
            "Capitulo 32.cbz · Página 8 de 20".to_owned()
        )
    );
    // Sem catálogo sobra o nome do arquivo, e aí repetir ele embaixo seria à toa.
    assert_eq!(
        reading_lines("Capitulo 32.cbz", None, 7, 20),
        ("Capitulo 32.cbz".to_owned(), "Página 8 de 20".to_owned())
    );
    // Página que ainda não carregou não inventa contagem.
    assert_eq!(
        reading_lines("Vol 01.cbz", Some("Abara"), 0, 0),
        ("Abara".to_owned(), "Vol 01.cbz · Abrindo...".to_owned())
    );
}

#[test]
fn texto_do_cartao_respeita_o_minimo_e_o_maximo_do_discord() {
    // O Discord recusa menos de 2 e mais de 128 caracteres.
    assert_eq!(clip(""), "  ");
    assert_eq!(clip("A"), "A  ");
    assert_eq!(clip("Bocchi"), "Bocchi");
    assert_eq!(clip(&"x".repeat(200)).chars().count(), 120);
}

#[test]
fn o_presence_so_reenvia_quando_o_estado_muda() {
    let (tx, rx) = mpsc::channel();
    let mut presence = Presence {
        tx,
        last: None,
        generic: Arc::new(AtomicBool::new(false)),
    };
    let tocando = |start: i64, episode: &str| State::Watching {
        title: "Akira".to_owned(),
        episode: Some(episode.to_owned()),
        cover: None,
        start: Some(start),
        end: Some(start + 1000),
        audio: false,
        link: None,
    };

    presence.update(tocando(100, "Episódio 1"));
    presence.update(tocando(103, "Episódio 1"));
    assert_eq!(rx.try_iter().count(), 1, "3 s de deriva não reenvia");
    presence.update(tocando(104, "Episódio 1"));
    assert_eq!(rx.try_iter().count(), 1, "4 s é busca no vídeo");
    presence.update(tocando(104, "Episódio 2"));
    assert_eq!(rx.try_iter().count(), 1);

    presence.set_generic(false);
    presence.update(tocando(104, "Episódio 2"));
    assert_eq!(rx.try_iter().count(), 0, "mesmo estilo não reenvia");
    presence.set_generic(true);
    presence.update(tocando(104, "Episódio 2"));
    assert_eq!(
        rx.try_iter().count(),
        1,
        "trocar o estilo reenvia o mesmo estado"
    );
}
