//! Progresso de leitura por capítulo: em que página cada arquivo do acervo parou.
//!
//! Guarda o caminho remoto (a chave estável do acervo) e o índice da página. Sumir ou corromper o
//! arquivo não pode derrubar o app: na dúvida, começa do começo.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Página em que cada capítulo parou, por caminho remoto.
pub(crate) type Store = HashMap<String, usize>;

/// Lê o progresso salvo.
pub(crate) fn load() -> Store {
    load_from(&file()).unwrap_or_default()
}

/// JSON inválido ou ausente vira store vazio.
pub(crate) fn load_from(path: &Path) -> Option<Store> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

/// Grava o progresso.
pub(crate) fn save(store: &Store) -> Result<(), String> {
    save_to(&file(), store)
}

/// Grava em `.tmp` e renomeia, para crash no meio não deixar JSON pela metade.
pub(crate) fn save_to(path: &Path, store: &Store) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("criar {dir:?}: {e}"))?;
    }
    let text = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("gravar progresso: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("trocar progresso: {e}"))
}

fn file() -> PathBuf {
    crate::platform::paths::data_dir().join("progresso-manga.json")
}

#[cfg(test)]
mod tests;
