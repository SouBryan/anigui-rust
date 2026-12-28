
use super::*;

fn full(w: f32, h: f32) -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(w, h))
}

#[test]
fn o_card_cabe_na_janela_e_fica_centrado() {
    let janela = full(1296.0, 886.0);
    let card = modal_card(Modal::Settings, janela);
    assert_eq!(card.width(), MODAL_W);
    assert_eq!(card.height(), SETTINGS_H);
    assert_eq!(card.center(), janela.center());
}

#[test]
fn janela_pequena_encolhe_o_card_sem_estourar() {
    let janela = full(400.0, 500.0);
    for modal in [Modal::Settings, Modal::About] {
        let card = modal_card(modal, janela);
        assert!(janela.contains_rect(card), "o card não cabe em 400x500");
    }
    assert_eq!(modal_card(Modal::Settings, janela).height(), 460.0);
    assert_eq!(modal_card(Modal::About, janela).height(), 460.0);
}

#[test]
fn o_sobre_e_mais_baixo_que_as_configuracoes() {
    let janela = full(1296.0, 886.0);
    assert!(
        modal_card(Modal::About, janela).height() < modal_card(Modal::Settings, janela).height()
    );
}

#[test]
fn as_colunas_dividem_a_largura_util_do_card() {
    let card = modal_card(Modal::Settings, full(1296.0, 886.0));
    // Duas colunas com 12 de respiro entre elas ocupam a largura do card menos as margens.
    assert_eq!(two_cols(card) * 2.0 + 12.0, card.width() - 48.0);
    // Três colunas com 10 de respiro entre elas ocupam a mesma faixa.
    assert_eq!(three_cols(card) * 3.0 + 20.0, card.width() - 48.0);
}
