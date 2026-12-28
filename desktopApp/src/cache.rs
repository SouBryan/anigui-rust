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
mod tests {
    use super::*;

    /// Uma pasta por teste: dois testes no mesmo diretório apagavam o arquivo um do outro.
    fn dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("anigui-cache-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn ida_e_volta_do_cache() {
        let path = dir("ida-e-volta").join("catalogo.json");
        let entries = vec!["a".to_owned(), "b".to_owned()];
        save(&path, 2, &entries).unwrap();
        assert_eq!(load::<String>(&path, 2, 3600), Some(entries));
        // Versão diferente da gravada: o cache é ignorado.
        assert_eq!(load::<String>(&path, 3, 3600), None);
        // Gravado há muito tempo (epoch 0), fora de qualquer validade razoável.
        std::fs::write(&path, r#"{"version":2,"fetched_at":0,"entries":["a"]}"#).unwrap();
        assert_eq!(load::<String>(&path, 2, 3600), None);
    }

    #[test]
    fn cache_de_formato_antigo_sem_versao_e_ignorado() {
        // Como ficou no disco antes do `mal_id`: sem `version`.
        let path = dir("formato-antigo").join("manga-catalog.json");
        std::fs::write(&path, r#"{"fetched_at":0,"entries":["a"]}"#).unwrap();
        assert_eq!(
            load::<String>(&path, 2, i64::MAX),
            None,
            "sem versão o `Entry` carregaria sem os campos novos"
        );
        // JSON quebrado também não derruba nada.
        std::fs::write(&path, "{").unwrap();
        assert_eq!(load::<String>(&path, 2, i64::MAX), None);
    }
}
