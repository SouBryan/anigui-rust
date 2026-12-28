use super::*;
use crate::player::geometry::{player_bar_geom, player_gear_rect};
use crate::test_support::janela;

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
