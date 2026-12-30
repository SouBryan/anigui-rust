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

#[test]
fn teto_das_capas_poupa_as_de_playlist() {
    let dir = std::env::temp_dir().join(format!("anigui-capas-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["playlist-1.png", "7.jpg", "8.jpg"] {
        std::fs::write(dir.join(name), [0u8; 10]).unwrap();
    }
    super::prune_covers_in(&dir, 10);
    assert!(dir.join("playlist-1.png").is_file());
    assert!(!dir.join("7.jpg").exists() && !dir.join("8.jpg").exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn teto_das_capas_poupa_downloads() {
    let dir = std::env::temp_dir().join(format!("anigui-capas-dl-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["Naruto - 01.mkv", "001.jpg", "7.jpg"] {
        std::fs::write(dir.join(name), [0u8; 10]).unwrap();
    }
    // Só a capa conta no teto: 10 bytes cabem, e os downloads não a empurram para fora.
    super::prune_covers_in(&dir, 10);
    assert!(dir.join("7.jpg").is_file());
    super::prune_covers_in(&dir, 0);
    assert!(!dir.join("7.jpg").exists());
    assert!(dir.join("Naruto - 01.mkv").is_file() && dir.join("001.jpg").is_file());
    let _ = std::fs::remove_dir_all(dir);
}
