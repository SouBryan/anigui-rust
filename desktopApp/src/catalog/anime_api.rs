//! Catálogo de anime: busca no servidor e cópia em disco.

use crate::catalog::entry::Entry;
use std::time::Duration;

const WORKER: &str = "https://aniapi.kingvegeta.workers.dev";

/// Validade do cache em disco, em segundos.
pub(crate) const CACHE_SECS: i64 = 4 * 3600;

/// Sobe quando o `Entry` ganha campo que só o servidor fornece (foi o caso do `mal_id`).
const CACHE_VERSION: u32 = 2;

fn http() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(90))
        .user_agent("AniGUI/0.3")
        .build()
        .map_err(|e| e.to_string())
}

/// Lê o cache se ainda estiver dentro da validade e na versão do formato atual.
pub(crate) fn load_cache(max_age: i64) -> Option<Vec<Entry>> {
    crate::platform::json_cache::load(&file(), CACHE_VERSION, max_age)
}

fn save_cache(entries: &[Entry]) -> Result<(), String> {
    crate::platform::json_cache::save(&file(), CACHE_VERSION, entries)
}

fn file() -> std::path::PathBuf {
    crate::platform::paths::data_dir().join("catalog.json")
}

/// Busca o catálogo inteiro no worker, paginando de 1000 em 1000.
pub(crate) fn fetch(report: &mut dyn FnMut(usize, usize)) -> Result<Vec<Entry>, String> {
    let http = http()?;
    let mut out: Vec<Entry> = Vec::new();
    let mut total;
    let mut page = 1u32;
    loop {
        let resp = http
            .get(format!("{WORKER}/api/catalog"))
            .query(&[("page", page.to_string()), ("limit", "1000".to_owned())])
            .send()
            .map_err(|e| format!("catálogo: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("catálogo: HTTP {}", resp.status().as_u16()));
        }
        let body: serde_json::Value = resp.json().map_err(|e| format!("catálogo: {e}"))?;
        total = body["total"].as_u64().unwrap_or(0) as usize;
        let Some(items) = body["animes"].as_array() else {
            break;
        };
        if items.is_empty() {
            break;
        }
        for item in items {
            let Some(id) = item["id"].as_i64() else {
                continue;
            };
            let Some(name) = item["name"].as_str() else {
                continue;
            };
            if name.trim().is_empty() {
                continue;
            }
            let jikan = match &item["jikan"] {
                serde_json::Value::String(s) => {
                    serde_json::from_str::<serde_json::Value>(s).unwrap_or_default()
                }
                v => v.clone(),
            };
            let title = jikan["title_english"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| jikan["title"].as_str())
                .unwrap_or(name)
                .to_owned();
            let image = jikan["images"]["jpg"]["image_url"]
                .as_str()
                .or_else(|| jikan["images"]["jpg"]["small_image_url"].as_str())
                .unwrap_or_default()
                .to_owned();
            let year = jikan["year"]
                .as_i64()
                .or_else(|| jikan["aired"]["prop"]["from"]["year"].as_i64());
            out.push(Entry {
                id,
                name: name.to_owned(),
                path: item["path"].as_str().unwrap_or("").to_owned(),
                title,
                year,
                score: jikan["score"].as_f64(),
                episodes: jikan["episodes"].as_i64(),
                image,
                mal_id: jikan["mal_id"].as_i64(),
                source: String::new(),
            });
        }
        report(out.len(), total.max(out.len()));
        // `total` ausente (0) não pode encerrar a paginação: encerraria com uma página só, calado.
        if total > 0 && out.len() >= total {
            break;
        }
        page += 1;
        if page > 12 {
            break;
        }
    }
    if out.is_empty() {
        return Err("catálogo vazio".to_owned());
    }
    let _ = save_cache(&out);
    Ok(out)
}
