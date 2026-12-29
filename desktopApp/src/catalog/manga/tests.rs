use super::*;
use crate::catalog::entry;
use crate::catalog::manga_api::parse_page;
use crate::test_support::pagina_de_mangas;

#[test]
fn o_id_do_anilist_sai_positivo_para_o_link() {
    let entries = parse_page(&serde_json::json!({
        "mangas": [
            { "id": 158536, "name": "Só AniList (2001)", "source": "anilist" },
            { "id": 2, "name": "Com MAL (2002)", "source": "anilist", "mal_id": 7 },
            { "id": 3, "name": "Do MAL (2003)", "source": "mal" }
        ]
    }));
    assert_eq!(
        anilist_id(&entries[0]),
        Some(158536),
        "o id do Entry é negativo; o do link não"
    );
    assert_eq!(anilist_id(&entries[1]), None);
    assert_eq!(anilist_id(&entries[2]), None);
}

fn entradas() -> Vec<Entry> {
    parse_page(&pagina_de_mangas())
}

#[test]
fn o_relatorio_do_mal_id_acha_o_que_falta_e_o_que_se_repete() {
    let entries = parse_page(&serde_json::json!({
        "mangas": [
            { "id": 1, "name": "Com id (2001)", "title": "Com id", "mal_id": 10 },
            { "id": 2, "name": "Sem id (2002)", "title": "Sem id" },
            { "id": 3, "name": "Outra com o mesmo (2003)", "title": "Outra", "mal_id": 10 }
        ]
    }));
    let (sem, repetidos) = mal_id_issues(&entries);
    assert_eq!(sem, vec!["Sem id (2002)".to_owned()]);
    assert_eq!(repetidos.len(), 1);
    assert_eq!(repetidos[0].0, 10);
    assert_eq!(
        repetidos[0].1,
        vec![
            "Com id (2001)".to_owned(),
            "Outra com o mesmo (2003)".to_owned()
        ]
    );

    // Catálogo sadio não inventa problema.
    let (sem, repetidos) = mal_id_issues(&entradas());
    assert_eq!(sem, vec!["One Piece (1997)".to_owned()]);
    assert!(repetidos.is_empty());
}

#[test]
fn serie_do_arquivo_aberto_vem_da_pasta_de_titulo() {
    let entries = entradas();
    let remote = "Mangás/Séries Mangás/Letra S/Sabaku no Harem (2014)/Sabaku no Harem Vol 01.rar";
    let serie = series_for(&entries, remote).expect("devia achar a série");
    assert_eq!(
        serie.title, "Sabaku no Harem",
        "é o nome que vai para o presence"
    );
    assert_eq!(serie.image, "https://s4.anilist.co/x.jpg");
    // Arquivo fora de qualquer pasta do catálogo não tem série.
    assert!(series_for(&entries, "Mangás/Séries Mangás/Letra Z/Outro (2001)/a.rar").is_none());
    // Série sem capa no catálogo ainda é achada: o nome aparece, só a capa fica de fora.
    let sem_capa = "Mangás/Séries Mangás/Letra O/One Piece (1997)/One Piece Vol 01.cbz";
    assert_eq!(
        series_for(&entries, sem_capa).map(|entry| entry.title.as_str()),
        Some("One Piece")
    );
    assert_eq!(
        series_for(&entries, sem_capa).map(|entry| entry.image.as_str()),
        Some("")
    );
}

#[test]
fn serie_pega_a_pasta_mais_funda() {
    let curta = Entry {
        id: -1,
        name: "Abara (2005)".into(),
        path: "Mangás/A".into(),
        image: "curta".into(),
        ..Entry::default()
    };
    let funda = Entry {
        id: -2,
        name: "Chrono".into(),
        path: "Mangás/A/Abara (2005)".into(),
        image: "funda".into(),
        ..Entry::default()
    };
    let entries = vec![curta, funda];
    let serie =
        series_for(&entries, "Mangás/A/Abara (2005)/Chrono/01.rar").expect("devia achar a versão");
    assert_eq!(serie.image, "funda", "a capa é a da pasta mais funda");
    assert_eq!(serie.name, "Chrono");
}

#[test]
fn selo_de_incompleto_so_quando_faltam_volumes() {
    let entries = entradas();
    let pasta = "Mangás/Séries Mangás/Letra S/Sabaku no Harem (2014)";
    assert_eq!(volume_gap(&entries, pasta, 4), Some((4, 10)));
    assert_eq!(
        volume_gap(&entries, pasta, 10),
        None,
        "completo não ganha selo"
    );
    assert_eq!(
        volume_gap(&entries, pasta, 12),
        None,
        "sobra não ganha selo"
    );
    assert_eq!(
        volume_gap(&entries, pasta, 0),
        None,
        "pasta só com subpastas não ganha selo"
    );

    // Série em andamento (volumes nulos) nunca é marcada.
    let em_andamento = "Mangás/Séries Mangás/Letra O/One Piece (1997)";
    assert_eq!(volume_gap(&entries, em_andamento, 3), None);
    // Pasta fora do catálogo também não.
    assert_eq!(volume_gap(&entries, "Mangás/Outra (2001)", 3), None);
}

#[test]
fn busca_do_catalogo_de_anime_serve_para_o_de_manga() {
    let entries = parse_page(&pagina_de_mangas());
    let hits = entry::search(&entries, "sabaku");
    assert_eq!(hits.first().map(|e| e.id), Some(-85829));
    // E o ano dentro do nome da pasta não atrapalha a busca por título.
    assert!(
        entry::search(&entries, "one piece")
            .iter()
            .any(|e| e.id == -13)
    );
}

#[test]
fn lista_de_manga_filtra_por_letra_e_por_busca() {
    let e = |name: &str| catalog::Entry {
        name: name.to_owned(),
        title: name.to_owned(),
        ..catalog::Entry::default()
    };
    let entries = vec![
        e("Berserk (1989)"),
        e("Blue Lock (2018)"),
        e("Abara (2005)"),
    ];

    // Sem letra e sem busca: tudo.
    assert_eq!(filter_mangas(&entries, "", None).len(), 3);
    // Letra recorta pela inicial do nome da pasta.
    let b: Vec<String> = filter_mangas(&entries, "", Some('B'))
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert_eq!(b, vec!["Berserk (1989)", "Blue Lock (2018)"]);
    // Busca do topo e letra se combinam.
    let hits: Vec<String> = filter_mangas(&entries, "blue", Some('B'))
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert_eq!(hits, vec!["Blue Lock (2018)"]);
    // Busca que só casa fora da letra escolhida não volta.
    assert!(filter_mangas(&entries, "abara", Some('B')).is_empty());
}

#[test]
fn serie_de_nome_parecido_nao_e_a_do_arquivo() {
    let entries = [Entry {
        name: "Naruto".into(),
        path: "Mangás/N".into(),
        ..Entry::default()
    }];
    assert!(series_for(&entries, "Mangás/N/Naruto Gaiden/01.cbz").is_none());
}
