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

/// A janela do tamanho exato do monitor pisca preto ao entrar em tela cheia.
#[cfg(target_os = "windows")]
#[test]
fn tela_cheia_passa_um_pixel_da_altura_do_monitor() {
    let ctx = egui::Context::default();
    let mut input = egui::RawInput::default();
    let janela = input.viewports.entry(egui::ViewportId::ROOT).or_default();
    janela.native_pixels_per_point = Some(1.25);
    janela.monitor_size = Some(egui::vec2(1536.0, 864.0));
    let mut st = PlayerState::default();

    let mut comandos = |on| {
        let mut saida = ctx.run_ui(input.clone(), |ui| st.set_fullscreen(ui.ctx(), on));
        saida.textures_delta.clear();
        saida.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .clone()
    };

    let entrar = comandos(true);
    assert_eq!(entrar[0], egui::ViewportCommand::Fullscreen(true));
    let egui::ViewportCommand::InnerSize(tamanho) = entrar[1] else {
        panic!("faltou o tamanho depois da tela cheia: {entrar:?}");
    };
    assert_eq!((tamanho * 1.25).round(), egui::vec2(1920.0, 1081.0));

    assert_eq!(
        comandos(false),
        [egui::ViewportCommand::Fullscreen(false)],
        "sair devolve o tamanho de antes"
    );
}
