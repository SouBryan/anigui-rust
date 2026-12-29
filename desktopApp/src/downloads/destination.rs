//! Onde cada download é gravado, sem sobrescrever nem repetir destino.

use crate::cloud;
use crate::downloads::store::QueueItem;
use crate::library::files::{Layout, safe_name};

/// Destino de um job salvo em disco: reaproveita se ainda está dentro da pasta de downloads
/// e sem `..`; senão refaz pela regra segura, na pasta do `layout` (fila pode ser editada à mão).
pub(crate) fn queue_dest(
    dir: &std::path::Path,
    layout: Layout,
    i: &QueueItem,
) -> std::path::PathBuf {
    let old = std::path::Path::new(&i.dest);
    let inside = old.starts_with(dir)
        && !old
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir));
    match old.file_name().and_then(|n| n.to_str()) {
        Some(leaf) if inside && safe_name(leaf) == leaf => old.to_path_buf(),
        _ => dir
            .join(layout.file_dir(&i.remote))
            .join(safe_name(&i.name)),
    }
}

/// Os dois caminhos são o mesmo destino?
pub(crate) fn same_dest(a: &std::path::Path, b: &std::path::Path) -> bool {
    #[cfg(target_os = "windows")]
    {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    }
    #[cfg(not(target_os = "windows"))]
    {
        a == b
    }
}

/// O destino já é usado no disco ou na fila? Com `remote`, um download pela metade também ocupa, a não
/// ser que seja desse mesmo arquivo: aí o novo pedido continua dele.
fn dest_taken(
    candidate: &std::path::Path,
    reserved: &[std::path::PathBuf],
    remote: Option<&str>,
) -> bool {
    candidate.exists()
        || remote.is_some_and(|remote| {
            cloud::has_partial_files(candidate) && !cloud::partial_is_from(candidate, remote)
        })
        || reserved.iter().any(|p| same_dest(p, candidate))
}

/// Destino livre em `dir` para `name`, numerando quando o nome já está em uso.
pub(crate) fn unique_dest_with(
    dir: &std::path::Path,
    name: &str,
    reserved: &[std::path::PathBuf],
    remote: Option<&str>,
) -> std::path::PathBuf {
    let candidate = dir.join(name);
    if !dest_taken(&candidate, reserved, remote) {
        return candidate;
    }
    let path = std::path::Path::new(name);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("arquivo");
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    for n in 1..1000 {
        let candidate = dir.join(format!("{stem} ({n}){ext}"));
        if !dest_taken(&candidate, reserved, remote) {
            return candidate;
        }
    }
    candidate
}

/// O arquivo já foi baixado em `dir`, com o próprio nome ou com o ` (n)` do `unique_dest_with`?
/// Temporadas juntas repetem nome (`01.mkv`), então só o tamanho diz se é o mesmo episódio.
pub(crate) fn already_downloaded(dir: &std::path::Path, name: &str, size: i64) -> bool {
    let path = std::path::Path::new(name);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("arquivo");
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    let same = |file: std::path::PathBuf| {
        std::fs::metadata(file).is_ok_and(|m| size <= 0 || m.len() == size as u64)
    };
    same(dir.join(name)) || (1..100).any(|n| same(dir.join(format!("{stem} ({n}){ext}"))))
}

#[cfg(test)]
mod tests;
