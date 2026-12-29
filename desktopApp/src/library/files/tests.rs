use super::*;
use crate::catalog::entry::anime_of;

#[test]
fn numero_do_nome_ordena_ep_2_antes_de_ep_10() {
    // take_number é o que natural_cmp usa para comparar 2 com 10.
    let mut it = "123abc".chars().peekable();
    assert_eq!(take_number(&mut it), 123);
    let mut sem_digito = "abc".chars().peekable();
    assert_eq!(take_number(&mut sem_digito), 0);
    // 40 dígitos saturam em vez de estourar o u64.
    let enorme = "9".repeat(40);
    let mut it = enorme.chars().peekable();
    assert_eq!(take_number(&mut it), u64::MAX);
}

#[test]
fn joins_remote_paths_without_double_slash() {
    assert_eq!(join_path("", "Animes"), "Animes");
    assert_eq!(join_path("Animes", "Naruto"), "Animes/Naruto");
}

#[test]
fn natural_order_puts_episode_2_before_10() {
    let mut names = vec!["Ep 10.mkv", "Ep 2.mkv", "ep 1.mkv", "Ep 2 (2).mkv"];
    names.sort_by(|a, b| natural_cmp(a, b));
    // O espaço ordena antes do ponto, então a variação "(2)" vem logo depois do episódio 2.
    assert_eq!(names, ["ep 1.mkv", "Ep 2 (2).mkv", "Ep 2.mkv", "Ep 10.mkv"]);
}

#[test]
fn download_names_cannot_escape_or_break_windows() {
    assert_eq!(safe_name("Anime * 01.mkv"), "Anime _ 01.mkv");
    assert_eq!(safe_name("../../evil.mkv"), "evil.mkv");
    assert_eq!(safe_name("C:\\Users\\x\\video.mkv"), "video.mkv");
    assert_eq!(safe_name("CON"), "_CON");
    assert_eq!(safe_name("nul.mkv"), "_nul.mkv");
    assert_eq!(safe_name("ponto. "), "ponto");
    assert_eq!(safe_name("   "), "arquivo");
    assert_eq!(safe_name(".."), "arquivo");
    assert_eq!(safe_name("a<b>c:d\"e|f?g*h.mkv"), "a_b_c_d_e_f_g_h.mkv");
    let long = safe_name(&format!("{}.mkv", "a".repeat(400)));
    assert!(
        long.ends_with(".mkv") && long.chars().count() <= 150,
        "{long}"
    );
}

#[test]
fn folder_download_paths_stay_inside_the_download_dir() {
    assert_eq!(
        local_rel("Anime/01.mkv"),
        std::path::PathBuf::from("Anime").join("01.mkv")
    );
    assert_eq!(
        local_rel("Anime eps/01 a.mkv"),
        std::path::PathBuf::from("Anime eps").join("01 a.mkv")
    );
    // `..`, caminhos absolutos e separadores alternativos não escapam da pasta.
    for evil in [
        "../../etc/passwd",
        "..\\..\\x.mkv",
        "C:/Windows/x.mkv",
        "a/../../b.mkv",
        "//servidor/share",
    ] {
        let rel = local_rel(evil);
        assert!(
            rel.components()
                .all(|c| matches!(c, std::path::Component::Normal(_))),
            "{evil} virou {rel:?}"
        );
        assert!(!rel.is_absolute(), "{evil} virou {rel:?}");
    }
    assert_eq!(
        local_rel("Anime/*:?.mkv"),
        std::path::PathBuf::from("Anime").join("___.mkv")
    );
}

