use super::*;

#[test]
fn kind_parse_rejects_embedded() {
    assert!(matches!(Kind::parse("mpv"), Some(Kind::Mpv)));
    assert!(matches!(Kind::parse("vlc"), Some(Kind::Vlc)));
    assert!(Kind::parse("embedded").is_none());
}

#[test]
fn build_m3u8_respects_player_start_behavior() {
    let titles = ["Ep 01", "Ep 02", "Ep 03"];
    let urls = vec![
        "http://127.0.0.1:1/t/0".to_owned(),
        "http://127.0.0.1:1/t/1".to_owned(),
        "http://127.0.0.1:1/t/2".to_owned(),
    ];
    let mpv = build_m3u8(Kind::Mpv, &titles, &urls, 1);
    assert!(mpv.contains("Ep 01") && mpv.contains("Ep 02") && mpv.contains("Ep 03"));
    let vlc = build_m3u8(Kind::Vlc, &titles, &urls, 1);
    assert!(!vlc.contains("Ep 01") && vlc.contains("Ep 02") && vlc.contains("Ep 03"));
}

#[test]
fn a_playlist_temporaria_e_so_do_dono_e_sai_com_o_proxy() {
    let itens = [("Ep 01", "A/1.mkv"), ("Ep 02", "A/2.mkv")];
    // Qualquer programa serve de player: o que importa é o arquivo que ele receberia.
    let programa = std::env::current_exe().unwrap();
    let abre = || {
        let mut launch =
            launch_queue(Kind::Vlc, &itens, 0, "a=1", programa.to_str().unwrap()).unwrap();
        let _ = launch.child.kill();
        let _ = launch.child.wait();
        launch.stream.unwrap()
    };
    let (primeira, segunda) = (abre(), abre());
    let arquivo = primeira.playlist.clone().unwrap();
    assert_ne!(
        primeira.playlist, segunda.playlist,
        "uma fila não pode trocar o arquivo da outra"
    );
    assert!(
        std::fs::read_to_string(&arquivo).unwrap().contains("Ep 02"),
        "o player pode ler depois de o processo aberto terminar"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let modo = std::fs::metadata(&arquivo).unwrap().permissions().mode();
        assert_eq!(modo & 0o077, 0, "modo {modo:o}");
    }

    drop(primeira);
    assert!(!arquivo.exists());
}
