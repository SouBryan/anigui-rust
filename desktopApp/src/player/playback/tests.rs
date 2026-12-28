use super::*;
use crate::test_support::{app_de_teste, playlist_de_teste};

#[test]
fn a_fila_da_playlist_anda_e_para_nas_pontas() {
    let ctx = egui::Context::default();
    let mut app = app_de_teste();
    app.playlists.store.playlists = vec![playlist_de_teste(9, &["1.txt", "2.txt", "3.txt"])];

    app.play_playlist(&ctx, 9, 1, false);
    assert_eq!(app.queue.len(), 3);
    assert_eq!(app.queue_pos, 1);
    assert_eq!(
        app.player.error.as_deref(),
        Some("não abre: só vídeo, áudio e mangá .cbz/.cbr/.rar")
    );

    app.queue_step(&ctx, 1);
    assert_eq!(app.queue_pos, 2);
    app.queue_step(&ctx, 1);
    assert_eq!(app.queue_pos, 2, "a última não passa do fim");
    app.queue_step(&ctx, -5);
    assert_eq!(app.queue_pos, 0, "voltar demais para na primeira");

    app.play_playlist(&ctx, 9, 99, false);
    assert_eq!(app.queue_pos, 2, "começo fora da lista vira a última");
}

#[test]
fn embaralhar_comeca_pelo_escolhido_e_mantem_todos() {
    let ctx = egui::Context::default();
    let mut app = app_de_teste();
    app.playlists.store.playlists =
        vec![playlist_de_teste(9, &["1.txt", "2.txt", "3.txt", "4.txt"])];

    app.play_playlist(&ctx, 9, 2, true);

    assert_eq!(app.queue_pos, 0);
    assert_eq!(app.queue[0].name, "3.txt");
    let mut nomes: Vec<&str> = app.queue.iter().map(|i| i.name.as_str()).collect();
    nomes.sort_unstable();
    assert_eq!(nomes, ["1.txt", "2.txt", "3.txt", "4.txt"]);
}

#[test]
fn playlist_vazia_ou_inexistente_nao_mexe_na_fila() {
    let ctx = egui::Context::default();
    let mut app = app_de_teste();
    app.playlists.store.playlists = vec![playlist_de_teste(9, &[])];
    app.play_playlist(&ctx, 9, 0, false);
    app.play_playlist(&ctx, 77, 0, false);
    assert!(app.queue.is_empty());
    assert!(app.player.error.is_none());
}
