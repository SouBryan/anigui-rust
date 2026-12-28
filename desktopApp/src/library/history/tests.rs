use super::*;

#[test]
fn historico_volta_e_avanca_entre_pastas_playlist_e_catalogo() {
    let root = Spot::Folder(String::new());
    let mut h = History::new(root.clone());
    assert!(!h.can_back(), "tela inicial não tem para onde voltar");
    assert!(!h.can_forward());

    h.push(root.clone());
    assert!(!h.can_back(), "entrar de novo na mesma tela não cria passo");

    h.push(Spot::Playlist(7));
    h.push(Spot::Catalog);
    assert!(h.can_back());
    assert_eq!(h.back(), Some(Spot::Playlist(7)));
    assert_eq!(h.back(), Some(root.clone()));
    assert_eq!(h.back(), None, "não passa do começo");

    assert!(h.can_forward());
    assert_eq!(h.forward(), Some(Spot::Playlist(7)));
    assert_eq!(h.forward(), Some(Spot::Catalog));
    assert_eq!(h.forward(), None, "não passa do fim");
}

#[test]
fn historico_corta_o_futuro_ao_abrir_outra_tela() {
    let mut h = History::new(Spot::Folder("Animes".to_owned()));
    h.push(Spot::Playlist(1));
    h.push(Spot::Search("naruto".to_owned()));
    h.back();
    h.back();
    assert!(h.can_forward());

    h.push(Spot::Catalog);
    assert!(!h.can_forward(), "navegar descarta o que estava à frente");
    assert_eq!(h.back(), Some(Spot::Folder("Animes".to_owned())));
    assert_eq!(h.forward(), Some(Spot::Catalog));
}
