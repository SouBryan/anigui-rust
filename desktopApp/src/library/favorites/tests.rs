use super::*;
use crate::test_support::app_de_teste;

#[test]
fn favorites_roundtrip_and_corrupt_file_is_empty() {
    let dir = std::env::temp_dir().join(format!("anigui-fav-test-{}", rand::random::<u64>()));
    let file = dir.join("favorites.json");
    let list = vec!["Animes/A".to_owned(), "Animes/B".to_owned()];
    save_favorites_to(&file, &list).unwrap();
    assert_eq!(load_favorites_from(&file), list);

    std::fs::write(&file, "{json quebrado").unwrap();
    assert!(load_favorites_from(&file).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn favorito_liga_e_desliga_pelo_caminho() {
    let mut app = app_de_teste();
    app.favorites.clear();
    app.toggle_favorite("Animes/A");
    app.toggle_favorite("Animes/B");
    assert!(app.is_favorite("Animes/A"));
    app.toggle_favorite("Animes/A");
    assert_eq!(app.favorites, ["Animes/B"]);
}
