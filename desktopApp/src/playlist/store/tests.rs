use super::*;
use crate::test_support::item_de_playlist;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("anigui-playlist-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("playlists.json")
}

#[test]
fn roundtrip_and_atomic_save() {
    let path = temp("roundtrip");
    let mut store = Store::default();
    let id = store.create("Domingo");
    store.add(id, vec![item_de_playlist("Animes/F/1.mkv")]);
    save_to(&path, &store).unwrap();
    let back = load_from(&path).unwrap();
    assert_eq!(back.playlists, store.playlists);
    assert!(!path.with_extension("json.tmp").exists());
}

#[test]
fn corrupt_file_is_empty_not_fatal() {
    let path = temp("corrupt");
    std::fs::write(&path, "{ nao é json").unwrap();
    assert!(load_from(&path).is_none());
    assert_eq!(Store::default().playlists.len(), 0);
}

#[test]
fn cover_survives_roundtrip_and_old_json_loads_without_it() {
    let path = temp("cover");
    let mut store = Store::default();
    let id = store.create("Com capa");
    store.get_mut(id).unwrap().cover = Some("anime:42".to_owned());
    save_to(&path, &store).unwrap();
    let back = load_from(&path).unwrap();
    assert_eq!(back.get(id).unwrap().cover.as_deref(), Some("anime:42"));

    std::fs::write(
        &path,
        r#"{"playlists":[{"id":1,"name":"Antiga","items":[]}]}"#,
    )
    .unwrap();
    assert!(load_from(&path).unwrap().get(1).unwrap().cover.is_none());
}

#[test]
fn o_formato_das_playlists_em_disco_nao_muda() {
    let texto = r#"{"playlists":[{"id":1,"name":"Maratona","items":[{"path":"a/1.mkv","name":"1.mkv","size":5}]}]}"#;
    let store: Store = serde_json::from_str(texto).unwrap();
    assert_eq!(serde_json::to_string(&store).unwrap(), texto);
}
