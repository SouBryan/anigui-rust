use super::*;
use crate::test_support::item_de_playlist;

#[test]
fn a_capa_sugerida_e_a_do_anime_certo_entre_nomes_parecidos() {
    let anime = |id, name: &str| catalog::Entry {
        id,
        name: name.into(),
        path: "Animes/Letra N".into(),
        image: "capa".into(),
        ..Default::default()
    };
    let catalogo = [anime(1, "Naruto"), anime(2, "Naruto Shippuden")];
    let pl = Playlist {
        id: 1,
        name: "Lista".into(),
        items: vec![item_de_playlist("Animes/Letra N/Naruto Shippuden/01.mkv")],
        cover: None,
    };
    let ids: Vec<i64> = cover_options(&pl, &catalogo).iter().map(|e| e.id).collect();
    assert_eq!(ids, [2]);
}
