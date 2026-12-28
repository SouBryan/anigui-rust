use super::*;
use crate::test_support::pagina_de_mangas;

#[test]
fn pagina_vira_entry_com_volumes_em_episodes() {
    let entries = parse_page(&pagina_de_mangas());
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].title, "Sabaku no Harem");
    assert_eq!(entries[0].episodes, Some(10));
    assert_eq!(entries[0].year, Some(2014));
    assert_eq!(
        entries[0].folder(),
        "Mangás/Séries Mangás/Letra S/Sabaku no Harem (2014)"
    );
}

#[test]
fn a_fonte_do_registro_chega_ao_entry() {
    let entries = parse_page(&serde_json::json!({
        "mangas": [
            { "id": 1, "name": "Do AniList (2001)", "title": "Do AniList", "source": "anilist" },
            { "id": 2, "name": "Do MAL (2002)", "title": "Do MAL", "source": "mal", "mal_id": 7 },
            { "id": 3, "name": "Sem fonte (2003)", "title": "Sem fonte" }
        ]
    }));
    assert_eq!(entries[0].source, "anilist");
    assert_eq!(entries[1].source, "mal");
    assert_eq!(entries[2].source, "", "campo ausente não vira lixo");
}

#[test]
fn id_do_mal_vem_da_api_e_nulo_nao_quebra() {
    let entries = parse_page(&pagina_de_mangas());
    assert_eq!(
        entries[0].mal_id,
        Some(37755),
        "é o id do botão do MyAnimeList"
    );
    assert_eq!(
        entries[1].mal_id, None,
        "série sem id no MAL não inventa um"
    );
}

#[test]
fn titulo_em_ingles_vence_e_nulo_nao_quebra() {
    let entries = parse_page(&pagina_de_mangas());
    assert_eq!(entries[1].title, "One Piece");
    assert_eq!(
        entries[1].episodes, None,
        "série em andamento vem sem volumes"
    );
    assert_eq!(entries[1].image, "", "capa nula vira string vazia");
}

#[test]
fn id_negativo_separa_o_espaco_de_capas_do_catalogo_de_anime() {
    let entries = parse_page(&pagina_de_mangas());
    assert_eq!(entries[0].id, -85829);
    assert!(entries.iter().all(|e| e.id < 0));
}

#[test]
fn pagina_sem_mangas_ou_com_lixo_nao_estoura() {
    assert!(parse_page(&serde_json::json!({})).is_empty());
    assert!(parse_page(&serde_json::json!({ "mangas": [] })).is_empty());
    let sem_id = serde_json::json!({ "mangas": [{ "name": "X (2001)" }] });
    assert!(parse_page(&sem_id).is_empty());
    let sem_nome = serde_json::json!({ "mangas": [{ "id": 5, "name": "  " }] });
    assert!(parse_page(&sem_nome).is_empty());
}
