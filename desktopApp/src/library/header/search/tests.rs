use super::*;

#[test]
fn a_busca_fica_entre_o_piso_e_o_teto() {
    assert_eq!(
        search_width(0.0, 1000.0),
        SEARCH_MAX_W,
        "janela larga não estica a busca"
    );
    assert_eq!(
        search_width(0.0, 200.0),
        SEARCH_MIN_W,
        "janela estreita não some com ela"
    );
    assert_eq!(
        search_width(100.0, 440.0),
        200.0,
        "no meio do intervalo a busca cede o que sobra"
    );
}
