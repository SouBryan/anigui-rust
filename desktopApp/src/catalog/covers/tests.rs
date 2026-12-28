use super::*;

#[test]
fn cover_cache_evicts_lru_above_budget() {
    let mut cache = CoverCache::new(100);
    cache.insert_loaded(1, "a", 40);
    cache.insert_loaded(2, "b", 40);
    assert_eq!(cache.get(1), Some(&"a"));
    // Inserir 40 passa de 100 -> deve evictar id 2 (menos recentemente usado), mantendo 1 e 3.
    cache.insert_loaded(3, "c", 40);
    assert_eq!(cache.get(1), Some(&"a"));
    assert_eq!(cache.get(2), None);
    assert_eq!(cache.get(3), Some(&"c"));
}
