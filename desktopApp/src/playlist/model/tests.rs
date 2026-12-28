use super::*;
use crate::test_support::item_de_playlist;

#[test]
fn adds_in_order_and_ignores_duplicates() {
    let mut store = Store::default();
    let id = store.create("Maratona");
    assert_eq!(id, 1);
    let added = store.add(
        id,
        vec![
            item_de_playlist("Animes/B/1.mkv"),
            item_de_playlist("Animes/C/2.mkv"),
            item_de_playlist("Animes/B/1.mkv"),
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
fn remove_item() {
    let mut store = Store::default();
    let id = store.create("X");
    store.add(
        id,
        vec![item_de_playlist("a/1.mkv"), item_de_playlist("a/2.mkv")],
    );
    store.remove_item(id, 0);
    assert_eq!(store.get(id).unwrap().items[0].path, "a/2.mkv");
}

#[test]
fn remove_deletes_only_the_chosen_playlist() {
    let mut store = Store::default();
    let keep = store.create("Fica");
    let gone = store.create("Sai");
    store.add(gone, vec![item_de_playlist("a/1.mkv")]);
    store.remove(gone);
    assert!(store.get(gone).is_none());
    assert_eq!(store.get(keep).unwrap().name, "Fica");
    store.remove(gone);
    assert_eq!(store.playlists.len(), 1);
}

#[test]
fn shuffle_is_stable_per_seed_and_keeps_items() {
    let items: Vec<Item> = (0..8)
        .map(|i| item_de_playlist(&format!("a/{i}.mkv")))
        .collect();
    let one = shuffled(&items, 42);
    assert_eq!(one, shuffled(&items, 42));
    assert_ne!(one, items);
    let mut got: Vec<&str> = one.iter().map(|i| i.path.as_str()).collect();
    got.sort();
    let mut want: Vec<&str> = items.iter().map(|i| i.path.as_str()).collect();
    want.sort();
    assert_eq!(got, want);
}
