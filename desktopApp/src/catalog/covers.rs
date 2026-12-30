//! Capas em memória, com teto: a menos usada sai primeiro.

use std::collections::HashMap;

/// Memória que as capas podem ocupar, em bytes.
pub(crate) const COVER_BUDGET: u64 = 64 * 1024 * 1024;

struct CoverEntry<T> {
    tex: Option<T>,
    weight: u64,
    last: std::cell::Cell<u64>,
}

/// Capas carregadas, com descarte das menos usadas quando passam do orçamento.
pub(crate) struct CoverCache<T> {
    map: HashMap<i64, CoverEntry<T>>,
    clock: std::cell::Cell<u64>,
    total: u64,
    budget: u64,
}

impl<T> CoverCache<T> {
    pub(crate) fn new(budget: u64) -> Self {
        Self {
            map: HashMap::new(),
            clock: std::cell::Cell::new(0),
            total: 0,
            budget,
        }
    }

    fn tick(&self) -> u64 {
        let next = self.clock.get() + 1;
        self.clock.set(next);
        next
    }

    pub(crate) fn contains(&self, id: i64) -> bool {
        self.map.contains_key(&id)
    }

    /// Quantas capas estão sendo baixadas.
    pub(crate) fn pending_count(&self) -> usize {
        self.map.values().filter(|e| e.tex.is_none()).count()
    }

    pub(crate) fn has_pending(&self) -> bool {
        self.map.values().any(|e| e.tex.is_none())
    }

    /// Marca a capa como em carga, para não pedir duas vezes.
    pub(crate) fn insert_pending(&mut self, id: i64) {
        let now = self.tick();
        if let Some(old) = self.map.insert(
            id,
            CoverEntry {
                tex: None,
                weight: 0,
                last: std::cell::Cell::new(now),
            },
        ) {
            self.total = self.total.saturating_sub(old.weight);
        }
    }

    /// Guarda a capa e descarta as menos usadas se passar do orçamento.
    pub(crate) fn insert_loaded(&mut self, id: i64, tex: T, weight: u64) {
        let now = self.tick();
        if let Some(old) = self.map.insert(
            id,
            CoverEntry {
                tex: Some(tex),
                weight,
                last: std::cell::Cell::new(now),
            },
        ) {
            self.total = self.total.saturating_sub(old.weight);
        }
        self.total += weight;
        while self.total > self.budget {
            let victim = self
                .map
                .iter()
                .filter(|(k, e)| **k != id && e.tex.is_some())
                .min_by_key(|(_, e)| e.last.get())
                .map(|(k, _)| *k);
            let Some(victim) = victim else { break };
            if let Some(removed) = self.map.remove(&victim) {
                self.total = self.total.saturating_sub(removed.weight);
            }
        }
    }

    pub(crate) fn remove(&mut self, id: i64) {
        if let Some(removed) = self.map.remove(&id) {
            self.total = self.total.saturating_sub(removed.weight);
        }
    }

    /// Capa pronta, contando como uso recente.
    pub(crate) fn get(&self, id: i64) -> Option<&T> {
        let e = self.map.get(&id)?;
        e.last.set(self.tick());
        e.tex.as_ref()
    }
}

/// Teto da pasta `covers/`, somando capas do catálogo e de playlists.
const COVERS_CEILING: u64 = 500 * 1024 * 1024;

/// Apaga as capas de catálogo mais antigas quando a pasta passa do teto.
pub(crate) fn prune_covers() {
    prune_covers_in(
        &crate::platform::paths::data_dir().join("covers"),
        COVERS_CEILING,
    );
}

/// O nome é de capa que o app grava (`<id>.jpg` ou `playlist-<id>.png`), ou do temporário dela? O
/// número tem que ser como o app escreve: `001.jpg` é página de alguém, não capa.
pub(crate) fn is_cover_file(name: &str) -> bool {
    let name = name.split_once(".tmp-").map_or(name, |(base, _)| base);
    if let Some(id) = name.strip_suffix(".jpg") {
        return id.parse::<i64>().is_ok_and(|n| n.to_string() == id);
    }
    name.strip_prefix("playlist-")
        .and_then(|rest| rest.strip_suffix(".png"))
        .is_some_and(|id| id.parse::<u64>().is_ok_and(|n| n.to_string() == id))
}

/// As capas de playlist contam no teto mas nunca saem: a pessoa as escolheu e não dá para baixar
/// de novo.
fn prune_covers_in(dir: &std::path::Path, ceiling: u64) {
    let keep: Vec<std::path::PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("playlist-"))
        .map(|entry| entry.path())
        .collect();
    crate::reader::cache::prune_dir(dir, ceiling, &keep, is_cover_file);
}

#[cfg(test)]
mod tests;
