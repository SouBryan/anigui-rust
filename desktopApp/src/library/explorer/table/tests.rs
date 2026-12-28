use super::*;
use crate::test_support::{arquivo, pasta};

#[test]
fn a_altura_da_lista_e_a_faixa_de_titulos_mais_as_linhas() {
    assert_eq!(table_height(0), TABLE_HEAD_H);
    assert_eq!(table_height(1) - table_height(0), TABLE_ROW_H);
    assert_eq!(table_height(7), TABLE_HEAD_H + 7.0 * TABLE_ROW_H);
}

#[test]
fn as_linhas_da_lista_encostam_uma_na_outra() {
    let primeira = table_row_rect(21.0, 900.0, 60.0, 0);
    assert_eq!(primeira.min, pos2(21.0, 60.0));
    assert_eq!(primeira.size(), vec2(900.0, TABLE_ROW_H));
    assert_eq!(
        table_row_rect(21.0, 900.0, 60.0, 1).top() - primeira.top(),
        TABLE_ROW_H
    );
    assert_eq!(
        table_row_rect(21.0, 900.0, 60.0, 3).top(),
        60.0 + 3.0 * TABLE_ROW_H
    );
}

#[test]
fn a_coluna_de_tamanho_da_lista_diz_travessao_para_pasta() {
    assert_eq!(table_size_label(&pasta("Animes")), "—");
    assert_eq!(
        table_size_label(&arquivo("a.mkv", 123456789)),
        format_size(123456789)
    );
}

#[test]
fn as_colunas_fixas_saem_do_que_sobra() {
    let cols = table_cols(None, 1000.0);
    assert_eq!(cols.check_w, 48.0);
    assert_eq!(cols.action_w, 72.0);
    // As três colunas elásticas mais as duas fixas preenchem a largura interna.
    assert_eq!(
        cols.name_w + cols.size_w + cols.date_w + cols.check_w + cols.action_w,
        1000.0
    );

    // O que veio do arrasto é respeitado no tamanho e na data; o nome fica com o resto.
    let arrastadas = table_cols(Some([1.0, 120.0, 150.0]), 1000.0);
    assert_eq!((arrastadas.size_w, arrastadas.date_w), (120.0, 150.0));
    assert_eq!(arrastadas.name_w, 1000.0 - 48.0 - 72.0 - 120.0 - 150.0);
}
