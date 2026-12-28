//! Catálogo de mangá: lê a API própria (`anigui.mangapi.dpdns.org`) e devolve o mesmo
//! `catalog::Entry` que a tela de catálogo já sabe desenhar — capa, título, ano, nota e uma contagem.
//!
//! O `mangas.json` publicado traz `volumes`, não `episodes`; a contagem entra em `episodes` para a
//! grade não precisar de um segundo tipo (é o que o plano da API previa).
//!
//! Uma carga custa 3 requisições (1.016 títulos, 500 por página) e fica em cache por 4 h. A API é
//! servida pelo Worker, que lê o R2 — nada de acervo aqui.

use std::time::Duration;

use crate::catalog::Entry;

pub const API: &str = "https://anigui.mangapi.dpdns.org";
pub const CACHE_SECS: i64 = 4 * 3600;
/// Teto do Worker é 500 por página.
const PAGE: u32 = 500;

/// Sobe quando o `Entry` ganha campo que só o servidor fornece (foi o caso do `mal_id` e, depois,
/// do `source` da série).
const CACHE_VERSION: u32 = 3;

fn file() -> std::path::PathBuf {
    crate::vault::data_dir().join("manga-catalog.json")
}

/// Lê o cache se ainda estiver dentro da validade e na versão do formato atual.
pub fn load_cache(max_age: i64) -> Option<Vec<Entry>> {
    crate::cache::load(&file(), CACHE_VERSION, max_age)
}

fn save_cache(entries: &[Entry]) -> Result<(), String> {
    crate::cache::save(&file(), CACHE_VERSION, entries)
}

/// Uma página da API vira `Entry`. Tolerante a campo nulo: o catálogo tem título em inglês nulo,
/// volume nulo (série em andamento) e capa nula.
///
/// O `id` sai **negativo** de propósito: a capa é guardada por `id` em `covers/<id>.jpg` e o catálogo
/// de anime usa o mesmo espaço de arquivos — negativo garante que um id de mangá nunca reescreva a
/// capa de um anime.
pub fn parse_page(body: &serde_json::Value) -> Vec<Entry> {
    let Some(items) = body["mangas"].as_array() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let (Some(id), Some(name)) = (item["id"].as_i64(), item["name"].as_str()) else {
            continue;
        };
        if name.trim().is_empty() {
            continue;
        }
        let title = item["title_english"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| item["title"].as_str())
            .unwrap_or(name)
            .to_owned();
        out.push(Entry {
            id: -id,
            name: name.to_owned(),
            path: item["path"].as_str().unwrap_or("").to_owned(),
            title,
            year: item["year"].as_i64(),
            score: item["score"].as_f64(),
            episodes: item["volumes"].as_i64(),
            image: item["image"].as_str().unwrap_or("").to_owned(),
            mal_id: item["mal_id"].as_i64(),
            source: item["source"].as_str().unwrap_or_default().to_owned(),
        });
    }
    out
}

/// Busca o catálogo inteiro, paginando de 500 em 500.
pub fn fetch(report: &mut dyn FnMut(usize, usize)) -> Result<Vec<Entry>, String> {
    let http = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(60))
        .user_agent("AniGUI/0.4")
        .build()
        .map_err(|e| e.to_string())?;

    let mut out: Vec<Entry> = Vec::new();
    let mut page = 1u32;
    loop {
        let resp = http
            .get(format!("{API}/api/mangas"))
            .query(&[("page", page.to_string()), ("limit", PAGE.to_string())])
            .send()
            .map_err(|e| format!("mangás: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("mangás: HTTP {}", resp.status().as_u16()));
        }
        let body: serde_json::Value = resp.json().map_err(|e| format!("mangás: {e}"))?;
        let total = body["total"].as_u64().unwrap_or(0) as usize;
        let items = parse_page(&body);
        if items.is_empty() {
            break;
        }
        out.extend(items);
        report(out.len(), total.max(out.len()));
        // `total` ausente (0) não pode encerrar a paginação: encerraria com uma página só, calado.
        if (total > 0 && out.len() >= total) || page >= 20 {
            break;
        }
        page += 1;
    }
    if out.is_empty() {
        return Err("catálogo de mangá vazio".to_owned());
    }
    let _ = save_cache(&out);
    Ok(out)
}

/// Série a que um arquivo remoto pertence. Serve ao Rich Presence: lendo
/// `Mangás/Séries Mangás/Letra A/Abara (2005)/Abara Vol 01.rar`, a série é a pasta `Abara (2005)`.
/// Escolhe a pasta mais funda que casa, para não pegar a série cujo nome é prefixo de outra.
pub fn series_for<'a>(entries: &'a [Entry], remote: &str) -> Option<&'a Entry> {
    let mut best: Option<&Entry> = None;
    for entry in entries {
        let folder = entry.folder();
        if folder.is_empty() || !remote.starts_with(&folder) {
            continue;
        }
        if best
            .map(|b| folder.len() > b.folder().len())
            .unwrap_or(true)
        {
            best = Some(entry);
        }
    }
    best
}

