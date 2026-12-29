use super::*;

#[test]
fn resolves_anime_title_episode_and_cover_from_catalog_folder() {
    let catalog = vec![crate::catalog::Entry {
        id: 1,
        name: "Futari wa Pretty Cure".into(),
        path: "Animes/Letra F".into(),
        title: "Futari wa Precure".into(),
        year: Some(2004),
        score: Some(7.5),
        episodes: Some(49),
        image: "https://cdn.myanimelist.net/images/anime/1/1.jpg".into(),
        mal_id: Some(1519),
        source: String::new(),
    }];
    let info = resolve_media(
        Some(
            "Animes/Letra F/Futari wa Pretty Cure/[Aenianos]_Futari_wa_Pretty_Cure_01_[960x720][290930D1].mkv",
        ),
        "[Aenianos]_Futari_wa_Pretty_Cure_01_[960x720][290930D1].mkv",
        Some(&catalog),
    );
    assert_eq!(info.title, "Futari wa Precure");
    assert_eq!(info.episode.as_deref(), Some("Episódio 01"));
    // O botão "abrir no MyAnimeList" do cabeçalho usa este id: sem ele, o botão não aparece.
    assert_eq!(info.mal_id, Some(1519));
    assert_eq!(
        info.cover.as_deref(),
        Some("https://cdn.myanimelist.net/images/anime/1/1.jpg")
    );
}

#[test]
fn resolves_parent_folder_when_inside_season_subfolder() {
    let catalog = vec![crate::catalog::Entry {
        id: 2,
        name: "B't X".into(),
        path: "Animes/Letra B".into(),
        title: "B't X".into(),
        image: "https://cdn.myanimelist.net/images/anime/2/2.jpg".into(),
        ..Default::default()
    }];
    let info = resolve_media(
        Some("Animes/Letra B/B't X/Temporada 1/[Fansub] Bt X - S01E12 [1080p].mkv"),
        "[Fansub] Bt X - S01E12 [1080p].mkv",
        Some(&catalog),
    );
    assert_eq!(info.title, "B't X");
    assert_eq!(info.episode.as_deref(), Some("Temporada 1 · Episódio 12"));
    assert_eq!(
        info.cover.as_deref(),
        Some("https://cdn.myanimelist.net/images/anime/2/2.jpg")
    );
}

#[test]
fn resolves_series_folder_above_two_levels_of_subfolder() {
    // O caso do Bocchi: a série tem subpasta de ano e, dentro dela, a pasta do lançamento.
    let catalog = vec![crate::catalog::Entry {
        id: 3,
        name: "Bocchi the Rock".into(),
        path: "Animes/Letra B".into(),
        title: "Bocchi the Rock!".into(),
        image: "https://cdn.myanimelist.net/images/anime/3/3.jpg".into(),
        mal_id: Some(47917),
        ..Default::default()
    }];
    let info = resolve_media(
        Some(
            "Animes/Letra B/Bocchi the Rock/[2022] Bocchi the Rock!/Bocchi the Rock [BD 1080p x265 OPUS][DUAL][Anipakku]/Bocchi the Rock - 01 [BD 1080p x265 OPUS][DUAL][Anipakku].mkv",
        ),
        "Bocchi the Rock - 01 [BD 1080p x265 OPUS][DUAL][Anipakku].mkv",
        Some(&catalog),
    );
    assert_eq!(info.title, "Bocchi the Rock!");
    assert_eq!(info.episode.as_deref(), Some("Episódio 01"));
    assert_eq!(
        info.mal_id,
        Some(47917),
        "sem isto o botão do MyAnimeList não aparece"
    );
    assert_eq!(
        info.cover.as_deref(),
        Some("https://cdn.myanimelist.net/images/anime/3/3.jpg")
    );
}

#[test]
fn a_series_whose_name_only_starts_the_same_does_not_steal_the_match() {
    // `Naruto` não pode casar com `Naruto Shippuden`: a comparação exige a barra depois do nome.
    let catalog = vec![crate::catalog::Entry {
        id: 4,
        name: "Naruto".into(),
        path: "Animes/Letra N".into(),
        title: "Naruto".into(),
        ..Default::default()
    }];
    let info = resolve_media(
        Some("Animes/Letra N/Naruto Shippuden/[Anitsu] Naruto Shippuden - 12.mkv"),
        "[Anitsu] Naruto Shippuden - 12.mkv",
        Some(&catalog),
    );
    assert!(
        info.title.starts_with("Naruto Shippuden"),
        "veio: {}",
        info.title
    );
    assert!(info.mal_id.is_none());
}

