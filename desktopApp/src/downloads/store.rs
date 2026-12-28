//! Fila gravada em disco, retomada na abertura seguinte.

use crate::downloads::destination::{queue_dest, same_dest, unique_dest_with};
use crate::downloads::queue::{Job, new_job};
use crate::library::files::Layout;
use crate::platform::paths;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Um download como fica gravado na fila em disco.
#[derive(Serialize, Deserialize)]
pub(crate) struct QueueItem {
    pub(crate) name: String,
    pub(crate) remote: String,
    pub(crate) dest: String,
    pub(crate) done: u64,
    pub(crate) total: u64,
}

/// Arquivo da fila em disco.
pub(crate) fn queue_file() -> std::path::PathBuf {
    paths::data_dir().join("queue.json")
}

/// Lê a fila que ficou da última vez.
pub(crate) fn load_queue(dir: &std::path::Path, layout: Layout) -> Vec<Job> {
    let Ok(raw) = std::fs::read_to_string(queue_file()) else {
        return Vec::new();
    };
    let items: Vec<QueueItem> = serde_json::from_str(&raw).unwrap_or_default();
    dedup_loaded_queue(dir, layout, items)
}

/// Monta os downloads da fila lida, sem os que já estão completos nem destinos repetidos.
fn dedup_loaded_queue(dir: &std::path::Path, layout: Layout, items: Vec<QueueItem>) -> Vec<Job> {
    let mut out = Vec::new();
    let mut reserved: Vec<std::path::PathBuf> = Vec::new();
    for i in items {
        // Destino já completo não volta para a fila.
        if std::path::Path::new(&i.dest).exists() {
            continue;
        }
        let mut dest = queue_dest(dir, layout, &i);
        if dest.exists() || reserved.iter().any(|p| same_dest(p, &dest)) {
            let parent = dest.parent().unwrap_or(dir);
            let leaf = dest
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("arquivo");
            dest = unique_dest_with(parent, leaf, &reserved, false);
        }
        reserved.push(dest.clone());
        // Volta pausada e fora da espera: só roda quando alguém manda retomar.
        out.push(Job {
            done: i.done,
            total: i.total,
            waiting: false,
            pause: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            ..new_job(i.remote, i.name, dest, 0)
        });
    }
    out
}

#[cfg(test)]
mod tests;
