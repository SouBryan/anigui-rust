use super::*;

#[test]
fn apaga_o_que_e_do_app_e_poupa_o_resto() {
    let dir = std::env::temp_dir().join(format!("anigui-wipe-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("covers")).unwrap();
    std::fs::create_dir_all(dir.join("Meus downloads")).unwrap();
    let ours = [
        "session.bin",
        "settings.json",
        "queue.json.tmp-1-2",
        "favorites.json.tmp",
        "session.tmp-9",
    ];
    for name in ours.iter().chain(&["covers/1.jpg", "notas.txt"]) {
        std::fs::write(dir.join(name), "x").unwrap();
    }
    wipe_in(&dir);
    for name in ours {
        assert!(!dir.join(name).exists(), "{name}");
    }
    assert!(!dir.join("covers").exists());
    assert!(dir.join("notas.txt").is_file() && dir.join("Meus downloads").is_dir());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn poupa_download_guardado_nas_pastas_de_cache() {
    let dir = std::env::temp_dir().join(format!("anigui-wipe-cache-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("covers/Naruto")).unwrap();
    std::fs::create_dir_all(dir.join("leitor")).unwrap();
    let ours = [
        "covers/21.jpg",
        "covers/-7.jpg",
        "covers/21.jpg.tmp-10-2",
        "covers/playlist-3.png",
        "leitor/0123456789abcdef-Cap 1.cbz",
        "leitor/0123456789abcdef-Cap 1.cbz.part",
    ];
    let downloads = [
        "covers/Naruto/01.jpg",
        "covers/Naruto - 01.mkv",
        "leitor/Bocchi - 01.mkv.part.0",
    ];
    for name in ours.iter().chain(&downloads) {
        std::fs::write(dir.join(name), "x").unwrap();
    }
    wipe_in(&dir);
    for name in ours {
        assert!(!dir.join(name).exists(), "{name}");
    }
    for name in downloads {
        assert!(dir.join(name).is_file(), "{name}");
    }
    let _ = std::fs::remove_dir_all(dir);
}
