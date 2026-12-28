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
    crate::platform::paths::data_dir().join("manga-catalog.json")
}

/// Lê o cache se ainda estiver dentro da validade e na versão do formato atual.
pub fn load_cache(max_age: i64) -> Option<Vec<Entry>> {
    crate::platform::json_cache::load(&file(), CACHE_VERSION, max_age)
}

fn save_cache(entries: &[Entry]) -> Result<(), String> {
    crate::platform::json_cache::save(&file(), CACHE_VERSION, entries)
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
mod tests;
