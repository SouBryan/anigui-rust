//! Capítulos guardados em disco e a poda que segura o tamanho.

use crate::library::files::safe_name;
use crate::platform::paths;

/// Cache dos capítulos abertos no leitor (não é a pasta de downloads do usuário).
pub(crate) fn reader_cache_dir() -> std::path::PathBuf {
    paths::data_dir().join("leitor")
}

/// Inclui hash do caminho remoto para capítulos homônimos de pastas diferentes não colidirem.
pub(crate) fn reader_cache_file(remote: &str, title: &str) -> std::path::PathBuf {
    use sha2::{Digest, Sha256};
    use std::fmt::Write as _;

    let digest = Sha256::digest(remote.as_bytes());
    let mut prefix = String::with_capacity(16);
    for b in &digest[..8] {
        let _ = write!(prefix, "{b:02x}");
    }
    let clean = safe_name(title);
    let suffix = if clean.chars().count() > 100 {
        let ext = std::path::Path::new(&clean)
            .extension()
            .and_then(|e| e.to_str())
            .filter(|e| e.chars().count() <= 12)
            .map(|e| format!(".{e}"))
            .unwrap_or_default();
        let keep = 100usize.saturating_sub(ext.chars().count());
        format!("{}{ext}", clean.chars().take(keep).collect::<String>())
    } else {
        clean
    };
    reader_cache_dir().join(format!("{prefix}-{suffix}"))
}

/// O nome é de arquivo do cache (ver [`reader_cache_file`]), inclusive as partes de download?
pub(crate) fn is_cache_file(name: &str) -> bool {
    name.split_once('-').is_some_and(|(prefix, _)| {
        prefix.len() == 16
            && prefix
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    })
}

/// Teto do cache em `data_dir()/leitor/`. Cada capítulo extraído de um contêiner grava ~10 MB, então
/// sem teto a pasta cresce por meses.
pub(crate) const READER_CACHE_CEILING: u64 = 2 * 1024 * 1024 * 1024;

/// Arquivo do cache do leitor: caminho, tamanho e quando foi tocado por último.
pub(crate) struct CacheEntry {
    pub(crate) path: std::path::PathBuf,
    pub(crate) size: u64,
    pub(crate) used: std::time::SystemTime,
}

/// Quais arquivos saem para o cache caber no teto: os mais antigos primeiro. Os de `keep` (ver
/// `ReaderState::protected_files`) e os `.part` de download em andamento nunca saem.
pub(crate) fn cache_victims(
    entries: &[CacheEntry],
    ceiling: u64,
    keep: &[std::path::PathBuf],
) -> Vec<std::path::PathBuf> {
    let mut total: u64 = entries.iter().map(|entry| entry.size).sum();
    if total <= ceiling {
        return Vec::new();
    }
    let mut candidates: Vec<&CacheEntry> = entries
        .iter()
        .filter(|entry| {
            !keep.contains(&entry.path) && entry.path.extension().is_none_or(|ext| ext != "part")
        })
        .collect();
    candidates.sort_by_key(|entry| entry.used);
    let mut victims = Vec::new();
    for entry in candidates {
        if total <= ceiling {
            break;
        }
        total = total.saturating_sub(entry.size);
        victims.push(entry.path.clone());
    }
    victims
}

/// Mantém `data_dir()/leitor/` abaixo do teto, deixando em paz os arquivos de `keep`.
pub(crate) fn prune_reader_cache(keep: &[std::path::PathBuf]) {
    prune_dir(
        &reader_cache_dir(),
        READER_CACHE_CEILING,
        keep,
        is_cache_file,
    );
}

/// Apaga os arquivos mais antigos da pasta até caber no teto, menos os de `keep`. Só conta e apaga
/// os que `ours` reconhece pelo nome: a pessoa pode ter posto downloads na mesma pasta.
pub(crate) fn prune_dir(
    dir: &std::path::Path,
    ceiling: u64,
    keep: &[std::path::PathBuf],
    ours: fn(&str) -> bool,
) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries = Vec::new();
    for entry in read.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() || !ours(&entry.file_name().to_string_lossy()) {
            continue;
        }
        entries.push(CacheEntry {
            path: entry.path(),
            size: meta.len(),
            used: meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH),
        });
    }
    for path in cache_victims(&entries, ceiling, keep) {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests;
