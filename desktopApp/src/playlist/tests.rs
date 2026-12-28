use super::*;

fn item(path: &str) -> Item {
    Item {
        path: path.to_owned(),
        name: path.rsplit('/').next().unwrap().to_owned(),
        size: 1,
    }
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("anigui-playlist-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("playlists.json")
}

#[test]
fn adds_in_order_and_ignores_duplicates() {
    let mut store = Store::default();
    let id = store.create("Maratona");
    assert_eq!(id, 1);
    let added = store.add(
        id,
        vec![
            item("Animes/B/1.mkv"),
            item("Animes/C/2.mkv"),
            item("Animes/B/1.mkv"),
        ],
    );
    assert_eq!(added, 2);
    let paths: Vec<&str> = store
        .get(id)
        .unwrap()
        .items
        .iter()
        .map(|i| i.path.as_str())
        .collect();
    assert_eq!(paths, ["Animes/B/1.mkv", "Animes/C/2.mkv"]);
}

#[test]
fn ids_keep_growing_and_empty_name_gets_default() {
    let mut store = Store::default();
    store.create("A");
    let second = store.create("  ");
    assert_eq!(second, 2);
    assert_eq!(store.get(second).unwrap().name, "Playlist 2");
}

#[test]
fn roundtrip_and_atomic_save() {
    let path = temp("roundtrip");
    let mut store = Store::default();
    let id = store.create("Domingo");
    store.add(id, vec![item("Animes/F/1.mkv")]);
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
fn remove_item() {
    let mut store = Store::default();
    let id = store.create("X");
    store.add(id, vec![item("a/1.mkv"), item("a/2.mkv")]);
    store.remove_item(id, 0);
    assert_eq!(store.get(id).unwrap().items[0].path, "a/2.mkv");
}

#[test]
fn remove_deletes_only_the_chosen_playlist() {
    let mut store = Store::default();
    let keep = store.create("Fica");
    let gone = store.create("Sai");
    store.add(gone, vec![item("a/1.mkv")]);
    store.remove(gone);
    assert!(store.get(gone).is_none());
    assert_eq!(store.get(keep).unwrap().name, "Fica");
    store.remove(gone);
    assert_eq!(store.playlists.len(), 1);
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
fn shuffle_is_stable_per_seed_and_keeps_items() {
    let items: Vec<Item> = (0..8).map(|i| item(&format!("a/{i}.mkv"))).collect();
    let one = shuffled(&items, 42);
    assert_eq!(one, shuffled(&items, 42));
    assert_ne!(one, items);
    let mut got: Vec<&str> = one.iter().map(|i| i.path.as_str()).collect();
    got.sort();
    let mut want: Vec<&str> = items.iter().map(|i| i.path.as_str()).collect();
    want.sort();
    assert_eq!(got, want);
}

#[test]
fn o_formato_das_playlists_em_disco_nao_muda() {
    let texto = r#"{"playlists":[{"id":1,"name":"Maratona","items":[{"path":"a/1.mkv","name":"1.mkv","size":5}]}]}"#;
    let store: Store = serde_json::from_str(texto).unwrap();
    assert_eq!(serde_json::to_string(&store).unwrap(), texto);
}
