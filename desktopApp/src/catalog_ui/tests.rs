
use super::*;

#[test]
fn a_grade_cabe_quatro_cartoes_numa_janela_larga() {
    // 800 de largura: (800 + 16) / 200 = 4 colunas, e o respiro entre elas sai da largura.
    let g = grid_metrics(800.0, 8);
    assert_eq!(g.cols, 4);
    assert_eq!(g.card_w, 188.0, "(800 - 3 * 16) / 4");
    assert_eq!(g.card_h, 188.0 * 1.5 + 62.0);
    assert_eq!(
        g.content_h,
        2.0 * (g.card_h + 16.0),
        "oito entradas em duas linhas"
    );
}

#[test]
fn janela_estreita_fica_com_uma_coluna_e_o_cartao_encolhe() {
    let g = grid_metrics(150.0, 3);
    assert_eq!(g.cols, 1, "abaixo de CARD_MIN_W não cabe mais de uma");
    assert_eq!(g.card_w, 150.0, "uma coluna usa a largura toda");
    assert_eq!(g.content_h, 3.0 * (g.card_h + 16.0));
}

#[test]
fn grade_sem_entrada_nao_ocupa_altura() {
    let g = grid_metrics(800.0, 0);
    assert_eq!(g.content_h, 0.0, "sem cartão não há o que rolar");
    assert_eq!(g.cols, 4, "as colunas continuam sendo as da largura");
}

#[test]
fn rotulo_da_busca_conta_os_aproximados() {
    assert_eq!(
        results_label("re:zero", 5, 2),
        "5 resultados para \"re:zero\" — 2 casam e 3 são aproximados"
    );
    assert_eq!(
        results_label("re:zero", 3, 3),
        "3 resultados para \"re:zero\"",
        "todos casando, não há o que separar"
    );
}