#[test]
fn downloads_follow_the_chosen_layout() {
    let path = |parts: &[&str]| parts.iter().collect::<std::path::PathBuf>();
    let file = "Animes/Letra N/Naruto/Temporada 1/[Grupo] Naruto/01.mkv";
    let season = "Animes/Letra N/Naruto/Temporada 1";
    assert_eq!(Layout::Anime.file_dir(file), path(&["Naruto"]));
    assert_eq!(Layout::Anime.folder_dir(season), path(&["Naruto"]));
    assert_eq!(
        Layout::Acervo.file_dir(file),
        path(&["Naruto", "Temporada 1", "[Grupo] Naruto"])
    );
    assert_eq!(
        Layout::Acervo.folder_dir(season),
        path(&["Naruto", "Temporada 1"])
    );
    assert_eq!(Layout::Flat.file_dir(file), path(&[]));
    assert_eq!(Layout::Flat.folder_dir(season), path(&["Temporada 1"]));
    // Fora do índice por letra vale a última pasta; na raiz não há subpasta.
    assert_eq!(
        Layout::Anime.file_dir("Filmes/Akira/Akira.mkv"),
        path(&["Akira"])
    );
    assert_eq!(
        Layout::Anime.folder_dir("Animes/Letra N"),
        path(&["Letra N"])
    );
    assert_eq!(Layout::Anime.file_dir("solto.mkv"), path(&[]));
    // Nome inválido no Windows é limpo e `..` não escapa.
    assert_eq!(
        Layout::Anime.folder_dir("Animes/Letra R/Re:Zero"),
        path(&["Re_Zero"])
    );
    assert_eq!(
        Layout::Acervo.folder_dir("Animes/Letra R/../../x"),
        path(&["x"])
    );
}

#[test]
fn only_video_extensions_enter_a_playlist_folder() {
    assert!(is_video("01.mkv"));
    assert!(is_video("02.MP4"));
    assert!(!is_video("legenda.srt"));
    assert!(!is_video("sem-extensao"));
    assert_eq!(
        anime_of("Animes/B/Naruto/01.mkv").as_deref(),
        Some("Animes/B/Naruto")
    );
    assert_eq!(anime_of("solto.mkv"), None);
}

#[test]
fn player_only_takes_video_and_audio() {
    assert!(is_media("01 - Dive.mp3"));
    assert!(is_media("ost.flac"));
    assert!(is_media("ep.mkv"));
    // Mangá não tem leitor: não pode cair no mpv (que abria lixo de dentro do zip).
    assert!(!is_media("Vol. 11 Ch. 106.cbz"));
    assert!(!is_media("capitulo.pdf"));
    assert!(!is_media("volume.epub"));
    assert_eq!(ext_of("Ep 01.MKV"), "mkv");
    assert_eq!(ext_of("sem-extensao"), "sem-extensao");
}

#[test]
fn folder_download_takes_media_and_chapters_only() {
    assert!(is_downloadable("01.mkv"));
    assert!(is_downloadable("01 - Dive.mp3"));
    assert!(is_downloadable("Vol. 11 Ch. 106.cbz"));
    // O acervo de mangá é quase todo .rar: sem isto "Baixar a pasta" baixava zero.
    assert!(is_downloadable("[Chrono] Abara - Volume 01.rar"));
    assert!(is_downloadable("Sakura CardCaptor - Volume 01.cbr"));
    assert!(!is_downloadable("legenda.srt"));
    assert!(!is_downloadable("capa.jpg"));
    assert!(!is_downloadable("ANIMAX037.pdf"));
}

#[test]
fn numero_decimal_vem_depois_do_inteiro() {
    let certo = [
        "Cap 9.cbz",
        "Cap 10 (v2).cbz",
        "Cap 10.cbz",
        "Cap 10.5.cbz",
        "Cap 10.10.cbz",
        "Cap 11.cbz",
        "Dr. Stone 1.png",
        "Dr. Stone 1.5.png",
        "Dr. Stone 2.png",
        "Temporada 1",
        "Temporada 1.5",
        "Temporada 2",
    ];
    // Todos os pares, nos dois sentidos: a ordem não pode depender de como a lista chegou.
    for (i, a) in certo.iter().enumerate() {
        for (j, b) in certo.iter().enumerate() {
            assert_eq!(natural_cmp(a, b), i.cmp(&j), "{a} x {b}");
        }
    }
}
