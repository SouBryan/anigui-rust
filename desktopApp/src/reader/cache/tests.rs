use super::*;

#[test]
fn cache_pruning_removes_the_oldest_first_and_spares_what_is_in_use() {
    use std::path::{Path, PathBuf};
    use std::time::{Duration, UNIX_EPOCH};
    let at = |secs| UNIX_EPOCH + Duration::from_secs(secs);
    let entries = vec![
        CacheEntry {
            path: PathBuf::from("/leitor/a.zip"),
            size: 40,
            used: at(1),
        },
        CacheEntry {
            path: PathBuf::from("/leitor/b.zip"),
            size: 40,
            used: at(3),
        },
        CacheEntry {
            path: PathBuf::from("/leitor/c.zip"),
            size: 40,
            used: at(2),
        },
    ];
    let old = Path::new("/capitulo-aberto.zip");

    // 120 no total com teto 50: saem os dois mais antigos (a e c), sobra o mais novo.
    assert_eq!(
        cache_victims(&entries, 50, &[old.to_path_buf()]),
        vec![
            PathBuf::from("/leitor/a.zip"),
            PathBuf::from("/leitor/c.zip")
        ]
    );
    // O capítulo aberto nunca sai, mesmo sendo o mais antigo.
    assert_eq!(
        cache_victims(&entries, 50, &[PathBuf::from("/leitor/a.zip")]),
        vec![
            PathBuf::from("/leitor/c.zip"),
            PathBuf::from("/leitor/b.zip")
        ]
    );
    // Dentro do teto nada sai.
    assert!(cache_victims(&entries, 500, &[old.to_path_buf()]).is_empty());
    // `.part` é download em andamento: fica, mesmo sendo o mais antigo e o maior.
    let downloading = vec![
        CacheEntry {
            path: PathBuf::from("/leitor/x.zip.part"),
            size: 999,
            used: at(0),
        },
        CacheEntry {
            path: PathBuf::from("/leitor/y.zip"),
            size: 40,
            used: at(5),
        },
    ];
    assert_eq!(
        cache_victims(&downloading, 10, &[old.to_path_buf()]),
        vec![PathBuf::from("/leitor/y.zip")]
    );
}

#[test]
fn reader_cache_separates_same_title_from_different_folders() {
    let a = reader_cache_file("Mangás/Mangá A/Capítulo 01.cbz", "Capítulo 01.cbz");
    let b = reader_cache_file("Mangás/Mangá B/Capítulo 01.cbz", "Capítulo 01.cbz");
    let a2 = reader_cache_file("Mangás/Mangá A/Capítulo 01.cbz", "Capítulo 01.cbz");
    assert_ne!(a, b);
    assert_eq!(a, a2);
    assert!(
        a.file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with("Capítulo 01.cbz")
    );
}

#[test]
fn teto_do_leitor_poupa_downloads() {
    let dir = std::env::temp_dir().join(format!("anigui-leitor-dl-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cached = reader_cache_file("Mangás/A/Cap 1.cbz", "Cap 1.cbz");
    let cached = dir.join(cached.file_name().unwrap());
    let downloads = ["Naruto - 01.mkv", "Naruto - 02.mkv.part.0"].map(|name| dir.join(name));
    for file in downloads.iter().chain([&cached]) {
        std::fs::write(file, [0u8; 10]).unwrap();
    }
    prune_dir(&dir, 0, &[], is_cache_file);
    assert!(!cached.exists());
    assert!(downloads.iter().all(|file| file.is_file()));
    let _ = std::fs::remove_dir_all(dir);
}