/// Quantos volumes a pasta aberta tem de fato, quando ela fica devendo ao catálogo:
/// `Some((tem, esperado))` só quando há capítulo na pasta e faltam volumes.
///
/// Pasta que só tem subpastas (`Versão Chrono`, `Versão Panini`) devolve `None`: ali não dá para saber
/// quantos volumes existem sem descer um nível, e marcar como incompleto seria mentira.
pub fn volume_gap(entries: &[Entry], folder: &str, chapters: usize) -> Option<(usize, usize)> {
    let entry = entries.iter().find(|e| e.folder() == folder)?;
    let want = entry.episodes.filter(|volumes| *volumes > 0)? as usize;
    (chapters > 0 && chapters < want).then_some((chapters, want))
}

/// Id no AniList para o botão do leitor: só a série que veio de lá e não tem par no MAL. O
/// `Entry::id` de mangá é negativo (ver `parse_page`), então o sinal é desfeito aqui.
pub fn anilist_id(entry: &Entry) -> Option<i64> {
    (entry.mal_id.is_none() && entry.source == "anilist").then_some(-entry.id)
}

/// O que está torto no `mal_id` do catálogo publicado: as séries sem id (o app não mostra o botão do
/// MyAnimeList) e os ids que aparecem em duas séries (uma delas está com o metadado da outra). É o
/// relatório do `--mangas`: quem mantém a API corrige em `data/overrides.json`, e não aqui.
pub fn mal_id_issues(entries: &[Entry]) -> (Vec<String>, Vec<(i64, Vec<String>)>) {
    let sem = entries
        .iter()
        .filter(|e| e.mal_id.is_none())
        .map(|e| e.name.clone())
        .collect();
    let mut por_id: Vec<(i64, Vec<String>)> = Vec::new();
    for entry in entries {
        let Some(id) = entry.mal_id else { continue };
        match por_id.iter_mut().find(|(outro, _)| *outro == id) {
            Some((_, nomes)) => nomes.push(entry.name.clone()),
            None => por_id.push((id, vec![entry.name.clone()])),
        }
    }
    por_id.retain(|(_, nomes)| nomes.len() > 1);
    por_id.sort_by_key(|(id, _)| *id);
    (sem, por_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body() -> serde_json::Value {
        serde_json::json!({
            "total": 2,
            "mangas": [
                {
                    "id": 85829, "name": "Sabaku no Harem (2014)", "path": "Mangás/Séries Mangás/Letra S",
                    "title": "Sabaku no Harem", "title_english": null, "year": 2014, "score": 7.2,
                    "volumes": 10, "chapters": 41, "image": "https://s4.anilist.co/x.jpg", "mal_id": 37755
                },
                {
                    "id": 13, "name": "One Piece (1997)", "path": "Mangás/Séries Mangás/Letra O",
                    "title": "ONE PIECE", "title_english": "One Piece", "year": 1997, "score": 9.2,
                    "volumes": null, "chapters": null, "image": null
                }
            ]
        })
    }

    #[test]
    fn pagina_vira_entry_com_volumes_em_episodes() {
        let entries = parse_page(&body());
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

    #[test]
    fn id_do_mal_vem_da_api_e_nulo_nao_quebra() {
        let entries = parse_page(&body());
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
        let entries = parse_page(&body());
        assert_eq!(entries[1].title, "One Piece");
        assert_eq!(
            entries[1].episodes, None,
            "série em andamento vem sem volumes"
        );
        assert_eq!(entries[1].image, "", "capa nula vira string vazia");
    }

    #[test]
    fn id_negativo_separa_o_espaco_de_capas_do_catalogo_de_anime() {
        let entries = parse_page(&body());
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

    fn entradas() -> Vec<Entry> {
        parse_page(&body())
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
        let remote =
            "Mangás/Séries Mangás/Letra S/Sabaku no Harem (2014)/Sabaku no Harem Vol 01.rar";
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
        let serie = series_for(&entries, "Mangás/A/Abara (2005)/Chrono/01.rar")
            .expect("devia achar a versão");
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
        let entries = parse_page(&body());
        let hits = crate::catalog::search(&entries, "sabaku");
        assert_eq!(hits.first().map(|e| e.id), Some(-85829));
        // E o ano dentro do nome da pasta não atrapalha a busca por título.
        assert!(
            crate::catalog::search(&entries, "one piece")
                .iter()
                .any(|e| e.id == -13)
        );
    }
}
