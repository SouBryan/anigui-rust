//! Fila gravada em disco, retomada na abertura seguinte.

use crate::downloads::destination::{queue_dest, same_dest, unique_dest_with};
use crate::downloads::queue::{Job, next_job_id};
use crate::library::files::Layout;
use crate::platform::paths;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Serialize, Deserialize)]
pub struct QueueItem {
    pub name: String,
    pub remote: String,
    pub dest: String,
    pub done: u64,
    pub total: u64,
}

pub fn queue_file() -> std::path::PathBuf {
    paths::data_dir().join("queue.json")
}

pub fn load_queue(dir: &std::path::Path, layout: Layout) -> Vec<Job> {
    let Ok(raw) = std::fs::read_to_string(queue_file()) else {
        return Vec::new();
    };
    let items: Vec<QueueItem> = serde_json::from_str(&raw).unwrap_or_default();
    dedup_loaded_queue(dir, layout, items)
}

pub fn dedup_loaded_queue(
    dir: &std::path::Path,
    layout: Layout,
    items: Vec<QueueItem>,
) -> Vec<Job> {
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
        out.push(Job {
            id: next_job_id(),
            name: i.name,
            remote: i.remote,
            dest,
            done: i.done,
            total: i.total,
            speed_bps: 0.0,
            speed_last_done: None,
            speed_sample_at: None,
            speed_accum_bytes: 0,
            error: None,
            waiting: false,
            cancelled: false,
            started: false,
            finished: false,
            cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            pause: Arc::new(std::sync::atomic::AtomicBool::new(true)),
        });
    }
    out
}

#[cfg(test)]
mod tests;
