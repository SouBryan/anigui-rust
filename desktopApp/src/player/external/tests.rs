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
