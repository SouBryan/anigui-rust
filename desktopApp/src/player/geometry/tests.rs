use super::*;
use crate::test_support::{janela, perto};

#[test]
fn barra_do_player_segue_as_medidas_do_player_de_referencia() {
    // Player de 1889x816: barra de 116 px, margem de 20 px, tempos de 100 px e trilho entre eles.
    let g = player_bar_geom(Rect::from_min_size(pos2(0.0, 0.0), vec2(1889.0, 816.0)));
    assert_eq!(g.bar.top(), 700.0);
    assert_eq!(g.row.top(), 720.0);
    assert_eq!(g.row.left(), 20.0);
    assert_eq!(g.row.width(), 1849.0);
    assert_eq!(g.time_l.left(), 20.0);
    assert_eq!(g.time_l.width(), 100.0);
    assert!((g.track.left() - 130.0).abs() < 0.01);
    assert!((g.track.width() - 1629.0).abs() < 0.01);
    assert!((g.track.center().y - 780.5).abs() < 0.01);
    assert!((g.time_r.right() - 1869.0).abs() < 0.01);
    assert!((g.time_r.left() - 1769.0).abs() < 0.01);
}

#[test]
fn barra_do_player_cabe_em_janela_pequena() {
    let g = player_bar_geom(Rect::from_min_size(pos2(0.0, 0.0), vec2(420.0, 236.0)));
    assert!(g.track.width() > 0.0);
    assert!(g.track.left() >= g.time_l.right());
    assert!(g.track.right() <= g.time_r.left());
    assert!(g.track.top() >= g.bar.top() && g.track.bottom() <= g.bar.bottom());
}

#[test]
fn painel_do_volume_fica_inteiro_acima_do_icone() {
    let icon = Rect::from_min_size(pos2(100.0, 500.0), vec2(44.0, 44.0));
    let panel = volume_panel_rect(icon);
    assert_eq!(panel.width(), 44.0);
    assert_eq!(panel.height(), 100.0);
    assert_eq!(panel.bottom(), icon.top() - 8.0);
    assert_eq!(panel.center().x, icon.center().x);
    // O mouse sobre o painel (e não sobre o ícone) mantém o controle aberto.
    assert!(panel.contains(pos2(icon.center().x, panel.center().y)));
}

#[test]
fn posicao_das_legendas_acompanha_a_altura_do_video() {
    // 618,8 px de vídeo (o player na janela) pede ~85%; 1080 px pede ~93,5%.
    assert!((84.0..=86.0).contains(&sub_pos_for(618.8)));
    assert!((93.0..=94.5).contains(&sub_pos_for(1080.0)));
    // Vídeo muito baixo não empurra a legenda para fora do topo.
    assert_eq!(sub_pos_for(100.0), 50.0);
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
