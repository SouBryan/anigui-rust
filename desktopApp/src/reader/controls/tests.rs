use super::*;
use crate::reader::modes::reader_half_nav;

#[test]
fn reader_keys_and_click_halves_follow_the_reading_mode() {
    use egui::Key;
    // LTR: seta direita avança, esquerda volta.
    assert_eq!(
        reader_nav_for_key(ReaderMode::Ltr, Key::ArrowRight),
        Some(ReaderNav::Next)
    );
    assert_eq!(
        reader_nav_for_key(ReaderMode::Ltr, Key::ArrowLeft),
        Some(ReaderNav::Prev)
    );
    // RTL: espelhado.
    assert_eq!(
        reader_nav_for_key(ReaderMode::Rtl, Key::ArrowRight),
        Some(ReaderNav::Prev)
    );
    assert_eq!(
        reader_nav_for_key(ReaderMode::Rtl, Key::ArrowLeft),
        Some(ReaderNav::Next)
    );
    for mode in [ReaderMode::Ltr, ReaderMode::Rtl] {
        // O que não é seta não muda com o modo.
        assert_eq!(reader_nav_for_key(mode, Key::Space), Some(ReaderNav::Next));
        assert_eq!(
            reader_nav_for_key(mode, Key::PageDown),
            Some(ReaderNav::Next)
        );
        assert_eq!(reader_nav_for_key(mode, Key::PageUp), Some(ReaderNav::Prev));
        assert_eq!(reader_nav_for_key(mode, Key::Home), Some(ReaderNav::First));
        assert_eq!(reader_nav_for_key(mode, Key::End), Some(ReaderNav::Last));
        assert_eq!(reader_nav_for_key(mode, Key::F), None);
    }
    // Contínuo: leitura vertical, nada de espelhar; as quatro setas navegam.
    assert_eq!(
        reader_nav_for_key(ReaderMode::Webtoon, Key::ArrowDown),
        Some(ReaderNav::Next)
    );
    assert_eq!(
        reader_nav_for_key(ReaderMode::Webtoon, Key::ArrowUp),
        Some(ReaderNav::Prev)
    );
    assert_eq!(
        reader_nav_for_key(ReaderMode::Webtoon, Key::ArrowRight),
        Some(ReaderNav::Next)
    );
    assert_eq!(
        reader_nav_for_key(ReaderMode::Webtoon, Key::ArrowLeft),
        Some(ReaderNav::Prev)
    );
    assert_eq!(
        reader_nav_for_key(ReaderMode::Webtoon, Key::Space),
        Some(ReaderNav::Next)
    );
    // Clique: em RTL a metade esquerda avança.
    assert_eq!(reader_half_nav(ReaderMode::Ltr, true), ReaderNav::Prev);
    assert_eq!(reader_half_nav(ReaderMode::Ltr, false), ReaderNav::Next);
    assert_eq!(reader_half_nav(ReaderMode::Rtl, true), ReaderNav::Next);
    assert_eq!(reader_half_nav(ReaderMode::Rtl, false), ReaderNav::Prev);
}
