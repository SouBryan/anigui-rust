
use super::*;

#[test]
fn quad_fragment_shader_forces_opaque_alpha() {
    assert!(QUAD_FS.contains("vec4(texture(tex, v_uv).rgb, 1.0)"));
}

#[test]
fn take_frame_dirty_throttles_idle_ui_repaints() {
    let dirty = AtomicBool::new(true);
    assert!(take_frame_dirty(&dirty, false));
    assert!(
        !take_frame_dirty(&dirty, false),
        "repaint de cursor/foco sem quadro novo reutiliza o FBO"
    );
    assert!(
        take_frame_dirty(&dirty, true),
        "resize do FBO sempre exige render novo"
    );
    dirty.store(true, Ordering::Release);
    assert!(take_frame_dirty(&dirty, true));
    assert!(
        !dirty.load(Ordering::Acquire),
        "flag deve ter sido consumida mesmo no resize"
    );
}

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
