
use super::*;

#[test]
fn a_curva_da_transicao_comeca_e_termina_nos_extremos() {
    // A busca binária de 16 passos converge para os extremos, não acerta o zero exato.
    assert!(ease(0.0, 0.35, 1.0) < 1e-6);
    assert!(
        (ease(1.0, 0.35, 1.0) - 1.0).abs() < 1e-6,
        "o fim da curva é 1"
    );
    let meio = ease(0.5, 0.35, 1.0);
    assert!(
        meio > 0.0 && meio < 1.0,
        "o meio do caminho fica entre os extremos: {meio}"
    );
}
