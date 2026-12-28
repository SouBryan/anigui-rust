//! Pastas favoritas e o arquivo onde elas ficam.

use crate::app::App;
use crate::platform::paths;

fn favorites_file() -> std::path::PathBuf {
    paths::data_dir().join("favorites.json")
}

/// Pastas favoritas salvas.
pub(crate) fn load_favorites() -> Vec<String> {
    load_favorites_from(&favorites_file())
}

fn load_favorites_from(path: &std::path::Path) -> Vec<String> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let list: Vec<String> = serde_json::from_str(&raw).unwrap_or_default();
    let mut out = Vec::new();
    for item in list {
        if !item.is_empty() && !out.iter().any(|existing| existing == &item) {
            out.push(item);
        }
    }
    out
}

fn save_favorites(favorites: &[String]) -> Result<(), String> {
    save_favorites_to(&favorites_file(), favorites)
}

fn save_favorites_to(path: &std::path::Path, favorites: &[String]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("criar {dir:?}: {e}"))?;
    }
    let text = serde_json::to_string_pretty(favorites).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("gravar favoritos: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("trocar favoritos: {e}"))
}

impl App {
    /// Põe ou tira a pasta dos favoritos e salva.
    pub(crate) fn toggle_favorite(&mut self, path: &str) {
        if let Some(pos) = self.favorites.iter().position(|f| f == path) {
            self.favorites.remove(pos);
        } else {
            self.favorites.push(path.to_owned());
        }
        if !self.demo {
            let _ = save_favorites(&self.favorites);
        }
    }

    pub(crate) fn is_favorite(&self, path: &str) -> bool {
        self.favorites.iter().any(|f| f == path)
    }
}

#[cfg(test)]
mod tests;
