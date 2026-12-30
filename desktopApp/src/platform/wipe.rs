//! "Apagar meus dados": marca o pedido e apaga só depois que a janela fecha, para nada do app
//! regravar por cima.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

static REQUESTED: AtomicBool = AtomicBool::new(false);

/// Tudo que o app grava na pasta de dados. Lista fechada: o que a pessoa pôs lá por conta própria,
/// como downloads, não é tocado.
const FILES: &[&str] = &[
    "session.bin",
    "settings.json",
    "queue.json",
    "playlists.json",
    "favorites.json",
    "catalog.json",
    "manga-catalog.json",
    "progresso-manga.json",
];
/// Pastas de cache e como reconhecer o que o app gravou nelas.
type IsOurs = fn(&str) -> bool;
const DIRS: &[(&str, IsOurs)] = &[
    ("covers", crate::catalog::covers::is_cover_file),
    ("leitor", crate::reader::cache::is_cache_file),
];

pub(crate) fn request() {
    REQUESTED.store(true, Ordering::Relaxed);
}

/// Chamado com a janela já fechada.
pub(crate) fn run_if_requested() {
    if !REQUESTED.load(Ordering::Relaxed) {
        return;
    }
    crate::session::vault::clear();
    let dir = crate::platform::paths::data_dir();
    wipe_in(&dir);
    // A pasta portátil fica, vazia: sem ela a próxima abertura copiaria de novo os dados antigos.
    if !crate::platform::paths::is_portable() {
        let _ = std::fs::remove_dir(&dir);
    }
}

fn wipe_in(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        // Temporários de gravação interrompida: `arquivo.json.tmp…` e, no cofre, `session.tmp-…`.
        let ours = name.starts_with("session.tmp-")
            || FILES
                .iter()
                .any(|file| name == *file || name.starts_with(&format!("{file}.tmp")));
        if let Some((_, is_ours)) = DIRS.iter().find(|(dir, _)| *dir == name) {
            wipe_cache(&entry.path(), *is_ours);
        } else if ours {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Apaga de uma pasta de cache só o que é do app; ela sai junto se ficar vazia.
fn wipe_cache(dir: &Path, is_ours: IsOurs) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if is_ours(&entry.file_name().to_string_lossy()) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    let _ = std::fs::remove_dir(dir);
}

#[cfg(test)]
mod tests;
