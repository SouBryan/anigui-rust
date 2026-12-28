use super::*;
use crate::settings::modals::modal_card;
use crate::settings::state::Modal;
use crate::test_support::tela;

#[test]
fn as_colunas_dividem_a_largura_util_do_card() {
    let card = modal_card(Modal::Settings, tela(1296.0, 886.0));
    // Duas colunas com 12 de respiro entre elas ocupam a largura do card menos as margens.
    assert_eq!(two_cols(card) * 2.0 + 12.0, card.width() - 48.0);
    // Três colunas com 10 de respiro entre elas ocupam a mesma faixa.
    assert_eq!(three_cols(card) * 3.0 + 20.0, card.width() - 48.0);
}
