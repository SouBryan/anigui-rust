//! Catálogo de mangá: busca no servidor e cópia em disco.

use crate::catalog::entry::Entry;
use std::time::Duration;

/// Endereço do catálogo de mangá.
pub(crate) const API: &str = "https://anigui.mangapi.dpdns.org";

/// Validade do cache em disco, em segundos.
pub(crate) const CACHE_SECS: i64 = 4 * 3600;

/// Teto do Worker é 500 por página.
const PAGE: u32 = 500;

/// Sobe quando o `Entry` ganha campo que só o servidor fornece (foi o caso do `mal_id` e, depois,
/// do `source` da série).
const CACHE_VERSION: u32 = 3;

fn file() -> std::path::PathBuf {
    crate::platform::paths::data_dir().join("manga-catalog.json")
}

/// Lê o cache se ainda estiver dentro da validade e na versão do formato atual.
pub(crate) fn load_cache(max_age: i64) -> Option<Vec<Entry>> {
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
pub(crate) fn parse_page(body: &serde_json::Value) -> Vec<Entry> {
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
pub(crate) fn fetch(report: &mut dyn FnMut(usize, usize)) -> Result<Vec<Entry>, String> {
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

#[cfg(test)]
mod tests;
