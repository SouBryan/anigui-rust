use super::*;
use crate::test_support::{arquivo, pasta};

#[test]
fn a_grade_divide_a_largura_entre_as_colunas() {
    let larga = grid_metrics(1296.0);
    assert_eq!(larga.cols, 3);
    assert_eq!(larga.card_w, (1296.0 - larga.gap * 2.0) / 3.0);
    // Três colunas mais dois respiros preenchem a largura toda.
    assert_eq!(larga.card_w * 3.0 + larga.gap * 2.0, 1296.0);

    let media = grid_metrics(700.0);
    assert_eq!(media.cols, 2);

    let estreita = grid_metrics(500.0);
    assert_eq!(estreita.cols, 1);
    assert_eq!(estreita.card_w, 500.0, "uma coluna ocupa tudo, sem respiro");
}

#[test]
fn a_altura_conta_as_linhas_cheias_e_a_ultima_pela_metade() {
    let grid = grid_metrics(1296.0);
    let linha = ROW_H + grid.row_gap;

    assert_eq!(
        grid_total_h(0, grid),
        grid.top_pad,
        "sem itens, só o respiro do topo"
    );
    assert_eq!(
        grid_total_h(3, grid),
        grid.top_pad + linha,
        "três itens, uma linha"
    );
    assert_eq!(
        grid_total_h(4, grid),
        grid.top_pad + linha * 2.0,
        "o quarto abre a segunda linha"
    );
    assert_eq!(grid_total_h(9, grid), grid.top_pad + linha * 3.0);
}

#[test]
fn cada_cartao_cai_na_sua_coluna_e_linha() {
    let clip = Rect::from_min_size(pos2(10.0, 100.0), vec2(1296.0, 600.0));
    let grid = grid_metrics(clip.width());

    let primeiro = grid_card_rect(clip, 0, grid, 0.0);
    assert_eq!(primeiro.min, pos2(10.0, 100.0 + grid.top_pad));
    assert_eq!(primeiro.size(), vec2(grid.card_w, ROW_H));

    let segunda_coluna = grid_card_rect(clip, 1, grid, 0.0);
    assert_eq!(
        segunda_coluna.left() - primeiro.left(),
        grid.card_w + grid.gap
    );

    let segunda_linha = grid_card_rect(clip, grid.cols, grid, 0.0);
    assert_eq!(segunda_linha.top() - primeiro.top(), ROW_H + grid.row_gap);

    let rolado = grid_card_rect(clip, 0, grid, 40.0);
    assert_eq!(
        rolado.top(),
        primeiro.top() - 40.0,
        "a rolagem sobe o cartão"
    );
}

#[test]
fn o_cartao_sob_o_rato_sobe_e_leva_o_checkbox() {
    let card = Rect::from_min_size(pos2(100.0, 200.0), vec2(400.0, ROW_H));

    let (parado, check_hit, check_visual) = grid_hover_lift(card, false);
    assert_eq!(parado, card);
    assert_eq!(check_hit.min, pos2(card.right() - 36.0, card.top() + 10.0));
    assert_eq!(check_hit.size(), vec2(32.0, 32.0));
    assert_eq!(
        check_visual.size(),
        vec2(20.0, 20.0),
        "o desenho é menor que a área do clique"
    );
    assert_eq!(check_visual.center(), check_hit.center());

    let (hover, check_hit_hover, check_visual_hover) = grid_hover_lift(card, true);
    assert_eq!(hover.top(), card.top() - 4.0, "o cartão sobe 4 pixels");
    assert_eq!(
        check_hit_hover.top(),
        check_hit.top() - 4.0,
        "o checkbox acompanha"
    );
    assert_eq!(check_visual_hover.center().y, check_visual.center().y - 4.0);
    assert_eq!(hover.bottom(), card.bottom() - 4.0);
}

#[test]
fn a_linha_de_apoio_diz_pasta_ou_tamanho_e_a_data() {
    let data_pasta = format_date("2026-11-04T03:00:00Z");
    assert_eq!(
        card_meta(&pasta("Animes"), false),
        format!("Folder • {data_pasta}")
    );
    assert_eq!(
        card_meta(&pasta("Animes"), true),
        format!("pasta • {data_pasta}")
    );

    let data_arquivo = format_date("2026-12-16T03:00:00Z");
    let tamanho = format_size(123456789);
    assert_eq!(
        card_meta(&arquivo("a.mkv", 123456789), false),
        format!("{tamanho} • {data_arquivo}")
    );
    assert_eq!(
        card_meta(&arquivo("a.mkv", 123456789), true),
        format!("{tamanho} • {data_arquivo}"),
        "arquivo não muda o rótulo entre os temas"
    );
}
