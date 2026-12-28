use super::*;
use crate::library::demo::demo_listing;
use crate::library::history::History;
use crate::reader::state::{Container, ContainerSource};
use crate::test_support::{app_de_teste, playlist_de_teste};

#[test]
fn voltar_pula_a_playlist_que_nao_existe_mais() {
    let ctx = egui::Context::default();
    let mut app = app_de_teste();
    app.phase = Phase::Ready;
    app.explorer.listing = Some(demo_listing());
    app.explorer.history = History::new(Spot::Folder(String::new()));
    app.playlists.store.playlists = vec![playlist_de_teste(1, &["1.txt"])];

    app.open_playlist(&ctx, 1);
    assert_eq!(app.playlists.active, Some(1));
    app.explorer.history.push(Spot::Playlist(404));
    app.explorer.history.push(Spot::Search("x".to_owned()));

    app.go_back(&ctx);
    assert_eq!(app.playlists.active, Some(1), "a 404 é pulada");

    app.go_back(&ctx);
    assert_eq!(app.playlists.active, None);
    assert!(
        matches!(&app.phase, Phase::Ready),
        "a pasta na tela não recarrega"
    );

    app.go_forward(&ctx);
    assert_eq!(app.playlists.active, Some(1));
}

#[test]
fn sair_do_conteiner_fica_na_pasta_dele() {
    let ctx = egui::Context::default();
    let mut app = app_de_teste();
    app.explorer.path = "Mangás/Serie".to_owned();
    app.explorer.scroll = 50.0;
    app.reader.container = Some(Container {
        title: "Caps.zip".to_owned(),
        source: ContainerSource::Remote("Mangás/Serie/Caps.zip".to_owned()),
        chapters: vec!["1.cbz".to_owned()],
    });

    app.go_up(&ctx);

    assert!(app.reader.container.is_none());
    assert_eq!(app.explorer.path, "Mangás/Serie");
    assert_eq!(app.explorer.scroll, 0.0);
}
