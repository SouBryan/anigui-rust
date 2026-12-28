use super::*;

#[test]
fn janela_estreita_empilha_a_fila_embaixo_do_explorador() {
    let (browser, transfer) = layout_rects(Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 800.0)));
    assert_eq!((browser.left(), browser.right()), (16.0, 884.0));
    assert_eq!(
        transfer.top(),
        browser.bottom() + 16.0,
        "a fila entra logo abaixo"
    );
    assert_eq!(transfer.bottom(), 784.0);
    assert_eq!((transfer.left(), transfer.right()), (16.0, 884.0));
}

#[test]
fn janela_larga_poe_a_fila_a_direita_com_a_largura_do_painel() {
    let (browser, transfer) =
        layout_rects(Rect::from_min_size(pos2(0.0, 0.0), vec2(1400.0, 800.0)));
    assert_eq!(transfer.width(), TRANSFER_PANEL_WIDTH);
    assert_eq!(
        browser.right(),
        transfer.left() - 16.0,
        "16 px entre os dois"
    );
    assert_eq!(
        browser.bottom(),
        784.0,
        "lado a lado, os dois vão até embaixo"
    );
    assert_eq!(transfer.bottom(), 784.0);
}

#[test]
fn entre_960_e_1120_a_fila_encolhe_para_280() {
    let (_, transfer) = layout_rects(Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 800.0)));
    assert_eq!(transfer.width(), 280.0);
}
