//! Arquivo das playlists.

use crate::playlist::model::Store;
use std::path::{Path, PathBuf};

/// Lê as playlists salvas.
pub(crate) fn load() -> Store {
    load_from(&file()).unwrap_or_default()
}

/// JSON inválido ou ausente vira store vazio: nunca derruba o app por playlist.
pub(crate) fn load_from(path: &Path) -> Option<Store> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

/// Grava as playlists.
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
    std::fs::write(&tmp, text).map_err(|e| format!("gravar playlist: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("trocar playlist: {e}"))
}

fn file() -> PathBuf {
    crate::platform::paths::data_dir().join("playlists.json")
}

#[cfg(test)]
mod tests;
