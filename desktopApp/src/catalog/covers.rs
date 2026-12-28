//! Capas em memória, com teto: a menos usada sai primeiro.

use std::collections::HashMap;

pub const COVER_BUDGET: u64 = 64 * 1024 * 1024;

struct CoverEntry<T> {
    tex: Option<T>,
    weight: u64,
    last: std::cell::Cell<u64>,
}

pub struct CoverCache<T> {
    map: HashMap<i64, CoverEntry<T>>,
    clock: std::cell::Cell<u64>,
    total: u64,
    budget: u64,
}

impl<T> CoverCache<T> {
    pub fn new(budget: u64) -> Self {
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

    pub fn contains(&self, id: i64) -> bool {
        self.map.contains_key(&id)
    }

    pub fn pending_count(&self) -> usize {
        self.map.values().filter(|e| e.tex.is_none()).count()
    }

    pub fn has_pending(&self) -> bool {
        self.map.values().any(|e| e.tex.is_none())
    }

    pub fn insert_pending(&mut self, id: i64) {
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

    pub fn insert_loaded(&mut self, id: i64, tex: T, weight: u64) {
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

    pub fn remove(&mut self, id: i64) {
        if let Some(removed) = self.map.remove(&id) {
            self.total = self.total.saturating_sub(removed.weight);
        }
    }

    pub fn get(&self, id: i64) -> Option<&T> {
        let e = self.map.get(&id)?;
        e.last.set(self.tick());
        e.tex.as_ref()
    }
}

#[cfg(test)]
mod tests;
