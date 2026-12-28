use super::*;
use crate::test_support::tela;

#[test]
fn o_card_cabe_na_janela_e_fica_centrado() {
    let janela = tela(1296.0, 886.0);
    let card = modal_card(Modal::Settings, janela);
    assert_eq!(card.width(), MODAL_W);
    assert_eq!(card.height(), SETTINGS_H);
    assert_eq!(card.center(), janela.center());
}

#[test]
fn janela_pequena_encolhe_o_card_sem_estourar() {
    let janela = tela(400.0, 500.0);
    for modal in [Modal::Settings, Modal::About] {
        let card = modal_card(modal, janela);
        assert!(janela.contains_rect(card), "o card não cabe em 400x500");
    }
    assert_eq!(modal_card(Modal::Settings, janela).height(), 460.0);
    assert_eq!(modal_card(Modal::About, janela).height(), 460.0);
}

#[test]
fn o_sobre_e_mais_baixo_que_as_configuracoes() {
    let janela = tela(1296.0, 886.0);
    assert!(
        modal_card(Modal::About, janela).height() < modal_card(Modal::Settings, janela).height()
    );
}
