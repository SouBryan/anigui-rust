
use super::*;

fn janela(largura: f32, altura: f32) -> Rect {
    Rect::from_min_size(pos2(0.0, 0.0), vec2(largura, altura))
}

/// Medida calculada em f32 nunca fecha igual no último bit; para geometria, um centésimo basta.
fn perto(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

#[test]
fn em_tela_cheia_a_area_e_a_tela_toda() {
    let full = janela(1920.0, 1080.0);
    assert_eq!(player_area(full, true), full);
}

#[test]
fn fora_da_tela_cheia_a_area_e_centrada_com_margem_e_teto() {
    let full = janela(1920.0, 1080.0);
    let area = player_area(full, false);
    assert_eq!(
        area.size(),
        vec2(PLAYER_CARD_MAX_W, PLAYER_CARD_MAX_H),
        "o teto vale em monitor grande"
    );
    assert_eq!(area.center(), full.center(), "centrado na janela");

    let area = player_area(janela(800.0, 600.0), false);
    assert_eq!(
        area.size(),
        vec2(720.0, 520.0),
        "janela pequena perde 80 px de cada lado"
    );
}

#[test]
fn o_card_tem_o_formato_do_video_e_nao_sobra_tarja() {
    let area = janela(1100.0, 760.0);

    let video = fit_aspect(area, ASPECT_16_9);
    assert_eq!(video.width(), 1100.0);
    assert!(
        perto(video.height(), 1100.0 * 9.0 / 16.0),
        "16:9 numa área 4:3 perde altura"
    );
    assert_eq!(video.center(), area.center());

    let quatro_tres = fit_aspect(area, 4.0 / 3.0);
    assert_eq!(quatro_tres.height(), 760.0, "4:3 usa a altura toda da área");
    assert!(perto(quatro_tres.width(), 760.0 * 4.0 / 3.0));
    assert!(quatro_tres.width() <= area.width());

    let ultra = fit_aspect(area, 21.0 / 9.0);
    assert_eq!(ultra.width(), 1100.0);
    assert!(perto(ultra.height(), 1100.0 * 9.0 / 21.0));
}

#[test]
fn formato_estranho_vira_16_por_9_e_area_vazia_nao_zera_o_card() {
    let area = janela(1100.0, 760.0);
    assert_eq!(
        fit_aspect(area, f64::NAN).size(),
        fit_aspect(area, ASPECT_16_9).size()
    );
    assert_eq!(
        fit_aspect(area, 0.0).size(),
        fit_aspect(area, ASPECT_16_9).size()
    );

    let vazio = fit_aspect(janela(0.0, 0.0), ASPECT_16_9);
    assert!(vazio.width() >= 1.0 && vazio.height() >= 1.0);
}
#[test]
fn o_menu_do_player_cai_acima_da_engrenagem_e_dentro_do_video() {
    let video = janela(1889.0, 816.0);
    let anchor = player_gear_rect(player_bar_geom(video));
    let painel = menu_panel(anchor, video, 5);

    assert_eq!(painel.width(), MENU_W);
    assert_eq!(painel.height(), 5.0 * MENU_ROW_H);
    assert_eq!(painel.bottom(), anchor.top(), "nasce acima da engrenagem");
    assert_eq!(painel.right(), anchor.right(), "alinhado com ela");
    assert!(video.contains_rect(painel));
}

#[test]
fn menu_colado_no_topo_do_video_encosta_no_respiro_de_oito() {
    let video = janela(800.0, 400.0);
    let anchor = Rect::from_min_size(pos2(700.0, 4.0), vec2(44.0, 44.0));
    let painel = menu_panel(anchor, video, 6);

    assert_eq!(painel.top(), video.top() + 8.0, "não sai por cima");
    assert!(video.contains_rect(painel));
}

#[test]
fn a_engrenagem_fica_no_canto_direito_da_fileira_de_botoes() {
    let bars = player_bar_geom(Rect::from_min_size(pos2(0.0, 0.0), vec2(1889.0, 816.0)));
    let gear = player_gear_rect(bars);
    assert_eq!(gear.size(), vec2(44.0, 44.0));
    assert_eq!(
        gear.right(),
        bars.row.right() - 44.0,
        "44 px de folga antes do X"
    );
    assert_eq!(gear.top(), bars.row.top(), "alinhada com a fileira");
}