#[test]
fn prefers_specific_season_entry_when_present_in_catalog() {
    let catalog = vec![
        crate::catalog::Entry {
            id: 10,
            name: "Seihantai na Kimi to Boku".into(),
            path: "Animes/Letra S".into(),
            title: "You and I Are Polar Opposites".into(),
            image: "https://cdn.myanimelist.net/images/anime/10/10.jpg".into(),
            ..Default::default()
        },
        crate::catalog::Entry {
            id: 11,
            name: "Seihantai na Kimi to Boku 2nd Season".into(),
            path: "Animes/Letra S".into(),
            title: "You and I Are Polar Opposites 2nd Season".into(),
            image: "https://cdn.myanimelist.net/images/anime/11/11.jpg".into(),
            ..Default::default()
        },
    ];
    let info = resolve_media(
        Some(
            "Animes/Letra S/Seihantai na Kimi to Boku/2nd Season/[Anitsu] Seihantai na Kimi to Boku 2nd Season - 01.mkv",
        ),
        "[Anitsu] Seihantai na Kimi to Boku 2nd Season - 01.mkv",
        Some(&catalog),
    );
    assert_eq!(info.title, "You and I Are Polar Opposites 2nd Season");
    assert_eq!(info.episode.as_deref(), Some("Episódio 01"));
    assert_eq!(
        info.cover.as_deref(),
        Some("https://cdn.myanimelist.net/images/anime/11/11.jpg")
    );
}

#[test]
fn extracts_common_episode_formats_and_skips_movies_without_number() {
    assert_eq!(
        extract_episode("Anime - 04 [1080p].mkv").as_deref(),
        Some("Episódio 04")
    );
    assert_eq!(
        extract_episode("Anime Ep 15.mp4").as_deref(),
        Some("Episódio 15")
    );
    assert_eq!(
        extract_episode("Anime S02E03v2.mkv").as_deref(),
        Some("Episódio 03")
    );
    assert_eq!(extract_episode("Kimi no Na wa [BD 1080p].mkv"), None);
}

#[test]
fn o_nome_do_arquivo_vira_titulo_sem_o_ruido_do_pack() {
    assert_eq!(
        strip_brackets_and_ext("[Anipakku] Bocchi the Rock - 01 [BD 1080p x265 OPUS][DUAL].mkv"),
        " Bocchi the Rock - 01 "
    );
    assert_eq!(
        clean_media_title("[Anipakku] Bocchi the Rock - 01 [BD 1080p x265 OPUS][DUAL].mkv"),
        "Bocchi the Rock - 01"
    );
    // Sem extensão conhecida o nome fica inteiro, e o parêntese de dublagem sai.
    assert_eq!(clean_media_title("Naruto (Dublado)"), "Naruto");
}

#[test]
fn token_tecnico_do_pack_nao_entra_no_titulo() {
    for tech in ["1080p", "x265", "BD", "DUAL", "1920x1080", "10bit"] {
        assert!(is_tech_token(tech), "{tech} é ruído de release");
    }
    for nome in ["Bocchi", "Rock", "01", "Temporada"] {
        assert!(!is_tech_token(nome), "{nome} faz parte do nome");
    }
}

#[test]
fn numero_de_episodio_sai_com_dois_digitos_ate_dez() {
    assert_eq!(format_episode_num("1"), "Episódio 01");
    assert_eq!(format_episode_num("9"), "Episódio 09");
    assert_eq!(format_episode_num("10"), "Episódio 10");
    assert_eq!(format_episode_num("104"), "Episódio 104");
    assert_eq!(
        format_episode_num("????"),
        "Episódio 00",
        "lixo não derruba a formatação"
    );
}

#[test]
fn subpasta_entra_antes_do_episodio_com_separador() {
    assert_eq!(
        with_subfolder("", Some("Episódio 01".to_owned())).as_deref(),
        Some("Episódio 01")
    );
    assert_eq!(with_subfolder("", None), None);
    assert_eq!(
        with_subfolder("Temporada 2", Some("Episódio 01".to_owned())).as_deref(),
        Some("Temporada 2 · Episódio 01")
    );
    assert_eq!(with_subfolder("Extras", None).as_deref(), Some("Extras"));
}

#[test]
fn o_cartao_usa_o_titulo_do_catalogo_e_cai_no_nome_da_pasta() {
    let completo = crate::catalog::Entry {
        title: "  Futari wa Precure ".into(),
        name: "Futari wa Pretty Cure".into(),
        image: " https://cdn/1.jpg ".into(),
        mal_id: Some(1519),
        ..Default::default()
    };
    let info = info_from_entry(&completo, Some("Episódio 01".to_owned()));
    assert_eq!(
        info.title, "Futari wa Precure",
        "o título do catálogo ganha do nome da pasta"
    );
    assert_eq!(info.cover.as_deref(), Some("https://cdn/1.jpg"));
    assert_eq!(info.mal_id, Some(1519));

    let sem_titulo = crate::catalog::Entry {
        title: "   ".into(),
        name: "Pasta Sem Catalogo".into(),
        image: String::new(),
        ..Default::default()
    };
    let info = info_from_entry(&sem_titulo, None);
    assert_eq!(
        info.title, "Pasta Sem Catalogo",
        "sem título, vale o nome da pasta"
    );
    assert!(info.cover.is_none(), "imagem vazia não vira capa");
    assert!(info.mal_id.is_none());
}

#[test]
fn episodio_que_comeca_com_vinte_nao_e_ano() {
    for (nome, esperado) in [
        ("Anime - 20.mkv", Some("Episódio 20")),
        ("Anime - 200.mkv", Some("Episódio 200")),
        ("Anime - 209.mkv", Some("Episódio 209")),
        ("Anime 1999.mkv", None),
        ("Anime 2024.mkv", None),
    ] {
        assert_eq!(extract_episode(nome).as_deref(), esperado, "{nome}");
    }
}
