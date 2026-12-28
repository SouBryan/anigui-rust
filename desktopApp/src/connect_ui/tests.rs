
use super::*;

#[test]
fn cartao_fica_centrado_com_a_largura_maxima_na_janela_larga() {
    let full = Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0));
    let card = card_rect(full);
    assert_eq!(card.width(), CARD_W);
    assert_eq!(card.height(), CARD_H);
    assert_eq!(
        card.center(),
        full.center(),
        "o cartão fica no meio da janela"
    );
}

#[test]
fn janela_estreita_guarda_a_folga_do_cartao() {
    let full = Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 800.0));
    let card = card_rect(full);
    assert_eq!(
        card.width(),
        300.0 - CARD_MARGIN,
        "o cartão cabe com a folga dos dois lados"
    );
    assert_eq!(card.left(), CARD_MARGIN / 2.0);
    assert_eq!(card.right(), full.width() - CARD_MARGIN / 2.0);
}
