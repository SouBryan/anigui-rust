//! Cache em disco dos catálogos: um JSON por catálogo, com a versão do formato gravada junto.
//!
//! A versão existe porque `Entry` ganha campo que só o servidor fornece (foi o caso do `mal_id`):
//! cache de formato antigo é ignorado, em vez de carregado pela metade. Ficou num módulo só porque
//! catálogo de anime e de mangá mudam juntos — o `version` subiu nos dois na mesma semana.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct File<T> {
    /// Versão do formato gravado (`0` quando o JSON é de antes deste campo existir).
    #[serde(default)]
    version: u32,
    fetched_at: i64,
    entries: Vec<T>,
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Lê o cache se a versão bater e ele estiver dentro da validade. Nunca falha por cache ausente,
/// corrompido ou de formato antigo: nesses casos devolve `None` e quem chamou busca de novo.
pub fn load<T: DeserializeOwned>(path: &Path, version: u32, max_age: i64) -> Option<Vec<T>> {
    let raw = std::fs::read_to_string(path).ok()?;
    let file: File<T> = serde_json::from_str(&raw).ok()?;
    (file.version == version && now() - file.fetched_at <= max_age && !file.entries.is_empty())
        .then_some(file.entries)
}

pub fn save<T: Serialize + Clone>(path: &Path, version: u32, entries: &[T]) -> Result<(), String> {
    let text = serde_json::to_string(&File {
        version,
        fetched_at: now(),
        entries: entries.to_vec(),
    })
    .map_err(|e| e.to_string())?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("criar {dir:?}: {e}"))?;
    }
    std::fs::write(path, text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests;
