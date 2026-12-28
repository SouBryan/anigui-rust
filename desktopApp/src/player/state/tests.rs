use super::*;

/// Fechar o card sai do fullscreen, esconde o vídeo e fecha o menu de trilhas, que é o que o
/// `App` fazia em `close_player` antes de o estado do player virar struct.
#[test]
fn fechar_sai_do_fullscreen_e_esconde_o_card() {
    let ctx = egui::Context::default();
    let mut st = PlayerState {
        fullscreen: true,
        hidden: false,
        track_menu: Some("player".to_owned()),
        ..PlayerState::default()
    };
    st.close(&ctx);
    assert!(!st.fullscreen, "o card não pode continuar em tela cheia");
    assert!(st.hidden, "o card fecha");
    assert!(st.track_menu.is_none(), "menu de trilhas fecha junto");
}
